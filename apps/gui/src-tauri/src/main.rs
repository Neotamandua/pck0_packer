#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::PreviewCache::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::inspect_archive,
            commands::list_folder,
            commands::get_entry,
            commands::read_entry,
            commands::verify_archive,
            commands::extract_archive,
            commands::pack_directory,
            commands::repack_directory,
            commands::extraction_defaults,
            commands::reveal_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PCK0 Workbench");
}
