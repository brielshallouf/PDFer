//! Permanent redaction.
//!
//! Strategy: rasterize each affected page, paint opaque black over the redaction
//! rectangles *in the pixels*, and replace the page with the flattened image.
//! The original text, vector and image data for that page no longer exist in the
//! output, so nothing can be recovered by copy/paste, text extraction or
//! editing the PDF. Trade-off: redacted pages lose selectable text.
use crate::{PdfError, Rect, Result};
use pdfium_render::prelude::*;

const DPI_SCALE: f32 = 300.0 / 72.0;

/// Build a new document where every page in `rects_by_page` is redacted and
/// flattened; untouched pages are copied as-is.
pub fn redact<'a>(
    out: &mut PdfDocument<'a>, src: &PdfDocument, rects_by_page: &[(usize, Vec<Rect>)],
) -> Result<()> {
    let n = src.pages().len() as usize;
    for i in 0..n {
        let rects = rects_by_page.iter().find(|(p, _)| *p == i).map(|(_, r)| r);
        match rects {
            None => {
                let at = out.pages().len();
                out.pages_mut().copy_page_from_document(src, i as i32, at)?;
            }
            Some(rects) => redact_page(out, src, i, rects)?,
        }
    }
    Ok(())
}

fn redact_page(out: &mut PdfDocument, src: &PdfDocument, i: usize, rects: &[Rect]) -> Result<()> {
    let page = src.pages().get(i as i32).map_err(|_| PdfError::PageRange(i))?;
    let (w_pt, h_pt) = (page.width().value, page.height().value);
    let cfg = PdfRenderConfig::new().scale_page_by_factor(DPI_SCALE).render_annotations(true);
    let mut img = page.render_with_config(&cfg)?.as_image()?.to_rgba8();
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    for r in rects {
        // PDF origin is bottom-left; image origin is top-left.
        let x0 = ((r.left.min(r.right) / w_pt) * iw).floor().max(0.0) as u32;
        let x1 = ((r.left.max(r.right) / w_pt) * iw).ceil().min(iw) as u32;
        let y0 = (((h_pt - r.top.max(r.bottom)) / h_pt) * ih).floor().max(0.0) as u32;
        let y1 = (((h_pt - r.top.min(r.bottom)) / h_pt) * ih).ceil().min(ih) as u32;
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
    }
    let flat = image::DynamicImage::ImageRgba8(img);
    let at = out.pages().len();
    let mut new_page = out.pages_mut().create_page_at_index(
        PdfPagePaperSize::Custom(PdfPoints::new(w_pt), PdfPoints::new(h_pt)), at)?;
    let obj = PdfPageImageObject::new_with_size(out, &flat, PdfPoints::new(w_pt), PdfPoints::new(h_pt))?;
    new_page.objects_mut().add_image_object(obj)?;
    Ok(())
}
