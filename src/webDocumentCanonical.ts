const PLAIN_TEXT_EXTS = new Set(["txt", "md", "csv", "json", "xml", "html", "htm", "tex"]);
const OOXML_EXTS = new Set(["docx", "xlsx", "pptx"]);
const ODF_EXTS = new Set(["odt", "ods", "odp"]);

const textEncoder = new TextEncoder();
const strictUtf8 = new TextDecoder("utf-8", { fatal: true });

function fileExtLower(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? name.slice(dot + 1).toLowerCase() : "";
}

function bytesToHex(buf: ArrayBuffer | Uint8Array): string {
  const arr = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
  let out = "";
  for (let i = 0; i < arr.length; i++) {
    out += arr[i].toString(16).padStart(2, "0");
  }
  return out;
}

function u64Le(n: number): Uint8Array {
  const buf = new Uint8Array(8);
  const view = new DataView(buf.buffer);
  view.setUint32(0, n >>> 0, true);
  view.setUint32(4, Math.floor(n / 0x100000000), true);
  return buf;
}

function concatBytes(chunks: Uint8Array[]): Uint8Array {
  let total = 0;
  for (const c of chunks) total += c.byteLength;
  const out = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    out.set(c, offset);
    offset += c.byteLength;
  }
  return out;
}

async function sha256Hex(data: Uint8Array): Promise<string> {
  const copy = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
  const digest = await crypto.subtle.digest("SHA-256", copy as ArrayBuffer);
  return bytesToHex(digest);
}

function normalizeLineEndings(s: string): string {
  return s.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
}

function decodeUtf8OrNull(bytes: Uint8Array): string | null {
  try {
    return strictUtf8.decode(bytes);
  } catch {
    return null;
  }
}

function normalizeOoxmlXml(entryPath: string, text: string): string {
  let out = normalizeLineEndings(text);
  out = out.replace(
    /\s+(?:w:rsid(?:RPr|RDefault|R|P|Tr|Sect|Del|Ins)?|w14:paraId|w14:textId)=("[^"]*"|'[^']*')/g,
    ""
  );
  out = out.replace(/<w:rsids\b[\s\S]*?<\/w:rsids>/g, "");
  const lower = entryPath.toLowerCase();
  if (lower === "[content_types].xml") {
    out = out.replace(/<Override\b[^>]*PartName=["']\/docProps\/[^"']*["'][^>]*\/>/g, "");
  } else if (lower === "_rels/.rels") {
    out = out.replace(/<Relationship\b[^>]*Target=["']\/?docProps\/[^"']*["'][^>]*\/>/g, "");
  }
  return out;
}

/** Settings inside the book information that change how pages are shown or read aloud. */
const EPUB_DISPLAY_SETTING =
  /["'](?:rendition:|media:|fixed-layout|original-resolution|primary-writing-mode|orientation-lock|book-type|zero-gutter|zero-margin)/;

/**
 * Drops the book information (title, author, identifier, dates, ...) and keeps display settings.
 * Scrambled fonts are decoded with the identifier, so it can be kept.
 */
function normalizeEpubOpf(text: string, keepIdentifier: boolean): string {
  return normalizeLineEndings(text).replace(
    /<metadata(?=[\s>])([\s\S]*?)<\/metadata>/g,
    (_, body: string) =>
      body
        .split("<")
        .slice(1)
        .filter(
          (element) =>
            (element.startsWith("meta") && EPUB_DISPLAY_SETTING.test(element)) ||
            (keepIdentifier && element.startsWith("dc:identifier"))
        )
        .map((element) => `<${element.trimEnd()}`)
        .join("")
  );
}

/** The EPUB 2 table of contents repeats the identifier, title, and author of the book. */
function normalizeEpubNcx(text: string): string {
  return normalizeLineEndings(text).replace(
    /<(head|docTitle|docAuthor)(?=[\s>])[\s\S]*?<\/\1>/g,
    ""
  );
}

async function inflateRaw(compressed: Uint8Array): Promise<Uint8Array> {
  if (typeof DecompressionStream === "undefined") {
    throw new Error("Browser lacks DecompressionStream support — use Fast mode or the native app");
  }
  const stream = new DecompressionStream("deflate-raw");
  const writer = stream.writable.getWriter();
  const writePromise = writer.write(compressed as BufferSource).then(() => writer.close());
  const reader = stream.readable.getReader();
  const parts: Uint8Array[] = [];
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    if (value) parts.push(value);
  }
  await writePromise;
  return concatBytes(parts);
}

