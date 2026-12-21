use crate::instance::{self, Instance, InstanceKind, ModLoader};
use crate::mod_meta;
use crate::server_instance;
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use std::io::Read;
use tauri::{Emitter, State};

const MAX_ICON_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFile {
    pub file_name: String,
    pub size: u64,
    pub enabled: bool,
    pub is_dependency: bool,
}

fn resolve_instance(state: &AppState, id: &str) -> Result<Instance, String> {
    instance::get_instance(&state.instances_dir(), id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Instance not found".to_string())
}

fn resolve_mods_dir(state: &AppState, id: &str) -> Result<std::path::PathBuf, String> {
    Ok(resolve_instance(state, id)?.mods_dir(&state.instances_dir()))
}

fn resolve_resourcepacks_dir(state: &AppState, id: &str) -> Result<std::path::PathBuf, String> {
    Ok(resolve_instance(state, id)?.resourcepacks_dir(&state.instances_dir()))
}

fn resolve_shaderpacks_dir(state: &AppState, id: &str) -> Result<std::path::PathBuf, String> {
    Ok(resolve_instance(state, id)?.shaderpacks_dir(&state.instances_dir()))
}

fn resolve_config_dir(state: &AppState, id: &str) -> Result<std::path::PathBuf, String> {
    Ok(resolve_instance(state, id)?.game_dir(&state.instances_dir()).join("config"))
}

fn resolve_logs_dir(state: &AppState, id: &str) -> Result<std::path::PathBuf, String> {
    Ok(resolve_instance(state, id)?.game_dir(&state.instances_dir()).join("logs"))
}

/// Joins `file_name` onto `dir` and rejects anything that would escape it
/// (e.g. a `../` component) - the same guard `delete_mod`/`delete_resourcepack`
/// already apply inline, pulled out here since configs/logs need it in more
/// than one place each.
pub(crate) fn safe_child(dir: &std::path::Path, file_name: &str) -> Result<std::path::PathBuf, String> {
    let path = dir.join(file_name);
    if path.parent() != Some(dir) {
        return Err("Invalid file name".to_string());
    }
    Ok(path)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourcePackFile {
    pub file_name: String,
    pub size: u64,
    pub enabled: bool,
}

#[tauri::command]
pub fn list_instances(state: State<AppState>) -> Result<Vec<Instance>, String> {
    instance::list_instances(&state.instances_dir()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reorder_instances(state: State<AppState>, ordered_ids: Vec<String>) -> Result<Vec<Instance>, String> {
    instance::reorder_instances(&state.instances_dir(), &ordered_ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_instance(
    state: State<AppState>,
    name: String,
    version_id: String,
    loader: ModLoader,
    loader_version: Option<String>,
) -> Result<Instance, String> {
    if name.trim().is_empty() {
        return Err("Instance name can't be empty".to_string());
    }
    instance::create_instance(&state.instances_dir(), name, version_id, loader, loader_version, InstanceKind::Client)
        .map_err(|e| e.to_string())
}

/// A dedicated server instance - kept as its own command rather than an
/// extra `kind` param on `create_instance` so the EULA gate stays explicit
/// and localized to server creation, and so the client creation path (used
/// by every existing instance) stays untouched. `eula_accepted` must already
/// be `true` here - `CreateServerDialog` only calls this after the user has
/// checked the EULA box, never the other way around.
#[tauri::command]
pub fn create_server_instance(
    state: State<AppState>,
    name: String,
    version_id: String,
    loader: ModLoader,
    loader_version: Option<String>,
    eula_accepted: bool,
) -> Result<Instance, String> {
    if name.trim().is_empty() {
        return Err("Instance name can't be empty".to_string());
    }
    if !eula_accepted {
        return Err("You must accept the Minecraft EULA to create a server".to_string());
    }
    let mut inst = instance::create_instance(
        &state.instances_dir(),
        name,
        version_id,
        loader,
        loader_version,
        InstanceKind::Server,
    )
    .map_err(|e| e.to_string())?;
    inst.eula_accepted = true;
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerDetection {
    pub version_id: String,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
}

/// Live preview for `ImportServerDialog`: runs the same auto-detection
/// `import_server_folder` itself relies on, so the dialog can show what was
/// found (or why detection failed) before the user commits to importing.
#[tauri::command(async)]
pub fn detect_server_instance(source_path: String) -> Result<ServerDetection, String> {
    let detection =
        server_instance::detect_server(std::path::Path::new(&source_path)).map_err(|e| e.to_string())?;
    Ok(ServerDetection {
        version_id: detection.version_id,
        loader: detection.loader,
        loader_version: detection.loader_version,
    })
}

/// Imports an existing dedicated server folder in place (see
/// `server_instance::import_server_folder`) - version/loader are
/// auto-detected from the folder itself, and nothing is copied, so this
/// finishes near-instantly with no progress to report.
#[tauri::command]
pub async fn import_server_folder(
    state: State<'_, AppState>,
    source_path: String,
    name: String,
    eula_accepted: bool,
) -> Result<Instance, String> {
    if name.trim().is_empty() {
        return Err("Instance name can't be empty".to_string());
    }
    let instances_dir = state.instances_dir();
    tauri::async_runtime::spawn_blocking(move || {
        server_instance::import_server_folder(&instances_dir, std::path::Path::new(&source_path), name, eula_accepted)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_instance(state: State<AppState>, id: String) -> Result<(), String> {
    instance::delete_instance(&state.instances_dir(), &id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_instance(state: State<AppState>, id: String) -> Result<Option<Instance>, String> {
    instance::get_instance(&state.instances_dir(), &id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn list_mods(state: State<AppState>, id: String) -> Result<Vec<ModFile>, String> {
    let dir = resolve_mods_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let meta = mod_meta::load(&dir);

    let mut mods = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let lower = file_name.to_lowercase();
        if !lower.ends_with(".jar") && !lower.ends_with(".jar.disabled") {
            continue;
        }
        let size = entry.metadata().map_err(|e| e.to_string())?.len();
        let is_dependency = meta.get(&file_name).is_some_and(|m| m.is_dependency);
        mods.push(ModFile {
            enabled: !lower.ends_with(".disabled"),
            size,
            file_name,
            is_dependency,
        });
    }
    mods.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(mods)
}

/// Same ceiling the remote API puts on an uploaded jar.
const MAX_DROPPED_MOD_BYTES: usize = 300 * 1024 * 1024;

/// Reverses the frontend's `encodeURIComponent` - IPC headers must be plain
/// ASCII, so the instance id and file name travel percent-encoded.
fn percent_decode(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3).ok_or("Bad header encoding")?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| "Bad header encoding")?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "Bad header encoding".to_string())
}

/// Writes a .jar dragged onto the Mods list into the instance's mods folder.
/// The file bytes come as the raw IPC body (no base64/JSON round-trip for a
/// multi-MB jar); the instance id and file name ride along as headers.
/// Returns the file name it was saved under.
#[tauri::command]
pub async fn add_mod_file(state: State<'_, AppState>, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let header = |name: &str| -> Result<String, String> {
        let raw = request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| format!("Missing {name} header"))?;
        percent_decode(raw)
    };
    let id = header("x-instance-id")?;
    let file_name = header("x-file-name")?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Expected the file contents as raw bytes".to_string());
    };
    if !file_name.to_lowercase().ends_with(".jar") {
        return Err(format!("{file_name} isn't a .jar file"));
    }
    if data.len() > MAX_DROPPED_MOD_BYTES {
        return Err(format!("{file_name} is too large"));
    }
    let dir = resolve_mods_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = safe_child(&dir, &file_name)?;
    // Written to a temp name and renamed in, so a half-written jar never
    // shows up in the list (it refreshes on a 5s timer) or gets loaded.
    let tmp = dir.join(format!(".{file_name}.part"));
    tokio::fs::write(&tmp, data).await.map_err(|e| e.to_string())?;
    if let Err(e) = tokio::fs::rename(&tmp, &dest).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e.to_string());
    }
    Ok(file_name)
}

/// The checks every dropped-file path goes through: a `.jar`, an existing regular file, not over the size cap.
/// Returns its file name and size.
fn check_dropped_jar(path: &std::path::Path) -> Result<(String, u64), String> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "Invalid file".to_string())?;
    if !file_name.to_lowercase().ends_with(".jar") {
        return Err(format!("{file_name} isn't a .jar file"));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("{file_name}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{file_name} isn't a file"));
    }
    if meta.len() > MAX_DROPPED_MOD_BYTES as u64 {
        return Err(format!("{file_name} is too large"));
    }
    Ok((file_name, meta.len()))
}

/// Copies a .jar dropped onto the Mods list into the instance's mods folder, by its path. Linux delivers file
/// drops this way (Tauri's native drop, which knows the real path) - WebKitGTK gives the page neither the file
/// nor its address. Same temp-then-rename as `add_mod_file`. Returns the saved file name.
#[tauri::command]
pub async fn add_mod_path(state: State<'_, AppState>, id: String, path: String) -> Result<String, String> {
    let source = std::path::PathBuf::from(&path);
    let (file_name, _) = check_dropped_jar(&source)?;
    let dir = resolve_mods_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = safe_child(&dir, &file_name)?;
    if source.canonicalize().ok() == dest.canonicalize().ok() {
        // Dragged out of this very mods folder and back in
        return Ok(file_name);
    }
    let tmp = dir.join(format!(".{file_name}.part"));
    tokio::fs::copy(&source, &tmp).await.map_err(|e| e.to_string())?;
    if let Err(e) = tokio::fs::rename(&tmp, &dest).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e.to_string());
    }
    Ok(file_name)
}

