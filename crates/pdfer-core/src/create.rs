//! Creating new PDFs: blank pages, images (one per page) and plain text.
//!
//! Limits are deliberately conservative because inputs are untrusted files.
use crate::{PdfError, Result};
use pdfium_render::prelude::*;
use serde::Deserialize;
use std::io::Cursor;

pub const MAX_PAGES: usize = 2000;
pub const MAX_IMAGE_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_TEXT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_IMAGE_SIDE: u32 = 20_000;
const MAX_IMAGE_PIXELS: u64 = 120_000_000;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PageSize {
    A4,
    Letter,
    Legal,
}

impl PageSize {
    /// (width, height) in PDF points, portrait.
    pub fn points(self) -> (f32, f32) {
        match self {
            PageSize::A4 => (595.276, 841.89),
            PageSize::Letter => (612.0, 792.0),
            PageSize::Legal => (612.0, 1008.0),
        }
    }
}

fn custom(w: f32, h: f32) -> PdfPagePaperSize {
    PdfPagePaperSize::Custom(PdfPoints::new(w), PdfPoints::new(h))
}

pub fn blank(doc: &mut PdfDocument, size: PageSize, count: usize) -> Result<()> {
    if count == 0 || count > MAX_PAGES {
        return Err(PdfError::Engine(format!("page count must be 1 to {MAX_PAGES}")));
    }
    let (w, h) = size.points();
    for _ in 0..count {
        let at = doc.pages().len();
        doc.pages_mut().create_page_at_index(custom(w, h), at)?;
    }
    Ok(())
}

fn image_dims(bytes: &[u8]) -> Result<(u32, u32, bool)> {
    let err = |e: image::ImageError| PdfError::Image(e.to_string());
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
        .map_err(|e| PdfError::Image(e.to_string()))?;
    let is_jpeg = reader.format() == Some(image::ImageFormat::Jpeg);
    let (w, h) = reader.into_dimensions().map_err(err)?;
    if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE || (w as u64) * (h as u64) > MAX_IMAGE_PIXELS {
        return Err(PdfError::Image(format!("image is too large ({w}x{h})")));
    }
    Ok((w, h, is_jpeg))
}

/// Add one page for an image. `size == None` makes the page match the image (at 96 dpi);
/// otherwise the image is fitted, centred, inside a 36 pt margin on that paper size,
/// switching to landscape for wide images.
pub fn add_image_page(doc: &mut PdfDocument, bytes: &[u8], size: Option<PageSize>) -> Result<()> {
    if doc.pages().len() as usize >= MAX_PAGES {
        return Err(PdfError::Engine(format!("too many pages (max {MAX_PAGES})")));
    }
    let (iw, ih, is_jpeg) = image_dims(bytes)?;
    let (pw, ph, margin) = match size {
        None => (iw as f32 * 0.75, ih as f32 * 0.75, 0.0),
        Some(s) => {
            let (w, h) = s.points();
            if iw > ih { (h, w, 36.0) } else { (w, h, 36.0) }
        }
    };
    let scale = ((pw - 2.0 * margin) / iw as f32).min((ph - 2.0 * margin) / ih as f32);
    let (dw, dh) = (iw as f32 * scale, ih as f32 * scale);
    let mut obj = if is_jpeg {
        // JPEGs are embedded as-is (no recompression, so no quality loss and small files).
        let o = PdfPageImageObject::new_from_jpeg_reader(doc, Cursor::new(bytes.to_vec()))?;
        let mut o = o;
        o.scale(dw, dh)?;
        o
    } else {
        let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
            .map_err(|e| PdfError::Image(e.to_string()))?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(768 * 1024 * 1024);
        reader.limits(limits);
        let img = reader.decode().map_err(|e| PdfError::Image(e.to_string()))?;
        PdfPageImageObject::new_with_size(doc, &img, PdfPoints::new(dw), PdfPoints::new(dh))?
    };
    obj.translate(PdfPoints::new((pw - dw) / 2.0), PdfPoints::new((ph - dh) / 2.0))?;
    let at = doc.pages().len();
    let mut page = doc.pages_mut().create_page_at_index(custom(pw, ph), at)?;
    page.objects_mut().add_image_object(obj)?;
    Ok(())
}

/// Lay out plain text in Courier (fixed width, so wrapping is exact) on as many pages as needed.
/// Characters outside Latin-1 are replaced with '?', since the built-in font cannot draw them.
pub fn add_text_pages(doc: &mut PdfDocument, text: &str, size: PageSize, font_size: f32) -> Result<()> {
    let fs = font_size.clamp(6.0, 36.0);
    let (pw, ph) = size.points();
    let margin = 54.0;
    let cols = (((pw - 2.0 * margin) / (0.6 * fs)).floor() as usize).max(1);
    let line_h = fs * 1.2;
    let per_page = (((ph - 2.0 * margin) / line_h).floor() as usize).max(1);

    let clean = |c: char| match c { '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c, _ => '?' };
    let mut lines: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let raw = raw.replace('\t', "    ");
        let chars: Vec<char> = raw.chars().map(clean).collect();
        if chars.is_empty() { lines.push(String::new()); continue }
        // Wrap at the last space that fits; break long words.
        let mut start = 0;
        while start < chars.len() {
            let mut end = (start + cols).min(chars.len());
            if end < chars.len() {
                if let Some(sp) = chars[start..end].iter().rposition(|&c| c == ' ') {
                    if sp > 0 { end = start + sp; }
                }
            }
            lines.push(chars[start..end].iter().collect::<String>().trim_end().to_string());
            start = end;
            while start < chars.len() && chars[start] == ' ' && end < chars.len() { start += 1; }
        }
        if lines.len() > MAX_PAGES * per_page { return Err(PdfError::Engine("text is too long".into())); }
    }
    while lines.last().is_some_and(|l| l.is_empty()) { lines.pop(); }
    if lines.is_empty() { return Err(PdfError::Engine("the text file is empty".into())); }

    let font = doc.fonts_mut().courier();
    for chunk in lines.chunks(per_page) {
        let at = doc.pages().len();
        let mut page = doc.pages_mut().create_page_at_index(custom(pw, ph), at)?;
        for (i, line) in chunk.iter().enumerate() {
            if line.trim().is_empty() { continue }
            let y = ph - margin - fs * 0.9 - i as f32 * line_h;
            page.objects_mut().create_text_object(
                PdfPoints::new(margin), PdfPoints::new(y), line, font, PdfPoints::new(fs),
            )?;
        }
    }
    Ok(())
}
