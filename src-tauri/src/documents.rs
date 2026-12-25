use anyhow::{anyhow, ensure, Result};
use duplicate_cleaner_core::analyzer::{AnalyzedFile, CompareOptions, FileAnalyzer, FileMetrics, ScanMode};
use lopdf::{xref::XrefEntry, Dictionary, Document, Object, ObjectId, Stream};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs::{self, File},
    io::{Read, Write as _},
    path::Path,
};
use zip::ZipArchive;

pub const PLAIN_TEXT_EXTS: &[&str] = &["txt", "md", "csv", "json", "xml", "html", "htm", "tex"];
pub const OOXML_EXTS: &[&str] = &["docx", "xlsx", "pptx"];
pub const ODF_EXTS: &[&str] = &["odt", "ods", "odp"];
pub const EPUB_EXTS: &[&str] = &["epub"];
pub const PDF_EXTS: &[&str] = &["pdf"];

pub const ALL_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "epub", "txt", "md",
    "csv", "json", "xml", "html", "htm", "tex",
];

const INHERITED_PAGE_KEYS: &[&[u8]] = &[
    b"MediaBox",
    b"CropBox",
    b"BleedBox",
    b"TrimBox",
    b"ArtBox",
    b"Rotate",
    b"Resources",
];

/// Everything else a page can show or do. `Contents` is compared separately.
const PAGE_KEYS: &[&[u8]] = &[b"Annots", b"UserUnit", b"Group", b"AF", b"AA"];

/// Document-wide content that no page refers to: form values, attachments, bookmarks, layers…
const CATALOG_KEYS: &[&[u8]] = &[
    b"AcroForm",
    b"Names",
    b"AF",
    b"Outlines",
    b"Dests",
    b"PageLabels",
    b"OCProperties",
    b"OpenAction",
    b"AA",
    b"Collection",
];

/// Containers nested directly inside each other; references do not count, they are queued.
const MAX_PDF_NESTING: u32 = 256;

/// Largest stream or XML part expanded in memory; bigger ones are compared as stored.
const MAX_EXPANDED_BYTES: u64 = 512 * 1024 * 1024;

