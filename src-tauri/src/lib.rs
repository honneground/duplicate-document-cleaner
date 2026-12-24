mod documents;

use documents::DocumentAnalyzer;
use duplicate_cleaner_core::{AndroidStorageMode, AppBrandConfig};
use std::sync::Arc;

const LINUX_ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

const BRAND: AppBrandConfig = AppBrandConfig {
    app_name: "Duplicate Document Cleaner",
    app_version: env!("CARGO_PKG_VERSION"),
    slug: "duplicate-document-cleaner",
    repo_slug: "honneground/duplicate-document-cleaner",
    update_public_key_b64: "71IBL4xhe8TXw47V0WWxft5QDCpyuAFLhVPRtXy1hWs=",
    windows_uninstall_key_name: "DuplicateDocumentCleaner",
    desktop_comment: "Find and safely remove duplicate documents",
    desktop_categories: "Utility;Office;",
    linux_icon_png: LINUX_ICON_PNG,
    default_light_bg: "#F3F6FD",
    default_light_fg: "#181C24",
    default_dark_bg: "#111318",
    default_dark_fg: "#E2E5EC",
    finding_phase_label: "Finding documents",
    analyzing_phase_label: "Analyzing documents",
    android_suggested_folders: &[],
    android_storage_mode: AndroidStorageMode::Saf,
};

pub fn maybe_handle_uninstall_flag() -> bool {
    duplicate_cleaner_core::maybe_handle_uninstall_flag(&BRAND)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    duplicate_cleaner_core::run_app(
        &BRAND,
        Arc::new(DocumentAnalyzer),
        tauri::generate_context!(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use duplicate_cleaner_core::analyzer::ScanMode;
    use duplicate_cleaner_core::scanner::{scan_folders, RootFolder, ScanOptions, ScanProgress};
    use std::{
        fs,
        sync::{
            atomic::{AtomicBool, AtomicUsize},
            Mutex,
        },
    };

    fn run_scan(
        roots: Vec<RootFolder>,
        options: ScanOptions,
    ) -> duplicate_cleaner_core::scanner::ScanSession {
        let cancel = AtomicBool::new(false);
        let done = AtomicUsize::new(0);
        let total = AtomicUsize::new(0);
        let phase = Mutex::new(String::new());
        let next_id = AtomicUsize::new(1);
        let progress = ScanProgress {
            cancel: &cancel,
            done: &done,
            total: &total,
            phase: &phase,
            next_id: &next_id,
            finding_label: BRAND.finding_phase_label,
            analyzing_label: BRAND.analyzing_phase_label,
        };
        scan_folders(roots, &options, &DocumentAnalyzer, &progress).unwrap()
    }

    #[test]
    fn standard_matches_normalized_text_while_fast_requires_exact_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("docs");
        fs::create_dir_all(&root).unwrap();

        fs::write(root.join("unix.md"), "Title\nBody\n").unwrap();
        fs::write(root.join("win.md"), "\u{FEFF}Title\r\nBody\r\n").unwrap();
        fs::write(root.join("ignore.bin"), "Title\nBody\n").unwrap();

        let std_session = run_scan(
            vec![RootFolder {
                path: root.clone(),
                protected: false,
            }],
            ScanOptions {
                mode: ScanMode::Standard,
                ..ScanOptions::default()
            },
        );
        assert_eq!(std_session.report.count, 2);
        assert_eq!(std_session.report.groups.len(), 1);

        let fast_session = run_scan(
            vec![RootFolder {
                path: root,
                protected: false,
            }],
            ScanOptions {
                mode: ScanMode::Fast,
                ..ScanOptions::default()
            },
        );
        assert_eq!(fast_session.report.count, 2);
        assert_eq!(fast_session.report.groups.len(), 0);
    }

    #[test]
    fn excludes_hardlinks_in_standard_mode() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("docs");
        fs::create_dir_all(&root).unwrap();

        let a = root.join("a.txt");
        let b = root.join("b.txt");
        fs::write(&a, "same physical inode").unwrap();
        fs::hard_link(&a, &b).unwrap();

        let session = run_scan(
            vec![RootFolder {
                path: root,
                protected: false,
            }],
            ScanOptions {
                mode: ScanMode::Standard,
                ..ScanOptions::default()
            },
        );
        assert_eq!(session.report.count, 2);
        assert_eq!(session.report.groups.len(), 0);
    }
}