/// The bytes of a .jar dropped onto a remote server's Mods list, so the page can upload it - on Linux the drop
/// only gives a path (see `add_mod_path`). Limited to the same checks, so it can't be used to read other files.
#[tauri::command]
pub async fn read_dropped_jar(path: String) -> Result<tauri::ipc::Response, String> {
    let source = std::path::PathBuf::from(&path);
    check_dropped_jar(&source)?;
    let data = tokio::fs::read(&source).await.map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(data))
}

#[tauri::command]
pub fn delete_mod(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let dir = resolve_mods_dir(&state, &id)?;
    let path = dir.join(&file_name);
    if path.parent() != Some(dir.as_path()) {
        return Err("Invalid mod file name".to_string());
    }
    std::fs::remove_file(path).map_err(|e| e.to_string())?;
    mod_meta::remove_entry(&dir, &file_name);
    Ok(())
}

#[tauri::command]
pub fn toggle_mod(
    state: State<AppState>,
    id: String,
    file_name: String,
    enabled: bool,
) -> Result<String, String> {
    let dir = resolve_mods_dir(&state, &id)?;
    let old_path = dir.join(&file_name);
    if old_path.parent() != Some(dir.as_path()) {
        return Err("Invalid mod file name".to_string());
    }

    let currently_enabled = !file_name.to_lowercase().ends_with(".disabled");
    if currently_enabled == enabled {
        return Ok(file_name);
    }

    let new_name = if enabled {
        file_name
            .strip_suffix(".disabled")
            .ok_or_else(|| "Invalid mod file name".to_string())?
            .to_string()
    } else {
        format!("{file_name}.disabled")
    };

    let new_path = dir.join(&new_name);
    std::fs::rename(&old_path, &new_path).map_err(|e| e.to_string())?;
    mod_meta::rename_entry(&dir, &file_name, &new_name);
    Ok(new_name)
}

#[tauri::command]
pub fn update_instance_settings(
    state: State<AppState>,
    id: String,
    name: String,
    memory_mb: u32,
    java_args: Option<String>,
    account_id: Option<String>,
) -> Result<Instance, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Instance name can't be empty".to_string());
    }
    let mut inst = resolve_instance(&state, &id)?;
    inst.name = name;
    inst.memory_mb = memory_mb.clamp(512, 32768);
    inst.java_args = java_args.filter(|s| !s.trim().is_empty());
    inst.account_id = account_id.filter(|s| !s.is_empty());
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