fn file_ext_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn update_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn normalize_line_endings(input: &str) -> String {
    if !input.contains('\r') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            out.push('\n');
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Remove a matched XML tag attribute like ` w:rsidR="00AB12CD"` or ` w14:paraId='...'`.
fn strip_xml_attr(input: &str, attr_name: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(attr_name) {
        let after_name = &rest[pos + attr_name.len()..];
        let valid_prev = pos > 0 && rest.as_bytes()[pos - 1].is_ascii_whitespace();
        if !valid_prev || !after_name.starts_with('=') {
            out.push_str(&rest[..pos + attr_name.len()]);
            rest = after_name;
            continue;
        }
        let after_eq = &after_name[1..];
        let quote = match after_eq.as_bytes().first().copied() {
            Some(b'"') => '"',
            Some(b'\'') => '\'',
            _ => {
                out.push_str(&rest[..pos + attr_name.len()]);
                rest = after_name;
                continue;
            }
        };
        if let Some(end_q) = after_eq[1..].find(quote) {
            // Trim the preceding ASCII whitespace that belonged to this attribute.
            let prefix = &rest[..pos];
            out.push_str(prefix.trim_end_matches(|c: char| c.is_ascii_whitespace()));
            rest = &after_eq[1 + end_q + 1..];
        } else {
            out.push_str(&rest[..pos + attr_name.len()]);
            rest = after_name;
        }
    }
    out.push_str(rest);
    out
}

/// Strip `<tag ...>...</tag>` blocks (non-nested).
fn strip_xml_block(input: &str, open_prefix: &str, close_tag: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(open_prefix) {
        let after_open = &rest[start + open_prefix.len()..];
        let valid_boundary = matches!(
            after_open.as_bytes().first().copied(),
            Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'/')
        );
        if !valid_boundary {
            out.push_str(&rest[..start + open_prefix.len()]);
            rest = after_open;
            continue;
        }
        if let Some(end_rel) = after_open.find(close_tag) {
            out.push_str(&rest[..start]);
            rest = &after_open[end_rel + close_tag.len()..];
        } else {
            out.push_str(&rest[..start + open_prefix.len()]);
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

/// Strip self-closing XML elements matching `tag_prefix` whose body contains `needle`.
fn strip_self_closing_containing(input: &str, tag_prefix: &str, needle: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(tag_prefix) {
        let after_prefix = &rest[start + tag_prefix.len()..];
        let valid_boundary = matches!(
            after_prefix.as_bytes().first().copied(),
            Some(b' ') | Some(b'\t') | Some(b'\n')
        );
        if !valid_boundary {
            out.push_str(&rest[..start + tag_prefix.len()]);
            rest = after_prefix;
            continue;
        }
        if let Some(end_rel) = rest[start..].find("/>") {
            let elem = &rest[start..start + end_rel + 2];
            out.push_str(&rest[..start]);
            if !elem.contains(needle) {
                out.push_str(elem);
            }
            rest = &rest[start + end_rel + 2..];
        } else {
            out.push_str(rest);
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// EPUB settings inside the book information that change how pages are shown or read aloud.
const EPUB_DISPLAY_SETTINGS: &[&str] = &[
    "rendition:",
    "media:",
    "fixed-layout",
    "original-resolution",
    "primary-writing-mode",
    "orientation-lock",
    "book-type",
    "zero-gutter",
    "zero-margin",
];

/// Drop the book information (title, author, identifier, dates, ...) of an EPUB package file and
/// keep its display settings. Scrambled fonts are decoded with the identifier, so it can be kept.
fn strip_epub_metadata(input: &str, keep_identifier: bool) -> String {
    const CLOSE: &str = "</metadata>";
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<metadata") {
        let body = &rest[start + "<metadata".len()..];
        let end = body.find(CLOSE);
        let (Some(end), true) = (end, body.starts_with(|c: char| c == '>' || c.is_whitespace()))
        else {
            out.push_str(&rest[..start + "<metadata".len()]);
            rest = body;
            continue;
        };
        out.push_str(&rest[..start]);
        for element in body[..end].split('<').skip(1) {
            let display = element.starts_with("meta")
                && EPUB_DISPLAY_SETTINGS.iter().any(|name| {
                    element.contains(&format!("\"{name}")) || element.contains(&format!("'{name}"))
                });
            if display || (keep_identifier && element.starts_with("dc:identifier")) {
                out.push('<');
                out.push_str(element.trim_end());
            }
        }
        rest = &body[end + CLOSE.len()..];
    }
    out.push_str(rest);
    out
}

/// The EPUB 2 table of contents repeats the identifier, title, and author of the book.
fn strip_ncx_metadata(input: &str) -> String {
    let out = strip_xml_block(input, "<head", "</head>");
    let out = strip_xml_block(&out, "<docTitle", "</docTitle>");
    strip_xml_block(&out, "<docAuthor", "</docAuthor>")
}

fn normalize_ooxml_xml(entry_path: &str, text: &str) -> String {
    let mut out = normalize_line_endings(text);
    for attr in [
        "w:rsidRPr",
        "w:rsidRDefault",
        "w:rsidR",
        "w:rsidP",
        "w:rsidTr",
        "w:rsidSect",
        "w:rsidDel",
        "w:rsidIns",
        "w:rsid",
        "w14:paraId",
        "w14:textId",
    ] {
        out = strip_xml_attr(&out, attr);
    }
    out = strip_xml_block(&out, "<w:rsids", "</w:rsids>");
    let lower = entry_path.to_ascii_lowercase();
    if lower == "[content_types].xml" {
        out = strip_self_closing_containing(&out, "<Override", "PartName=\"/docProps/");
        out = strip_self_closing_containing(&out, "<Override", "PartName='/docProps/");
    } else if lower == "_rels/.rels" {
        out = strip_self_closing_containing(&out, "<Relationship", "Target=\"docProps/");
        out = strip_self_closing_containing(&out, "<Relationship", "Target=\"/docProps/");
        out = strip_self_closing_containing(&out, "<Relationship", "Target='docProps/");
        out = strip_self_closing_containing(&out, "<Relationship", "Target='/docProps/");
    }
    out
}

fn hash_plain_text(bytes: &[u8]) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            let stripped = text.strip_prefix('\u{FEFF}').unwrap_or(text);
            let normalized = normalize_line_endings(stripped);
            hasher.update(b"doc:text:v1\0");
            hasher.update(normalized.as_bytes());
        }
        Err(_) => {
            hasher.update(b"doc:raw-text:v1\0");
            hasher.update(bytes);
        }
    }
    hasher.finalize()
}

fn hash_zip_container(path: &Path, ext: &str, properties: bool) -> Result<blake3::Hash> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let is_ooxml = OOXML_EXTS.contains(&ext);
    let is_odf = ODF_EXTS.contains(&ext);
    let is_epub = EPUB_EXTS.contains(&ext);
    let keep_identifier =
        is_epub && archive.index_for_name("META-INF/encryption.xml").is_some();

    let mut entries: BTreeMap<String, blake3::Hash> = BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let norm_path = entry
            .name()
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_string();
        let lower = norm_path.to_ascii_lowercase();
        let skip = if is_ooxml {
            lower.starts_with("docprops/")
                && (!properties || lower.starts_with("docprops/thumbnail"))
        } else if is_odf {
            (lower == "meta.xml" && !properties) || lower.starts_with("thumbnails/")
        } else {
            false
        };
        if skip {
            continue;
        }
        let is_opf = lower.ends_with(".opf");
        let normalize = |text: &str| {
            if is_ooxml {
                normalize_ooxml_xml(&norm_path, text)
            } else if is_opf {
                strip_epub_metadata(&normalize_line_endings(text), keep_identifier)
            } else {
                strip_ncx_metadata(&normalize_line_endings(text))
            }
        };
        let mut hasher = blake3::Hasher::new();
        if (is_ooxml && (lower.ends_with(".xml") || lower.ends_with(".rels")))
            || (is_epub && !properties && (is_opf || lower.ends_with(".ncx")))
        {
            let mut buf = Vec::new();
            entry
                .by_ref()
                .take(MAX_EXPANDED_BYTES)
                .read_to_end(&mut buf)?;
            match std::str::from_utf8(&buf) {
                Ok(text) if (buf.len() as u64) < MAX_EXPANDED_BYTES => {
                    hasher.update(normalize(text).as_bytes());
                }
                _ => {
                    hasher.update(&buf);
                }
            }
        }
        // Media and other parts are streamed, so a large embedded video is never held in memory.
        std::io::copy(&mut entry, &mut hasher)?;
        hasher.flush()?;
        ensure!(
            entries.insert(norm_path, hasher.finalize()).is_none(),
            "Document container lists the same part twice"
        );
    }

    ensure!(!entries.is_empty(), "Invalid or empty document container");

    let mut hasher = blake3::Hasher::new();
    let prefix = if is_ooxml {
        format!("doc:ooxml:{ext}:v2\0")
    } else if is_odf {
        format!("doc:odf:{ext}:v2\0")
    } else {
        "doc:epub:v2\0".to_string()
    };
    hasher.update(prefix.as_bytes());
    hasher.update(&(entries.len() as u64).to_le_bytes());
    for (name, digest) in &entries {
        update_len_prefixed(&mut hasher, name.as_bytes());
        hasher.update(digest.as_bytes());
    }
    Ok(hasher.finalize())
}

