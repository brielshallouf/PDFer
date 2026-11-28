# Security model

PDFs are a classic malware vector. PDFer's defenses:

1. **No network.** The core crate has no HTTP dependency. The Tauri shell must ship with a CSP of `default-src 'self'` and no `http` plugin allowed.
2. **No active content.** PDFium is built/loaded without V8 (JavaScript) and XFA. Launch/URI/embedded-file actions are never executed automatically; links open only after a user confirmation showing the URL.
3. **Hostile input.** Every parse/render failure surfaces as a `PdfError`. Fuzzing (`cargo fuzz`) of the open/render path is on the roadmap.
4. **Process isolation (planned).** Rendering moves into a separate low-privilege worker process (Windows job object / AppContainer) so a PDFium exploit cannot touch user files.
5. **DLL planting.** PDFium is loaded only from the app's own directory, never PATH or CWD.
6. **Atomic saves.** Write to a temp file then rename; never corrupt the original.
7. **Real redaction.** Redacted pages are rasterized with black pixels burned in, and the original page content is dropped (verified by test: the secret string is absent from output bytes). Cost: redacted pages lose selectable text.
8. **Supply chain.** Pinned dependencies, `cargo audit`/`cargo deny` in CI, pinned PDFium release with checksum verification, code-signed installer.

Known limits today: visual signatures are images, not cryptographic; encryption is not implemented yet.

## Creating PDFs from files
Image and text inputs are untrusted. Limits: 100 MB per image, 20,000 px per side, 120 megapixels total (checked from the header before decoding), 8 MB of text, 2,000 pages. JPEGs are embedded unmodified; other images are decoded with an allocation cap. Tests cover a decompression-bomb header and non-image files.