/// One-way: only a Vanilla instance can be upgraded, and only to a loader
/// that's actually launchable (see `do_launch`) - Forge/Quilt are modeled
/// but not wired up yet. No files change hands here; the loader jar/
/// libraries are resolved and downloaded lazily on the instance's next
/// launch, same as a Fabric instance created from scratch.
#[tauri::command]
pub fn upgrade_instance_loader(
    state: State<AppState>,
    id: String,
    loader: ModLoader,
    loader_version: String,
) -> Result<Instance, String> {
    if loader != ModLoader::Fabric {
        return Err(format!("{loader:?} isn't supported yet"));
    }
    let mut inst = resolve_instance(&state, &id)?;
    if inst.loader != ModLoader::Vanilla {
        return Err("This instance already uses a mod loader".to_string());
    }
    inst.loader = loader;
    inst.loader_version = Some(loader_version);
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

/// For an instance already on Fabric - moves it to a different Fabric
/// loader build (a newer one, typically, but nothing here actually
/// enforces that) without touching the Minecraft version, mods, worlds, or
/// config. Same lazy-resolution story as `upgrade_instance_loader`: nothing
/// is downloaded here, the new loader's libraries/profile are simply
/// re-resolved on the instance's next launch.
#[tauri::command]
pub fn update_fabric_loader_version(state: State<AppState>, id: String, loader_version: String) -> Result<Instance, String> {
    let mut inst = resolve_instance(&state, &id)?;
    if inst.loader != ModLoader::Fabric {
        return Err("This instance isn't using Fabric".to_string());
    }
    inst.loader_version = Some(loader_version);
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

/// Moves an instance to a newer Minecraft version without recreating it -
/// mods, worlds, and config are untouched. Libraries and (for Fabric) the
/// loader profile are simply re-resolved against the new version on the
/// instance's next launch, the same lazy resolution a freshly created
/// instance goes through. Restricted to strictly newer versions (by release
/// date) so this can't be used to quietly downgrade an instance, which
/// `do_launch` never expects and isn't tested against.
#[tauri::command]
pub async fn update_instance_version(
    state: State<'_, AppState>,
    id: String,
    version_id: String,
) -> Result<Instance, String> {
    let manifest = crate::minecraft::download::fetch_version_manifest(&state)
        .await
        .map_err(|e| e.to_string())?;
    let target = manifest
        .versions
        .iter()
        .find(|v| v.id == version_id)
        .ok_or_else(|| "Unknown Minecraft version".to_string())?;

    let mut inst = resolve_instance(&state, &id)?;
    if let Some(current) = manifest.versions.iter().find(|v| v.id == inst.version_id) {
        if target.release_time <= current.release_time {
            return Err("Pick a version newer than the instance's current one".to_string());
        }
    }
    inst.version_id = version_id;
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

/// The curated `server.properties` settings surfaced in the UI - see
/// `minecraft::server_properties` for how these are read/written without
/// disturbing the rest of the file.
#[tauri::command(async)]
pub fn get_server_properties(state: State<AppState>, id: String) -> Result<std::collections::HashMap<String, String>, String> {
    let inst = resolve_instance(&state, &id)?;
    if inst.kind != InstanceKind::Server {
        return Err("This isn't a server instance".to_string());
    }
    Ok(crate::minecraft::server_properties::read_properties(&inst.game_dir(&state.instances_dir())))
}

#[tauri::command]
pub fn save_server_properties(
    state: State<AppState>,
    id: String,
    values: std::collections::HashMap<String, String>,
) -> Result<(), String> {
    let inst = resolve_instance(&state, &id)?;
    if inst.kind != InstanceKind::Server {
        return Err("This isn't a server instance".to_string());
    }
    crate::minecraft::server_properties::write_properties(&inst.game_dir(&state.instances_dir()), &values)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn get_ops(state: State<AppState>, id: String) -> Result<Vec<crate::minecraft::server_admin::OpEntry>, String> {
    let inst = resolve_instance(&state, &id)?;
    Ok(crate::minecraft::server_admin::read_ops(&inst.game_dir(&state.instances_dir())))
}

#[tauri::command(async)]
pub fn get_whitelist(state: State<AppState>, id: String) -> Result<Vec<crate::minecraft::server_admin::WhitelistEntry>, String> {
    let inst = resolve_instance(&state, &id)?;
    Ok(crate::minecraft::server_admin::read_whitelist(&inst.game_dir(&state.instances_dir())))
}

#[tauri::command(async)]
pub fn get_banned_players(
    state: State<AppState>,
    id: String,
) -> Result<Vec<crate::minecraft::server_admin::BannedPlayerEntry>, String> {
    let inst = resolve_instance(&state, &id)?;
    Ok(crate::minecraft::server_admin::read_banned_players(&inst.game_dir(&state.instances_dir())))
}

/// Guards the direct-file-edit admin commands below: while the server is
/// actually running, its own in-memory copy of ops/whitelist/bans is
/// authoritative and can silently overwrite a direct file edit the next time
/// anything touches them, so those cases are expected to go through the
/// equivalent console command (`op`/`whitelist add`/`ban`/...) instead -
/// `PlayersPanel` already picks the right path based on whether the server
/// is running.
async fn ensure_not_running(state: &AppState, id: &str) -> Result<(), String> {
    if state.running_instances.lock().await.contains_key(id) {
        return Err("Use the console/online players list for this while the server is running".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn remove_op_entry(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    ensure_not_running(&state, &id).await?;
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::server_admin::remove_op(&inst.game_dir(&state.instances_dir()), &name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_whitelist_entry(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    ensure_not_running(&state, &id).await?;
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::server_admin::remove_whitelist(&inst.game_dir(&state.instances_dir()), &name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unban_player_entry(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    ensure_not_running(&state, &id).await?;
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::server_admin::unban_player(&inst.game_dir(&state.instances_dir()), &name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_op_entry(state: State<'_, AppState>, id: String, username: String) -> Result<(), String> {
    ensure_not_running(&state, &id).await?;
    let inst = resolve_instance(&state, &id)?;
    let (uuid, name) = crate::minecraft::server_admin::lookup_uuid(&state.http, &username)
        .await
        .map_err(|e| e.to_string())?;
    crate::minecraft::server_admin::add_op(&inst.game_dir(&state.instances_dir()), uuid, name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_whitelist_entry(state: State<'_, AppState>, id: String, username: String) -> Result<(), String> {
    ensure_not_running(&state, &id).await?;
    let inst = resolve_instance(&state, &id)?;
    let (uuid, name) = crate::minecraft::server_admin::lookup_uuid(&state.http, &username)
        .await
        .map_err(|e| e.to_string())?;
    crate::minecraft::server_admin::add_whitelist(&inst.game_dir(&state.instances_dir()), uuid, name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_ban_entry(
    state: State<'_, AppState>,
    id: String,
    username: String,
    reason: String,
) -> Result<(), String> {
    ensure_not_running(&state, &id).await?;
    let inst = resolve_instance(&state, &id)?;
    let (uuid, name) = crate::minecraft::server_admin::lookup_uuid(&state.http, &username)
        .await
        .map_err(|e| e.to_string())?;
    crate::minecraft::server_admin::add_ban(&inst.game_dir(&state.instances_dir()), uuid, name, reason)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_instance_icon(state: State<AppState>, id: String, data_base64: String) -> Result<Instance, String> {
    let data = STANDARD.decode(data_base64.as_bytes()).map_err(|e| e.to_string())?;
    if data.len() > MAX_ICON_BYTES {
        return Err("Image is too large (max 5MB)".to_string());
    }
    if instance::sniff_image_mime(&data).is_none() {
        return Err("Unrecognized image format - use PNG, JPEG, GIF, or WebP".to_string());
    }

    let mut inst = resolve_instance(&state, &id)?;
    std::fs::write(inst.icon_path(&state.instances_dir()), &data).map_err(|e| e.to_string())?;
    inst.has_icon = true;
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

#[tauri::command]
pub fn remove_instance_icon(state: State<AppState>, id: String) -> Result<Instance, String> {
    let mut inst = resolve_instance(&state, &id)?;
    let _ = std::fs::remove_file(inst.icon_path(&state.instances_dir()));
    inst.has_icon = false;
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

#[tauri::command(async)]
pub fn get_instance_icon(state: State<AppState>, id: String) -> Result<Option<String>, String> {
    let inst = resolve_instance(&state, &id)?;
    let Ok(data) = std::fs::read(inst.icon_path(&state.instances_dir())) else {
        return Ok(None);
    };
    let Some(mime) = instance::sniff_image_mime(&data) else {
        return Ok(None);
    };
    Ok(Some(format!("data:{mime};base64,{}", STANDARD.encode(&data))))
}

/// A dedicated server's own `server-icon.png` (the same 64x64 favicon a
/// vanilla client shows for it in the multiplayer list) - used as the
/// instance's icon in the sidebar when the user hasn't set a custom one, so
/// a server instance shows the icon it was actually configured with instead
/// of a generic letter avatar.
#[tauri::command(async)]
pub fn get_server_icon(state: State<AppState>, id: String) -> Result<Option<String>, String> {
    let inst = resolve_instance(&state, &id)?;
    let Ok(data) = std::fs::read(inst.game_dir(&state.instances_dir()).join("server-icon.png")) else {
        return Ok(None);
    };
    let Some(mime) = instance::sniff_image_mime(&data) else {
        return Ok(None);
    };
    Ok(Some(format!("data:{mime};base64,{}", STANDARD.encode(&data))))
}

/// A large instance's worlds/mods can take a while to zip/unzip - `async`
/// plus `spawn_blocking` keeps that file I/O off the main thread, so the
/// window stays responsive instead of the OS reporting Mint as "not
/// responding" mid-export/import.
#[tauri::command]
pub async fn export_instance(state: State<'_, AppState>, id: String, dest_path: String) -> Result<(), String> {
    let instances_dir = state.instances_dir();
    tauri::async_runtime::spawn_blocking(move || {
        instance::export_instance(&instances_dir, &id, std::path::Path::new(&dest_path))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Refused while the source is running: copying a world (or a server's
/// files) that's being written to can capture a half-saved, corrupt state.
#[tauri::command]
pub async fn duplicate_instance(state: State<'_, AppState>, id: String) -> Result<Instance, String> {
    if state.running_instances.lock().await.contains_key(&id) {
        return Err("Stop this instance before duplicating it".to_string());
    }
    let instances_dir = state.instances_dir();
    tauri::async_runtime::spawn_blocking(move || instance::duplicate_instance(&instances_dir, &id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_instance(state: State<'_, AppState>, source_path: String) -> Result<Instance, String> {
    let instances_dir = state.instances_dir();
    tauri::async_runtime::spawn_blocking(move || {
        instance::import_instance(&instances_dir, std::path::Path::new(&source_path))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ping_server(address: String) -> Result<crate::minecraft::server_ping::ServerStatus, String> {
    crate::minecraft::server_ping::ping(&address).await.map_err(|e| e.to_string())
}

/// Reads the server list live from the instance's own `servers.dat`, the
/// same file Minecraft itself reads/writes - so a server added in-game shows
/// up here too, not just ones added through Mint.
#[tauri::command]
pub fn list_servers(state: State<AppState>, id: String) -> Result<Vec<crate::instance::ServerEntry>, String> {
    let inst = resolve_instance(&state, &id)?;
    Ok(crate::minecraft::servers_dat::read_servers(&inst.game_dir(&state.instances_dir())))
}

#[tauri::command]
pub fn save_servers(
    state: State<AppState>,
    id: String,
    servers: Vec<crate::instance::ServerEntry>,
) -> Result<Vec<crate::instance::ServerEntry>, String> {
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::servers_dat::write_servers(&inst.game_dir(&state.instances_dir()), &servers)
        .map_err(|e| e.to_string())?;
    Ok(servers)
}

#[tauri::command]
pub fn get_mods_dir(state: State<AppState>, id: String) -> Result<String, String> {
    let dir = resolve_mods_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

/// Reveals `path` in the OS file manager. A hand-rolled command rather than
/// `tauri-plugin-opener`'s `openPath` - that plugin gates every call through
/// an ACL path-scope the frontend has no reliable way to pre-authorize for a
/// folder the user only picks at runtime (an imported instance's linked
/// folder can be anywhere on disk, not just under Mint's own app-data dir),
/// so it kept rejecting perfectly valid folders. This command is one of
/// Mint's own `#[tauri::command]`s, which - like every other filesystem
/// command here - the frontend can already call freely without a separate
/// permission grant.
#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    let path = std::path::PathBuf::from(path);
    if !path.is_dir() {
        return Err("That folder doesn't exist".to_string());
    }
    #[cfg(target_os = "linux")]
    let mut cmd = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = std::process::Command::new("explorer");

    cmd.arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Emits `mod-update-checked` as each mod's check finishes (see
/// `modrinth::check_updates_matching`'s `on_result`) so `ModsPanel` can show
/// results appearing one by one instead of a long wait followed by all of
/// them at once - still returns the complete list too, both as the return
/// value every caller already expects and as a safety net for a listener
/// that missed an event (e.g. one set up slightly after this started).
#[tauri::command]
pub async fn check_mod_updates(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<crate::minecraft::modrinth::ModUpdateInfo>, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.mods_dir(&state.instances_dir());
    crate::minecraft::modrinth::check_updates(
        &state.http,
        &dir,
        &inst.version_id,
        inst.loader.modrinth_loader(),
        |info| {
            let _ = app.emit("mod-update-checked", serde_json::json!({ "instanceId": id, "info": info }));
        },
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_mod_update(
    state: State<'_, AppState>,
    id: String,
    old_file_name: String,
    download_url: String,
) -> Result<(), String> {
    let dir = resolve_mods_dir(&state, &id)?;
    crate::minecraft::modrinth::apply_update(&state.http, &dir, &old_file_name, &download_url)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_mods(
    state: State<'_, AppState>,
    id: String,
    query: String,
    offset: u32,
) -> Result<crate::minecraft::modrinth::ModSearchPage, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.mods_dir(&state.instances_dir());
    crate::minecraft::modrinth::search_mods(
        &state.http,
        &query,
        &inst.version_id,
        inst.loader.modrinth_loader(),
        offset,
        &dir,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_mod_info(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> Result<crate::minecraft::modrinth::ModDetails, String> {
    let dir = resolve_mods_dir(&state, &id)?;
    crate::minecraft::modrinth::fetch_mod_details(&state.http, &dir, &file_name)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_project_info(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
) -> Result<crate::minecraft::modrinth::ModProjectDetails, String> {
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::modrinth::fetch_project_details(
        &state.http,
        &project_id,
        &inst.version_id,
        inst.loader.modrinth_loader(),
        "mod",
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_resourcepack_project_info(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
) -> Result<crate::minecraft::modrinth::ModProjectDetails, String> {
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::modrinth::fetch_project_details(&state.http, &project_id, &inst.version_id, None, "resourcepack")
        .await
        .map_err(|e| e.to_string())
}

// `async` so the folder-pack size walk below runs off the main thread - it
// recurses through every unzipped pack, and this runs on every window focus.
#[tauri::command(async)]
pub fn list_resourcepacks(state: State<AppState>, id: String) -> Result<Vec<ResourcePackFile>, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.resourcepacks_dir(&state.instances_dir());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let enabled_set = crate::minecraft::resourcepacks::enabled_resourcepacks(&inst.game_dir(&state.instances_dir()));

    let mut packs = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let file_name = entry.file_name().to_string_lossy().into_owned();

        // A resource pack is either a `.zip` (the only form Modrinth
        // distributes, and what Mint's own installer writes) or a plain
        // unzipped folder - both are equally valid to Minecraft itself, and
        // folder packs are common enough (e.g. carried over by the launcher
        // importer) that skipping them would silently hide real packs.
        let size = if file_type.is_dir() {
            crate::minecraft::resourcepacks::dir_size(&entry.path())
        } else if file_type.is_file() && file_name.to_lowercase().ends_with(".zip") {
            entry.metadata().map_err(|e| e.to_string())?.len()
        } else {
            continue;
        };
        let enabled = enabled_set.contains(&file_name);
        packs.push(ResourcePackFile { file_name, size, enabled });
    }
    packs.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(packs)
}

#[tauri::command]
pub fn toggle_resourcepack(state: State<AppState>, id: String, file_name: String, enabled: bool) -> Result<(), String> {
    let inst = resolve_instance(&state, &id)?;
    let game_dir = inst.game_dir(&state.instances_dir());
    crate::minecraft::resourcepacks::set_resourcepack_enabled(&game_dir, &file_name, enabled)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_resourcepack_info(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> Result<crate::minecraft::modrinth::ResourcePackDetails, String> {
    let dir = resolve_resourcepacks_dir(&state, &id)?;
    crate::minecraft::modrinth::fetch_resourcepack_details(&state.http, &dir, &file_name)
        .await
        .map_err(|e| e.to_string())
}

/// See `check_mod_updates` - same "emit as each one finishes, still return
/// the full list too" shape, on its own event name.
#[tauri::command]
pub async fn check_resourcepack_updates(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<crate::minecraft::modrinth::ModUpdateInfo>, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.resourcepacks_dir(&state.instances_dir());
    crate::minecraft::modrinth::check_resourcepack_updates(&state.http, &dir, &inst.version_id, |info| {
        let _ = app.emit("resourcepack-update-checked", serde_json::json!({ "instanceId": id, "info": info }));
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_resourcepack_update(
    state: State<'_, AppState>,
    id: String,
    old_file_name: String,
    download_url: String,
) -> Result<(), String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.resourcepacks_dir(&state.instances_dir());
    let game_dir = inst.game_dir(&state.instances_dir());
    let was_enabled = crate::minecraft::resourcepacks::enabled_resourcepacks(&game_dir).contains(&old_file_name);
    let new_file_name = crate::minecraft::modrinth::apply_update(&state.http, &dir, &old_file_name, &download_url)
        .await
        .map_err(|e| e.to_string())?;
    // options.txt lists packs by file name, and the update's name differs.
    if was_enabled && new_file_name != old_file_name {
        let _ = crate::minecraft::resourcepacks::set_resourcepack_enabled(&game_dir, &old_file_name, false);
        let _ = crate::minecraft::resourcepacks::set_resourcepack_enabled(&game_dir, &new_file_name, true);
    }
    Ok(())
}

#[tauri::command]
pub fn delete_resourcepack(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let dir = resolve_resourcepacks_dir(&state, &id)?;
    let path = dir.join(&file_name);
    if path.parent() != Some(dir.as_path()) {
        return Err("Invalid resource pack file name".to_string());
    }
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn get_resourcepacks_dir(state: State<AppState>, id: String) -> Result<String, String> {
    let dir = resolve_resourcepacks_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn search_resourcepacks(
    state: State<'_, AppState>,
    id: String,
    query: String,
    offset: u32,
) -> Result<crate::minecraft::modrinth::ModSearchPage, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.resourcepacks_dir(&state.instances_dir());
    crate::minecraft::modrinth::search_resourcepacks(&state.http, &query, &inst.version_id, offset, &dir)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_resourcepack(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
) -> Result<crate::minecraft::modrinth::InstalledModInfo, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.resourcepacks_dir(&state.instances_dir());
    let game_dir = inst.game_dir(&state.instances_dir());
    crate::minecraft::modrinth::install_resourcepack(&state.http, &dir, &game_dir, &inst.version_id, &project_id)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderPackList {
    /// `enabled` marks the one active pack (Iris runs one at a time).
    pub packs: Vec<ResourcePackFile>,
    /// Iris (the shader mod) runs on Fabric and Quilt only.
    pub loader_supported: bool,
    pub iris_installed: bool,
}

// `async` for the same folder-size walk as `list_resourcepacks`.
#[tauri::command(async)]
pub fn list_shaderpacks(state: State<AppState>, id: String) -> Result<ShaderPackList, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.shaderpacks_dir(&state.instances_dir());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let active = crate::minecraft::shaderpacks::active_shaderpack(&inst.game_dir(&state.instances_dir()));

    let mut packs = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        // Zips, or unzipped pack folders - Iris loads both.
        let size = if file_type.is_dir() {
            crate::minecraft::resourcepacks::dir_size(&entry.path())
        } else if file_type.is_file() && file_name.to_lowercase().ends_with(".zip") {
            entry.metadata().map_err(|e| e.to_string())?.len()
        } else {
            continue;
        };
        let enabled = active.as_deref() == Some(file_name.as_str());
        packs.push(ResourcePackFile { file_name, size, enabled });
    }
    packs.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(ShaderPackList {
        packs,
        loader_supported: matches!(inst.loader, ModLoader::Fabric | ModLoader::Quilt),
        iris_installed: crate::minecraft::shaderpacks::iris_installed(&inst.mods_dir(&state.instances_dir())),
    })
}

/// Makes `file_name` the active shader pack; `None` turns shaders off.
#[tauri::command]
pub fn set_active_shaderpack(state: State<AppState>, id: String, file_name: Option<String>) -> Result<(), String> {
    let inst = resolve_instance(&state, &id)?;
    if let Some(name) = &file_name {
        safe_child(&inst.shaderpacks_dir(&state.instances_dir()), name)?;
    }
    crate::minecraft::shaderpacks::set_active_shaderpack(&inst.game_dir(&state.instances_dir()), file_name.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_shaderpack(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let path = safe_child(&resolve_shaderpacks_dir(&state, &id)?, &file_name)?;
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn get_shaderpacks_dir(state: State<AppState>, id: String) -> Result<String, String> {
    let dir = resolve_shaderpacks_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn search_shaderpacks(
    state: State<'_, AppState>,
    id: String,
    query: String,
    offset: u32,
) -> Result<crate::minecraft::modrinth::ModSearchPage, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.shaderpacks_dir(&state.instances_dir());
    crate::minecraft::modrinth::search_shaderpacks(&state.http, &query, &inst.version_id, offset, &dir)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_shaderpack(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
) -> Result<crate::minecraft::modrinth::InstalledModInfo, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.shaderpacks_dir(&state.instances_dir());
    let game_dir = inst.game_dir(&state.instances_dir());
    crate::minecraft::modrinth::install_shaderpack(&state.http, &dir, &game_dir, &inst.version_id, &project_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_shaderpack_project_info(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
) -> Result<crate::minecraft::modrinth::ModProjectDetails, String> {
    let inst = resolve_instance(&state, &id)?;
    crate::minecraft::modrinth::fetch_project_details(&state.http, &project_id, &inst.version_id, Some("iris"), "shader")
        .await
        .map_err(|e| e.to_string())
}

/// See `check_resourcepack_updates`.
#[tauri::command]
pub async fn check_shaderpack_updates(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<crate::minecraft::modrinth::ModUpdateInfo>, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.shaderpacks_dir(&state.instances_dir());
    crate::minecraft::modrinth::check_shaderpack_updates(&state.http, &dir, &inst.version_id, |info| {
        let _ = app.emit("shaderpack-update-checked", serde_json::json!({ "instanceId": id, "info": info }));
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_shaderpack_update(
    state: State<'_, AppState>,
    id: String,
    old_file_name: String,
    download_url: String,
) -> Result<(), String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.shaderpacks_dir(&state.instances_dir());
    let game_dir = inst.game_dir(&state.instances_dir());
    let was_active =
        crate::minecraft::shaderpacks::active_shaderpack(&game_dir).as_deref() == Some(old_file_name.as_str());
    let new_file_name = crate::minecraft::modrinth::apply_update(&state.http, &dir, &old_file_name, &download_url)
        .await
        .map_err(|e| e.to_string())?;
    // Iris names the active pack by file name, and the update's name differs.
    if was_active {
        let _ = crate::minecraft::shaderpacks::set_active_shaderpack(&game_dir, Some(&new_file_name));
    }
    Ok(())
}

/// `version_id`: a specific version to install (or switch to) instead of the latest compatible one.
/// Optional, so callers that only pass a project keep working.
#[tauri::command]
pub async fn install_mod(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
    version_id: Option<String>,
) -> Result<crate::minecraft::modrinth::InstallSummary, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.mods_dir(&state.instances_dir());
    crate::minecraft::modrinth::install_mod(
        &state.http,
        &dir,
        &inst.version_id,
        inst.loader.modrinth_loader(),
        &project_id,
        version_id.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

/// One of our own mods from its GitHub releases ("minty": the Minty client, "mintless": the Mintless pack mod), into
/// this instance's mods folder, replacing any older copy. Only these two fixed downloads: the frontend can't pass a URL.
#[tauri::command]
pub async fn install_minty_mod(state: State<'_, AppState>, id: String, which: String) -> Result<String, String> {
    let (url, file, prefix, title) = match which.as_str() {
        "minty" => ("https://github.com/mintymcflir/Minty-client/releases/latest/download/minty-client-public.jar", "minty-client-public.jar", "minty-client", "Minty Client"),
        "mintless" => ("https://github.com/mintymcflir/Mintless-releases/releases/latest/download/mintless.jar", "mintless.jar", "mintless", "Mintless"),
        _ => return Err("Unknown download".into()),
    };
    let inst = resolve_instance(&state, &id)?;
    if inst.loader != crate::instance::ModLoader::Fabric {
        return Err(format!("{title} needs a Fabric instance."));
    }
    let dir = inst.mods_dir(&state.instances_dir());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let resp = state.http.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() < 4 || &bytes[..2] != b"PK" {
        return Err("The download wasn't a mod jar.".into());
    }
    let tmp = dir.join(format!(".{file}.part"));
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with(prefix) && (name.ends_with(".jar") || name.ends_with(".jar.disabled")) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    std::fs::rename(&tmp, dir.join(file)).map_err(|e| e.to_string())?;
    let mut msg = format!("Installed {title}");
    if which == "minty" {
        // Minty needs Fabric API (Mintless carries its own)
        let _ = crate::minecraft::modrinth::install_mod(&state.http, &dir, &inst.version_id, inst.loader.modrinth_loader(), "fabric-api", None).await;
        msg.push_str(" (and Fabric API)");
    }
    if inst.version_id != "26.3" {
        msg.push_str(&format!(". Note: it's made for Minecraft 26.3, this instance is {}", inst.version_id));
    }
    Ok(msg)
}

/// A mod's versions for this instance's loader, newest first - just the ones for its Minecraft version
/// unless `all_game_versions`.
#[tauri::command]
pub async fn list_mod_versions(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
    all_game_versions: bool,
) -> Result<Vec<crate::minecraft::modrinth::ModVersionInfo>, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.mods_dir(&state.instances_dir());
    crate::minecraft::modrinth::list_project_versions(
        &state.http,
        &project_id,
        &inst.version_id,
        inst.loader.modrinth_loader(),
        all_game_versions,
        &dir,
    )
    .await
    .map_err(|e| e.to_string())
}

const MAX_TEXT_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LOG_TEXT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigEntry {
    pub file_name: String,
    pub size: u64,
    pub is_dir: bool,
}

/// Top-level entries only (mirrors `list_mods`/`list_resourcepacks`, not a
/// recursive tree view) - most mod configs sit directly in `config/`, and a
/// per-mod subfolder still shows up (with its total size), just not
/// browsable into yet.
#[tauri::command(async)]
pub fn list_config_files(state: State<AppState>, id: String) -> Result<Vec<ConfigEntry>, String> {
    let dir = resolve_config_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let (size, is_dir) = if file_type.is_dir() {
            (crate::minecraft::resourcepacks::dir_size(&entry.path()), true)
        } else {
            (entry.metadata().map_err(|e| e.to_string())?.len(), false)
        };
        entries.push(ConfigEntry { file_name, size, is_dir });
    }
    entries.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(entries)
}

#[tauri::command(async)]
pub fn read_config_file(state: State<AppState>, id: String, file_name: String) -> Result<String, String> {
    let dir = resolve_config_dir(&state, &id)?;
    let path = safe_child(&dir, &file_name)?;
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_TEXT_FILE_BYTES {
        return Err("This file is too large to edit here - open it in a text editor instead".to_string());
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|_| "This file isn't plain text".to_string())
}

#[tauri::command(async)]
pub fn write_config_file(
    state: State<AppState>,
    id: String,
    file_name: String,
    content: String,
) -> Result<(), String> {
    let dir = resolve_config_dir(&state, &id)?;
    let path = safe_child(&dir, &file_name)?;
    std::fs::write(path, content).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_config_file(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let dir = resolve_config_dir(&state, &id)?;
    let path = safe_child(&dir, &file_name)?;
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn get_config_dir(state: State<AppState>, id: String) -> Result<String, String> {
    let dir = resolve_config_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub file_name: String,
    pub size: u64,
    pub modified_at: Option<String>,
}

#[tauri::command(async)]
pub fn list_log_files(state: State<AppState>, id: String) -> Result<Vec<LogEntry>, String> {
    let dir = resolve_logs_dir(&state, &id)?;
    let mut entries = Vec::new();
    if dir.is_dir() {
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let lower = file_name.to_lowercase();
            if !lower.ends_with(".log") && !lower.ends_with(".log.gz") {
                continue;
            }
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            let modified_at = meta.modified().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
            entries.push(LogEntry { file_name, size: meta.len(), modified_at });
        }
    }
    entries.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    Ok(entries)
}

/// Transparently decompresses a rotated `.log.gz` - Minecraft compresses
/// every log but the current session's `latest.log` once it rotates out.
///
/// `async` + `spawn_blocking` rather than a plain sync command: those run on
/// the main thread, and this is polled every couple of seconds (see the
/// console/chat fallback for a server Mint doesn't hold the console of) - and
/// a plain `latest.log` used to be read *whole* (then decoded and copied
/// again) just to show its last few MB, so on a server that's been up for
/// days every poll froze the window. A live `latest.log` now only reads its
/// tail; a rotated `.gz` still has to be decompressed in full to find its end.
#[tauri::command]
pub async fn read_log_file(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
    max_bytes: Option<usize>,
) -> Result<String, String> {
    let dir = resolve_logs_dir(&state, &id)?;
    let path = safe_child(&dir, &file_name)?;
    let is_gz = file_name.to_lowercase().ends_with(".gz");
    // The console/chat tails poll this every couple of seconds and only show the last
    // few thousand lines, so they ask for a small tail; the log viewer gets the full cap.
    let limit = max_bytes.unwrap_or(MAX_LOG_TEXT_BYTES).clamp(16 * 1024, MAX_LOG_TEXT_BYTES);
    tauri::async_runtime::spawn_blocking(move || read_log_text(&path, is_gz, limit))
        .await
        .map_err(|e| e.to_string())?
}

fn read_log_text(path: &std::path::Path, is_gz: bool, limit: usize) -> Result<String, String> {
    use std::io::{Seek, SeekFrom};
    let (bytes, truncated) = if is_gz {
        let raw = std::fs::read(path).map_err(|e| e.to_string())?;
        let mut decoder = flate2::read::GzDecoder::new(std::io::Cursor::new(raw));
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).map_err(|e| e.to_string())?;
        let truncated = out.len() > limit;
        if truncated {
            out.drain(..out.len() - limit);
        }
        (out, truncated)
    } else {
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        let start = len.saturating_sub(limit as u64);
        file.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity((len - start) as usize);
        file.read_to_end(&mut out).map_err(|e| e.to_string())?;
        (out, start > 0)
    };
    let text = String::from_utf8_lossy(&bytes);
    if truncated {
        // The cut usually lands mid-line (or mid-character) - drop that
        // partial first line rather than showing a mangled fragment.
        let tail = text.split_once('\n').map_or(text.as_ref(), |(_, rest)| rest);
        if limit >= 1024 * 1024 {
            Ok(format!("(showing only the last {}MB of this log)\n…\n{tail}", limit / (1024 * 1024)))
        } else {
            Ok(format!("…\n{tail}"))
        }
    } else {
        Ok(text.into_owned())
    }
}

#[tauri::command]
pub fn get_logs_dir(state: State<AppState>, id: String) -> Result<String, String> {
    let dir = resolve_logs_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopPlayer {
    pub name: String,
    pub playtime_seconds: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub local_ip: Option<String>,
    pub port: u16,
    pub level_name: String,
    /// From server.properties (so it shows while stopped too), `§` codes
    /// already turned into styled runs.
    pub motd: Vec<crate::minecraft::server_ping::TextRun>,
    /// Unix seconds the server process started, while it's running.
    pub started_at: Option<u64>,
    /// When this instance was created in (or imported into) Mint.
    pub added_to_mint: String,
    /// Last time Mint started it.
    pub last_started: Option<String>,
    /// When the world folder was created on disk - the closest thing to a
    /// "server created" date, since it predates Mint for an imported server.
    /// `None` where the filesystem doesn't record creation times.
    pub world_created: Option<String>,
    /// Total time the server has had this world running, from the world's
    /// own tick counter - includes time from before Mint managed it.
    pub world_run_seconds: Option<u64>,
    /// Players who have ever joined - one stats file per player in the world.
    pub total_players_joined: usize,
    pub total_playtime_seconds: u64,
    pub top_players: Vec<TopPlayer>,
    pub world_size_bytes: u64,
    pub mod_count: usize,
    pub op_count: usize,
    pub whitelist_count: usize,
    pub ban_count: usize,
}

/// The LAN address other machines on the network would use. Connecting a UDP
/// socket only asks the OS which interface it would route through - nothing
/// is sent.
fn local_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

fn dir_size(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// `Data.Time` from level.dat: ticks the world has ever run (it only
/// advances while the server is up, and survives restarts). Rather than a
/// full NBT parser, this finds the one Long tag named exactly "Time" - the
/// 2-byte length prefix makes the name match exact, so `DayTime` etc. don't
/// collide.
fn world_ticks(world: &std::path::Path) -> Option<u64> {
    let file = std::fs::File::open(world.join("level.dat")).ok()?;
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(file).take(16 * 1024 * 1024).read_to_end(&mut data).ok()?;
    const TAG: &[u8] = b"\x04\x00\x04Time";
    let at = data.windows(TAG.len()).position(|w| w == TAG)? + TAG.len();
    let value = i64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?);
    u64::try_from(value).ok()
}

pub(crate) fn collect_server_info(inst: &Instance, instances_dir: &std::path::Path) -> ServerInfo {
    let game_dir = inst.game_dir(instances_dir);
    let props = crate::minecraft::server_properties::read_properties(&game_dir);
    let level_name = props.get("level-name").cloned().unwrap_or_else(|| "world".to_string());
    let port = props.get("server-port").and_then(|p| p.parse().ok()).unwrap_or(25565);
    let world = game_dir.join(&level_name);

    let names: std::collections::HashMap<String, String> =
        std::fs::read_to_string(game_dir.join("usercache.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|v| Some((v.get("uuid")?.as_str()?.to_lowercase(), v.get("name")?.as_str()?.to_string())))
            .collect();

    let mut players: Vec<TopPlayer> = Vec::new();
    let mut total_players_joined = 0;
    if let Ok(entries) = std::fs::read_dir(world.join("stats")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            total_players_joined += 1;
            let uuid = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            let ticks = std::fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|v| {
                    let custom = v.get("stats")?.get("minecraft:custom")?;
                    // Renamed from play_one_minute in 1.21.2.
                    custom.get("minecraft:play_time").or_else(|| custom.get("minecraft:play_one_minute"))?.as_u64()
                })
                .unwrap_or(0);
            players.push(TopPlayer {
                name: names.get(&uuid).cloned().unwrap_or(uuid),
                playtime_seconds: ticks / 20,
            });
        }
    }
    let total_playtime_seconds = players.iter().map(|p| p.playtime_seconds).sum();
    players.sort_by(|a, b| b.playtime_seconds.cmp(&a.playtime_seconds));
    players.truncate(5);

    let motd = crate::minecraft::server_ping::parse_legacy_motd(&crate::minecraft::server_properties::unescape_value(
        props.get("motd").map(String::as_str).unwrap_or("A Minecraft Server"),
    ));

    ServerInfo {
        local_ip: local_ip(),
        port,
        level_name,
        motd,
        started_at: None,
        added_to_mint: inst.created_at.clone(),
        last_started: inst.last_played.clone(),
        world_run_seconds: world_ticks(&world).map(|t| t / 20),
        world_created: std::fs::metadata(&world)
            .and_then(|m| m.created())
            .ok()
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()),
        total_players_joined,
        total_playtime_seconds,
        top_players: players,
        world_size_bytes: dir_size(&world),
        mod_count: std::fs::read_dir(inst.mods_dir(instances_dir))
            .map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".jar")).count())
            .unwrap_or(0),
        op_count: crate::minecraft::server_admin::read_ops(&game_dir).len(),
        whitelist_count: crate::minecraft::server_admin::read_whitelist(&game_dir).len(),
        ban_count: crate::minecraft::server_admin::read_banned_players(&game_dir).len(),
    }
}

#[tauri::command]
pub async fn get_server_info(state: State<'_, AppState>, id: String) -> Result<ServerInfo, String> {
    let inst = resolve_instance(&state, &id)?;
    if inst.kind != InstanceKind::Server {
        return Err("This isn't a server instance".to_string());
    }
    let instances_dir = state.instances_dir();
    let mut info = tauri::async_runtime::spawn_blocking(move || collect_server_info(&inst, &instances_dir))
        .await
        .map_err(|e| e.to_string())?;
    info.started_at = crate::commands::launch::instance_start_time(&state, &id).await;
    Ok(info)
}

/// The machine's internet-facing address, as an outside service sees it.
pub(crate) async fn lookup_public_ip(http: &reqwest::Client) -> Result<String, String> {
    // Cached for a while - remote admins' headers poll for this.
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, String)>> = std::sync::Mutex::new(None);
    if let Some((at, ip)) = CACHE.lock().ok().and_then(|c| c.clone()) {
        if at.elapsed() < std::time::Duration::from_secs(600) {
            return Ok(ip);
        }
    }
    let ip = fetch_public_ip(http).await?;
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((std::time::Instant::now(), ip.clone()));
    }
    Ok(ip)
}

async fn fetch_public_ip(http: &reqwest::Client) -> Result<String, String> {
    let text = http
        .get("https://api.ipify.org")
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
        .map_err(|_| "Couldn't look up the public IP".to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let ip = text.trim().to_string();
    if ip.parse::<std::net::IpAddr>().is_err() {
        return Err("Couldn't look up the public IP".to_string());
    }
    Ok(ip)
}

#[tauri::command]
pub async fn get_public_ip(state: State<'_, AppState>) -> Result<String, String> {
    lookup_public_ip(&state.http).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerAddresses {
    pub local_ip: Option<String>,
    pub port: u16,
    pub domain: Option<String>,
}

/// Just the connect details for the instance header - cheap, unlike
/// `get_server_info` (which walks the world folder).
#[tauri::command]
pub async fn get_server_addresses(state: State<'_, AppState>, id: String) -> Result<ServerAddresses, String> {
    let inst = resolve_instance(&state, &id)?;
    let props = crate::minecraft::server_properties::read_properties(&inst.game_dir(&state.instances_dir()));
    let port = props.get("server-port").and_then(|p| p.parse().ok()).unwrap_or(25565);
    let domain = state.settings.lock().await.server_domains.get(&id).cloned();
    Ok(ServerAddresses { local_ip: local_ip(), port, domain })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotFile {
    pub file_name: String,
    pub size: u64,
    pub modified_at: Option<String>,
}

/// A client instance's `screenshots` folder, newest first. The images
/// themselves come through `get_screenshot_thumbnail`/`read_screenshot`.
#[tauri::command]
pub async fn list_screenshots(state: State<'_, AppState>, id: String) -> Result<Vec<ScreenshotFile>, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.game_dir(&state.instances_dir()).join("screenshots");
    let files = tauri::async_runtime::spawn_blocking({
        let dir = dir.clone();
        move || -> Vec<ScreenshotFile> {
            let Ok(entries) = std::fs::read_dir(&dir) else { return Vec::new() };
            let mut files: Vec<ScreenshotFile> = entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let lower = name.to_lowercase();
                    if !(lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
                        return None;
                    }
                    let meta = e.metadata().ok().filter(|m| m.is_file())?;
                    Some(ScreenshotFile {
                        file_name: name,
                        size: meta.len(),
                        modified_at: meta.modified().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()),
                    })
                })
                .collect();
            files.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
            files
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(files)
}

const THUMB_WIDTH: u32 = 320;

fn image_mime(file_name: &str) -> &'static str {
    if file_name.to_lowercase().ends_with(".png") { "image/png" } else { "image/jpeg" }
}

/// Box-filter downscale of a PNG to `THUMB_WIDTH` wide, re-encoded as PNG.
fn make_png_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let channels = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return None,
    };
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 {
        return None;
    }
    let tw = THUMB_WIDTH.min(w);
    let th = ((h as u64 * tw as u64) / w as u64).max(1) as u32;
    let mut out = Vec::with_capacity((tw * th * 3) as usize);
    for ty in 0..th {
        let y0 = ty * h / th;
        let y1 = ((ty + 1) * h / th).max(y0 + 1);
        for tx in 0..tw {
            let x0 = tx * w / tw;
            let x1 = ((tx + 1) * w / tw).max(x0 + 1);
            let mut sum = [0u32; 3];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * w + x) as usize) * channels;
                    let px = match channels {
                        1 | 2 => [buf[i]; 3],
                        _ => [buf[i], buf[i + 1], buf[i + 2]],
                    };
                    for c in 0..3 {
                        sum[c] += px[c] as u32;
                    }
                    n += 1;
                }
            }
            out.extend(sum.iter().map(|s| (s / n) as u8));
        }
    }
    let mut png_out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_out, tw, th);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&out).ok()?;
    }
    Some(png_out)
}

/// A small preview of one screenshot as a data URL. Thumbnails are cached in
/// the data folder keyed by the file's path, size and modified time, so
/// each one is only ever decoded once.
#[tauri::command]
pub async fn get_screenshot_thumbnail(state: State<'_, AppState>, id: String, file_name: String) -> Result<String, String> {
    use std::hash::{Hash, Hasher};
    let inst = resolve_instance(&state, &id)?;
    let path = safe_child(&inst.game_dir(&state.instances_dir()).join("screenshots"), &file_name)?;
    let cache_dir = state.data_dir.join("cache").join("screenshot-thumbs");
    tauri::async_runtime::spawn_blocking(move || {
        let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut hasher);
        meta.len().hash(&mut hasher);
        meta.modified().ok().hash(&mut hasher);
        let cached = cache_dir.join(format!("{:016x}.png", hasher.finish()));
        if let Ok(bytes) = std::fs::read(&cached) {
            return Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
        }
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        match make_png_thumbnail(&bytes) {
            Some(thumb) => {
                let _ = std::fs::create_dir_all(&cache_dir);
                let _ = std::fs::write(&cached, &thumb);
                Ok(format!("data:image/png;base64,{}", STANDARD.encode(thumb)))
            }
            // Not a PNG we can decode (a JPEG, say) - the original will do.
            None => Ok(format!("data:{};base64,{}", image_mime(&file_name), STANDARD.encode(bytes))),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// One screenshot at full size, as a data URL - only fetched when it's opened.
#[tauri::command]
pub async fn read_screenshot(state: State<'_, AppState>, id: String, file_name: String) -> Result<String, String> {
    let inst = resolve_instance(&state, &id)?;
    let path = safe_child(&inst.game_dir(&state.instances_dir()).join("screenshots"), &file_name)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        Ok(format!("data:{};base64,{}", image_mime(&file_name), STANDARD.encode(bytes)))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn delete_screenshot(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.game_dir(&state.instances_dir()).join("screenshots");
    let path = safe_child(&dir, &file_name)?;
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn get_screenshots_dir(state: State<AppState>, id: String) -> Result<String, String> {
    let inst = resolve_instance(&state, &id)?;
    let dir = inst.game_dir(&state.instances_dir()).join("screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

fn screenshot_path(state: &AppState, id: &str, file_name: &str) -> Result<std::path::PathBuf, String> {
    let inst = resolve_instance(state, id)?;
    safe_child(&inst.game_dir(&state.instances_dir()).join("screenshots"), file_name)
}

/// Puts a screenshot on the system clipboard as an image, ready to paste
/// into Discord etc. Done here rather than in the webview, whose clipboard
/// image support isn't dependable on Linux.
#[tauri::command]
pub async fn copy_screenshot(state: State<'_, AppState>, id: String, file_name: String) -> Result<(), String> {
    let path = screenshot_path(&state, &id, &file_name)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|_| "Only PNG screenshots can be copied".to_string())?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => buf[..(info.width * info.height * 4) as usize].to_vec(),
            png::ColorType::Rgb => buf[..(info.width * info.height * 3) as usize]
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            _ => return Err("Unsupported screenshot format".to_string()),
        };
        clipboard_set_image(info.width as usize, info.height as usize, rgba)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// One clipboard handle for the whole run: on Linux the clipboard's contents
/// are served by whoever owns them, so dropping the handle right after
/// setting the image would make the paste come up empty.
fn clipboard_set_image(width: usize, height: usize, rgba: Vec<u8>) -> Result<(), String> {
    static CLIPBOARD: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
    let mut guard = CLIPBOARD.lock().map_err(|e| e.to_string())?;
    if guard.is_none() {
        *guard = Some(arboard::Clipboard::new().map_err(|e| format!("Couldn't open the clipboard: {e}"))?);
    }
    guard
        .as_mut()
        .unwrap()
        .set_image(arboard::ImageData { width, height, bytes: std::borrow::Cow::Owned(rgba) })
        .map_err(|e| format!("Couldn't copy the image: {e}"))
}

/// Opens a screenshot in the system's default image app.
#[tauri::command(async)]
pub fn open_screenshot(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let path = screenshot_path(&state, &id, &file_name)?;
    #[cfg(target_os = "linux")]
    let mut cmd = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    };
    cmd.arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Opens the file manager with this screenshot selected (falls back to just
/// opening the folder where selecting isn't supported).
#[tauri::command(async)]
pub fn show_screenshot_in_folder(state: State<AppState>, id: String, file_name: String) -> Result<(), String> {
    let path = screenshot_path(&state, &id, &file_name)?;
    #[cfg(target_os = "windows")]
    {
        return std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open").arg("-R").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string());
    }
    #[cfg(target_os = "linux")]
    {
        // The freedesktop FileManager1 interface (Nautilus, Dolphin, Nemo...)
        // opens the folder with the file highlighted.
        let uri = format!("file://{}", path.display());
        let selected = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if selected {
            return Ok(());
        }
        let dir = path.parent().ok_or_else(|| "No folder".to_string())?;
        std::process::Command::new("xdg-open").arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// The mods list's user-made groups for an instance (see ModsPanel) - kept
/// as the frontend's own JSON in the mods folder, so it travels with the
/// instance (backups, duplicates). An empty object when there are none.
#[tauri::command(async)]
pub fn get_mod_groups(state: State<AppState>, id: String) -> Result<serde_json::Value, String> {
    let dir = resolve_mods_dir(&state, &id)?;
    Ok(std::fs::read_to_string(dir.join(".mint_mod_groups.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({})))
}

#[tauri::command(async)]
pub fn save_mod_groups(state: State<AppState>, id: String, groups: serde_json::Value) -> Result<(), String> {
    let dir = resolve_mods_dir(&state, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&groups).map_err(|e| e.to_string())?;
    if text.len() > 1024 * 1024 {
        return Err("Too much group data".to_string());
    }
    std::fs::write(dir.join(".mint_mod_groups.json"), text).map_err(|e| e.to_string())
}

/// Saves a server's restart schedule and crash auto-restart switch.
#[tauri::command(async)]
pub fn set_server_automation(
    state: State<AppState>,
    id: String,
    schedule: crate::instance::RestartSchedule,
    auto_restart_on_crash: bool,
) -> Result<Instance, String> {
    let mut inst = resolve_instance(&state, &id)?;
    if inst.kind != InstanceKind::Server {
        return Err("This isn't a server instance".to_string());
    }
    let mut schedule = schedule;
    // Normalize to sorted, de-duplicated "HH:MM".
    let mut minutes: Vec<u32> = schedule
        .times
        .iter()
        .map(|t| crate::instance::parse_hhmm(t).ok_or_else(|| format!("\"{t}\" isn't a time like 05:00")))
        .collect::<Result<_, _>>()?;
    minutes.sort_unstable();
    minutes.dedup();
    if schedule.enabled && schedule.mode == crate::instance::RestartScheduleMode::Daily && minutes.is_empty() {
        return Err("Add at least one restart time".to_string());
    }
    schedule.times = minutes.iter().map(|m| format!("{:02}:{:02}", m / 60, m % 60)).collect();
    schedule.interval_hours = schedule.interval_hours.clamp(1, 168);
    inst.restart_schedule = schedule;
    inst.auto_restart_on_crash = auto_restart_on_crash;
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    Ok(inst)
}

/// Saves a server's "sleep when empty" settings and applies them (see
/// `crate::sleep`).
#[tauri::command]
pub async fn set_server_sleep(
    state: State<'_, AppState>,
    id: String,
    settings: crate::sleep::SleepSettings,
) -> Result<Instance, String> {
    let mut inst = resolve_instance(&state, &id)?;
    if inst.kind != InstanceKind::Server {
        return Err("This isn't a server instance".to_string());
    }
    let game_dir = inst.game_dir(&state.instances_dir());
    let running = state.running_instances.lock().await.contains_key(&id)
        || crate::sleep::find_server_pid(&state, &game_dir).await.is_some();
    let was = inst.sleep.clone();
    let mut s = settings;
    if s.public_port == 0 {
        s.public_port = if was.public_port != 0 {
            was.public_port
        } else {
            crate::minecraft::server_properties::read_properties(&game_dir)
                .get("server-port")
                .and_then(|p| p.parse().ok())
                .unwrap_or(25565)
        };
    }
    if s.public_port == s.backend() {
        return Err("The public and internal ports must be different".to_string());
    }
    s.sleep_after_secs = s.sleep_after_secs.clamp(30, 24 * 3600);
    s.minimum_online_secs = s.minimum_online_secs.min(24 * 3600);
    s.hold_secs = s.hold_secs.clamp(5, 60);
    if running && s.enabled != was.enabled {
        return Err(if s.enabled {
            "Stop the server first: sleep takes over its port, so it has to be off while you turn this on".to_string()
        } else {
            "Stop the server first, then turn sleep off".to_string()
        });
    }
    if running && s.enabled && (s.public_port != was.public_port || s.backend() != was.backend()) {
        return Err("Stop the server before changing its ports".to_string());
    }
    inst.sleep = s;
    inst.save(&state.instances_dir()).map_err(|e| e.to_string())?;
    crate::sleep::apply(&state, &inst, was.enabled).await.map_err(|e| e.to_string())?;
    Ok(inst)
}

#[tauri::command(async)]
pub fn get_admin_log(state: State<AppState>, limit: Option<usize>) -> Vec<crate::admin_log::LogEntry> {
    crate::admin_log::read(&state.data_dir, limit.unwrap_or(1000).min(5000))
}

#[tauri::command(async)]
pub fn clear_admin_log(state: State<AppState>) -> Result<(), String> {
    crate::admin_log::clear(&state.data_dir).map_err(|e| e.to_string())
}
