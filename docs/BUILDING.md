# Building

## Engine tests (any OS)
```
# Download pdfium-binaries for your OS from https://github.com/bblanchon/pdfium-binaries
export PDFIUM_DYNAMIC_LIB_PATH=/path/to/pdfium/lib   # dir holding pdfium.dll / libpdfium.so
cargo test -p pdfer-core
```

## UI in a browser (no Rust needed)
`npm install && npm run dev` opens the UI against a built-in mock backend (dev builds only). Use this for design work.

## Desktop app (Windows)
Prereqs: Rust, Node 22, WebView2 (preinstalled on Windows 11).
```
# 1. put pdfium.dll at src-tauri/pdfium/pdfium.dll  (pdfium-win-x64 from pdfium-binaries)
# 2. dev:    set PDFIUM_DYNAMIC_LIB_PATH=<folder containing pdfium.dll>  then  npm run tauri dev
# 3. release: npm run tauri build   ->  target/release/bundle/nsis/PDFer_*_x64-setup.exe
```
CI (`.github/workflows/ci.yml`) does all of this on `windows-latest` and uploads the installer as an artifact.
