use pdfer_core::*;
use pdfium_render::prelude::*;
use std::path::PathBuf;

fn engine() -> &'static Engine {
    let dir = std::env::var("PDFIUM_DYNAMIC_LIB_PATH").expect("set PDFIUM_DYNAMIC_LIB_PATH");
    Engine::global(&PathBuf::from(dir)).unwrap()
}

fn sample<'a>(e: &'a Engine, pages: &[&str]) -> PdfDocument<'a> {
    let mut doc = e.new_document().unwrap();
    let font = doc.fonts_mut().helvetica();
    for text in pages {
        let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).unwrap();
        page.objects_mut()
            .create_text_object(PdfPoints::new(72.0), PdfPoints::new(700.0), *text, font, PdfPoints::new(18.0))
            .unwrap();
    }
    doc
}

#[test]
fn render_and_search() {
    let e = engine();
    let doc = sample(e, &["Hello world", "Secret 12345"]);
    assert_eq!(page_infos(&doc).len(), 2);
    let png = render_page_png(&doc, 0, 1.0).unwrap();
    assert_eq!(&png[..4], b"\x89PNG");
    let hits = search_text(&doc, "secret", false).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page, 1);
    assert!(search_text(&doc, "secret", true).unwrap().is_empty());
}

#[test]
fn organize_ops() {
    let e = engine();
    let a = sample(e, &["A1", "A2", "A3"]);
    let b = sample(e, &["B1"]);
    let mut out = e.new_document().unwrap();
    organize::merge_into(&mut out, &a).unwrap();
    organize::merge_into(&mut out, &b).unwrap();
    assert_eq!(out.pages().len(), 4);
    organize::delete_pages(&mut out, &[1]).unwrap();
    assert_eq!(out.pages().len(), 3);
    organize::rotate_page(&mut out, 0, 90).unwrap();
    assert_eq!(out.pages().get(0).unwrap().rotation().unwrap().as_degrees() as u32, 90);
    let mut re = e.new_document().unwrap();
    organize::reorder(&mut re, &out, &[2, 1, 0]).unwrap();
    assert!(re.pages().get(0).unwrap().text().unwrap().all().contains("B1"));
    assert!(organize::delete_pages(&mut out, &[99]).is_err());
}

#[test]
fn redaction_removes_text_for_real() {
    let e = engine();
    let doc = sample(e, &["Public line", "Secret 12345"]);
    let hit = &search_text(&doc, "12345", false).unwrap()[0];
    let r = Rect { left: hit.left - 1.0, bottom: hit.bottom - 1.0, right: hit.right + 1.0, top: hit.top + 1.0 };
    let mut out = e.new_document().unwrap();
    redact::redact(&mut out, &doc, &[(1, vec![r])]).unwrap();
    // Save and reopen so we test the actual bytes, not in-memory state.
    let bytes = out.save_to_bytes().unwrap();
    let reopened = e.open_bytes(&bytes, None).unwrap();
    assert_eq!(reopened.pages().len(), 2);
    // Untouched page keeps its text; redacted page has no text at all (even "Secret").
    assert!(search_text(&reopened, "Public", false).unwrap().len() == 1);
    assert!(search_text(&reopened, "12345", false).unwrap().is_empty());
    assert!(search_text(&reopened, "Secret", false).unwrap().is_empty());
    assert!(!bytes.windows(5).any(|w| w == b"12345"));
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    let e = engine();
    assert!(e.open_bytes(b"not a pdf", None).is_err());
}

#[test]
fn session_lifecycle() {
    use pdfer_core::session::*;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("a.pdf");
    {
        let e = engine();
        sample(e, &["One", "Two", "Three"]).save_to_file(&src).unwrap();
    }
    let s = Session::new(engine());
    let info = s.open(&src, None).unwrap();
    assert_eq!(info.pages.len(), 3);
    assert_eq!(s.render(info.id, 0, 1.0).unwrap()[1..4], *b"PNG");
    assert_eq!(s.search(info.id, "Two", false).unwrap().len(), 1);
    let info2 = s.rotate(info.id, 0, 90).unwrap();
    assert_eq!(info2.pages.len(), 3);
    let m = s.merge(info.id, &src, None).unwrap();
    assert_eq!(m.pages.len(), 6);
    assert!(s.delete_pages(info.id, &[0, 1, 2, 3, 4, 5]).is_err());
    let d = s.delete_pages(info.id, &[5]).unwrap();
    assert_eq!(d.pages.len(), 5);
    let r = s.search(info.id, "Two", false).unwrap()[0].clone();
    let rects = [PageRect { page: r.page, rect: Rect { left: r.left, bottom: r.bottom, right: r.right, top: r.top } }];
    s.redact(info.id, &rects).unwrap();
    assert!(s.search(info.id, "Two", false).unwrap().len() == 1); // second copy from merge is untouched
    let out = dir.path().join("out.pdf");
    s.save(info.id, &out).unwrap();
    assert!(out.exists());
    s.close(info.id);
    assert!(s.render(info.id, 0, 1.0).is_err());
}

