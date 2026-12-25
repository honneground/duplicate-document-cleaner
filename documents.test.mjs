import assert from "node:assert/strict";
import test from "node:test";
import { canonicalizeDocumentBytes, documentDetails } from "./src/webDocumentCanonical.ts";

function crc32(bytes) {
  let c = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    c ^= bytes[i];
    for (let j = 0; j < 8; j++) {
      c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0);
    }
  }
  return (c ^ 0xffffffff) >>> 0;
}

function makeStoredZip(entries, dosDate = 0x5421) {
  const enc = new TextEncoder();
  const localParts = [];
  const cdParts = [];
  let offset = 0;

  for (const [name, dataInput] of entries) {
    const nameBytes = enc.encode(name);
    const data = typeof dataInput === "string" ? enc.encode(dataInput) : dataInput;
    const crc = crc32(data);

    const local = new Uint8Array(30 + nameBytes.length + data.length);
    const lv = new DataView(local.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true);
    lv.setUint16(6, 0, true);
    lv.setUint16(8, 0, true);
    lv.setUint16(10, 0, true);
    lv.setUint16(12, dosDate, true);
    lv.setUint32(14, crc, true);
    lv.setUint32(18, data.length, true);
    lv.setUint32(22, data.length, true);
    lv.setUint16(26, nameBytes.length, true);
    lv.setUint16(28, 0, true);
    local.set(nameBytes, 30);
    local.set(data, 30 + nameBytes.length);
    localParts.push(local);

    const cd = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(cd.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true);
    cv.setUint16(6, 20, true);
    cv.setUint16(8, 0, true);
    cv.setUint16(10, 0, true);
    cv.setUint16(12, 0, true);
    cv.setUint16(14, dosDate, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, data.length, true);
    cv.setUint32(24, data.length, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint16(30, 0, true);
    cv.setUint16(32, 0, true);
    cv.setUint16(34, 0, true);
    cv.setUint16(36, 0, true);
    cv.setUint32(38, 0, true);
    cv.setUint32(42, offset, true);
    cd.set(nameBytes, 46);
    cdParts.push(cd);
    offset += local.length;
  }

  const cdSize = cdParts.reduce((s, p) => s + p.length, 0);
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, cdSize, true);
  ev.setUint32(16, offset, true);

  const total = offset + cdSize + eocd.length;
  const out = new Uint8Array(total);
  let pos = 0;
  for (const p of localParts) {
    out.set(p, pos);
    pos += p.length;
  }
  for (const p of cdParts) {
    out.set(p, pos);
    pos += p.length;
  }
  out.set(eocd, pos);
  return out;
}

test("plain text strips UTF-8 BOM and normalizes line endings only", async () => {
  const enc = new TextEncoder();
  const a = await canonicalizeDocumentBytes("a.txt", enc.encode("\uFEFFHello\r\nWorld\r\n"));
  const b = await canonicalizeDocumentBytes("b.txt", enc.encode("Hello\nWorld\n"));
  const c = await canonicalizeDocumentBytes("c.txt", enc.encode("Hello  World\n"));
  assert.equal(a, b);
  assert.notEqual(a, c);
});

test("OOXML docx strips docProps and rsid noise while preserving embedded media", async () => {
  const zipA = makeStoredZip(
    [
      ["[Content_Types].xml", '<Types><Override PartName="/docProps/core.xml" ContentType="x"/><Override PartName="/word/document.xml" ContentType="y"/></Types>'],
      ["_rels/.rels", '<Relationships><Relationship Id="r1" Target="docProps/core.xml"/></Relationships>'],
      ["docProps/core.xml", "<core>Alice 2025</core>"],
      ["word/document.xml", '<w:document><w:p w:rsidR="00112233"><w:t>Hello</w:t></w:p><w:rsids><w:rsidRoot w:val="00112233"/></w:rsids></w:document>'],
      ["word/media/pic.png", new Uint8Array([1, 2, 3])],
    ],
    0x5421
  );
  const zipB = makeStoredZip(
    [
      ["word/media/pic.png", new Uint8Array([1, 2, 3])],
      ["word/document.xml", '<w:document><w:p w:rsidR="99AABBCC"><w:t>Hello</w:t></w:p><w:rsids><w:rsidRoot w:val="99AABBCC"/></w:rsids></w:document>'],
      ["docProps/core.xml", "<core>Bob 2026</core>"],
      ["_rels/.rels", "<Relationships></Relationships>"],
      ["[Content_Types].xml", '<Types><Override PartName="/word/document.xml" ContentType="y"/></Types>'],
    ],
    0x5a21
  );
  const zipC = makeStoredZip(
    [
      ["[Content_Types].xml", '<Types><Override PartName="/word/document.xml" ContentType="y"/></Types>'],
      ["word/document.xml", "<w:document><w:p><w:t>Hello</w:t></w:p></w:document>"],
      ["word/media/pic.png", new Uint8Array([1, 2, 4])],
    ],
    0x5a21
  );

  const ha = await canonicalizeDocumentBytes("a.docx", zipA);
  const hb = await canonicalizeDocumentBytes("b.docx", zipB);
  const hc = await canonicalizeDocumentBytes("c.docx", zipC);
  assert.equal(ha, hb);
  assert.notEqual(ha, hc);
});

