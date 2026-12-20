//! "Sleep when empty" for server instances. Mint runs a bundled, patched
//! lazymc (resources/lazymc-linux-x86_64; 0.2.11 plus
//! resources/lazymc-transfer-login.patch so `/server`-style transfer logins
//! can wake it) as a systemd user service per server. lazymc holds the
//! server's public port, starts the real server on the first join and stops
//! it again once it has been empty for a while, so a sleeping server uses no
//! RAM or CPU.
//!
//! What the buttons mean for such a server:
//! - Start: makes sure lazymc is running, then wakes the server and adopts
//!   its process like any server started outside Mint.
//! - Stop: the usual graceful `stop` (over RCON). The server shuts down and
//!   lazymc puts it to sleep; the next join wakes it again.
//! - Kill: same, without the save.
//! - Restart: Stop then Start.

use crate::instance::{Instance, InstanceKind};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SleepSettings {
    pub enabled: bool,
    /// Seconds with nobody online before it goes to sleep.
    pub sleep_after_secs: u32,
    /// Stay up at least this long after waking, even if everyone leaves.
    pub minimum_online_secs: u32,
    /// The port players connect to (lazymc listens here). 0 = take the
    /// server's own port when sleep is first turned on.
    pub public_port: u16,
    /// Where the real server listens, on 127.0.0.1 only. 0 = public + 10000.
    pub backend_port: u16,
    /// Server-list text while asleep (§ colour codes, \n for line 2).
    pub motd_sleeping: String,
    /// How long a joining player is held while it wakes before being told to
    /// retry.
    pub hold_secs: u32,
    /// With the server's whitelist on, only whitelisted players can wake it.
    pub wake_whitelist: bool,
    /// Pass players' real IPs with a PROXY header (needs the
    /// proxy-protocol-support mod set to trust 127.0.0.1).
    pub real_ips: bool,
}

impl Default for SleepSettings {
    fn default() -> Self {
        SleepSettings {
            enabled: false,
            sleep_after_secs: 300,
            minimum_online_secs: 120,
            public_port: 0,
            backend_port: 0,
            motd_sleeping: "§7☾ Asleep - §ajoin to wake it up".to_string(),
            hold_secs: 25,
            wake_whitelist: true,
            real_ips: false,
        }
    }
}

impl SleepSettings {
    pub fn backend(&self) -> u16 {
        if self.backend_port != 0 {
            self.backend_port
        } else {
            self.public_port.checked_add(10000).unwrap_or(self.public_port.saturating_sub(10000))
        }
    }
}

const LAZYMC_BIN: &[u8] = include_bytes!("../resources/lazymc-linux-x86_64");

fn safe_id(inst: &Instance) -> String {
    inst.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

pub fn unit_name(inst: &Instance) -> String {
    format!("mint-sleep-{}.service", safe_id(inst))
}

fn work_dir(state: &AppState, inst: &Instance) -> PathBuf {
    state.data_dir.join("sleep").join(safe_id(inst))
}

fn unit_path(inst: &Instance) -> anyhow::Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("HOME isn't set"))?;
    Ok(PathBuf::from(home).join(".config/systemd/user").join(unit_name(inst)))
}

