pub mod commands;
pub use raven_core::{domain, infra};

use domain::policy::ContentPolicyEngine;
use infra::process::TaskRegistry;
use infra::queue::QueueManager;
use infra::storage::RavenStorage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Raven");

    let policy = ContentPolicyEngine::new_embedded(Some(data_dir.join("policy-cache.json")));
    let storage = RavenStorage::open(&data_dir.join("raven.db"))
        .or_else(|_| RavenStorage::open_in_memory())
        .expect("falha ao inicializar SQLite do Raven");

    let saved_concurrency = storage
        .get_setting("concurrency")
        .ok()
        .flatten()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(2);

    let queue = QueueManager::new(
        saved_concurrency,
        policy.clone(),
        Some(storage.clone()),
        None,
    );

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(TaskRegistry::default())
        .manage(policy)
        .manage(storage)
        .manage(queue)
        .invoke_handler(tauri::generate_handler![
            commands::detect_engines,
            commands::get_policy_status,
            commands::default_download_dir,
            commands::analyze_url,
            commands::analyze_playlist,
            commands::enqueue_download,
            commands::list_queue,
            commands::cancel_queue_job,
            commands::retry_queue_job,
            commands::remove_queue_job,
            commands::set_concurrency,
            commands::get_concurrency,
            commands::search_history,
            commands::clear_history,
            commands::get_history_enabled,
            commands::set_history_enabled,
            commands::update_ytdlp,
            commands::install_ffmpeg,
            commands::install_deno,
            commands::install_missing_engines,
            commands::rollback_ytdlp,
            commands::reveal_in_folder,
            commands::start_download,
            commands::cancel_download,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao inicializar a aplicação Raven");
}