fn find_inherited_page_attr(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current_id = Some(page_id);
    let mut depth = 0;
    while let Some(id) = current_id {
        if depth > 64 {
            break;
        }
        depth += 1;
        let dict = match doc.get_object(id).ok()? {
            Object::Dictionary(d) => d,
            _ => break,
        };
        if let Ok(val) = dict.get(key) {
            return Some(val.clone());
        }
        current_id = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

/// Bytes of a stream after undoing Flate compression, or `None` when they must be compared as
/// stored. Damaged data is never accepted partially: two files could agree on the readable part.
fn inflate_stream(stream: &Stream) -> Option<Vec<u8>> {
    if stream.dict.get(b"Filter").is_err() {
        return Some(stream.content.clone());
    }
    let filters = stream.filters().ok()?;
    if filters.iter().any(|f| f != "FlateDecode" && f != "Fl") {
        return None;
    }
    let mut data = stream.content.clone();
    for _ in filters {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(data.as_slice())
            .take(MAX_EXPANDED_BYTES)
            .read_to_end(&mut out)
            .ok()?;
        if out.len() as u64 >= MAX_EXPANDED_BYTES {
            return None;
        }
        data = out;
    }
    Some(data)
}

/// The document has a part this parser cannot represent, so only its raw bytes are trustworthy.
struct Unrepresentable;

/// Writes a PDF object graph into a hasher independently of object numbers. Referenced objects
/// are numbered in discovery order and written once, from a queue instead of by recursion, so
/// neither long chains (bookmarks, linked annotations) nor cycles are cut short.
struct PdfHasher<'a> {
    doc: &'a Document,
    hasher: blake3::Hasher,
    ids: HashMap<ObjectId, u32>,
    queue: VecDeque<ObjectId>,
}

impl PdfHasher<'_> {
    /// Page tree nodes differ between writers and carry nothing beyond inherited attributes.
    fn is_page_tree_parent(&self, value: &Object) -> bool {
        value
            .as_reference()
            .and_then(|id| self.doc.get_dictionary(id))
            .and_then(|dict| dict.get(b"Type"))
            .and_then(Object::as_name)
            .is_ok_and(|name| name == b"Pages")
    }

    fn value(&mut self, obj: &Object, depth: u32) -> Result<(), Unrepresentable> {
        if depth > MAX_PDF_NESTING {
            return Err(Unrepresentable);
        }
        match obj {
            Object::Null => {
                self.hasher.update(b"N");
            }
            Object::Boolean(b) => {
                self.hasher.update(&[b'B', *b as u8]);
            }
            Object::Integer(i) => {
                self.hasher.update(b"I");
                self.hasher.update(&i.to_le_bytes());
            }
            Object::Real(r) => {
                let bits = if *r == 0.0 { 0.0f32.to_bits() } else { r.to_bits() };
                self.hasher.update(b"R");
                self.hasher.update(&bits.to_le_bytes());
            }
            Object::Name(n) => {
                self.hasher.update(b"M");
                update_len_prefixed(&mut self.hasher, n);
            }
            Object::String(bytes, _fmt) => {
                self.hasher.update(b"S");
                update_len_prefixed(&mut self.hasher, bytes);
            }
            Object::Array(items) => {
                self.hasher.update(b"A");
                self.hasher.update(&(items.len() as u64).to_le_bytes());
                for item in items {
                    self.value(item, depth + 1)?;
                }
            }
            Object::Reference(id) => {
                let next = self.ids.len() as u32;
                let index = *self.ids.entry(*id).or_insert_with(|| {
                    self.queue.push_back(*id);
                    next
                });
                self.hasher.update(b"P");
                self.hasher.update(&index.to_le_bytes());
            }
            Object::Dictionary(dict) => {
                self.hasher.update(b"D");
                self.dict(dict, &[b"StructParents"], depth)?;
            }
            Object::Stream(stream) => {
                self.hasher.update(b"T");
                if let Some(data) = inflate_stream(stream) {
                    // `DecodeParms` stays in: a predictor changes what the inflated bytes mean.
                    self.dict(&stream.dict, &[b"Length", b"Filter"], depth)?;
                    self.hasher.update(b"Z");
                    update_len_prefixed(&mut self.hasher, &data);
                } else {
                    self.dict(&stream.dict, &[b"Length"], depth)?;
                    self.hasher.update(b"U");
                    update_len_prefixed(&mut self.hasher, &stream.content);
                }
            }
        }
        Ok(())
    }

    fn dict(&mut self, dict: &Dictionary, skip: &[&[u8]], depth: u32) -> Result<(), Unrepresentable> {
        let mut entries: Vec<(&Vec<u8>, &Object)> = dict
            .iter()
            .filter(|(key, value)| {
                key.as_slice() != b"Metadata"
                    && !skip.contains(&key.as_slice())
                    && !(key.as_slice() == b"Parent" && self.is_page_tree_parent(value))
            })
            .collect();
        entries.sort_by_key(|(key, _)| *key);
        self.hasher.update(&(entries.len() as u64).to_le_bytes());
        for (key, value) in entries {
            update_len_prefixed(&mut self.hasher, key);
            self.value(value, depth + 1)?;
        }
        Ok(())
    }

    fn labelled(&mut self, key: &[u8], value: Option<&Object>) -> Result<(), Unrepresentable> {
        self.hasher.update(b"G");
        update_len_prefixed(&mut self.hasher, key);
        match value {
            Some(value) => self.value(value, 0),
            None => {
                self.hasher.update(b"-");
                Ok(())
            }
        }
    }

    /// Writers split page content into any number of streams, so the joined data is compared.
    fn page_content(&mut self, page_id: ObjectId) -> Result<(), Unrepresentable> {
        let streams = self.doc.get_page_contents(page_id);
        let mut joined = Vec::new();
        for id in &streams {
            let data = self
                .doc
                .get_object(*id)
                .and_then(Object::as_stream)
                .ok()
                .and_then(inflate_stream);
            let Some(data) = data else {
                self.hasher.update(b"X");
                self.hasher.update(&(streams.len() as u64).to_le_bytes());
                for id in &streams {
                    self.value(&Object::Reference(*id), 0)?;
                }
                return Ok(());
            };
            joined.extend_from_slice(&data);
        }
        self.hasher.update(b"C");
        update_len_prefixed(&mut self.hasher, &joined);
        Ok(())
    }

    fn drain(&mut self) -> Result<(), Unrepresentable> {
        let doc = self.doc;
        while let Some(id) = self.queue.pop_front() {
            self.hasher.update(b"O");
            match doc.objects.get(&id) {
                Some(object) => self.value(object, 0)?,
                // A reference to a missing object means null, but one that is listed and could
                // not be parsed has unknown content.
                None => match doc.reference_table.get(id.0) {
                    Some(XrefEntry::Normal { .. } | XrefEntry::Compressed { .. }) => {
                        return Err(Unrepresentable)
                    }
                    _ => {
                        self.hasher.update(b"!");
                    }
                },
            }
        }
        Ok(())
    }
}