async function readZipEntries(bytes: Uint8Array): Promise<Map<string, Uint8Array>> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const minEocd = Math.max(0, bytes.byteLength - 65557);
  let eocdOffset = -1;
  for (let i = bytes.byteLength - 22; i >= minEocd; i--) {
    if (view.getUint32(i, true) === 0x06054b50) {
      eocdOffset = i;
      break;
    }
  }
  if (eocdOffset === -1) {
    throw new Error("Invalid document container (missing ZIP central directory)");
  }

  const totalEntries = view.getUint16(eocdOffset + 10, true);
  const cdSize = view.getUint32(eocdOffset + 12, true);
  const cdOffset = view.getUint32(eocdOffset + 16, true);
  if (cdOffset === 0xffffffff || totalEntries === 0xffff) {
    throw new Error("ZIP64 containers require the native app");
  }
  if (cdOffset + cdSize > bytes.byteLength) {
    throw new Error("Truncated ZIP central directory");
  }

  const entries = new Map<string, Uint8Array>();
  let pos = cdOffset;
  for (let i = 0; i < totalEntries; i++) {
    if (pos + 46 > bytes.byteLength || view.getUint32(pos, true) !== 0x02014b50) {
      throw new Error("Corrupt ZIP central directory entry");
    }
    const method = view.getUint16(pos + 10, true);
    const compressedSize = view.getUint32(pos + 20, true);
    const nameLen = view.getUint16(pos + 28, true);
    const extraLen = view.getUint16(pos + 30, true);
    const commentLen = view.getUint16(pos + 32, true);
    const localOffset = view.getUint32(pos + 42, true);

    const rawName = strictUtf8.decode(bytes.subarray(pos + 46, pos + 46 + nameLen));
    pos += 46 + nameLen + extraLen + commentLen;
    if (rawName.endsWith("/")) continue;

    if (localOffset + 30 > bytes.byteLength || view.getUint32(localOffset, true) !== 0x04034b50) {
      throw new Error("Corrupt ZIP local file header");
    }
    const localNameLen = view.getUint16(localOffset + 26, true);
    const localExtraLen = view.getUint16(localOffset + 28, true);
    const dataStart = localOffset + 30 + localNameLen + localExtraLen;
    const dataEnd = dataStart + compressedSize;
    if (dataEnd > bytes.byteLength) {
      throw new Error("Truncated ZIP entry payload");
    }
    const compressed = bytes.subarray(dataStart, dataEnd);
    let data: Uint8Array;
    if (method === 0) {
      data = compressed;
    } else if (method === 8) {
      data = await inflateRaw(compressed);
    } else {
      throw new Error(`Unsupported ZIP compression method (${method})`);
    }
    const normPath = rawName.replace(/\\/g, "/").replace(/^\/+/, "");
    entries.set(normPath, data);
  }
  return entries;
}

