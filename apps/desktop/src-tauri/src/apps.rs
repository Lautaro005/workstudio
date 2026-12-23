//! Installed? Running? Which version? Start, stop and open each app of the catalog.

use crate::catalog::AppDef;
use crate::shellenv;
use serde::Serialize;
use std::time::Duration;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct AppStatus {
    pub id: String,
    pub installed: bool,
    pub running: bool,
    pub version: Option<String>,
    /// Something that tells where it is installed (folder, .app or command path).
    pub location: Option<String>,
    /// Where its web interface answers when that is not the catalog's `url` (llama.cpp on another
    /// port or at the address set in Settings → Models).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

fn http_agent(timeout_ms: u64) -> ureq::Agent {
    crate::net::agent(
        Duration::from_millis(timeout_ms),
        Duration::from_millis(timeout_ms * 3),
    )
}

pub fn http_get_text(url: &str, timeout_ms: u64) -> Option<String> {
    let resp = http_agent(timeout_ms).get(url).call().ok()?;
    let mut body = String::new();
    use std::io::Read;
    resp.into_body()
        .into_reader()
        .take(2_000_000)
        .read_to_string(&mut body)
        .ok()?;
    Some(body)
}

pub fn http_get_json(url: &str, timeout_ms: u64) -> Option<serde_json::Value> {
    serde_json::from_str(&http_get_text(url, timeout_ms)?).ok()
}

fn healthy(app: &AppDef) -> bool {
    match &app.health {
        Some(h) if !h.url.is_empty() => match http_get_text(&h.url, 700) {
            Some(body) => h.contains.is_empty() || body.contains(&h.contains),
            None => false,
        },
        _ => false,
    }
}

pub fn process_running(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    #[cfg(windows)]
    {
        let exe = if name.ends_with(".exe") {
            name.to_string()
        } else {
            format!("{name}.exe")
        };
        shellenv::capture(
            &format!(
                "Get-Process -Name '{}' -ErrorAction SilentlyContinue | Select -First 1 -Expand Id",
                exe.trim_end_matches(".exe")
            ),
            Duration::from_secs(3),
        )
        .is_some()
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("pgrep")
            .args(["-x", name])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

fn location(app: &AppDef) -> Option<String> {
    if let Some(p) = crate::paths::find_mac_app(&app.mac_app) {
        return Some(p.to_string_lossy().into_owned());
    }
    if !app.home.is_empty() {
        let p = crate::paths::expand_path(&app.home);
        if p.exists() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    if !app.cli.is_empty() {
        if let Ok(p) = which::which(&app.cli) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

fn version(app: &AppDef, running: bool) -> Option<String> {
    let src = app.version.as_ref()?;
    // The installed file first: right after an update the running app still reports its old version.
    if !src.file.is_empty() {
        if let Ok(s) = std::fs::read_to_string(crate::paths::expand(&src.file)) {
            let s = s.trim();
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    if !src.cmd.is_empty() {
        let bin = src.cmd.split_whitespace().next().unwrap_or("");
        if shellenv::has(bin) {
            if let Some(out) = shellenv::capture(&src.cmd, Duration::from_secs(5)) {
                // "opencue 0.5.2" → "0.5.2"
                let last = out
                    .lines()
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .to_string();
                if !last.is_empty() {
                    return Some(last);
                }
            }
        }
    }
    if running && !src.json_url.is_empty() {
        if let Some(v) = http_get_json(&src.json_url, 900) {
            if let Some(s) = v.get(&src.field).and_then(|x| x.as_str()) {
                return Some(s.to_string());
            }
        }
    }
    None
}

pub fn status(app: &AppDef, with_version: bool) -> AppStatus {
    let location = location(app);
    let mut url = None;
    let running = match app.kind.as_str() {
        "native" => process_running(&app.process),
        _ if crate::llamacpp::is_llamacpp(app) => {
            // llama-server can answer on 9931, on 8080 (older builds) or at the configured address:
            // follow it there instead of trusting the catalog's fixed URL.
            let found = crate::llamacpp::find();
            if let Some(base) = &found {
                let ui = format!("{}/", base.trim_end_matches('/'));
                if ui != app.url {
                    url = Some(ui);
                }
            }
            found.is_some()
        }
        _ => healthy(app) || (app.health.is_none() && process_running(&app.process)),
    };
    let installed = location.is_some() || running;
    AppStatus {
        id: app.id.clone(),
        installed,
        running,
        version: if with_version && installed {
            version(app, running)
        } else {
            None
        },
        location,
        url,
    }
}

pub fn start(app: &AppDef) -> anyhow::Result<()> {
    if app.kind == "native" {
        return open_native(app);
    }
    let llama;
    let plain_llama = {
        let c = app.start.here();
        c.starts_with("llama-server")
            && !c.contains(" -m ")
            && !c.contains("--model")
            && !c.contains("-hf ")
            && !c.contains("--mcp-servers")
    };
    let cmd = if crate::llamacpp::is_llamacpp(app) && (app.builtin || plain_llama) {
        llama = crate::llamacpp::start_for_app();
        llama.as_str()
    } else {
        app.start.here()
    };
    anyhow::ensure!(
        !cmd.is_empty(),
        "{} no tiene un comando para iniciar",
        app.name
    );
    let bin = cmd.split_whitespace().next().unwrap_or("");
    anyhow::ensure!(
        shellenv::has(bin),
        "No encuentro el comando «{bin}». ¿Está instalado {}?",
        app.name
    );
    shellenv::spawn_detached(&app.id, cmd)
}

/// The last lines an app wrote to its log (`~/.workstudio/logs/<id>.log`) — shown when it does not
/// come up, so "it doesn't load" has a reason (a port in use, an old build, a missing model…).
pub fn log_tail(id: &str, lines: usize) -> String {
    let path = crate::paths::logs_dir().join(format!("{id}.log"));
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Asks the app's process to close (SIGTERM on macOS and Linux).
fn stop_process(app: &AppDef) {
    #[cfg(windows)]
    shellenv::capture(
        &format!(
            "Stop-Process -Name '{}' -ErrorAction SilentlyContinue; 'ok'",
            app.process
        ),
        Duration::from_secs(5),
    );
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("pkill")
            .args(["-x", &app.process])
            .status();
    }
}

pub fn stop(app: &AppDef) -> anyhow::Result<()> {
    if let Some(stop) = &app.stop {
        if !stop.url.is_empty() {
            // brain and Lumina keep their window in another process: close it too, or it would stay
            // open on a server that is gone. It may take its server down with it.
            if app.process != app.cli && uses_own_window(app) && process_running(&app.process) {
                stop_process(app);
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(250));
                    if !process_running(&app.process) {
                        break;
                    }
                }
                if !healthy(app) {
                    return Ok(());
                }
            }
            let mut req = http_agent(1500).post(&stop.url);
            if !stop.header.is_empty() {
                req = req.header(&stop.header, &stop.value);
            }
            req.header("Content-Type", "application/json")
                .send("{}")
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            return Ok(());
        }
    }
    anyhow::ensure!(!app.process.is_empty(), "No sé cómo cerrar {}", app.name);
    stop_process(app);
    Ok(())
}

/// The command that opens the app's own window. Native apps are started and opened the same way.
fn open_cmd(app: &AppDef) -> &str {
    let cmd = app.open.here();
    if !cmd.is_empty() {
        return cmd;
    }
    if app.kind != "native" {
        return "";
    }
    match app.start.here() {
        "" => &app.cli,
        c => c,
    }
}

/// Does the user open this app in its own window instead of inside WorkStudio?
pub fn uses_own_window(app: &AppDef) -> bool {
    app.kind == "native"
        || (!open_cmd(app).is_empty() && crate::settings::load().own_window.contains(&app.id))
}

/// Opens an app in its own window: the .app on macOS, otherwise its command. A server that already
/// runs is reused by the app, so this never starts a second one.
pub fn open_native(app: &AppDef) -> anyhow::Result<()> {
    if let Some(p) = crate::paths::find_mac_app(&app.mac_app) {
        let ok = std::process::Command::new("open").arg(&p).status()?;
        anyhow::ensure!(ok.success(), "{}: open {}", app.name, p.display());
        return Ok(());
    }
    let cmd = open_cmd(app);
    let bin = cmd.split_whitespace().next().unwrap_or("");
    anyhow::ensure!(
        shellenv::has(bin),
        "{} {}",
        app.name,
        crate::settings::tr("no está instalado", "is not installed")
    );
    shellenv::spawn_watched(&app.id, cmd, Duration::from_millis(2500))
}