test("ODF and EPUB normalize container metadata only", async () => {
  const odtA = makeStoredZip([
    ["meta.xml", "2025"],
    ["Thumbnails/thumbnail.png", new Uint8Array([9])],
    ["content.xml", "<doc>Body</doc>"],
  ]);
  const odtB = makeStoredZip([
    ["content.xml", "<doc>Body</doc>"],
    ["meta.xml", "2026"],
    ["Thumbnails/thumbnail.png", new Uint8Array([8])],
  ]);
  assert.equal(
    await canonicalizeDocumentBytes("a.odt", odtA),
    await canonicalizeDocumentBytes("b.odt", odtB)
  );

  const epubA = makeStoredZip([
    ["content.opf", '<pkg><metadata><meta property="dcterms:modified">2025-01-01T00:00:00Z</meta></metadata></pkg>'],
    ["ch1.xhtml", "<p>Chapter 1</p>"],
  ]);
  const epubB = makeStoredZip([
    ["ch1.xhtml", "<p>Chapter 1</p>"],
    ["content.opf", '<pkg><metadata><meta property="dcterms:modified">2026-12-25T00:00:00Z</meta></metadata></pkg>'],
  ]);
  assert.equal(
    await canonicalizeDocumentBytes("a.epub", epubA),
    await canonicalizeDocumentBytes("b.epub", epubB)
  );
});

test("properties and line endings only count when asked to", async () => {
  const same = async (name, a, b, ...compare) => {
    const hash = (raw) => canonicalizeDocumentBytes(name, raw, new Set(compare));
    return (await hash(a)) === (await hash(b));
  };
  const text = (value) => new TextEncoder().encode(value);
  assert.equal(await same("a.txt", text("a\r\nb"), text("a\nb")), true);
  assert.equal(await same("a.txt", text("a\r\nb"), text("a\nb"), "properties"), true);
  assert.equal(await same("a.txt", text("a\r\nb"), text("a\nb"), "text_encoding"), false);

  const docx = (author, thumb) =>
    makeStoredZip([
      ["docProps/core.xml", `<core>${author}</core>`],
      ["docProps/thumbnail.jpeg", thumb],
      ["word/document.xml", "<w:document/>"],
    ]);
  assert.equal(await same("a.docx", docx("Ann", "1"), docx("Ben", "2")), true);
  assert.equal(await same("a.docx", docx("Ann", "1"), docx("Ben", "1"), "properties"), false);
  assert.equal(await same("a.docx", docx("Ann", "1"), docx("Ann", "2"), "properties"), true);

  const odt = (meta) => makeStoredZip([["meta.xml", meta], ["content.xml", "<doc/>"]]);
  assert.equal(await same("a.odt", odt("1"), odt("2")), true);
  assert.equal(await same("a.odt", odt("1"), odt("2"), "properties"), false);
  const epub = (author, layout = "reflowable", body = "Hi", scrambled = false) =>
    makeStoredZip([
      [
        "OEBPS/c.opf",
        `<package><metadata xmlns:dc="x">\n <dc:identifier>${author}-1</dc:identifier>` +
          `<dc:title>Book of ${author}</dc:title><dc:creator>${author}</dc:creator>` +
          `<meta property="rendition:layout">${layout}</meta>\n</metadata><manifest/></package>`,
      ],
      [
        "OEBPS/toc.ncx",
        `<ncx><head><meta name="dtb:uid" content="${author}"/></head>` +
          `<docTitle><text>${author}</text></docTitle><navMap>${body}</navMap></ncx>`,
      ],
      ["OEBPS/ch1.xhtml", body],
      ...(scrambled ? [["META-INF/encryption.xml", "<encryption/>"]] : []),
    ]);
  assert.equal(await same("a.epub", epub("Ann"), epub("Ben")), true);
  assert.equal(await same("a.epub", epub("Ann"), epub("Ben"), "properties"), false);
  assert.equal(await same("a.epub", epub("Ann"), epub("Ann", "pre-paginated")), false);
  assert.equal(await same("a.epub", epub("Ann"), epub("Ann", "reflowable", "Bye")), false);
  const scrambled = (author) => epub(author, "reflowable", "Hi", true);
  assert.equal(await same("a.epub", scrambled("Ann"), scrambled("Ben")), false);
  assert.deepEqual(await documentDetails("a.epub", epub("Ann")), ["Title", "Author"]);
});

test("details list only filled document properties", async () => {
  const core =
    "<dc:title>Plan</dc:title><dc:creator>\n Ann</dc:creator><dc:subject></dc:subject>" +
    '<cp:keywords/><dc:description xml:lang="en">Hi</dc:description><dc:titlepage>x</dc:titlepage>';
  const docx = makeStoredZip([["docProps/core.xml", core], ["word/document.xml", "<w/>"]]);
  assert.deepEqual(await documentDetails("a.docx", docx), ["Title", "Author", "Description"]);
  const odt = makeStoredZip([["meta.xml", "<meta:initial-creator>A</meta:initial-creator>"]]);
  assert.deepEqual(await documentDetails("a.odt", odt), ["Author"]);
  assert.deepEqual(await documentDetails("a.docx", makeStoredZip([["w.xml", "<w/>"]])), []);
  assert.equal(await documentDetails("a.pdf", new Uint8Array(4)), undefined);
});
