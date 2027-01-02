mod bridge;
mod commands;
mod db;
mod engine;
mod error;
mod queue;
mod state;
mod utils;
mod extras;
mod classifier;
mod inspector;
mod request_context;
use tauri::Manager;
mod filename;
mod naming;
mod dependencies;
mod dependency_commands;
mod remux;
mod tools;
mod limits;
mod native;
pub use native::run_host as native_host;
pub mod ytdlp;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
     .plugin(tauri_plugin_single_instance::init(|app, _, _| extras::show(app)))
       .plugin(tauri_plugin_notification::init())
       .plugin(tauri_plugin_clipboard_manager::init())
       .on_window_event(|w, e| if let tauri::WindowEvent::CloseRequested { api, .. } = e {
           api.prevent_close();
           let _ = w.hide();
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let root = app.path().download_dir()?;
            std::fs::create_dir_all(&root)?;
            app.manage(state::AppState::new(&data.join("nexus.db"), root)?);
            limits::clean_orphans(&app.state::<state::AppState>());
            queue::pump(app.handle());
            bridge::start(app.handle().clone(), &data)?;
            if let Err(e) = native::register(app.handle()) {
                eprintln!("Native messaging not registered: {e}");
            }
            extras::setup(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::start_download,
            commands::pause_download,
            commands::resume_download,
            commands::delete_download,
            commands::get_downloads_history,
            bridge::get_bridge_token,
             extras::get_prefs,
           extras::set_prefs,
            commands::open_file,
            commands::open_folder,
            commands::open_download_folder,
            commands::get_failure_log,
            remux::partial_info,
            remux::open_partial,
            remux::retry_remux,
            tools::get_tool_status,
            tools::set_tool_paths,
            limits::get_download_options,
            limits::set_download_options,
            commands::get_default_folder,
            commands::set_default_folder,
            engine::media::fetch_media_info,
            engine::media::start_media_download,
            dependency_commands::get_dependency_status,
            dependency_commands::install_dependencies,
            dependency_commands::update_dependencies,
            ytdlp::inspect_media,
            ytdlp::queue_media,
            ytdlp::check_ytdlp_update,
            ytdlp::update_ytdlp,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Nexus Downloader")
        .run(|app, event| {
             #[cfg(target_os = "macos")]
           if let tauri::RunEvent::Reopen { .. } = event { extras::show(app); }
            if let tauri::RunEvent::Exit = event {
                let pids = app.state::<state::AppState>().pids.lock().unwrap().clone();
                pids.into_iter().for_each(engine::media::kill_tree);
            }
        });
}
