#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if duplicate_document_cleaner_lib::maybe_handle_uninstall_flag() {
        return;
    }
    duplicate_document_cleaner_lib::run();
}
