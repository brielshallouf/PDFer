# Building

Engine (any OS):
```
# Download a pdfium-binaries release for your OS, then:
export PDFIUM_DYNAMIC_LIB_PATH=/path/to/pdfium/lib   # directory holding pdfium.dll / libpdfium.so
cargo test -p pdfer-core
```
Windows: use https://github.com/bblanchon/pdfium-binaries (`pdfium-win-x64.tgz`), place `pdfium.dll` in the dir above.
Desktop shell (to be added): requires Rust, Node 20+, and the WebView2 runtime; `npm run tauri build`.
