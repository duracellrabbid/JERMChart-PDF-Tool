pub mod commands;
pub mod models;
pub mod output;
pub mod qpdf;
pub mod scanner;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            commands::inspect_paths,
            commands::unlock_pdf,
            commands::unlock_batch,
            commands::copy_ready_pdfs,
            commands::reveal_in_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JERMChart PDF Tool");
}