/** Lossless canonical SHA-256 fingerprint matching the native Rust/Android document rules. */
export async function canonicalizeDocumentBytes(
  fileName: string,
  raw: Uint8Array,
  compare: ReadonlySet<string> = new Set()
): Promise<string> {
  const ext = fileExtLower(fileName);
  const properties = compare.has("properties");

  if (PLAIN_TEXT_EXTS.has(ext)) {
    if (compare.has("text_encoding")) return await sha256Hex(raw);
    const decoded = decodeUtf8OrNull(raw);
    if (decoded !== null) {
      const stripped = decoded.startsWith("\uFEFF") ? decoded.slice(1) : decoded;
      const normalized = textEncoder.encode(normalizeLineEndings(stripped));
      return await sha256Hex(concatBytes([textEncoder.encode("doc:text:v1\0"), normalized]));
    }
    return await sha256Hex(concatBytes([textEncoder.encode("doc:raw-text:v1\0"), raw]));
  }

  if (OOXML_EXTS.has(ext) || ODF_EXTS.has(ext) || ext === "epub") {
    const rawEntries = await readZipEntries(raw);
    const isOoxml = OOXML_EXTS.has(ext);
    const isOdf = ODF_EXTS.has(ext);
    const keepIdentifier = rawEntries.has("META-INF/encryption.xml");
    const kept: Array<[string, Uint8Array]> = [];

    for (const [entryPath, payload] of rawEntries.entries()) {
      const lower = entryPath.toLowerCase();
      if (isOoxml && lower.startsWith("docprops/")) {
        if (!properties || lower.startsWith("docprops/thumbnail")) continue;
      }
      if (isOdf && ((lower === "meta.xml" && !properties) || lower.startsWith("thumbnails/"))) continue;

      let outBytes = payload;
      if (isOoxml && (lower.endsWith(".xml") || lower.endsWith(".rels"))) {
        const text = decodeUtf8OrNull(payload);
        if (text !== null) {
          outBytes = textEncoder.encode(normalizeOoxmlXml(entryPath, text));
        }
      } else if (ext === "epub" && /\.(?:opf|ncx)$/.test(lower) && !properties) {
        const text = decodeUtf8OrNull(payload);
        if (text !== null) {
          outBytes = textEncoder.encode(
            lower.endsWith(".opf") ? normalizeEpubOpf(text, keepIdentifier) : normalizeEpubNcx(text)
          );
        }
      }
      kept.push([entryPath, outBytes]);
    }

    if (kept.length === 0) {
      throw new Error("Invalid or empty document container");
    }
    kept.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));

    const prefix = isOoxml
      ? `doc:ooxml:${ext}:v1\0`
      : isOdf
        ? `doc:odf:${ext}:v1\0`
        : "doc:epub:v1\0";
    const parts: Uint8Array[] = [textEncoder.encode(prefix), u64Le(kept.length)];
    for (const [entryPath, data] of kept) {
      const pathBytes = textEncoder.encode(entryPath);
      parts.push(u64Le(pathBytes.byteLength), pathBytes, u64Le(data.byteLength), data);
    }
    return await sha256Hex(concatBytes(parts));
  }

  return await sha256Hex(concatBytes([textEncoder.encode(`doc:raw:${ext}:v1\0`), raw]));
}

export async function fingerprintDocumentFile(
  file: File,
  compare: ReadonlySet<string>
): Promise<{ hashHex: string; width?: number; height?: number }> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const hashHex = await canonicalizeDocumentBytes(file.name, bytes, compare);
  return { hashHex, width: 0, height: 0 };
}

const OOXML_DETAILS: [name: string, tag: string][] = [
  ["Title", "dc:title"],
  ["Author", "dc:creator"],
  ["Subject", "dc:subject"],
  ["Keywords", "cp:keywords"],
  ["Description", "dc:description"],
  ["Category", "cp:category"],
];
const ODF_DETAILS: [name: string, tag: string][] = [
  ["Title", "dc:title"],
  ["Author", "(?:dc:creator|meta:initial-creator)"],
  ["Subject", "dc:subject"],
  ["Keywords", "meta:keyword"],
  ["Description", "dc:description"],
];

const EPUB_DETAILS: [name: string, tag: string][] = [
  ["Title", "dc:title"],
  ["Author", "dc:creator"],
  ["Subject", "dc:subject"],
  ["Description", "dc:description"],
  ["Publisher", "dc:publisher"],
  ["Date", "dc:date"],
];

/** Filled-in document properties. Other formats only match here when their properties are equal. */
export async function documentDetails(
  fileName: string,
  raw: Uint8Array
): Promise<string[] | undefined> {
  const ext = fileExtLower(fileName);
  let source: { part: string; fields: [name: string, tag: string][] };
  if (OOXML_EXTS.has(ext)) source = { part: "docprops/core.xml", fields: OOXML_DETAILS };
  else if (ODF_EXTS.has(ext)) source = { part: "meta.xml", fields: ODF_DETAILS };
  else if (ext === "epub") source = { part: ".opf", fields: EPUB_DETAILS };
  else return undefined;
  const entries = await readZipEntries(raw);
  const part = [...entries].find(([entryPath]) => {
    const lower = entryPath.toLowerCase();
    return lower === source.part || (source.part === ".opf" && lower.endsWith(".opf"));
  })?.[1];
  const xml = part ? (decodeUtf8OrNull(part) ?? "") : "";
  return source.fields
    .filter(([, tag]) => new RegExp(`<${tag}(?:\\s[^>]*)?>\\s*[^<\\s]`).test(xml))
    .map(([name]) => name);
}

export async function readDocumentDetails(file: File): Promise<string[] | undefined> {
  return documentDetails(file.name, new Uint8Array(await file.arrayBuffer()));
}