const FORM_PDF: &str = "%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[5 0 R 6 0 R]/DA(/Helv 0 Tf 0 g)/DR<</Font<</Helv 4 0 R>>>>/NeedAppearances true>>>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R 7 0 R]/Count 2>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Annots[5 0 R 6 0 R]/Resources<</Font<</Helv 4 0 R>>>>>>endobj
4 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj
5 0 obj<</Type/Annot/Subtype/Widget/FT/Tx/T(name)/Rect[50 200 250 230]/F 4/P 3 0 R/DA(/Helv 12 Tf 0 g)/V()>>endobj
6 0 obj<</Type/Annot/Subtype/Widget/FT/Btn/T(agree)/Rect[50 150 70 170]/F 4/P 3 0 R/V/Off/AS/Off/MK<</CA(4)>>/DA(/ZaDb 0 Tf 0 g)>>endobj
7 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]>>endobj
trailer<</Root 1 0 R/Size 8>>
%%EOF
";

#[test]
fn forms_fill_and_reorder() {
    use pdfer_core::session::*;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("form.pdf");
    std::fs::write(&src, FORM_PDF).unwrap();
    let s = Session::new(engine());
    let info = s.open(&src, None).unwrap();
    assert_eq!(info.pages.len(), 2);
    let fields = s.list_fields(info.id).unwrap();
    assert_eq!(fields.len(), 2, "{fields:?}");
    let name = fields.iter().find(|f| f.name == "name").unwrap().clone();
    let agree = fields.iter().find(|f| f.name == "agree").unwrap().clone();
    assert_eq!(name.kind, "text");
    assert_eq!(agree.kind, "checkbox");
    assert!(name.right - name.left > 100.0);
    s.set_text(info.id, name.page, name.idx, "Ada Lovelace").unwrap();
    s.set_checked(info.id, agree.page, agree.idx, true).unwrap();
    // Round trip through saved bytes.
    let out = dir.path().join("filled.pdf");
    s.save(info.id, &out).unwrap();
    let s2 = Session::new(engine());
    let d2 = s2.open(&out, None).unwrap();
    let f2 = s2.list_fields(d2.id).unwrap();
    assert_eq!(f2.iter().find(|f| f.name == "name").unwrap().value.as_deref(), Some("Ada Lovelace"));
    assert_eq!(f2.iter().find(|f| f.name == "agree").unwrap().checked, Some(true));
    // Reordering must not lose the form fields.
    let r = s.reorder(info.id, &[1, 0]).unwrap();
    assert_eq!(r.pages.len(), 2);
    let f3 = s.list_fields(info.id).unwrap();
    assert_eq!(f3.len(), 2, "fields lost after reorder: {f3:?}");
    assert_eq!(f3[0].page, 1);
    assert!(s.reorder(info.id, &[0, 0]).is_err());
    assert!(s.reorder(info.id, &[0]).is_err());
}

#[test]
fn reorder_changes_order() {
    use pdfer_core::session::*;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("a.pdf");
    sample(engine(), &["AAA", "BBB", "CCC"]).save_to_file(&src).unwrap();
    let s = Session::new(engine());
    let id = s.open(&src, None).unwrap().id;
    s.reorder(id, &[2, 0, 1]).unwrap();
    assert_eq!(s.search(id, "CCC", true).unwrap()[0].page, 0);
    assert_eq!(s.search(id, "AAA", true).unwrap()[0].page, 1);
    assert_eq!(s.search(id, "BBB", true).unwrap()[0].page, 2);
}

fn px(png: &[u8]) -> image::RgbaImage { image::load_from_memory(png).unwrap().to_rgba8() }
fn count_where(img: &image::RgbaImage, f: impl Fn(&[u8; 4]) -> bool) -> usize {
    img.pixels().filter(|p| f(&p.0)).count()
}

