pub mod commands;

use commands::AppState;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            pool: Mutex::new(None),
            pin_lock: Mutex::new(meerkat_core::security::PinLock::new(15 * 60)),
            pin_configured: Mutex::new(false),
            skills_dir: Mutex::new(None),
            user_skills_dir: Mutex::new(None),
            data_dir: Mutex::new(None),
        })
        .setup(|app| {
            let state = app.state::<AppState>();
            // Local data dir: %LOCALAPPDATA%\MeerkatGuard (Win) / ~/Library/... (mac) / ~/.local/share (Linux)
            let data_dir = app
                .path()
                .app_local_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("meerkatguard"));
            let db_path = data_dir.join("meerkatguard.db");
            let pool = tauri::async_runtime::block_on(meerkat_core::db::connect(&db_path))
                .expect("failed to open MeerkatGuard database");
            *state.pool.lock().unwrap() = Some(pool.clone());
            // Voluntary PIN: configured only when a pin_config row exists.
            let pin_configured = tauri::async_runtime::block_on(async {
                sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pin_config WHERE id=1")
                    .fetch_one(&pool)
                    .await
                    .map(|n| n > 0)
                    .unwrap_or(false)
            });
            *state.pin_configured.lock().unwrap() = pin_configured;
            if !pin_configured {
                state.pin_lock.lock().unwrap().unlock();
            }
            *state.data_dir.lock().unwrap() = Some(data_dir.clone());
            let user_skills = data_dir.join("skills");
            let _ = std::fs::create_dir_all(&user_skills);
            *state.user_skills_dir.lock().unwrap() = Some(user_skills);

            // Skills: env override → bundled resource → repo layout (dev).
            let candidates = [
                std::env::var_os("MEERKATGUARD_SKILLS").map(std::path::PathBuf::from),
                app.path().resource_dir().ok().map(|d| d.join("skills")),
                Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../skills")),
            ];
            for c in candidates.into_iter().flatten() {
                if c.exists() {
                    *state.skills_dir.lock().unwrap() = Some(c);
                    break;
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::pin_status,
            commands::pin_setup,
            commands::pin_unlock,
            commands::pin_lock,
            commands::disable_pin,
            commands::list_workspaces,
            commands::create_workspace,
            commands::list_projects,
            commands::add_project,
            commands::detect_tools,
            commands::install_tool,
            commands::list_skills,
            commands::set_skill_enabled,
            commands::delete_custom_skill,
            commands::run_scan,
            commands::get_scan_history,
            commands::list_containers,
            commands::run_http_probes,
            commands::run_load_test,
            commands::evaluate_certification,
            commands::generate_plan,
            commands::get_latest_plan,
            commands::apply_plan,
            commands::revert_plan,
            commands::audit_packages,
            commands::upgrade_packages,
            commands::open_preview,
            commands::preview_devtools,
            commands::save_ai_provider,
            commands::list_ai_providers,
            commands::delete_ai_provider,
            commands::set_active_ai_provider,
            commands::set_ai_provider_enabled,
            commands::github_save_token,
            commands::github_push_fix,
            commands::agent_chat,
            commands::list_history,
            commands::start_service,
            commands::send_bottleneck_to_plan,
            commands::start_test_container,
            commands::stop_test_container,
            commands::docker_ping,
            commands::docker_pause_container,
            commands::docker_resume_container,
            commands::docker_start_existing,
            commands::docker_remove_container,
            commands::docker_update_container,
            commands::get_skill,
            commands::create_custom_skill,
            commands::save_skill_body,
            commands::change_pin,
            commands::github_list_repos,
            commands::github_import_repo,
            commands::run_browser_flow,
            commands::seed_test_container,
            commands::git_status,
            commands::git_commit,
            commands::git_push,
            commands::git_pull,
            commands::git_sync,
            commands::delete_workspace,
            commands::check_app_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MeerkatGuard");
}
