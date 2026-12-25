import type { CleanerAppConfig } from "@cleaner-core/appConfig.ts";
import { AppMark } from "./AppMark.tsx";
import { ScanHeroArt } from "./ScanHeroArt.tsx";
import { fingerprintDocumentFile, readDocumentDetails } from "./webDocumentCanonical.ts";

export const DOCUMENT_CLEANER_CONFIG: CleanerAppConfig = {
  appName: "Duplicate Document Cleaner",
  appVersion: "1.1.0",
  slug: "duplicate-document-cleaner",
  repoSlug: "honneground/duplicate-document-cleaner",
  storagePrefix: "duplicate-document-cleaner",
  defaultSeedColor: "#2A63C9",
  defaultLightBgHex: "#F3F6FD",
  defaultDarkBgHex: "#111318",
  itemNounSingular: "document",
  itemNounPlural: "documents",
  findingPhaseLabel: "Finding documents",
  webMobileBannerMessage:
    "Mobile browsers cannot modify local folders. Install the native app for full cleanup.",
  webReadOnlyBannerMessage:
    "This browser only supports read-only scanning. Use Chrome/Edge or the native app to clean duplicates.",
  androidPermissionBannerMessage:
    "Grant access to a folder using Android's system folder picker.",
  androidStorageMode: "saf",
  scanModes: "standard_and_fast",
  standardDescription:
    "Canonical content · Ignores metadata & re-save noise while keeping text, layout, and embedded media exact",
  standardDescriptionWeb:
    "Canonical content · Normalizes text & Office/ODF/EPUB containers (PDF uses exact bytes in browser)",
  detailsLabel: "Properties",
  webDetails: readDocumentDetails,
  matchOptions: [
    {
      id: "properties",
      title: "Document properties must match",
      description:
        "Off (default): title, author, dates, and other properties of PDF, Office, OpenDocument, and EPUB files are ignored. On: saving a document again usually makes it different.",
      web: true,
    },
    {
      id: "text_encoding",
      title: "Line endings must match",
      description:
        "Off (default): text files match whether they use Windows or Unix line endings, with or without a byte order mark.",
      web: true,
    },
  ],
  standardAnalyzingLabel: "Analyzing documents",
  webStandardFingerprint: fingerprintDocumentFile,
  webPickerStartIn: "documents",
  exactFileDescriptionNative:
    "Exact file · Size bucketing, 4 KB head/tail sampling, and streaming BLAKE3",
  exactFileDescriptionWeb:
    "Exact file · Size bucketing, 4 KB head/tail sampling, and SHA-256 verification",
  formatFilterMode: "formats",
  formatFilterTitle: "Document types",
  formatHelpTitle: "Supported documents",
  formatHelpNote:
    "Standard mode uses lossless canonical fingerprinting so re-saves match without ever merging documents with different text, formulas, annotations, or embedded images. Fast mode compares exact file bytes.",
  formatGroups: [
    {
      id: "pdf",
      label: "PDF",
      extensions: ["pdf"],
      description:
        "Ignores /Info metadata, xref offsets, and stream re-compression while keeping page streams, fonts, annotations, and scanned images exact (desktop native).",
    },
    {
      id: "office",
      label: "Office",
      extensions: ["docx", "xlsx", "pptx", "doc", "xls", "ppt"],
      description:
        "Modern OOXML (.docx/.xlsx/.pptx) strips docProps/, ZIP timestamps, and Word rsid noise while preserving body XML, styles, formulas, and media bytes. Legacy binary formats use exact bytes.",
    },
    {
      id: "odf",
      label: "ODF",
      extensions: ["odt", "ods", "odp"],
      description:
        "OpenDocument containers strip meta.xml and Thumbnails/ while hashing all content XML and embedded images verbatim.",
    },
    {
      id: "epub",
      label: "EPUB",
      extensions: ["epub"],
      description:
        "eBook containers ignore ZIP ordering, timestamps, and book information (title, author, identifier, dates) while keeping chapters, layout settings, and assets exact.",
    },
    {
      id: "text",
      label: "Text",
      extensions: ["txt", "md", "csv"],
      description:
        "Plain-text files strip UTF-8 BOM and unify CRLF/LF line endings without modifying any visible characters.",
    },
    {
      id: "markup",
      label: "Markup",
      extensions: ["json", "xml", "html", "htm", "tex"],
      description:
        "Structured markup and LaTeX source files normalize UTF-8 BOM and line endings only.",
    },
  ],
  supportsMinSizeFilter: true,
  supportsVisualThumbnails: false,
  compareLibraryDescription:
    "Protected reference folders. Documents inside a Library are never modified or removed.",
  compareTargetDescription:
    "Folders you want to clean up. Only Target documents that match a Library document are shown and can be removed.",
  desktopInstallSubtitleWindows:
    "Install per-user with a Start Menu shortcut and Uninstall entry",
  desktopInstallSubtitleLinux:
    "Copy this AppImage to ~/.local/bin and add an app launcher entry",
  defaultOs: "windows",
  defaultArch: "x64",
  defaultInstallKind: "windows_portable",
  AppMark,
  HeroArt: ScanHeroArt,
};
