mod accounts;
mod auth;
mod admin_log;
mod commands;
mod game_icon;
mod http_util;
mod importer;
mod instance;
mod minecraft;
mod mod_meta;
mod msa;
mod remote_api;
mod server_automation;
mod server_instance;
mod settings;
mod sleep;
mod state;
mod tunnel;

use state::AppState;
use std::path::PathBuf;
use tauri::Manager;

/// The folder next to the running executable, if it's carrying a
/// `portable.txt` marker - dropped there by the portable release zip (see
/// "Package portable Windows build" in .github/workflows/build.yml). `None`
/// means this is a normal installed build. Also used by the portable
/// self-updater in `commands::updater`.
pub fn portable_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?.to_path_buf();
    exe_dir.join("portable.txt").is_file().then_some(exe_dir)
}

/// Picks where the app stores its data (instances, settings, accounts,
/// backgrounds - everything under `AppState::data_dir`). Portable mode
/// (see `portable_root`) keeps data in a `data` folder next to the exe
/// instead of the normal per-OS app data directory, so moving/copying that
/// folder brings everything with it and leaves nothing on the host machine.
fn resolve_data_dir(app: &tauri::App) -> PathBuf {
    match portable_root() {
        Some(root) => root.join("data"),
        None => app.path().app_data_dir().expect("failed to resolve app data dir"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data_dir = resolve_data_dir(app);
            std::fs::create_dir_all(&data_dir)?;
            app.manage(AppState::new(data_dir));
            tauri::async_runtime::spawn(AppState::watch_for_dead_instances(app.handle().clone()));
            tauri::async_runtime::spawn(remote_api::run_supervisor(app.handle().clone()));
            tauri::async_runtime::spawn(server_automation::run_scheduler(app.handle().clone()));
            tauri::async_runtime::spawn(sleep::run_watcher(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::instances::list_instances,
            commands::instances::reorder_instances,
            commands::instances::create_instance,
            commands::instances::create_server_instance,
            commands::instances::detect_server_instance,
            commands::instances::import_server_folder,
            commands::instances::get_server_properties,
            commands::instances::get_server_info,
            commands::instances::get_public_ip,
            commands::instances::get_server_addresses,
            commands::instances::list_screenshots,
            commands::instances::get_mod_groups,
            commands::instances::set_server_automation,
            commands::instances::set_server_sleep,
            commands::instances::get_admin_log,
            commands::instances::clear_admin_log,
            commands::instances::save_mod_groups,
            commands::instances::get_screenshot_thumbnail,
            commands::instances::read_screenshot,
            commands::instances::copy_screenshot,
            commands::instances::open_screenshot,
            commands::instances::show_screenshot_in_folder,
            commands::instances::delete_screenshot,
            commands::instances::get_screenshots_dir,
            commands::instances::save_server_properties,
            commands::instances::get_ops,
            commands::instances::get_whitelist,
            commands::instances::get_banned_players,
            commands::instances::remove_op_entry,
            commands::instances::remove_whitelist_entry,
            commands::instances::unban_player_entry,
            commands::instances::add_op_entry,
            commands::instances::add_whitelist_entry,
            commands::instances::add_ban_entry,
            commands::instances::delete_instance,
            commands::instances::get_instance,
            commands::instances::list_mods,
            commands::instances::add_mod_file,
            commands::instances::add_mod_path,
            commands::instances::read_dropped_jar,
            commands::instances::delete_mod,
            commands::instances::get_mods_dir,
            commands::instances::open_folder,
            commands::instances::check_mod_updates,
            commands::instances::apply_mod_update,
            commands::instances::search_mods,
            commands::instances::install_mod,
            commands::instances::install_minty_mod,
            commands::instances::list_mod_versions,
            commands::instances::get_mod_info,
            commands::instances::list_resourcepacks,
            commands::instances::delete_resourcepack,
            commands::instances::get_resourcepacks_dir,
            commands::instances::search_resourcepacks,
            commands::instances::install_resourcepack,
            commands::instances::toggle_resourcepack,
            commands::instances::get_resourcepack_info,
            commands::instances::get_resourcepack_project_info,
            commands::instances::check_resourcepack_updates,
            commands::instances::apply_resourcepack_update,
            commands::instances::list_shaderpacks,
            commands::instances::set_active_shaderpack,
            commands::instances::delete_shaderpack,
            commands::instances::get_shaderpacks_dir,
            commands::instances::search_shaderpacks,
            commands::instances::install_shaderpack,
            commands::instances::get_shaderpack_project_info,
            commands::instances::check_shaderpack_updates,
            commands::instances::apply_shaderpack_update,
            commands::instances::list_config_files,
            commands::instances::read_config_file,
            commands::instances::write_config_file,
            commands::instances::delete_config_file,
            commands::instances::get_config_dir,
            commands::instances::list_log_files,
            commands::instances::read_log_file,
            commands::instances::get_logs_dir,
            commands::instances::list_servers,
            commands::instances::save_servers,
            commands::instances::ping_server,
            commands::instances::update_instance_settings,
            commands::instances::upgrade_instance_loader,
            commands::instances::update_fabric_loader_version,
            commands::instances::update_instance_version,
            commands::instances::set_instance_icon,
            commands::instances::remove_instance_icon,
            commands::instances::get_instance_icon,
            commands::instances::get_server_icon,
            commands::instances::export_instance,
            commands::instances::duplicate_instance,
            commands::instances::import_instance,
            commands::import_launcher::suggest_launcher_paths,
            commands::import_launcher::scan_external_launcher,
            commands::import_launcher::import_external_instance,
            commands::instances::get_project_info,
            commands::instances::toggle_mod,
            commands::versions::get_minecraft_versions,
            commands::versions::get_fabric_loader_versions,
            commands::auth::get_settings,
            commands::auth::set_microsoft_client_id,
            commands::auth::set_experimental_server_instances,
            commands::auth::set_experimental_configs_logs_tabs,
            commands::auth::set_remote_admin_enabled,
            commands::auth::set_remote_admin_port,
            commands::auth::set_remote_admin_instance,
            commands::auth::set_remote_admin_full_access,
            commands::auth::set_remote_admin_tunnel_enabled,
            commands::auth::get_tunnel_code,
            commands::auth::get_server_domain,
            commands::auth::set_server_domain,
            commands::auth::set_spacious_instance_view,
            commands::remote_client::remote_connect,
            commands::remote_client::remote_connect_code,
            commands::remote_client::remote_reconnect,
            commands::remote_client::list_remote_servers,
            commands::remote_client::remove_remote_server,
            commands::appearance::set_background_theme,
            commands::appearance::set_theme_opacity,
            commands::appearance::set_text_color,
            commands::appearance::set_text_backdrop_opacity,
            commands::appearance::add_custom_background,
            commands::appearance::rename_custom_background,
            commands::appearance::list_custom_backgrounds,
            commands::appearance::get_custom_background,
            commands::appearance::remove_custom_background,
            commands::auth::get_active_profile,
            commands::auth::sign_out,
            commands::auth::login_offline,
            commands::auth::login_microsoft,
            commands::auth::list_accounts,
            commands::auth::switch_account,
            commands::auth::remove_account,
            commands::auth::get_profile_details,
            commands::auth::upload_skin,
            commands::auth::reset_skin,
            commands::auth::set_cape,
            commands::auth::remove_cape,
            commands::auth::get_player_skin_url,
            commands::auth::lookup_player_uuid,
            commands::launch::launch_instance,
            commands::launch::stop_instance,
            commands::launch::restart_instance,
            commands::launch::cancel_restart,
            commands::launch::kill_instance,
            commands::launch::send_instance_command,
            commands::launch::list_online_players,
            commands::launch::get_server_player_count,
            commands::launch::get_server_tps,
            commands::launch::list_running_instances,
            commands::launch::get_process_stats,
            commands::launch::get_client_activity,
            commands::launch::detect_running_server,
            commands::updater::is_portable,
            commands::updater::check_portable_update,
            commands::updater::install_portable_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
