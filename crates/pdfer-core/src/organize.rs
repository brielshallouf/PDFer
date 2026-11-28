//! Merge, extract, delete, rotate and reorder pages. All indexes are zero-based.
use crate::{PdfError, Result};
use pdfium_render::prelude::*;

fn idx(i: usize) -> Result<i32> {
    i32::try_from(i).map_err(|_| PdfError::PageRange(i))
}

/// Append every page of `src` to the end of `dest`.
pub fn merge_into(dest: &mut PdfDocument, src: &PdfDocument) -> Result<()> {
    dest.pages_mut().append(src)?;
    Ok(())
}

/// Copy the given pages of `src` (in the given order) into `dest`.
pub fn extract_into(dest: &mut PdfDocument, src: &PdfDocument, pages: &[usize]) -> Result<()> {
    let n = src.pages().len() as usize;
    for &p in pages {
        if p >= n {
            return Err(PdfError::PageRange(p));
        }
    }
    for &p in pages {
        let at = dest.pages().len();
        dest.pages_mut().copy_page_from_document(src, idx(p)?, at)?;
    }
    Ok(())
}

pub fn delete_pages(doc: &mut PdfDocument, pages: &[usize]) -> Result<()> {
    let mut sorted = pages.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let n = doc.pages().len() as usize;
    if let Some(&bad) = sorted.iter().find(|&&p| p >= n) {
        return Err(PdfError::PageRange(bad));
    }
    // Delete from the end so earlier indexes stay valid.
    for &p in sorted.iter().rev() {
        doc.pages().get(idx(p)?)?.delete()?;
    }
    Ok(())
}

/// Rotate a page clockwise by 0/90/180/270 degrees (added to its current rotation).
pub fn rotate_page(doc: &mut PdfDocument, page: usize, degrees: u32) -> Result<()> {
    let mut p = doc.pages().get(idx(page).map_err(|_| PdfError::PageRange(page))?)
        .map_err(|_| PdfError::PageRange(page))?;
    let current = p.rotation()?.as_degrees() as u32;
    let total = (current + degrees) % 360;
    let rot = match total {
        0 => PdfPageRenderRotation::None,
        90 => PdfPageRenderRotation::Degrees90,
        180 => PdfPageRenderRotation::Degrees180,
        270 => PdfPageRenderRotation::Degrees270,
        _ => return Err(PdfError::Engine("rotation must be a multiple of 90".into())),
    };
    p.set_rotation(rot);
    Ok(())
}

/// Return a new document whose pages are `order` (indexes into `src`). Pages may be omitted or repeated.
pub fn reorder<'a>(new_doc: &mut PdfDocument<'a>, src: &PdfDocument, order: &[usize]) -> Result<()> {
    extract_into(new_doc, src, order)
}
