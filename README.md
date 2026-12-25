# Duplicate Document Cleaner

Find and safely remove duplicate documents across folders without risking false positives. Built on the shared [`duplicate-cleaner-core`](https://github.com/honneground/duplicate-cleaner-core) Rust engine and Material 3 Expressive UI.

## Detection Modes

- **Standard (Canonical content)** — Lossless structural normalization that ignores re-save and metadata noise while never merging documents with different text, layout, annotations, formulas, or embedded media:
  - **Plain text & markup** (`.txt`, `.md`, `.csv`, `.json`, `.xml`, `.html`, `.htm`, `.tex`): strips UTF-8 BOM and unifies CRLF/LF line endings; every other character is hashed verbatim.
  - **Office / ODF / EPUB containers** (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`, `.epub`): sorts entries canonically, strips pure metadata (`docProps/`, Word `rsid` attributes, ODF `meta.xml` / `Thumbnails/`, EPUB book information such as title, author, identifier, and dates, ZIP timestamps/compression), and hashes all body XML, styles, formulas, and embedded media byte-for-byte.
  - **PDF** (`.pdf`, native desktop): ignores `/Info` metadata, xref offsets, and stream re-compression while hashing inherited page geometry, decompressed page content streams, fonts, annotations, and embedded images (including scanned image-only PDFs). Encrypted PDFs and legacy binary Office files (`.doc`, `.xls`, `.ppt`) fall back safely to exact bytes.
- **Fast (Exact file)** — Size bucketing, 4 KB head/tail sampling, and streaming BLAKE3.
- **You decide what counts as a duplicate**: **Settings → Scanning** can require document properties (title, author, dates) or the line endings and byte order mark of text files to match in Standard mode. Both are off by default. PDF files opened in a browser are always compared byte by byte.
- **Keeps the best-described copy**: the default keep rule, *Most Complete Info → First by Name*, prefers the PDF, Office, OpenDocument, or EPUB copy with the most properties filled in (title, author, subject, keywords, ...). Results shows which fields each copy has.
- **Hard links** (several names of one stored file) are left out of the results. **Settings → Include hard links** lists them; removing one frees no space.

## Web Version

Try it in a desktop browser (Chromium-based browsers support folder cleanup via Move to folder):

https://honneground.github.io/duplicate-document-cleaner/

## Downloads & CLI Install

Pre-built binaries for Windows (`x64`/`arm64`), macOS (`arm64`), Linux (`x64`/`arm64` `.deb` and `.AppImage`), and Android (`arm64`/`x64` SAF-only APK with zero storage permissions) are published on the [Releases](https://github.com/honneground/duplicate-document-cleaner/releases) page with Ed25519-signed `SHA256SUMS.txt`.

### Quick Install

**Windows (PowerShell):**
```powershell
irm https://honneground.github.io/duplicate-document-cleaner/install.ps1 | iex
```

**Linux / macOS (Apple Silicon):**
```sh
curl -fsSL https://honneground.github.io/duplicate-document-cleaner/install.sh | sh
```

### Linux AppImage

```sh
chmod +x duplicate-document-cleaner-*.AppImage
./duplicate-document-cleaner-*.AppImage
```

### macOS Quarantine Note

If macOS reports the app cannot be opened because it is unverified, run:

```sh
xattr -cr "/Applications/Duplicate Document Cleaner.app"
```

## Development

```sh
git clone --recurse-submodules https://github.com/honneground/duplicate-document-cleaner.git
cd duplicate-document-cleaner
npm ci
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

## License

Copyright (C) 2026 honneground

This project is licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`).
