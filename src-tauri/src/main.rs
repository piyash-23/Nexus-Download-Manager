// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if !nexus_downloader_lib::native_host() {
        nexus_downloader_lib::run()
    }
}
