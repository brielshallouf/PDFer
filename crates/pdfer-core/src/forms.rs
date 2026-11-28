//! AcroForm fill-in and visual signature stamping.
use crate::{PdfError, Result};
use pdfium_render::prelude::*;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct FormField {
    pub page: usize,
    /// Index of the widget among the page's annotations; with `page` it identifies the field.
    pub idx: usize,
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
    pub read_only: bool,
    pub name: String,
    pub kind: &'static str,
    pub value: Option<String>,
    pub checked: Option<bool>,
}

pub fn list_fields(doc: &PdfDocument) -> Vec<FormField> {
    let mut out = Vec::new();
    for (pi, page) in doc.pages().iter().enumerate() {
        for (idx, ann) in page.annotations().iter().enumerate() {
            let Some(field) = ann.as_form_field() else { continue };
            let Ok(b) = ann.bounds() else { continue };
            let name = field.name().unwrap_or_default();
            let (kind, value, checked) = match field.field_type() {
                PdfFormFieldType::Text => ("text", field.as_text_field().and_then(|f| f.value()), None),
                PdfFormFieldType::Checkbox => (
                    "checkbox", None, field.as_checkbox_field().and_then(|f| f.is_checked().ok()),
                ),
                PdfFormFieldType::RadioButton => (
                    "radio", None, field.as_radio_button_field().and_then(|f| f.is_checked().ok()),
                ),
                PdfFormFieldType::ComboBox => ("combo", field.as_combo_box_field().and_then(|f| f.value()), None),
                PdfFormFieldType::ListBox => ("list", field.as_list_box_field().and_then(|f| f.value()), None),
                PdfFormFieldType::Signature => ("signature", None, None),
                _ => continue,
            };
            // Combo/list boxes can be read but not yet written by the PDF library wrapper.
            let read_only = matches!(kind, "combo" | "list" | "signature");
            out.push(FormField {
                page: pi, idx, left: b.left().value, bottom: b.bottom().value,
                right: b.right().value, top: b.top().value, read_only, name, kind, value, checked,
            });
        }
    }
    out
}

fn with_field<T>(
    doc: &mut PdfDocument, page: usize, idx: usize,
    f: impl FnOnce(&mut PdfFormField) -> Result<T>,
) -> Result<T> {
    let p = doc.pages().get(i32::try_from(page).map_err(|_| PdfError::PageRange(page))?)
        .map_err(|_| PdfError::PageRange(page))?;
    let mut annots = p.annotations();
    let mut ann = annots.get(idx).map_err(|_| PdfError::Engine("no such form field".into()))?;
    let field = ann.as_form_field_mut().ok_or_else(|| PdfError::Engine("not a form field".into()))?;
    f(field)
}

pub fn set_text(doc: &mut PdfDocument, page: usize, idx: usize, value: &str) -> Result<()> {
    with_field(doc, page, idx, |f| {
        let t = f.as_text_field_mut().ok_or_else(|| PdfError::Engine("not a text field".into()))?;
        Ok(t.set_value(value)?)
    })
}

/// Checkbox: sets the state. Radio button: `checked == true` selects it (radios cannot be cleared directly).
pub fn set_checked(doc: &mut PdfDocument, page: usize, idx: usize, checked: bool) -> Result<()> {
    with_field(doc, page, idx, |f| {
        if let Some(c) = f.as_checkbox_field_mut() { return Ok(c.set_checked(checked)?); }
        if let Some(r) = f.as_radio_button_field_mut() { if checked { return Ok(r.set_checked()?); } return Ok(()); }
        Err(PdfError::Engine("not a checkbox or radio button".into()))
    })
}

/// Stamp a PNG/JPEG image (e.g. a drawn or typed signature) onto a page.
/// Position is in PDF points, origin bottom-left. This is a *visual* signature only;
/// cryptographic signing is tracked in docs/ROADMAP.md.
pub fn stamp_image(
    doc: &mut PdfDocument, page: usize, image_bytes: &[u8],
    left: f32, bottom: f32, width: f32, height: f32,
) -> Result<()> {
    let img = image::load_from_memory(image_bytes).map_err(|e| PdfError::Image(e.to_string()))?;
    let mut p = doc.pages().get(i32::try_from(page).map_err(|_| PdfError::PageRange(page))?)
        .map_err(|_| PdfError::PageRange(page))?;
    let obj = PdfPageImageObject::new_with_size(doc, &img, PdfPoints::new(width), PdfPoints::new(height))?;
    let mut obj = obj;
    obj.translate(PdfPoints::new(left), PdfPoints::new(bottom))?;
    p.objects_mut().add_image_object(obj)?;
    Ok(())
}