/// Writes `contents` to `path` only if it differs, via a temp file + rename
/// (never over a file something may be running). Returns whether it changed.
fn write_if_changed(path: &Path, contents: &[u8], mode: Option<u32>) -> anyhow::Result<bool> {
    if std::fs::read(path).ok().as_deref() == Some(contents) {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("mint-tmp");
    std::fs::write(&tmp, contents)?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    std::fs::rename(&tmp, path)?;
    Ok(true)
}

fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn render_config(inst: &Instance, s: &SleepSettings, game_dir: &Path, start_sh: &Path) -> String {
    let name = inst.name.replace('\n', " ");
    let motd_sleeping = s.motd_sleeping.replace("\\n", "\n");
    let first_line = motd_sleeping.lines().next().unwrap_or("").to_string();
    let header = if motd_sleeping.contains('\n') { first_line } else { format!("§f{name}") };
    let sleeping = if motd_sleeping.contains('\n') { motd_sleeping.clone() } else { format!("{header}\n{motd_sleeping}") };
    format!(
        "# Written by Mint Launcher (Sleep settings for \"{name}\"); edits here are overwritten.\n\
         [public]\naddress = \"0.0.0.0:{public}\"\nversion = {version}\nprotocol = 777\n\n\
         [server]\naddress = \"127.0.0.1:{backend}\"\ndirectory = {dir}\ncommand = {cmd}\n\
         freeze_process = false\nwake_on_start = false\nwake_on_crash = false\n\
         start_timeout = 300\nstop_timeout = 150\nsend_proxy_v2 = {proxy}\nwake_whitelist = {ww}\n\n\
         [time]\nsleep_after = {after}\nminimum_online_time = {min}\n\n\
         [motd]\nsleeping = {sleeping}\nstarting = {starting}\nstopping = {stopping}\nfrom_server = false\n\n\
         [join]\nmethods = [\"hold\", \"kick\"]\n\n\
         [join.kick]\nstarting = {kick_start}\nstopping = {kick_stop}\n\n\
         [join.hold]\ntimeout = {hold}\n\n\
         [lockout]\nenabled = false\n\n\
         [rcon]\nenabled = false\n\n\
         [advanced]\nrewrite_server_properties = true\n\n\
         [config]\nversion = \"0.2.11\"\n",
        public = s.public_port,
        version = toml_str(&inst.version_id),
        backend = s.backend(),
        dir = toml_str(&game_dir.to_string_lossy()),
        cmd = toml_str(&start_sh.to_string_lossy()),
        proxy = s.real_ips,
        after = s.sleep_after_secs.max(30),
        min = s.minimum_online_secs,
        sleeping = toml_str(&sleeping),
        starting = toml_str(&format!("{header}\n§e⌛ Waking up...")),
        stopping = toml_str(&format!("{header}\n§8☾ §7Going to sleep...")),
        kick_start = toml_str("§eThe server is waking up.\n\n§7Try again in a few seconds."),
        kick_stop = toml_str("§7The server is going to sleep.\n\n§7Try again in a few seconds to wake it."),
        hold = s.hold_secs.clamp(5, 60),
        ww = s.wake_whitelist,
    )
}

fn render_unit(inst: &Instance, bin: &Path, config: &Path) -> String {
    format!(
        "# Written by Mint Launcher (Sleep settings for \"{name}\").\n\
         [Unit]\nDescription=Mint Launcher sleep-when-empty proxy for {name}\nAfter=network-online.target\n\n\
         [Service]\nExecStart=\"{bin}\" start --config \"{config}\"\nEnvironment=RUST_LOG=info\n\
         KillMode=control-group\nTimeoutStopSec=200\nRestart=on-failure\nRestartSec=10\n\n\
         [Install]\nWantedBy=default.target\n",
        name = inst.name.replace('\n', " "),
        bin = bin.display(),
        config = config.display(),
    )
}

fn systemctl(args: &[&str]) -> anyhow::Result<String> {
    let out = std::process::Command::new("systemctl").arg("--user").args(args).output()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() && args[0] != "is-active" {
        anyhow::bail!(
            "systemctl --user {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(text)
}

fn unit_active(inst: &Instance) -> bool {
    systemctl(&["is-active", &unit_name(inst)]).map(|s| s == "active").unwrap_or(false)
}

/// Writes the binary, config and unit. `start_cmd` (java + args) is only
/// known at launch time; without it the existing start.sh is kept. Returns
/// whether anything lazymc reads changed (i.e. it needs a restart).
fn write_files(state: &AppState, inst: &Instance, start_cmd: Option<&[String]>) -> anyhow::Result<bool> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        anyhow::bail!("Sleep when empty is only available on Linux (x86_64) for now");
    }
    let dir = work_dir(state, inst);
    let game_dir = inst.game_dir(&state.instances_dir());
    let bin = state.data_dir.join("sleep").join("lazymc");
    let start_sh = dir.join("start.sh");
    let config = dir.join("lazymc.toml");
    let mut changed = write_if_changed(&bin, LAZYMC_BIN, Some(0o755))?;
    if let Some(cmd) = start_cmd {
        let script = format!(
            "#!/bin/sh\n# Written by Mint Launcher: how lazymc starts \"{}\".\ncd {} || exit 1\n\
             # The server's own pre-start step (e.g. updating a mod while it was asleep); it can't stop the start.\n\
             if [ -f ./prestart.sh ]; then MINT_JAVA={} sh ./prestart.sh || true; fi\nexec {}\n",
            inst.name.replace('\n', " "),
            sh_quote(&game_dir.to_string_lossy()),
            sh_quote(cmd.first().map(|s| s.as_str()).unwrap_or("java")),
            cmd.iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ")
        );
        changed |= write_if_changed(&start_sh, script.as_bytes(), Some(0o755))?;
    } else if !start_sh.exists() {
        return Ok(false);
    }
    changed |= write_if_changed(&config, render_config(inst, &inst.sleep, &game_dir, &start_sh).as_bytes(), None)?;
    let unit = unit_path(inst)?;
    if write_if_changed(&unit, render_unit(inst, &bin, &config).as_bytes(), None)? {
        systemctl(&["daemon-reload"])?;
        changed = true;
    }
    Ok(changed)
}

fn pending_flag(state: &AppState, inst: &Instance) -> PathBuf {
    work_dir(state, inst).join("restart-when-asleep")
}

/// The java process running this server, found by its working directory.
pub async fn find_server_pid(state: &AppState, game_dir: &Path) -> Option<u32> {
    let target = std::fs::canonicalize(game_dir).unwrap_or_else(|_| game_dir.to_path_buf());
    let mut sys = state.process_stats.lock().await;
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing().with_cwd(sysinfo::UpdateKind::Always),
    );
    sys.processes()
        .iter()
        .find(|(_, p)| p.name().to_string_lossy().to_lowercase().contains("java") && p.cwd() == Some(target.as_path()))
        .map(|(pid, _)| pid.as_u32())
}

