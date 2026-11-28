//! Annotations.
//!
//! * Highlight / underline / strikeout / sticky note are real PDF annotations, so other
//!   viewers show them and they stay separate from the page content.
//! * Freehand ink and text boxes are drawn into the page content (always visible everywhere,
//!   but not editable afterwards in other viewers). Use undo while the document is open.
use crate::{PdfError, Rect, Result};
use pdfium_render::prelude::*;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MarkupKind {
    Highlight,
    Underline,
    Strikeout,
}

pub type Rgb = [u8; 3];

fn page_at<'a>(doc: &'a PdfDocument, page: usize) -> Result<PdfPage<'a>> {
    let i = i32::try_from(page).map_err(|_| PdfError::PageRange(page))?;
    doc.pages().get(i).map_err(|_| PdfError::PageRange(page))
}

fn pdf_rect(r: &Rect) -> PdfRect {
    PdfRect::new_from_values(
        r.bottom.min(r.top), r.left.min(r.right), r.bottom.max(r.top), r.left.max(r.right),
    )
}

/// Quad points in the order PDF viewers expect (Acrobat convention): top-left, top-right,
/// bottom-left, bottom-right. `PdfQuadPoints::from_rect` uses a different winding that
/// collapses to a zero-width sliver when PDFium draws the highlight.
fn quad(r: &Rect) -> PdfQuadPoints {
    let (l, rt) = (r.left.min(r.right), r.left.max(r.right));
    let (b, t) = (r.bottom.min(r.top), r.bottom.max(r.top));
    PdfQuadPoints::new_from_values(l, t, rt, t, l, b, rt, b)
}

/// Rectangles (one per text line) of the characters whose centre lies inside `area`.
/// Falls back to `area` itself when the region holds no text (e.g. a scanned page).
pub fn snap_to_text(page: &PdfPage, area: &Rect) -> Result<Vec<Rect>> {
    let (l, r) = (area.left.min(area.right), area.left.max(area.right));
    let (b, t) = (area.bottom.min(area.top), area.bottom.max(area.top));
    let mut lines: Vec<Rect> = Vec::new();
    let text = page.text()?;
    for ch in text.chars().iter() {
        if ch.unicode_char().map_or(true, |c| c.is_whitespace() || c.is_control()) { continue }
        let Ok(bb) = ch.loose_bounds() else { continue };
        let (cx, cy) = ((bb.left().value + bb.right().value) / 2.0, (bb.bottom().value + bb.top().value) / 2.0);
        if cx < l || cx > r || cy < b || cy > t { continue }
        let cr = Rect { left: bb.left().value, right: bb.right().value, bottom: bb.bottom().value, top: bb.top().value };
        let h = cr.top - cr.bottom;
        match lines.iter_mut().find(|ln| (ln.bottom - cr.bottom).abs() < h * 0.5) {
            Some(ln) => {
                ln.left = ln.left.min(cr.left); ln.right = ln.right.max(cr.right);
                ln.bottom = ln.bottom.min(cr.bottom); ln.top = ln.top.max(cr.top);
            }
            None => lines.push(cr),
        }
    }
    if lines.is_empty() {
        lines.push(Rect { left: l, right: r, bottom: b, top: t });
    }
    Ok(lines)
}

/// Add a highlight/underline/strikeout covering `area`, snapped to the text beneath it.
pub fn add_markup(doc: &mut PdfDocument, page: usize, kind: MarkupKind, area: &Rect, color: Rgb) -> Result<()> {
    let mut p = page_at(doc, page)?;
    let rects = snap_to_text(&p, area)?;
    // Highlights are translucent so the text underneath stays readable.
    let c = match kind {
        MarkupKind::Highlight => PdfColor::new(color[0], color[1], color[2], 115),
        _ => PdfColor::new(color[0], color[1], color[2], 255),
    };
    let union = rects.iter().fold(rects[0], |a, r| Rect {
        left: a.left.min(r.left), right: a.right.max(r.right), bottom: a.bottom.min(r.bottom), top: a.top.max(r.top),
    });
    macro_rules! build {
        ($ann:expr) => {{
            let mut a = $ann?;
            a.set_bounds(pdf_rect(&union))?;
            for r in &rects { a.attachment_points_mut().create_attachment_point_at_end(quad(r))?; }
            a.set_stroke_color(c)?;
        }};
    }
    let annots = p.annotations_mut();
    match kind {
        MarkupKind::Highlight => build!(annots.create_highlight_annotation()),
        MarkupKind::Underline => build!(annots.create_underline_annotation()),
        MarkupKind::Strikeout => build!(annots.create_strikeout_annotation()),
    }
    Ok(())
}

/// Sticky note: a note icon at (x, y) (its top-left corner) whose popup text is `text`.
pub fn add_note(doc: &mut PdfDocument, page: usize, x: f32, y: f32, text: &str, color: Rgb) -> Result<()> {
    let mut p = page_at(doc, page)?;
    let annots = p.annotations_mut();
    let mut a = annots.create_text_annotation(text)?;
    a.set_bounds(PdfRect::new_from_values(y - 20.0, x, y, x + 20.0))?;
    a.set_stroke_color(PdfColor::new(color[0], color[1], color[2], 255))?;
    a.set_fill_color(PdfColor::new(color[0], color[1], color[2], 255))?;
    Ok(())
}

/// Freehand stroke through `points` (PDF points, origin bottom-left).
pub fn add_ink(doc: &mut PdfDocument, page: usize, points: &[(f32, f32)], color: Rgb, width: f32) -> Result<()> {
    if points.is_empty() || points.len() > 20_000 {
        return Err(PdfError::Engine("invalid stroke".into()));
    }
    let mut p = page_at(doc, page)?;
    let (x0, y0) = points[0];
    let mut path = PdfPagePathObject::new(
        doc, PdfPoints::new(x0), PdfPoints::new(y0),
        Some(PdfColor::new(color[0], color[1], color[2], 255)), Some(PdfPoints::new(width.clamp(0.25, 40.0))), None,
    )?;
    // A single tap draws a dot.
    let pts = if points.len() == 1 { vec![(x0, y0), (x0 + 0.01, y0)] } else { points.to_vec() };
    for &(x, y) in &pts[1..] {
        path.line_to(PdfPoints::new(x), PdfPoints::new(y))?;
    }
    path.set_line_cap(PdfPageObjectLineCap::Round)?;
    path.set_line_join(PdfPageObjectLineJoin::Round)?;
    p.objects_mut().add_path_object(path)?;
    Ok(())
}

/// Text box. (x, y) is the top-left of the first line. Lines are split on '\n'.
/// Uses the built-in Helvetica, so characters outside Latin-1 may not render.
pub fn add_text(doc: &mut PdfDocument, page: usize, x: f32, y: f32, text: &str, size: f32, color: Rgb) -> Result<()> {
    let size = size.clamp(4.0, 144.0);
    let font = doc.fonts_mut().helvetica();
    let mut p = page_at(doc, page)?;
    for (i, line) in text.lines().enumerate() {
        if line.is_empty() { continue }
        let baseline = y - size * 0.9 - i as f32 * size * 1.2;
        let mut obj = p.objects_mut().create_text_object(
            PdfPoints::new(x), PdfPoints::new(baseline), line, font, PdfPoints::new(size),
        )?;
        obj.set_fill_color(PdfColor::new(color[0], color[1], color[2], 255))?;
    }
    Ok(())
}
