# PDFer

A safe, private, all-in-one PDF app for Windows: a trustworthy alternative to Adobe Acrobat.

**Principles:** offline by design (no telemetry, no cloud, no account) · no PDF JavaScript · memory-safe Rust core · open source (MIT).

**Stack:** Tauri 2 + Rust + [PDFium](https://pdfium.googlesource.com/pdfium/) (via `pdfium-render`), TypeScript UI.

## Status
| Area | Engine | UI |
|---|---|---|
| View: render, zoom, thumbnails, tabs, text search | done, tested | done |
| Organize: append PDF, rotate, delete page | done, tested | done |
| Permanent redaction (rasterizing) | done, tested | done |
| Sign: draw/type signature, place as image | done | done |
| Open password-protected PDFs | done | done |
| Create PDFs: blank, from images (JPG/PNG), from text files | done, tested | done |
| Fill forms: text, checkbox, radio (combo/list shown read-only) | done, tested | done |
| Drag-to-reorder pages | done, tested | done |
| Split / extract pages | engine done | todo |
| Annotations: highlight, underline, strikethrough, sticky note | done, tested | done |
| Annotations: freehand draw, text box (baked into page content) | done, tested | done |
| Undo / redo (all edits, 20 steps) | done, tested | done |
| Password encrypt, metadata scrub | todo | todo |
| Cryptographic (PAdES) signatures | todo | todo |

The desktop shell (`src-tauri`) has not yet been compiled or run on Windows; CI will do the first build.

See [docs/ROADMAP.md](docs/ROADMAP.md), [docs/SECURITY.md](docs/SECURITY.md), [docs/BUILDING.md](docs/BUILDING.md).