/// `None` for values that say nothing, which some writers add and others leave out.
fn meaningful_catalog_value<'a>(doc: &'a Document, catalog: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let value = catalog.get(key).ok()?;
    let resolved = match value {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(value),
        other => other,
    };
    let empty = match resolved {
        Object::Null => true,
        Object::Dictionary(dict) => dict.is_empty(),
        // `OpenAction` as an array is only the initial view position.
        Object::Array(items) => items.is_empty() || key == b"OpenAction",
        _ => false,
    };
    (!empty).then_some(value)
}

fn hash_pdf_structure(doc: &Document, properties: bool) -> Result<Option<blake3::Hash>> {
    let pages = doc.get_pages();
    ensure!(!pages.is_empty(), "PDF contains no pages");

    let mut out = PdfHasher {
        doc,
        hasher: blake3::Hasher::new(),
        // Links and form fields point back at pages; number those by position, not as content.
        ids: pages.values().copied().zip(0..).collect(),
        queue: VecDeque::new(),
    };
    out.hasher.update(b"doc:pdf:v2\0");
    out.hasher.update(&(pages.len() as u64).to_le_bytes());

    let write = || -> Result<(), Unrepresentable> {
        for (page_num, page_id) in pages {
            out.hasher.update(&page_num.to_le_bytes());
            for key in INHERITED_PAGE_KEYS {
                let value = find_inherited_page_attr(doc, page_id, key);
                out.labelled(key, value.as_ref())?;
            }
            out.page_content(page_id)?;
            let page = doc.get_dictionary(page_id).map_err(|_| Unrepresentable)?;
            for key in PAGE_KEYS {
                out.labelled(key, page.get(key).ok())?;
            }
        }
        if let Ok(catalog) = doc.catalog() {
            for key in CATALOG_KEYS {
                out.labelled(key, meaningful_catalog_value(doc, catalog, key))?;
            }
        }
        if properties {
            out.labelled(b"Info", doc.trailer.get(b"Info").ok())?;
            let xmp = doc.catalog().ok().and_then(|c| c.get(b"Metadata").ok());
            out.labelled(b"Metadata", xmp)?;
        }
        out.drain()
    };
    let complete = write().is_ok();
    Ok(complete.then(|| out.hasher.finalize()))
}

fn hash_pdf(path: &Path, properties: bool) -> Result<blake3::Hash> {
    let raw_bytes = fs::read(path)?;
    let doc = match Document::load_mem(&raw_bytes) {
        Ok(d) => d,
        Err(err) => return Err(anyhow!("Could not parse PDF: {err}")),
    };

    let raw_hash = |label: &[u8]| {
        let mut hasher = blake3::Hasher::new();
        hasher.update(label);
        hasher.update(&raw_bytes);
        hasher.finalize()
    };
    if doc.is_encrypted() {
        return Ok(raw_hash(b"doc:pdf-encrypted:v1\0"));
    }
    Ok(hash_pdf_structure(&doc, properties)?.unwrap_or_else(|| raw_hash(b"doc:pdf-raw:v1\0")))
}

/// Fingerprint what a document says. `compare` may add `properties` (title, author, dates) and
/// `text_encoding` (byte order mark and line endings of plain text).
pub fn analyze_document(path: &Path, compare: &CompareOptions) -> Result<AnalyzedFile> {
    let ext = file_ext_lower(path).unwrap_or_default();
    let properties = compare.has("properties");
    let hash = if PLAIN_TEXT_EXTS.contains(&ext.as_str()) {
        let bytes = fs::read(path)?;
        if compare.has("text_encoding") {
            blake3::hash(&bytes)
        } else {
            hash_plain_text(&bytes)
        }
    } else if OOXML_EXTS.contains(&ext.as_str())
        || ODF_EXTS.contains(&ext.as_str())
        || EPUB_EXTS.contains(&ext.as_str())
    {
        hash_zip_container(path, &ext, properties)?
    } else if PDF_EXTS.contains(&ext.as_str()) {
        hash_pdf(path, properties)?
    } else {
        let mut hasher = blake3::Hasher::new();
        hasher.update(format!("doc:legacy:{ext}:v1\0").as_bytes());
        hasher.update(&fs::read(path)?);
        hasher.finalize()
    };

    Ok(AnalyzedFile {
        hash,
        metrics: FileMetrics {
            width: 0,
            height: 0,
            frames: 1,
        },
    })
}

/// Whether `<tag ...>` holds any text.
fn xml_has_text(xml: &str, tag: &str) -> bool {
    xml.split(&format!("<{tag}")).skip(1).any(|rest| {
        rest.starts_with(|c: char| c == '>' || c.is_whitespace())
            && rest.split_once('>').is_some_and(|(_, body)| {
                body.trim_start().chars().next().is_some_and(|c| c != '<')
            })
    })
}

const OOXML_DETAILS: &[(&str, &str)] = &[
    ("Title", "dc:title"),
    ("Author", "dc:creator"),
    ("Subject", "dc:subject"),
    ("Keywords", "cp:keywords"),
    ("Description", "dc:description"),
    ("Category", "cp:category"),
];
const ODF_DETAILS: &[(&str, &str)] = &[
    ("Title", "dc:title"),
    ("Author", "dc:creator"),
    ("Author", "meta:initial-creator"),
    ("Subject", "dc:subject"),
    ("Keywords", "meta:keyword"),
    ("Description", "dc:description"),
];

const EPUB_DETAILS: &[(&str, &str)] = &[
    ("Title", "dc:title"),
    ("Author", "dc:creator"),
    ("Subject", "dc:subject"),
    ("Description", "dc:description"),
    ("Publisher", "dc:publisher"),
    ("Date", "dc:date"),
];