#[test]
fn annotations_markup_note_ink_text_and_undo() {
    use pdfer_core::annotate::MarkupKind;
    use pdfer_core::session::*;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("a.pdf");
    sample(engine(), &["Secret 12345"]).save_to_file(&src).unwrap();
    let s = Session::new(engine());
    let id = s.open(&src, None).unwrap().id;
    let base = px(&s.render(id, 0, 1.0).unwrap());
    // A 45%-opacity yellow over white is about (255, 246, 140).
    let yellow = |p: &[u8; 4]| p[0] > 200 && p[1] > 200 && p[2] < 180;
    assert_eq!(count_where(&base, yellow), 0);

    // Highlight: drag a rough rectangle around the word; it must snap to the text line.
    let hit = s.search(id, "Secret", true).unwrap()[0].clone();
    let area = Rect { left: hit.left + 1.0, right: hit.right - 1.0, bottom: hit.bottom + 2.0, top: hit.top - 2.0 };
    let info = s.markup(id, 0, MarkupKind::Highlight, area, [255, 235, 0]).unwrap();
    assert!(info.can_undo && !info.can_redo);
    let hl = px(&s.render(id, 0, 1.0).unwrap());
    assert!(count_where(&hl, yellow) > 300, "highlight not rendered");

    // Underline + strikeout + note exist as real annotations after a save/reload.
    s.markup(id, 0, MarkupKind::Underline, area, [0, 120, 255]).unwrap();
    s.markup(id, 0, MarkupKind::Strikeout, area, [255, 0, 0]).unwrap();
    let pre = px(&s.render(id, 0, 1.0).unwrap());
    s.note(id, 0, 300.0, 600.0, "Check this figure", [255, 200, 0]).unwrap();
    // The note shows up as a visible icon in the 20x20 pt box under its top-left corner.
    let post = px(&s.render(id, 0, 1.0).unwrap());
    let region = |img: &image::RgbaImage| (300..320u32).flat_map(|x| (242..262u32).map(move |y| (x, y)))
        .filter(|&(x, y)| img.get_pixel(x, y).0[2] < 200).count();
    assert!(region(&post) > region(&pre) + 40, "note icon not rendered: {} vs {}", region(&post), region(&pre));
    let out = dir.path().join("out.pdf");
    s.save(id, &out).unwrap();
    {
        let e = engine();
        let d = e.open_file(&out, None).unwrap();
        let page = d.pages().get(0).unwrap();
        let types: Vec<_> = page.annotations().iter().map(|a| a.annotation_type()).collect();
        assert!(types.contains(&PdfPageAnnotationType::Highlight), "{types:?}");
        assert!(types.contains(&PdfPageAnnotationType::Underline), "{types:?}");
        assert!(types.contains(&PdfPageAnnotationType::Strikeout), "{types:?}");
        let note = page.annotations().iter().find(|a| a.annotation_type() == PdfPageAnnotationType::Text).expect("note");
        assert_eq!(note.contents().as_deref(), Some("Check this figure"));
    }

    // Ink: a thick red stroke leaves red pixels on the right place.
    let red = |p: &[u8; 4]| p[0] > 200 && p[1] < 60 && p[2] < 60;
    let before = count_where(&px(&s.render(id, 0, 1.0).unwrap()), red);
    s.ink(id, 0, &[(100.0, 300.0), (200.0, 320.0), (300.0, 300.0)], [230, 20, 20], 4.0).unwrap();
    let after = px(&s.render(id, 0, 1.0).unwrap());
    assert!(count_where(&after, red) > before + 300);
    // A tap (single point) must not error.
    s.ink(id, 0, &[(50.0, 50.0)], [0, 0, 0], 3.0).unwrap();
    assert!(s.ink(id, 0, &[], [0, 0, 0], 3.0).is_err());

    // Text box is real, searchable text.
    s.text_box(id, 0, 72.0, 500.0, "Review by Friday\nthen send", 14.0, [0, 0, 0]).unwrap();
    assert_eq!(s.search(id, "Review by Friday", true).unwrap().len(), 1);
    assert_eq!(s.search(id, "then send", true).unwrap().len(), 1);

    // Undo walks back through every edit; redo returns.
    let mut n = 0;
    while s.undo(id).is_ok() { n += 1; assert!(n < 50); }
    assert_eq!(n, 7);
    assert_eq!(count_where(&px(&s.render(id, 0, 1.0).unwrap()), yellow), 0);
    assert!(s.search(id, "Review by Friday", true).unwrap().is_empty());
    let r = s.redo(id).unwrap();
    assert!(r.can_undo && r.can_redo);
    assert!(count_where(&px(&s.render(id, 0, 1.0).unwrap()), yellow) > 300);
    // A new edit clears the redo stack.
    let after_new = s.note(id, 0, 10.0, 100.0, "x", [255, 200, 0]).unwrap();
    assert!(!after_new.can_redo);
}
