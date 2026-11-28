# PDFer

A safe, private, all-in-one PDF app for Windows: a trustworthy alternative to Adobe Acrobat.

**Principles:** offline by design (no telemetry, no cloud, no account) · no PDF JavaScript · memory-safe Rust core · open source (MIT).

**Stack:** Tauri 2 + Rust + [PDFium](https://pdfium.googlesource.com/pdfium/) (via `pdfium-render`), TypeScript UI.

## Status
| Area | Engine (`crates/pdfer-core`) | UI |
|---|---|---|
| View: render, text search | done, tested | todo |
| Organize: merge, extract, delete, rotate, reorder | done, tested | todo |
| Fill forms, visual signature stamp | done (needs more tests) | todo |
| Permanent redaction (rasterizing) | done, tested | todo |
| Annotations (highlight, notes, draw) | todo | todo |
| Password encrypt/decrypt, metadata scrub | todo | todo |
| Cryptographic (PAdES) signatures | todo | todo |

See [docs/ROADMAP.md](docs/ROADMAP.md), [docs/SECURITY.md](docs/SECURITY.md), [docs/BUILDING.md](docs/BUILDING.md).
