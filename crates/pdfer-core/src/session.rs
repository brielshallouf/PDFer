//! Open-document registry used by the desktop shell. Documents live here, in Rust;
//! the UI only holds numeric ids and receives rendered PNGs, never raw PDF structures.
use crate::annotate::{self, MarkupKind, Rgb};
use crate::create::{self, PageSize};
use crate::{forms, organize, redact, render_page_png, page_infos, save_to_file, search_text};
use crate::{Engine, PageInfo, PdfError, Rect, Result, SearchHit};
use pdfium_render::prelude::PdfDocument;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct DocInfo {
    pub id: u32,
    pub pages: Vec<PageInfo>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Default)]
struct History {
    undo: Vec<Vec<u8>>,
    redo: Vec<Vec<u8>>,
}

const MAX_UNDO: usize = 20;

struct Checkpoint<'a> { s: &'a Session, id: u32, armed: bool }
impl Checkpoint<'_> {
    fn keep(mut self) { self.armed = false; }
}
impl Drop for Checkpoint<'_> {
    fn drop(&mut self) {
        if self.armed {
            if let Ok(mut h) = self.s.history.lock() {
                if let Some(e) = h.get_mut(&self.id) { e.undo.pop(); }
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PageRect {
    pub page: usize,
    #[serde(flatten)]
    pub rect: Rect,
}

pub struct Session {
    engine: &'static Engine,
    docs: Mutex<HashMap<u32, PdfDocument<'static>>>,
    history: Mutex<HashMap<u32, History>>,
    next: AtomicU32,
}

impl Session {
    pub fn new(engine: &'static Engine) -> Self {
        Self { engine, docs: Mutex::new(HashMap::new()), history: Mutex::new(HashMap::new()), next: AtomicU32::new(1) }
    }

    fn with<T>(&self, id: u32, f: impl FnOnce(&mut PdfDocument<'static>) -> Result<T>) -> Result<T> {
        let mut g = self.docs.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?;
        let d = g.get_mut(&id).ok_or_else(|| PdfError::Engine("document is not open".into()))?;
        f(d)
    }

    fn insert(&self, doc: PdfDocument<'static>) -> Result<DocInfo> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let pages = page_infos(&doc);
        self.docs.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?.insert(id, doc);
        Ok(DocInfo { id, pages, can_undo: false, can_redo: false })
    }

    /// Remember the current state so the next edit can be undone. The returned guard throws the
    /// checkpoint away again unless `keep()` is called, so a failed edit leaves no empty undo step.
    fn checkpoint(&self, id: u32) -> Result<Checkpoint<'_>> {
        let bytes = self.with(id, |d| Ok(d.save_to_bytes()?))?;
        let mut h = self.history.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?;
        let e = h.entry(id).or_default();
        e.undo.push(bytes);
        if e.undo.len() > MAX_UNDO { e.undo.remove(0); }
        e.redo.clear();
        Ok(Checkpoint { s: self, id, armed: true })
    }

    fn swap_state(&self, id: u32, undo: bool) -> Result<DocInfo> {
        let current = self.with(id, |d| Ok(d.save_to_bytes()?))?;
        let target = {
            let mut h = self.history.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?;
            let e = h.entry(id).or_default();
            let (from, to) = if undo { (&mut e.undo, &mut e.redo) } else { (&mut e.redo, &mut e.undo) };
            let t = from.pop().ok_or_else(|| PdfError::Engine("nothing to undo".into()))?;
            to.push(current);
            t
        };
        let doc = self.engine.open_vec(target, None)?;
        self.docs.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?.insert(id, doc);
        self.info(id)
    }

    pub fn undo(&self, id: u32) -> Result<DocInfo> { self.swap_state(id, true) }
    pub fn redo(&self, id: u32) -> Result<DocInfo> { self.swap_state(id, false) }

    fn info(&self, id: u32) -> Result<DocInfo> {
        let pages = self.with(id, |d| Ok(page_infos(d)))?;
        let h = self.history.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?;
        let (can_undo, can_redo) = h.get(&id).map_or((false, false), |e| (!e.undo.is_empty(), !e.redo.is_empty()));
        Ok(DocInfo { id, pages, can_undo, can_redo })
    }

    pub fn open(&self, path: &Path, password: Option<&str>) -> Result<DocInfo> {
        let bytes = std::fs::read(path).map_err(|e| PdfError::Engine(e.to_string()))?;
        self.insert(self.engine.open_vec(bytes, password)?)
    }

    fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>> {
        let len = std::fs::metadata(path).map_err(|e| PdfError::Engine(e.to_string()))?.len();
        if len > max {
            return Err(PdfError::Engine(format!("{} is too large (limit {} MB)", path.display(), max / 1024 / 1024)));
        }
        std::fs::read(path).map_err(|e| PdfError::Engine(e.to_string()))
    }

    /// New untitled document with `count` blank pages.
    pub fn create_blank(&self, size: PageSize, count: usize) -> Result<DocInfo> {
        let mut doc = self.engine.new_document()?;
        create::blank(&mut doc, size, count)?;
        self.insert(doc)
    }

    /// New document with one page per image, in the given order.
    pub fn create_from_images(&self, files: &[PathBuf], size: Option<PageSize>) -> Result<DocInfo> {
        if files.is_empty() { return Err(PdfError::Engine("no images selected".into())); }
        let mut doc = self.engine.new_document()?;
        for f in files {
            let bytes = Self::read_capped(f, create::MAX_IMAGE_BYTES)?;
            create::add_image_page(&mut doc, &bytes, size).map_err(|e| match e {
                PdfError::Image(m) => PdfError::Image(format!("{}: {m}", f.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()))),
                other => other,
            })?;
        }
        self.insert(doc)
    }

    /// New document from a plain-text file (UTF-8; invalid bytes are replaced).
    pub fn create_from_text(&self, path: &Path, size: PageSize, font_size: f32) -> Result<DocInfo> {
        let bytes = Self::read_capped(path, create::MAX_TEXT_BYTES)?;
        let text = String::from_utf8_lossy(&bytes);
        let mut doc = self.engine.new_document()?;
        create::add_text_pages(&mut doc, text.trim_start_matches('\u{feff}'), size, font_size)?;
        self.insert(doc)
    }

    pub fn close(&self, id: u32) {
        if let Ok(mut g) = self.docs.lock() { g.remove(&id); }
        if let Ok(mut h) = self.history.lock() { h.remove(&id); }
    }

    pub fn render(&self, id: u32, page: usize, scale: f32) -> Result<Vec<u8>> {
        self.with(id, |d| render_page_png(d, page, scale))
    }

    pub fn search(&self, id: u32, q: &str, case: bool) -> Result<Vec<SearchHit>> {
        self.with(id, |d| search_text(d, q, case))
    }

    pub fn rotate(&self, id: u32, page: usize, degrees: u32) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| organize::rotate_page(d, page, degrees))?;
        cp.keep();
        self.info(id)
    }

    pub fn delete_pages(&self, id: u32, pages: &[usize]) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| {
            if pages.len() >= d.pages().len() as usize {
                return Err(PdfError::Engine("cannot delete every page".into()));
            }
            organize::delete_pages(d, pages)
        })?;
        cp.keep();
        self.info(id)
    }

    /// Permanently redact; replaces the document's content with the flattened result.
    pub fn redact(&self, id: u32, rects: &[PageRect]) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        let mut grouped: Vec<(usize, Vec<Rect>)> = Vec::new();
        for r in rects {
            match grouped.iter_mut().find(|(p, _)| *p == r.page) {
                Some((_, v)) => v.push(r.rect),
                None => grouped.push((r.page, vec![r.rect])),
            }
        }
        let mut out = self.engine.new_document()?;
        self.with(id, |d| redact::redact(&mut out, d, &grouped))?;
        self.docs.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?.insert(id, out);
        cp.keep();
        self.info(id)
    }

    pub fn merge(&self, id: u32, other: &Path, password: Option<&str>) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        let bytes = std::fs::read(other).map_err(|e| PdfError::Engine(e.to_string()))?;
        let src = self.engine.open_vec(bytes, password)?;
        self.with(id, |d| organize::merge_into(d, &src))?;
        cp.keep();
        self.info(id)
    }

    pub fn stamp(&self, id: u32, page: usize, png: &[u8], r: Rect) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| {
            forms::stamp_image(d, page, png, r.left, r.bottom, r.right - r.left, r.top - r.bottom)
        })?;
        cp.keep();
        self.info(id)
    }

    pub fn markup(&self, id: u32, page: usize, kind: MarkupKind, area: Rect, color: Rgb) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| annotate::add_markup(d, page, kind, &area, color))?;
        cp.keep();
        self.info(id)
    }

    pub fn note(&self, id: u32, page: usize, x: f32, y: f32, text: &str, color: Rgb) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| annotate::add_note(d, page, x, y, text, color))?;
        cp.keep();
        self.info(id)
    }

    pub fn ink(&self, id: u32, page: usize, points: &[(f32, f32)], color: Rgb, width: f32) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| annotate::add_ink(d, page, points, color, width))?;
        cp.keep();
        self.info(id)
    }

    pub fn text_box(&self, id: u32, page: usize, x: f32, y: f32, text: &str, size: f32, color: Rgb) -> Result<DocInfo> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| annotate::add_text(d, page, x, y, text, size, color))?;
        cp.keep();
        self.info(id)
    }

    pub fn list_fields(&self, id: u32) -> Result<Vec<forms::FormField>> {
        self.with(id, |d| Ok(forms::list_fields(d)))
    }

    pub fn set_text(&self, id: u32, page: usize, idx: usize, value: &str) -> Result<()> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| forms::set_text(d, page, idx, value))?;
        cp.keep();
        Ok(())
    }

    pub fn set_checked(&self, id: u32, page: usize, idx: usize, checked: bool) -> Result<()> {
        let cp = self.checkpoint(id)?;
        self.with(id, |d| forms::set_checked(d, page, idx, checked))?;
        cp.keep();
        Ok(())
    }

    /// New page order: `order[k]` is the old index of the page that ends up at position k.
    /// Must be a permutation of 0..n.
    pub fn reorder(&self, id: u32, order: &[usize]) -> Result<DocInfo> {
        let n = self.with(id, |d| Ok(d.pages().len() as usize))?;
        let mut seen = vec![false; n];
        if order.len() != n || order.iter().any(|&i| i >= n || std::mem::replace(&mut seen[i], true)) {
            return Err(PdfError::Engine("invalid page order".into()));
        }
        let cp = self.checkpoint(id)?;
        let bytes = self.with(id, |d| Ok(d.save_to_bytes()?))?;
        let out = self.engine.open_vec(organize::reorder_bytes(&bytes, order)?, None)?;
        self.docs.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?.insert(id, out);
        cp.keep();
        self.info(id)
    }

    pub fn save(&self, id: u32, path: &Path) -> Result<()> {
        self.with(id, |d| save_to_file(d, path))
    }
}
