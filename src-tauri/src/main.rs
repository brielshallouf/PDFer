#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pdfer_core::session::{DocInfo, PageRect, Session};
use pdfer_core::{Engine, Rect, SearchHit};
use std::path::{Path, PathBuf};
use tauri::ipc::Response;
use tauri::State;

type R<T> = Result<T, String>;
fn e<T>(r: pdfer_core::Result<T>) -> R<T> { r.map_err(|e| e.to_string()) }

#[tauri::command]
fn open_pdf(s: State<Session>, path: String, password: Option<String>) -> R<DocInfo> {
    e(s.open(Path::new(&path), password.as_deref()))
}
#[tauri::command]
fn close_pdf(s: State<Session>, id: u32) { s.close(id) }
#[tauri::command]
fn render_page(s: State<Session>, id: u32, page: usize, scale: f32) -> R<Response> {
    e(s.render(id, page, scale)).map(Response::new)
}
#[tauri::command]
fn search(s: State<Session>, id: u32, query: String, case: bool) -> R<Vec<SearchHit>> {
    e(s.search(id, &query, case))
}
#[tauri::command]
fn rotate_page(s: State<Session>, id: u32, page: usize, degrees: u32) -> R<DocInfo> {
    e(s.rotate(id, page, degrees))
}
#[tauri::command]
fn delete_pages(s: State<Session>, id: u32, pages: Vec<usize>) -> R<DocInfo> {
    e(s.delete_pages(id, &pages))
}
#[tauri::command]
fn redact(s: State<Session>, id: u32, rects: Vec<PageRect>) -> R<DocInfo> {
    e(s.redact(id, &rects))
}
#[tauri::command]
fn merge_pdf(s: State<Session>, id: u32, path: String, password: Option<String>) -> R<DocInfo> {
    e(s.merge(id, Path::new(&path), password.as_deref()))
}
#[tauri::command]
fn stamp_signature(s: State<Session>, id: u32, page: usize, png: Vec<u8>, rect: Rect) -> R<()> {
    e(s.stamp(id, page, &png, rect))
}
#[tauri::command]
fn list_fields(s: State<Session>, id: u32) -> R<Vec<pdfer_core::forms::FormField>> {
    e(s.list_fields(id))
}
#[tauri::command]
fn set_field_text(s: State<Session>, id: u32, page: usize, idx: usize, value: String) -> R<()> {
    e(s.set_text(id, page, idx, &value))
}
#[tauri::command]
fn set_field_checked(s: State<Session>, id: u32, page: usize, idx: usize, checked: bool) -> R<()> {
    e(s.set_checked(id, page, idx, checked))
}
#[tauri::command]
fn reorder_pages(s: State<Session>, id: u32, order: Vec<usize>) -> R<DocInfo> {
    e(s.reorder(id, &order))
}
#[tauri::command]
fn save_pdf(s: State<Session>, id: u32, path: String) -> R<()> {
    e(s.save(id, Path::new(&path)))
}

/// PDFium is loaded only from the app's own directory (or an explicit dev override),
/// never from PATH or the current directory.
fn pdfium_dir() -> PathBuf {
    if cfg!(debug_assertions) {
        if let Ok(p) = std::env::var("PDFIUM_DYNAMIC_LIB_PATH") { return PathBuf::from(p); }
    }
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default()
}

fn main() {
    let engine = Engine::global(&pdfium_dir()).expect("could not load the PDF engine (pdfium.dll)");
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Session::new(engine))
        .invoke_handler(tauri::generate_handler![
            open_pdf, close_pdf, render_page, search, rotate_page, delete_pages, redact,
            merge_pdf, stamp_signature, save_pdf, list_fields, set_field_text, set_field_checked, reorder_pages
        ])
        .run(tauri::generate_context!())
        .expect("error while running PDFer");
}
