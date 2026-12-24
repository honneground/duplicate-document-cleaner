use anyhow::{anyhow, ensure, Result};
use duplicate_cleaner_core::analyzer::{AnalyzedFile, FileAnalyzer, FileMetrics, ScanMode};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::Read,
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
];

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

/// Strip `<meta ... property="dcterms:modified" ...>...</meta>` elements from EPUB OPF files.
fn strip_epub_modified_meta(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<meta") {
        let after = &rest[start + 5..];
        let valid_boundary = matches!(after.as_bytes().first().copied(), Some(b' ') | Some(b'\t') | Some(b'\n'));
        if !valid_boundary {
            out.push_str(&rest[..start + 5]);
            rest = after;
            continue;
        }
        if let Some(close_rel) = after.find("</meta>") {
            let full = &rest[start..start + 5 + close_rel + 7];
            out.push_str(&rest[..start]);
            if !(full.contains("property=\"dcterms:modified\"")
                || full.contains("property='dcterms:modified'"))
            {
                out.push_str(full);
            }
            rest = &after[close_rel + 7..];
        } else {
            out.push_str(&rest[..start + 5]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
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

fn hash_zip_container(path: &Path, ext: &str) -> Result<blake3::Hash> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let is_ooxml = OOXML_EXTS.contains(&ext);
    let is_odf = ODF_EXTS.contains(&ext);
    let is_epub = EPUB_EXTS.contains(&ext);

    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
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
        } else if is_odf {
            lower == "meta.xml" || lower.starts_with("thumbnails/")
        } else {
            false
        };
        if skip {
            continue;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        let normalized_bytes = if is_ooxml && (lower.ends_with(".xml") || lower.ends_with(".rels")) {
            match std::str::from_utf8(&buf) {
                Ok(text) => normalize_ooxml_xml(&norm_path, text).into_bytes(),
                Err(_) => buf,
            }
        } else if is_epub && lower.ends_with(".opf") {
            match std::str::from_utf8(&buf) {
                Ok(text) => strip_epub_modified_meta(&normalize_line_endings(text)).into_bytes(),
                Err(_) => buf,
            }
        } else {
            buf
        };
        entries.insert(norm_path, normalized_bytes);
    }

    ensure!(!entries.is_empty(), "Invalid or empty document container");

    let mut hasher = blake3::Hasher::new();
    let prefix = if is_ooxml {
        format!("doc:ooxml:{ext}:v1\0")
    } else if is_odf {
        format!("doc:odf:{ext}:v1\0")
    } else {
        "doc:epub:v1\0".to_string()
    };
    hasher.update(prefix.as_bytes());
    hasher.update(&(entries.len() as u64).to_le_bytes());
    for (name, data) in &entries {
        update_len_prefixed(&mut hasher, name.as_bytes());
        update_len_prefixed(&mut hasher, data);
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

fn hash_pdf_object(
    doc: &Document,
    obj: &Object,
    hasher: &mut blake3::Hasher,
    visited: &mut HashMap<ObjectId, u32>,
    next_id: &mut u32,
    depth: u32,
) {
    if depth > 48 {
        hasher.update(b"D");
        return;
    }
    match obj {
        Object::Null => {
            hasher.update(b"N");
        }
        Object::Boolean(b) => {
            hasher.update(b"B");
            hasher.update(&[*b as u8]);
        }
        Object::Integer(i) => {
            hasher.update(b"I");
            hasher.update(&i.to_le_bytes());
        }
        Object::Real(r) => {
            hasher.update(b"R");
            let bits = if *r == 0.0 { 0.0f32.to_bits() } else { r.to_bits() };
            hasher.update(&bits.to_le_bytes());
        }
        Object::Name(n) => {
            hasher.update(b"M");
            update_len_prefixed(hasher, n);
        }
        Object::String(bytes, _fmt) => {
            hasher.update(b"S");
            update_len_prefixed(hasher, bytes);
        }
        Object::Array(items) => {
            hasher.update(b"A");
            hasher.update(&(items.len() as u64).to_le_bytes());
            for item in items {
                hash_pdf_object(doc, item, hasher, visited, next_id, depth + 1);
            }
        }
        Object::Reference(id) => {
            if let Some(&canonical_idx) = visited.get(id) {
                hasher.update(b"P");
                hasher.update(&canonical_idx.to_le_bytes());
                return;
            }
            let canonical_idx = *next_id;
            *next_id += 1;
            visited.insert(*id, canonical_idx);
            hasher.update(b"O");
            hasher.update(&canonical_idx.to_le_bytes());
            if let Ok(resolved) = doc.get_object(*id) {
                hash_pdf_object(doc, resolved, hasher, visited, next_id, depth + 1);
            } else {
                hasher.update(b"!");
            }
        }
        Object::Dictionary(dict) => {
            hash_pdf_dict(doc, dict, hasher, visited, next_id, depth);
        }
        Object::Stream(stream) => {
            hasher.update(b"T");
            // Hash semantic stream dictionary entries excluding compression/length artifacts.
            let mut keys: Vec<&Vec<u8>> = stream
                .dict
                .iter()
                .map(|(k, _)| k)
                .filter(|k| {
                    !matches!(
                        k.as_slice(),
                        b"Length" | b"Filter" | b"DecodeParms" | b"Metadata" | b"Parent"
                    )
                })
                .collect();
            keys.sort();
            hasher.update(&(keys.len() as u64).to_le_bytes());
            for k in keys {
                update_len_prefixed(hasher, k);
                if let Ok(v) = stream.dict.get(k) {
                    hash_pdf_object(doc, v, hasher, visited, next_id, depth + 1);
                }
            }
            match stream.decompressed_content() {
                Ok(decoded) => {
                    hasher.update(b"Z");
                    update_len_prefixed(hasher, &decoded);
                }
                Err(_) => {
                    hasher.update(b"U");
                    update_len_prefixed(hasher, &stream.content);
                }
            }
        }
    }
}

fn hash_pdf_dict(
    doc: &Document,
    dict: &Dictionary,
    hasher: &mut blake3::Hasher,
    visited: &mut HashMap<ObjectId, u32>,
    next_id: &mut u32,
    depth: u32,
) {
    let mut keys: Vec<&Vec<u8>> = dict
        .iter()
        .map(|(k, _)| k)
        .filter(|k| !matches!(k.as_slice(), b"Metadata" | b"Parent" | b"StructParents"))
        .collect();
    keys.sort();
    hasher.update(b"D");
    hasher.update(&(keys.len() as u64).to_le_bytes());
    for k in keys {
        update_len_prefixed(hasher, k);
        if let Ok(v) = dict.get(k) {
            hash_pdf_object(doc, v, hasher, visited, next_id, depth + 1);
        }
    }
}

fn hash_pdf(path: &Path) -> Result<blake3::Hash> {
    let raw_bytes = fs::read(path)?;
    let doc = match Document::load_mem(&raw_bytes) {
        Ok(d) => d,
        Err(err) => return Err(anyhow!("Could not parse PDF: {err}")),
    };

    if doc.is_encrypted() {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"doc:pdf-encrypted:v1\0");
        hasher.update(&raw_bytes);
        return Ok(hasher.finalize());
    }

    let pages = doc.get_pages();
    ensure!(!pages.is_empty(), "PDF contains no pages");

    let mut hasher = blake3::Hasher::new();
    hasher.update(b"doc:pdf:v1\0");
    hasher.update(&(pages.len() as u64).to_le_bytes());

    let mut visited: HashMap<ObjectId, u32> = HashMap::new();
    let mut next_id: u32 = 1;

    for (page_num, page_id) in pages {
        hasher.update(&page_num.to_le_bytes());
        for key in INHERITED_PAGE_KEYS {
            hasher.update(b"G");
            update_len_prefixed(&mut hasher, key);
            if let Some(val) = find_inherited_page_attr(&doc, page_id, key) {
                hash_pdf_object(&doc, &val, &mut hasher, &mut visited, &mut next_id, 0);
            } else {
                hasher.update(b"N");
            }
        }

        let content = doc.get_page_content(page_id).unwrap_or_default();
        hasher.update(b"C");
        update_len_prefixed(&mut hasher, &content);

        if let Ok(Object::Dictionary(page_dict)) = doc.get_object(page_id) {
            hasher.update(b"RES");
            if let Ok(resources) = page_dict.get(b"Resources") {
                hash_pdf_object(&doc, resources, &mut hasher, &mut visited, &mut next_id, 0);
            } else {
                hasher.update(b"N");
            }

            hasher.update(b"ANN");
            if let Ok(annots) = page_dict.get(b"Annots") {
                hash_pdf_object(&doc, annots, &mut hasher, &mut visited, &mut next_id, 0);
            } else {
                hasher.update(b"N");
            }
        }
    }

    Ok(hasher.finalize())
}

pub fn analyze_document(path: &Path) -> Result<AnalyzedFile> {
    let ext = file_ext_lower(path).unwrap_or_default();
    let hash = if PLAIN_TEXT_EXTS.contains(&ext.as_str()) {
        hash_plain_text(&fs::read(path)?)
    } else if OOXML_EXTS.contains(&ext.as_str())
        || ODF_EXTS.contains(&ext.as_str())
        || EPUB_EXTS.contains(&ext.as_str())
    {
        hash_zip_container(path, &ext)?
    } else if PDF_EXTS.contains(&ext.as_str()) {
        hash_pdf(path)?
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

    fn analyze_standard(&self, path: &Path) -> Result<AnalyzedFile> {
        analyze_document(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, content::Content, Stream};
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};
    use zip::CompressionMethod;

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

        let epub_a = dir.path().join("a.epub");
        let epub_b = dir.path().join("b.epub");
        let epub_c = dir.path().join("c.epub");
        write_zip(&epub_a, &[("content.opf", br#"<pkg><meta property="dcterms:modified">2025-01-01T00:00:00Z</meta></pkg>"#), ("ch1.xhtml", b"<p>Hi</p>")], CompressionMethod::Deflated, (0x5421, 0));
        write_zip(&epub_b, &[("ch1.xhtml", b"<p>Hi</p>"), ("content.opf", br#"<pkg><meta property="dcterms:modified">2026-12-25T00:00:00Z</meta></pkg>"#)], CompressionMethod::Stored, (0x5A21, 0));
        write_zip(&epub_c, &[("ch1.xhtml", b"<p>Bye</p>"), ("content.opf", br#"<pkg></pkg>"#)], CompressionMethod::Stored, (0x5A21, 0));
        assert_eq!(analyze_document(&epub_a).unwrap().hash, analyze_document(&epub_b).unwrap().hash);
        assert_ne!(analyze_document(&epub_a).unwrap().hash, analyze_document(&epub_c).unwrap().hash);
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
        assert_ne!(analyze_document(&scan1).unwrap().hash, analyze_document(&scan2).unwrap().hash);
    }
}
