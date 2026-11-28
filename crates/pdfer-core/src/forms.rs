//! AcroForm fill-in and visual signature stamping.
use crate::{PdfError, Result};
use pdfium_render::prelude::*;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct FormField {
    pub page: usize,
    pub name: String,
    pub kind: &'static str,
    pub value: Option<String>,
    pub checked: Option<bool>,
}

pub fn list_fields(doc: &PdfDocument) -> Vec<FormField> {
    let mut out = Vec::new();
    for (pi, page) in doc.pages().iter().enumerate() {
        for ann in page.annotations().iter() {
            let Some(field) = ann.as_form_field() else { continue };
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
            out.push(FormField { page: pi, name, kind, value, checked });
        }
    }
    out
}

/// Set a text field's value by name. Returns `Ok(false)` if no such field exists.
pub fn set_text(doc: &mut PdfDocument, name: &str, value: &str) -> Result<bool> {
    let mut found = false;
    for page in doc.pages().iter() {
        for mut ann in page.annotations().iter() {
            let Some(field) = ann.as_form_field_mut() else { continue };
            if field.name().as_deref() != Some(name) { continue }
            if let Some(t) = field.as_text_field_mut() {
                t.set_value(value)?;
                found = true;
            }
        }
    }
    Ok(found)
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
