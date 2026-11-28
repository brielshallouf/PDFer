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