async fn adopt(app: &tauri::AppHandle, state: &AppState, instance_id: &str, pid: u32) {
    state.running_instances.lock().await.insert(
        instance_id.to_string(),
        crate::state::RunningInstance { pid, account_uuid: None, account_username: None },
    );
    state.persist_running_instances().await;
    let _ = app.emit("instance-running-changed", serde_json::json!({ "instanceId": instance_id, "running": true, "pid": pid }));
}

fn varint(mut n: u32, out: &mut Vec<u8>) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n != 0 { b | 0x80 } else { b });
        if n == 0 {
            break;
        }
    }
}

fn packet(id: u32, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    varint(id, &mut body);
    body.extend_from_slice(data);
    let mut out = Vec::new();
    varint(body.len() as u32, &mut out);
    out.extend(body);
    out
}

fn mc_string(s: &str, out: &mut Vec<u8>) {
    varint(s.len() as u32, out);
    out.extend_from_slice(s.as_bytes());
}

/// A name lazymc will accept as a waker: with the whitelist on (and
/// wake_whitelist), it has to be on it.
fn waker_name(game_dir: &Path) -> String {
    let props = crate::minecraft::server_properties::read_properties(game_dir);
    if props.get("white-list").is_some_and(|v| v == "true") {
        if let Ok(text) = std::fs::read_to_string(game_dir.join("whitelist.json")) {
            if let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(&text) {
                if let Some(name) = list.iter().find_map(|e| e.get("name")?.as_str().map(str::to_string)) {
                    return name;
                }
            }
        }
    }
    "MintLauncher".to_string()
}

/// Wakes the server the same way a player does: a login on the public port.
/// The connection is dropped straight away; lazymc keeps starting it.
async fn send_wake(port: u16, name: &str) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut stream = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::net::TcpStream::connect(("127.0.0.1", port)),
    )
    .await
    .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timed out"))??;
    let mut hs = Vec::new();
    varint(777, &mut hs);
    mc_string("localhost", &mut hs);
    hs.extend_from_slice(&port.to_be_bytes());
    varint(2, &mut hs);
    let mut login = Vec::new();
    mc_string(name, &mut login);
    login.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    let mut bytes = packet(0, &hs);
    bytes.extend(packet(0, &login));
    stream.write_all(&bytes).await?;
    stream.flush().await?;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    Ok(())
}

fn progress(app: &tauri::AppHandle, instance_id: &str, stage: &str, message: &str) {
    let _ = app.emit(
        "launch-progress",
        crate::minecraft::download::DownloadProgress {
            instance_id: instance_id.to_string(),
            stage: stage.to_string(),
            message: message.to_string(),
            current: 1,
            total: 1,
        },
    );
}

