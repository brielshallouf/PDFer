//! Open-document registry used by the desktop shell. Documents live here, in Rust;
//! the UI only holds numeric ids and receives rendered PNGs, never raw PDF structures.
use crate::{forms, organize, redact, render_page_png, page_infos, save_to_file, search_text};
use crate::{Engine, PageInfo, PdfError, Rect, Result, SearchHit};
use pdfium_render::prelude::PdfDocument;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct DocInfo {
    pub id: u32,
    pub pages: Vec<PageInfo>,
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
    next: AtomicU32,
}

impl Session {
    pub fn new(engine: &'static Engine) -> Self {
        Self { engine, docs: Mutex::new(HashMap::new()), next: AtomicU32::new(1) }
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
        Ok(DocInfo { id, pages })
    }

    fn info(&self, id: u32) -> Result<DocInfo> {
        self.with(id, |d| Ok(DocInfo { id, pages: page_infos(d) }))
    }

    pub fn open(&self, path: &Path, password: Option<&str>) -> Result<DocInfo> {
        let bytes = std::fs::read(path).map_err(|e| PdfError::Engine(e.to_string()))?;
        self.insert(self.engine.open_vec(bytes, password)?)
    }

    pub fn close(&self, id: u32) {
        if let Ok(mut g) = self.docs.lock() { g.remove(&id); }
    }

    pub fn render(&self, id: u32, page: usize, scale: f32) -> Result<Vec<u8>> {
        self.with(id, |d| render_page_png(d, page, scale))
    }

    pub fn search(&self, id: u32, q: &str, case: bool) -> Result<Vec<SearchHit>> {
        self.with(id, |d| search_text(d, q, case))
    }

    pub fn rotate(&self, id: u32, page: usize, degrees: u32) -> Result<DocInfo> {
        self.with(id, |d| organize::rotate_page(d, page, degrees))?;
        self.info(id)
    }

    pub fn delete_pages(&self, id: u32, pages: &[usize]) -> Result<DocInfo> {
        self.with(id, |d| {
            if pages.len() >= d.pages().len() as usize {
                return Err(PdfError::Engine("cannot delete every page".into()));
            }
            organize::delete_pages(d, pages)
        })?;
        self.info(id)
    }

    /// Permanently redact; replaces the document's content with the flattened result.
    pub fn redact(&self, id: u32, rects: &[PageRect]) -> Result<DocInfo> {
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
        self.info(id)
    }

    pub fn merge(&self, id: u32, other: &Path, password: Option<&str>) -> Result<DocInfo> {
        let bytes = std::fs::read(other).map_err(|e| PdfError::Engine(e.to_string()))?;
        let src = self.engine.open_vec(bytes, password)?;
        self.with(id, |d| organize::merge_into(d, &src))?;
        self.info(id)
    }

    pub fn stamp(&self, id: u32, page: usize, png: &[u8], r: Rect) -> Result<()> {
        self.with(id, |d| {
            forms::stamp_image(d, page, png, r.left, r.bottom, r.right - r.left, r.top - r.bottom)
        })
    }

    pub fn list_fields(&self, id: u32) -> Result<Vec<forms::FormField>> {
        self.with(id, |d| Ok(forms::list_fields(d)))
    }

    pub fn set_text(&self, id: u32, page: usize, idx: usize, value: &str) -> Result<()> {
        self.with(id, |d| forms::set_text(d, page, idx, value))
    }

    pub fn set_checked(&self, id: u32, page: usize, idx: usize, checked: bool) -> Result<()> {
        self.with(id, |d| forms::set_checked(d, page, idx, checked))
    }

    /// New page order: `order[k]` is the old index of the page that ends up at position k.
    /// Must be a permutation of 0..n.
    pub fn reorder(&self, id: u32, order: &[usize]) -> Result<DocInfo> {
        let n = self.with(id, |d| Ok(d.pages().len() as usize))?;
        let mut seen = vec![false; n];
        if order.len() != n || order.iter().any(|&i| i >= n || std::mem::replace(&mut seen[i], true)) {
            return Err(PdfError::Engine("invalid page order".into()));
        }
        let bytes = self.with(id, |d| Ok(d.save_to_bytes()?))?;
        let out = self.engine.open_vec(organize::reorder_bytes(&bytes, order)?, None)?;
        self.docs.lock().map_err(|_| PdfError::Engine("lock poisoned".into()))?.insert(id, out);
        self.info(id)
    }

    pub fn save(&self, id: u32, path: &Path) -> Result<()> {
        self.with(id, |d| save_to_file(d, path))
    }
}
