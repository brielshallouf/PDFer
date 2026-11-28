//! PDFer core engine.
//!
//! Design rules (see docs/SECURITY.md):
//! * No network access, ever. This crate has no HTTP dependency.
//! * PDF JavaScript and embedded launch actions are never executed
//!   (PDFium is loaded without V8/XFA).
//! * All input is treated as hostile; every failure is a `PdfError`, never a panic.

use pdfium_render::prelude::*;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("PDF engine error: {0}")]
    Engine(String),
    #[error("password required or incorrect")]
    Password,
    #[error("page {0} is out of range")]
    PageRange(usize),
    #[error("image encoding error: {0}")]
    Image(String),
}

impl From<PdfiumError> for PdfError {
    fn from(e: PdfiumError) -> Self {
        match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                PdfError::Password
            }
            other => PdfError::Engine(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, PdfError>;

#[derive(Debug, Clone, Serialize)]
pub struct PageInfo {
    pub width_pt: f32,
    pub height_pt: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub page: usize,
    /// Rectangle in PDF points, origin bottom-left.
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

/// Axis-aligned rectangle in PDF points, origin bottom-left.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Rect {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

pub struct Engine {
    pdfium: Pdfium,
}

impl Engine {
    /// Load PDFium from a specific directory (the app bundles it next to the exe).
    /// Never searches PATH or the working directory, to prevent DLL planting.
    pub fn from_library_dir(dir: &Path) -> Result<Self> {
        let name = Pdfium::pdfium_platform_library_name_at_path(dir);
        let bindings = Pdfium::bind_to_library(name)?;
        Ok(Self { pdfium: Pdfium::new(bindings) })
    }

    /// PDFium permits one binding per process, so the engine is a leaked singleton.
    pub fn global(dir: &Path) -> Result<&'static Engine> {
        static ENGINE: std::sync::OnceLock<Engine> = std::sync::OnceLock::new();
        if let Some(e) = ENGINE.get() { return Ok(e); }
        let e = Self::from_library_dir(dir)?;
        Ok(ENGINE.get_or_init(|| e))
    }

    pub fn open_file(&self, path: &Path, password: Option<&str>) -> Result<PdfDocument<'_>> {
        Ok(self.pdfium.load_pdf_from_file(path, password)?)
    }

    pub fn open_bytes<'a>(&'a self, bytes: &'a [u8], password: Option<&str>) -> Result<PdfDocument<'a>> {
        Ok(self.pdfium.load_pdf_from_byte_slice(bytes, password)?)
    }

    pub fn open_vec(&self, bytes: Vec<u8>, password: Option<&str>) -> Result<PdfDocument<'_>> {
        Ok(self.pdfium.load_pdf_from_byte_vec(bytes, password)?)
    }

    pub fn new_document(&self) -> Result<PdfDocument<'_>> {
        Ok(self.pdfium.create_new_pdf()?)
    }
}

pub fn page_infos(doc: &PdfDocument) -> Vec<PageInfo> {
    doc.pages()
        .iter()
        .map(|p| PageInfo { width_pt: p.width().value, height_pt: p.height().value })
        .collect()
}

/// Render one page to PNG. `scale` 1.0 = 72 dpi.
pub fn render_page_png(doc: &PdfDocument, index: usize, scale: f32) -> Result<Vec<u8>> {
    let page = get_page(doc, index)?;
    let cfg = PdfRenderConfig::new().scale_page_by_factor(scale.clamp(0.1, 8.0)).render_form_data(true);
    let bitmap = page.render_with_config(&cfg)?;
    let img = bitmap.as_image()?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| PdfError::Image(e.to_string()))?;
    Ok(out.into_inner())
}

pub fn search_text(doc: &PdfDocument, query: &str, case_sensitive: bool) -> Result<Vec<SearchHit>> {
    let mut hits = Vec::new();
    if query.is_empty() {
        return Ok(hits);
    }
    let opts = PdfSearchOptions::new().match_case(case_sensitive);
    for (i, page) in doc.pages().iter().enumerate() {
        let text = page.text()?;
        let search = text.search(query, &opts)?;
        for result in search.iter(PdfSearchDirection::SearchForward) {
            for seg in result.iter() {
                let b = seg.bounds();
                hits.push(SearchHit {
                    page: i,
                    left: b.left().value,
                    bottom: b.bottom().value,
                    right: b.right().value,
                    top: b.top().value,
                });
            }
        }
    }
    Ok(hits)
}

fn get_page<'a>(doc: &'a PdfDocument, index: usize) -> Result<PdfPage<'a>> {
    let i = i32::try_from(index).map_err(|_| PdfError::PageRange(index))?;
    doc.pages().get(i).map_err(|_| PdfError::PageRange(index))
}

pub fn save_to_file(doc: &PdfDocument, path: &Path) -> Result<()> {
    // Write to a temp file then rename so a crash never leaves a half-written PDF.
    let tmp = path.with_extension("pdf.tmp");
    doc.save_to_file(&tmp)?;
    std::fs::rename(&tmp, path).map_err(|e| PdfError::Engine(e.to_string()))
}

pub mod annotate;
pub mod create;
pub mod forms;
pub mod organize;
pub mod redact;
pub mod session;