/// Start for a sleep-enabled server: (re)writes lazymc's files with the
/// current java command, makes sure the service runs, wakes the server and
/// follows its process until it exits (goes to sleep or is stopped).
pub async fn launch(
    app: &tauri::AppHandle,
    state: &AppState,
    inst: &Instance,
    start_cmd: Vec<String>,
) -> anyhow::Result<i32> {
    let game_dir = inst.game_dir(&state.instances_dir());
    let mut pid = find_server_pid(state, &game_dir).await;
    if pid.is_none() {
        let changed = write_files(state, inst, Some(&start_cmd))?;
        let _ = std::fs::remove_file(pending_flag(state, inst));
        if changed || !unit_active(inst) {
            systemctl(&["enable", &unit_name(inst)])?;
            systemctl(&["restart", &unit_name(inst)])?;
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        progress(app, &inst.id, "launching", "Waking the server");
        let name = waker_name(&game_dir);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
        let mut last_wake: Option<std::time::Instant> = None;
        while pid.is_none() {
            if std::time::Instant::now() > deadline {
                anyhow::bail!("The server didn't wake up within 5 minutes (see `journalctl --user -u {}`)", unit_name(inst));
            }
            // Re-sent every few seconds: a wake during lazymc's own
            // "going to sleep" phase (e.g. right after Stop) is refused.
            if last_wake.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(5)) {
                if let Err(e) = send_wake(inst.sleep.public_port, &name).await {
                    eprintln!("sleep: wake for {} failed: {e}", inst.id);
                }
                last_wake = Some(std::time::Instant::now());
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            pid = find_server_pid(state, &game_dir).await;
        }
    }
    let pid = pid.expect("loop exits with a pid");
    adopt(app, state, &inst.id, pid).await;
    progress(app, &inst.id, "running", "Server is running (sleeps when empty)");
    while crate::state::pid_is_alive(pid) {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    progress(app, &inst.id, "exited", "Server is asleep - it wakes up when a player joins");
    Ok(0)
}

/// Called after the Sleep settings are saved.
pub async fn apply(state: &AppState, inst: &Instance, was_enabled: bool) -> anyhow::Result<()> {
    let game_dir = inst.game_dir(&state.instances_dir());
    if inst.sleep.enabled {
        if !write_files(state, inst, None)? {
            return Ok(()); // never launched with sleep on yet, or nothing changed
        }
        if find_server_pid(state, &game_dir).await.is_some() {
            // Restarting lazymc now would stop the server with it.
            std::fs::write(pending_flag(state, inst), b"")?;
        } else {
            systemctl(&["restart", &unit_name(inst)])?;
        }
        return Ok(());
    }
    if !was_enabled {
        return Ok(());
    }
    let _ = std::fs::remove_file(pending_flag(state, inst));
    let unit = unit_path(inst)?;
    if unit.exists() {
        systemctl(&["disable", "--now", &unit_name(inst)])?;
        std::fs::remove_file(&unit)?;
        systemctl(&["daemon-reload"])?;
    }
    // Hand the public port back to the server itself.
    let props = crate::minecraft::server_properties::read_properties(&game_dir);
    if props.get("server-port").and_then(|p| p.parse::<u16>().ok()) == Some(inst.sleep.backend()) {
        let mut updates = std::collections::HashMap::new();
        updates.insert("server-port".to_string(), inst.sleep.public_port.to_string());
        updates.insert("server-ip".to_string(), String::new());
        crate::minecraft::server_properties::write_properties(&game_dir, &updates)?;
    }
    Ok(())
}

/// Background loop: notices when a player wakes a sleeping server (so it
/// shows as running), and applies settings saved while it was awake once it
/// has gone back to sleep.
pub async fn run_watcher(app: tauri::AppHandle) {
    // On launcher start, bring back any sleep proxy that should be running
    // but isn't (e.g. its unit was removed or stopped by hand).
    {
        let state = app.state::<AppState>();
        for inst in crate::instance::list_instances(&state.instances_dir()).unwrap_or_default() {
            if inst.kind != InstanceKind::Server || !inst.sleep.enabled || unit_active(&inst) {
                continue;
            }
            let result = write_files(&state, &inst, None).and_then(|written| {
                if work_dir(&state, &inst).join("start.sh").exists() {
                    systemctl(&["enable", &unit_name(&inst)])?;
                    systemctl(&["restart", &unit_name(&inst)])?;
                }
                Ok(written)
            });
            if let Err(e) = result {
                eprintln!("sleep: couldn't start the sleep proxy for {}: {e}", inst.id);
            }
        }
    }
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let state = app.state::<AppState>();
        let Ok(instances) = crate::instance::list_instances(&state.instances_dir()) else { continue };
        for inst in instances.into_iter().filter(|i| i.kind == InstanceKind::Server && i.sleep.enabled) {
            let tracked = state.running_instances.lock().await.contains_key(&inst.id);
            if tracked {
                continue;
            }
            let backend_up = tokio::time::timeout(
                std::time::Duration::from_millis(300),
                tokio::net::TcpStream::connect(("127.0.0.1", inst.sleep.backend())),
            )
            .await
            .is_ok_and(|r| r.is_ok());
            let game_dir = inst.game_dir(&state.instances_dir());
            if backend_up {
                if let Some(pid) = find_server_pid(&state, &game_dir).await {
                    adopt(&app, &state, &inst.id, pid).await;
                    progress(&app, &inst.id, "running", "Server is running (a player woke it)");
                }
            } else if pending_flag(&state, &inst).exists() && find_server_pid(&state, &game_dir).await.is_none() {
                let _ = std::fs::remove_file(pending_flag(&state, &inst));
                if let Err(e) = systemctl(&["restart", &unit_name(&inst)]) {
                    eprintln!("sleep: applying saved settings for {} failed: {e}", inst.id);
                }
            }
        }
    }
}