fn zip_details(path: &Path, part: &str, fields: &[(&str, &str)]) -> Result<Vec<String>> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    let mut xml = String::new();
    let part = archive
        .file_names()
        .find(|name| {
            let name = name.to_ascii_lowercase();
            name == part || (part == ".opf" && name.ends_with(part))
        })
        .ok_or_else(|| anyhow!("The document has no properties"))?
        .to_string();
    archive.by_name(&part)?.take(MAX_EXPANDED_BYTES).read_to_string(&mut xml)?;
    let mut names: Vec<String> = Vec::new();
    for (name, tag) in fields {
        if xml_has_text(&xml, tag) && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

fn pdf_details(path: &Path) -> Result<Vec<String>> {
    let doc = Document::load_mem(&fs::read(path)?)?;
    let info = match doc.trailer.get(b"Info")? {
        Object::Reference(id) => doc.get_dictionary(*id)?,
        other => other.as_dict()?,
    };
    let filled = |key: &&str| {
        let value = match info.get(key.as_bytes()) {
            Ok(Object::Reference(id)) => doc.get_object(*id).ok(),
            other => other.ok(),
        };
        // Text may be UTF-16 with a byte order mark.
        value.and_then(|v| v.as_str().ok()).is_some_and(|text| {
            text.iter().any(|b| !matches!(b, 0 | 0xfe | 0xff) && !b.is_ascii_whitespace())
        })
    };
    let keys = ["Title", "Author", "Subject", "Keywords"];
    Ok(keys.iter().filter(|k| filled(k)).map(|k| k.to_string()).collect())
}

fn filled_details(path: &Path) -> Option<Vec<String>> {
    let ext = file_ext_lower(path)?;
    let ext = ext.as_str();
    let details = if OOXML_EXTS.contains(&ext) {
        zip_details(path, "docprops/core.xml", OOXML_DETAILS)
    } else if ODF_EXTS.contains(&ext) {
        zip_details(path, "meta.xml", ODF_DETAILS)
    } else if EPUB_EXTS.contains(&ext) {
        zip_details(path, ".opf", EPUB_DETAILS)
    } else if PDF_EXTS.contains(&ext) {
        pdf_details(path)
    } else {
        // The remaining formats only match when these fields are equal, or have none.
        return None;
    };
    Some(details.unwrap_or_default())
}

pub struct DocumentAnalyzer;

impl FileAnalyzer for DocumentAnalyzer {
    fn accepts_path(&self, path: &Path, allowed_extensions: &[String]) -> bool {
        let Some(ext) = file_ext_lower(path) else {
            return false;
        };
        if !ALL_EXTENSIONS.contains(&ext.as_str()) {
            return false;
        }
        if allowed_extensions.is_empty() {
            return true;
        }
        allowed_extensions
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(&ext))
    }

    fn pre_buckets_by_size(&self, mode: ScanMode) -> bool {
        mode == ScanMode::Fast
    }

    fn skips_empty_files(&self) -> bool {
        true
    }

    fn exclude_hardlinks(&self) -> bool {
        true
    }

    fn analyze_standard(&self, path: &Path, compare: &CompareOptions) -> Result<AnalyzedFile> {
        analyze_document(path, compare)
    }

    fn details(&self, path: &Path) -> Option<Vec<String>> {
        filled_details(path)
    }

    fn estimated_memory(&self, path: &Path) -> u64 {
        // A PDF is held as raw bytes plus parsed objects; Office and eBook parts are streamed.
        let size = fs::metadata(path).map_or(0, |meta| meta.len());
        match file_ext_lower(path).as_deref() {
            Some("pdf") => size.saturating_mul(3),
            _ => size,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, content::Content, Stream};
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};
    use zip::CompressionMethod;

    fn analyze_document(path: &Path) -> Result<AnalyzedFile> {
        super::analyze_document(path, &CompareOptions::default())
    }

    /// Whether two files match while comparing the given differences.
    fn same(a: &Path, b: &Path, compare: &[&str]) -> bool {
        let compare = CompareOptions::new(compare);
        let hash = |path| super::analyze_document(path, &compare).unwrap().hash;
        hash(a) == hash(b)
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])], method: CompressionMethod, mtime: (u16, u16)) {
        let file = File::create(path).unwrap();
        let mut writer = ZipWriter::new(file);
        let opts = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(zip::DateTime::from_date_and_time(
                1980 + ((mtime.0 >> 9) & 0x7f),
                ((mtime.0 >> 5) & 0x0f).max(1) as u8,
                (mtime.0 & 0x1f).max(1) as u8,
                0,
                0,
                0,
            ).unwrap());
        for (name, data) in entries {
            writer.start_file(*name, opts).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn plain_text_normalizes_bom_and_line_endings_only() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        let c = dir.path().join("c.txt");
        fs::write(&a, "\u{FEFF}Line 1\r\nLine 2\r\n").unwrap();
        fs::write(&b, "Line 1\nLine 2\n").unwrap();
        fs::write(&c, "Line 1\nLine  2\n").unwrap();

        let ha = analyze_document(&a).unwrap().hash;
        let hb = analyze_document(&b).unwrap().hash;
        let hc = analyze_document(&c).unwrap().hash;
        assert_eq!(ha, hb);
        assert_ne!(ha, hc);
        assert!(same(&a, &b, &["properties"]) && !same(&a, &b, &["text_encoding"]));
    }

    #[test]
    fn ooxml_docx_ignores_resave_noise_and_detects_media_change() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.docx");
        let b = dir.path().join("b.docx");
        let c = dir.path().join("c.docx");

        write_zip(
            &a,
            &[
                ("[Content_Types].xml", br#"<Types><Override PartName="/docProps/core.xml" ContentType="x"/><Override PartName="/word/document.xml" ContentType="y"/></Types>"#),
                ("_rels/.rels", br#"<Relationships><Relationship Id="r1" Target="docProps/core.xml"/></Relationships>"#),
                ("docProps/core.xml", b"<core>Author A 2025</core>"),
                ("word/document.xml", br#"<w:document><w:p w:rsidR="0011AA22" w14:paraId="1234"><w:t>Hello</w:t></w:p><w:rsids><w:rsidRoot w:val="0011AA22"/></w:rsids></w:document>"#),
                ("word/media/img.png", b"\x89PNG-IMG-V1"),
            ],
            CompressionMethod::Deflated,
            (0x5421, 0),
        );
        write_zip(
            &b,
            &[
                ("word/media/img.png", b"\x89PNG-IMG-V1"),
                ("word/document.xml", br#"<w:document><w:p w:rsidR="99FF88EE" w14:paraId="9999"><w:t>Hello</w:t></w:p><w:rsids><w:rsidRoot w:val="99FF88EE"/></w:rsids></w:document>"#),
                ("docProps/core.xml", b"<core>Author B 2026</core>"),
                ("_rels/.rels", br#"<Relationships></Relationships>"#),
                ("[Content_Types].xml", br#"<Types><Override PartName="/word/document.xml" ContentType="y"/></Types>"#),
            ],
            CompressionMethod::Stored,
            (0x5A21, 0),
        );
        write_zip(
            &c,
            &[
                ("[Content_Types].xml", br#"<Types><Override PartName="/word/document.xml" ContentType="y"/></Types>"#),
                ("word/document.xml", br#"<w:document><w:p><w:t>Hello</w:t></w:p></w:document>"#),
                ("word/media/img.png", b"\x89PNG-IMG-V2"),
            ],
            CompressionMethod::Stored,
            (0x5A21, 0),
        );

        let na = normalize_ooxml_xml("word/document.xml", r#"<w:document><w:p w:rsidR="0011AA22" w14:paraId="1234"><w:t>Hello</w:t></w:p><w:rsids><w:rsidRoot w:val="0011AA22"/></w:rsids></w:document>"#);
        let nb = normalize_ooxml_xml("word/document.xml", r#"<w:document><w:p w:rsidR="99FF88EE" w14:paraId="9999"><w:t>Hello</w:t></w:p><w:rsids><w:rsidRoot w:val="99FF88EE"/></w:rsids></w:document>"#);
        assert_eq!(na, nb, "doc mismatch:\nna={na}\nnb={nb}");
        let ra = normalize_ooxml_xml("_rels/.rels", r#"<Relationships><Relationship Id="r1" Target="docProps/core.xml"/></Relationships>"#);
        assert_eq!(ra, "<Relationships></Relationships>", "rels={ra}");
        let ca = normalize_ooxml_xml("[Content_Types].xml", r#"<Types><Override PartName="/docProps/core.xml" ContentType="x"/><Override PartName="/word/document.xml" ContentType="y"/></Types>"#);
        assert_eq!(ca, r#"<Types><Override PartName="/word/document.xml" ContentType="y"/></Types>"#, "ct={ca}");

        assert_eq!(analyze_document(&a).unwrap().hash, analyze_document(&b).unwrap().hash);
        assert_ne!(analyze_document(&a).unwrap().hash, analyze_document(&c).unwrap().hash);
        assert!(same(&a, &b, &["text_encoding"]) && !same(&a, &b, &["properties"]));
    }

    #[test]
    fn office_resave_noise_and_thumbnails_never_count_as_properties() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, rsid: &str, thumb: &[u8], core: &[u8]| {
            let path = dir.path().join(name);
            let body = format!(r#"<w:document><w:p w:rsidR="{rsid}"><w:t>Hi</w:t></w:p></w:document>"#);
            write_zip(
                &path,
                &[
                    ("docProps/core.xml", core),
                    ("docProps/thumbnail.jpeg", thumb),
                    ("word/document.xml", body.as_bytes()),
                ],
                CompressionMethod::Deflated,
                (0x5421, 0),
            );
            path
        };
        let a = file("a.docx", "0011AA22", b"t1", b"<core>Ann</core>");
        let b = file("b.docx", "99FF88EE", b"t2", b"<core>Ann</core>");
        let c = file("c.docx", "0011AA22", b"t1", b"<core>Ben</core>");
        assert!(same(&a, &b, &["properties"]));
        assert!(same(&a, &c, &[]) && !same(&a, &c, &["properties"]));
    }

    #[test]
    fn odf_and_epub_ignore_metadata_noise_and_detect_content_changes() {
        let dir = tempfile::tempdir().unwrap();
        let odt_a = dir.path().join("a.odt");
        let odt_b = dir.path().join("b.odt");
        let odt_c = dir.path().join("c.odt");
        write_zip(&odt_a, &[("meta.xml", b"2025"), ("Thumbnails/thumbnail.png", b"t1"), ("content.xml", b"<doc>A</doc>"), ("Pictures/a.png", b"img1")], CompressionMethod::Deflated, (0x5421, 0));
        write_zip(&odt_b, &[("content.xml", b"<doc>A</doc>"), ("Pictures/a.png", b"img1"), ("meta.xml", b"2026"), ("Thumbnails/thumbnail.png", b"t2")], CompressionMethod::Stored, (0x5A21, 0));
        write_zip(&odt_c, &[("content.xml", b"<doc>A</doc>"), ("Pictures/a.png", b"img2")], CompressionMethod::Stored, (0x5A21, 0));
        assert_eq!(analyze_document(&odt_a).unwrap().hash, analyze_document(&odt_b).unwrap().hash);
        assert_ne!(analyze_document(&odt_a).unwrap().hash, analyze_document(&odt_c).unwrap().hash);
        assert!(!same(&odt_a, &odt_b, &["properties"]));

        let epub_a = dir.path().join("a.epub");
        let epub_b = dir.path().join("b.epub");
        let epub_c = dir.path().join("c.epub");
        write_zip(&epub_a, &[("content.opf", br#"<pkg><metadata><meta property="dcterms:modified">2025-01-01T00:00:00Z</meta></metadata></pkg>"#), ("ch1.xhtml", b"<p>Hi</p>")], CompressionMethod::Deflated, (0x5421, 0));
        write_zip(&epub_b, &[("ch1.xhtml", b"<p>Hi</p>"), ("content.opf", br#"<pkg><metadata><meta property="dcterms:modified">2026-12-25T00:00:00Z</meta></metadata></pkg>"#)], CompressionMethod::Stored, (0x5A21, 0));
        write_zip(&epub_c, &[("ch1.xhtml", b"<p>Bye</p>"), ("content.opf", br#"<pkg></pkg>"#)], CompressionMethod::Stored, (0x5A21, 0));
        assert_eq!(analyze_document(&epub_a).unwrap().hash, analyze_document(&epub_b).unwrap().hash);
        assert_ne!(analyze_document(&epub_a).unwrap().hash, analyze_document(&epub_c).unwrap().hash);
        assert!(!same(&epub_a, &epub_b, &["properties"]));
    }

    fn build_pdf(
        path: &Path,
        author: &str,
        content_bytes: &[u8],
        compress: bool,
        image_bytes: Option<&[u8]>,
        annot_text: Option<&str>,
        rotate: Option<i64>,
        add_dummy_obj: bool,
    ) {
        let mut doc = Document::with_version("1.5");
        if add_dummy_obj {
            // Shifts all subsequent object IDs to verify object-ID renumbering invariance.
            doc.add_object(Object::String(b"unused".to_vec(), lopdf::StringFormat::Literal));
        }
        let pages_id = doc.new_object_id();
        let mut stream = Stream::new(dictionary! {}, content_bytes.to_vec());
        if compress {
            stream.compress().unwrap();
        }
        let content_id = doc.add_object(stream);

        let mut resources = dictionary! {};
        if let Some(img) = image_bytes {
            let mut img_stream = Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => 1,
                    "Height" => 1,
                    "ColorSpace" => "DeviceRGB",
                    "BitsPerComponent" => 8,
                },
                img.to_vec(),
            );
            if compress {
                img_stream.compress().unwrap();
            }
            let img_id = doc.add_object(img_stream);
            resources.set("XObject", dictionary! { "Im0" => img_id });
        }

        let mut page_dict = dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => content_id,
            "Resources" => resources,
        };
        if let Some(r) = rotate {
            page_dict.set("Rotate", r);
        }
        if let Some(note) = annot_text {
            let annot_id = doc.add_object(dictionary! {
                "Type" => "Annot",
                "Subtype" => "Text",
                "Contents" => Object::string_literal(note),
            });
            page_dict.set("Annots", vec![annot_id.into()]);
        }

        let page_id = doc.add_object(page_dict);
        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        let info_id = doc.add_object(dictionary! {
            "Author" => Object::string_literal(author),
        });
        doc.trailer.set("Root", catalog_id);
        doc.trailer.set("Info", info_id);
        doc.save(path).unwrap();
    }

    #[test]
    fn pdf_ignores_info_object_ids_and_compression_but_detects_scanned_images_and_annots() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.pdf");
        let b = dir.path().join("b.pdf");
        let c = dir.path().join("c.pdf");
        let d = dir.path().join("d.pdf");
        let scan1 = dir.path().join("scan1.pdf");
        let scan2 = dir.path().join("scan2.pdf");

        let content = Content { operations: vec![] }.encode().unwrap();
        build_pdf(&a, "Alice", &content, false, Some(&[255, 0, 0]), Some("Sign"), None, false);
        build_pdf(&b, "Bob", &content, true, Some(&[255, 0, 0]), Some("Sign"), None, true);
        build_pdf(&c, "Alice", &content, false, Some(&[255, 0, 0]), Some("Changed"), None, false);
        build_pdf(&d, "Alice", &content, false, Some(&[255, 0, 0]), Some("Sign"), Some(90), false);
        // Two scanned PDFs with empty text layer and different embedded page images.
        build_pdf(&scan1, "Scanner", &content, false, Some(&[10, 20, 30]), None, None, false);
        build_pdf(&scan2, "Scanner", &content, false, Some(&[40, 50, 60]), None, None, false);

        assert_eq!(analyze_document(&a).unwrap().hash, analyze_document(&b).unwrap().hash);
        assert_ne!(analyze_document(&a).unwrap().hash, analyze_document(&c).unwrap().hash);
        assert_ne!(analyze_document(&a).unwrap().hash, analyze_document(&d).unwrap().hash);
        assert!(!same(&a, &b, &["properties"]));
        let resaved = dir.path().join("resaved.pdf");
        build_pdf(&resaved, "Alice", &content, true, Some(&[255, 0, 0]), Some("Sign"), None, true);
        assert!(same(&a, &resaved, &["properties"]));
        assert_ne!(analyze_document(&scan1).unwrap().hash, analyze_document(&scan2).unwrap().hash);
    }

    /// One page whose attributes come from the page tree, plus whatever `edit` adds.
    fn pdf_with(path: &Path, edit: impl FnOnce(&mut Document, ObjectId, ObjectId, ObjectId)) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let content_id = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 12 Tf (Hi) Tj ET".to_vec()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
        });
        doc.objects.insert(
            pages_id,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            }
            .into(),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        edit(&mut doc, pages_id, page_id, catalog_id);
        doc.save(path).unwrap();
    }

    fn set(doc: &mut Document, id: ObjectId, key: &str, value: impl Into<Object>) {
        doc.get_object_mut(id).unwrap().as_dict_mut().unwrap().set(key, value.into());
    }

    fn assert_told_apart(build: impl Fn(&Path, &str)) {
        let dir = tempfile::tempdir().unwrap();
        let hash = |name: &str, text: &str| {
            let path = dir.path().join(name);
            build(&path, text);
            analyze_document(&path).unwrap().hash
        };
        assert_eq!(hash("a.pdf", "one"), hash("b.pdf", "one"));
        assert_ne!(hash("a.pdf", "one"), hash("c.pdf", "two"));
    }

    #[test]
    fn pdf_compares_resources_inherited_from_the_page_tree() {
        assert_told_apart(|path, text| {
            pdf_with(path, |doc, pages, _, _| {
                let image = doc.add_object(Stream::new(
                    dictionary! { "Type" => "XObject", "Subtype" => "Image" },
                    text.as_bytes().to_vec(),
                ));
                set(doc, pages, "Resources", dictionary! { "XObject" => dictionary! { "Im0" => image } });
            })
        });
    }

    #[test]
    fn pdf_compares_form_values_held_by_a_parent_field() {
        // Without an AcroForm entry the value is reachable only through the widget's Parent.
        assert_told_apart(|path, text| {
            pdf_with(path, |doc, _, page, _| {
                let field = doc.add_object(dictionary! {
                    "FT" => "Tx", "T" => Object::string_literal("name"), "V" => Object::string_literal(text),
                });
                let widget = doc.add_object(dictionary! {
                    "Type" => "Annot", "Subtype" => "Widget", "Parent" => field, "P" => page,
                });
                set(doc, field, "Kids", vec![widget.into()]);
                set(doc, page, "Annots", vec![widget.into()]);
            })
        });
    }

    #[test]
    fn pdf_compares_attachments_and_the_end_of_long_bookmark_chains() {
        assert_told_apart(|path, text| {
            pdf_with(path, |doc, _, _, catalog| {
                let file = doc.add_object(Stream::new(dictionary! {}, text.as_bytes().to_vec()));
                let spec = doc.add_object(dictionary! { "EF" => dictionary! { "F" => file } });
                let names = dictionary! { "Names" => vec![Object::string_literal("a.txt"), spec.into()] };
                set(doc, catalog, "Names", dictionary! { "EmbeddedFiles" => names });
            })
        });
        assert_told_apart(|path, text| {
            pdf_with(path, |doc, _, _, catalog| {
                let mut next = doc.add_object(dictionary! { "Title" => Object::string_literal(text) });
                for _ in 0..5000 {
                    next = doc.add_object(dictionary! { "Title" => Object::string_literal("x"), "Next" => next });
                }
                set(doc, catalog, "Outlines", dictionary! { "First" => next });
            })
        });
    }

    #[test]
    fn pdf_streams_match_across_compression_but_not_when_damaged() {
        let data = b"0 0 0 rg 0 0 100 100 re f ".repeat(100);
        let dir = tempfile::tempdir().unwrap();
        let build = |name: &str, change: &dyn Fn(&mut Stream)| {
            let path = dir.path().join(name);
            pdf_with(&path, |doc, _, page, _| {
                let mut stream = Stream::new(dictionary! { "Subtype" => "Image" }, data.clone());
                change(&mut stream);
                let image = doc.add_object(stream);
                set(doc, page, "Resources", dictionary! { "XObject" => dictionary! { "Im0" => image } });
            });
            analyze_document(&path).unwrap().hash
        };
        let plain = build("plain.pdf", &|_| {});
        let flate = |stream: &mut Stream| {
            stream.compress().unwrap();
            assert!(stream.dict.has(b"Filter"));
        };
        assert_eq!(plain, build("flate.pdf", &flate));

        // Same readable prefix, damaged at different places.
        let damaged = |cut: usize| {
            move |stream: &mut Stream| {
                stream.compress().unwrap();
                let end = stream.content.len() - cut;
                stream.content[end..].fill(0xff);
            }
        };
        let first = build("cut1.pdf", &damaged(6));
        assert_ne!(first, build("cut2.pdf", &damaged(5)));
        assert_ne!(first, plain);

        // Undecodable data is only the same if it is also decoded the same way.
        let filtered = |name: &'static str| move |stream: &mut Stream| stream.dict.set("Filter", name);
        assert_ne!(
            build("jpeg.pdf", &filtered("DCTDecode")),
            build("jpx.pdf", &filtered("JPXDecode"))
        );
    }

    #[test]
    fn details_list_filled_properties_only() {
        let dir = tempfile::tempdir().unwrap();
        let docx = dir.path().join("a.docx");
        let core = b"<cp:coreProperties><dc:title>Plan</dc:title><dc:creator>\n Ann</dc:creator>\
            <dc:subject></dc:subject><cp:keywords/><dc:description xml:lang=\"en\">Hi</dc:description>\
            <dc:titlepage>x</dc:titlepage></cp:coreProperties>";
        let parts: &[(&str, &[u8])] = &[("docProps/core.xml", core), ("word/document.xml", b"<w/>")];
        write_zip(&docx, parts, CompressionMethod::Deflated, (0x5421, 0));
        assert_eq!(filled_details(&docx).unwrap(), ["Title", "Author", "Description"]);

        let odt = dir.path().join("a.odt");
        let meta = b"<meta:initial-creator>A</meta:initial-creator><dc:creator>B</dc:creator>";
        write_zip(&odt, &[("Object 1/meta.xml", b"<dc:title>x</dc:title>" as &[u8]), ("meta.xml", meta)], CompressionMethod::Stored, (0x5421, 0));
        assert_eq!(filled_details(&odt).unwrap(), ["Author"]);

        let bare = dir.path().join("bare.docx");
        write_zip(&bare, &parts[1..], CompressionMethod::Stored, (0x5421, 0));
        assert!(filled_details(&bare).unwrap().is_empty());

        let pdf = dir.path().join("a.pdf");
        pdf_with(&pdf, |doc, _, _, _| {
            let info = doc.add_object(dictionary! {
                "Title" => Object::string_literal("Plan"),
                "Author" => Object::string_literal(" "),
                "Producer" => Object::string_literal("x"),
            });
            doc.trailer.set("Info", info);
        });
        assert_eq!(filled_details(&pdf).unwrap(), ["Title"]);
        assert!(filled_details(Path::new("a.txt")).is_none());
    }

    #[test]
    fn epub_book_information_is_ignored_but_display_settings_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let epub = |name: &str, author: &str, layout: &str, body: &str, scrambled: bool| {
            let path = dir.path().join(name);
            let opf = format!(
                "<package><metadata xmlns:dc=\"x\">\n <dc:identifier>{author}-1</dc:identifier>\
                 <dc:title>Book of {author}</dc:title><dc:creator>{author}</dc:creator>\
                 <meta property=\"rendition:layout\">{layout}</meta>\n</metadata><manifest/></package>"
            );
            let ncx = format!(
                "<ncx><head><meta name=\"dtb:uid\" content=\"{author}\"/></head>\
                 <docTitle><text>{author}</text></docTitle><navMap>{body}</navMap></ncx>"
            );
            let mut parts: Vec<(&str, &[u8])> = vec![
                ("OEBPS/content.opf", opf.as_bytes()),
                ("OEBPS/toc.ncx", ncx.as_bytes()),
                ("OEBPS/ch1.xhtml", body.as_bytes()),
            ];
            if scrambled {
                parts.push(("META-INF/encryption.xml", b"<encryption/>"));
            }
            write_zip(&path, &parts, CompressionMethod::Deflated, (0x5421, 0));
            path
        };
        let a = epub("a.epub", "Ann", "reflowable", "Hi", false);
        let b = epub("b.epub", "Ben", "reflowable", "Hi", false);
        assert!(same(&a, &b, &[]) && !same(&a, &b, &["properties"]));
        assert!(!same(&a, &epub("layout.epub", "Ann", "pre-paginated", "Hi", false), &[]));
        assert!(!same(&a, &epub("text.epub", "Ann", "reflowable", "Bye", false), &[]));
        let c = epub("c.epub", "Ann", "reflowable", "Hi", true);
        let d = epub("d.epub", "Ben", "reflowable", "Hi", true);
        assert!(!same(&c, &d, &[]), "scrambled fonts depend on the identifier");
        assert_eq!(filled_details(&a).unwrap(), ["Title", "Author"]);
    }
}
