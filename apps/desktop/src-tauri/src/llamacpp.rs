//! llama.cpp: `llama-server` speaks the OpenAI API and, when it starts without a model (router mode),
//! lists, loads, unloads, downloads and deletes models over HTTP — the same job Ollama does, with its
//! own web UI at the server's address. WorkStudio uses that API for the chat (`llamacpp:<model>`) and
//! for the "llama.cpp" card in Settings → Models. The server is found at the URL in the settings
//! (`llamacpp_url`) or, when empty, at the default ports of current (9931) and older (8080) builds.

use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

/// Where `llama-server` listens by default now, and by default in older builds.
const DEFAULT_PORTS: &[u16] = &[9931, 8080];

pub fn configured_url() -> String {
    crate::settings::load()
        .extra
        .get("llamacpp_url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .unwrap_or_default()
}

fn api_key() -> String {
    crate::settings::load()
        .extra
        .get("llamacpp_key")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn agent(ms: u64) -> ureq::Agent {
    crate::net::agent(
        Duration::from_millis(ms.min(2000)),
        Duration::from_millis(ms),
    )
}

/// Like `agent`, but HTTP errors come back as responses so `explain` can show the server's message.
fn lenient(ms: u64) -> ureq::Agent {
    crate::net::lenient_agent(
        Duration::from_millis(ms.min(2000)),
        Duration::from_millis(ms),
    )
}

fn with_key<B>(req: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
    let k = api_key();
    if k.is_empty() {
        req
    } else {
        req.header("Authorization", &format!("Bearer {k}"))
    }
}

fn get_json(url: &str, ms: u64) -> Option<Value> {
    with_key(agent(ms).get(url))
        .call()
        .ok()?
        .body_mut()
        .read_json::<Value>()
        .ok()
}

/// The server's base URL when something answers there (`/health` is public; `/v1/models` as a fallback).
pub fn find() -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    let cfg = configured_url();
    if !cfg.is_empty() {
        candidates.push(cfg);
    }
    for p in DEFAULT_PORTS {
        candidates.push(format!("http://127.0.0.1:{p}"));
    }
    candidates.into_iter().find(|base| {
        agent(600)
            .get(&format!("{base}/health"))
            .call()
            .map(|r| r.status().as_u16() < 500)
            .unwrap_or(false)
            || get_json(&format!("{base}/v1/models"), 800).is_some()
    })
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct LlModel {
    pub id: String,
    /// "loaded" | "unloaded" | "loading" | "sleeping" | "downloading" | … (router mode); "loaded" otherwise.
    pub status: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Status {
    pub url: String,
    pub up: bool,
    /// Started without a model: models can be loaded, unloaded, downloaded and deleted from here.
    pub router: bool,
    pub models: Vec<LlModel>,
    /// `llama-server` is installed (found in the PATH).
    pub installed: bool,
}

/// Reads the model list of `GET /models` (router) or `GET /v1/models` (a single model).
pub fn parse_models(models: Option<&Value>, v1: Option<&Value>) -> (bool, Vec<LlModel>) {
    if let Some(arr) = models.and_then(|v| v["data"].as_array()) {
        let router = arr.iter().any(|m| m.get("status").is_some());
        if router {
            let list = arr
                .iter()
                .filter_map(|m| {
                    Some(LlModel {
                        id: m["id"].as_str()?.to_string(),
                        status: m["status"]["value"]
                            .as_str()
                            .or_else(|| m["status"].as_str())
                            .unwrap_or("unloaded")
                            .to_string(),
                    })
                })
                .collect();
            return (true, list);
        }
    }
    let list = v1
        .and_then(|v| v["data"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    Some(LlModel {
                        id: m["id"].as_str()?.to_string(),
                        status: "loaded".into(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (false, list)
}

pub fn status() -> Status {
    crate::shellenv::extend_path();
    let installed = crate::shellenv::has("llama-server");
    match find() {
        Some(base) => status_at(&base, installed),
        None => Status {
            url: configured_url(),
            installed,
            ..Default::default()
        },
    }
}

fn status_at(base: &str, installed: bool) -> Status {
    let models = get_json(&format!("{base}/models"), 3000);
    let v1 = get_json(&format!("{base}/v1/models"), 3000);
    let (router, list) = parse_models(models.as_ref(), v1.as_ref());
    Status {
        url: base.to_string(),
        up: true,
        router,
        models: list,
        installed,
    }
}

/// Models the chat can use.
pub fn models() -> Vec<LlModel> {
    let Some(base) = find() else {
        return Vec::new();
    };
    let models = get_json(&format!("{base}/models"), 2500);
    let v1 = get_json(&format!("{base}/v1/models"), 2500);
    parse_models(models.as_ref(), v1.as_ref()).1
}

fn base_or_err() -> anyhow::Result<String> {
    find().ok_or_else(|| {
        anyhow::anyhow!(crate::settings::tr(
            "llama.cpp no está corriendo. Iniciá llama-server (sin indicar un modelo) y probá de nuevo.",
            "llama.cpp isn't running. Start llama-server (without a model) and try again."
        ))
    })
}

/// Sends a request and turns an HTTP error into a readable message (with the server's body).
fn checked(
    res: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> anyhow::Result<ureq::http::Response<ureq::Body>> {
    let mut res = res.map_err(|e| anyhow::anyhow!("llama.cpp: {e}"))?;
    match crate::net::failure(&mut res) {
        Some((code, body)) => Err(explain(code, body)),
        None => Ok(res),
    }
}

fn explain(code: u16, body: String) -> anyhow::Error {
    if code == 404 {
        anyhow::anyhow!(crate::settings::tr(
            "Este llama-server no está en modo router (se inició con un modelo): para cargar y descargar modelos desde acá, iniciá llama-server sin -m.",
            "This llama-server isn't in router mode (it was started with a model): to load and unload models from here, start llama-server without -m."
        ))
    } else {
        anyhow::anyhow!("llama.cpp ({code}): {body}")
    }
}

fn post_at(base: &str, path: &str, body: Value, ms: u64) -> anyhow::Result<()> {
    checked(with_key(lenient(ms).post(&format!("{base}{path}"))).send_json(body))?;
    Ok(())
}

fn post(path: &str, body: Value, ms: u64) -> anyhow::Result<()> {
    post_at(&base_or_err()?, path, body, ms)
}

/// Loading can take a while for a big model; the router answers when it is ready.
pub fn load(model: &str) -> anyhow::Result<()> {
    post("/models/load", json!({ "model": model }), 600_000)
}

pub fn unload(model: &str) -> anyhow::Result<()> {
    post("/models/unload", json!({ "model": model }), 60_000)
}

/// Starts a download (`user/repo:quant` from Hugging Face); the router keeps going in the background.
pub fn pull(model: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !model.trim().is_empty(),
        crate::settings::tr("Escribí el modelo", "Type the model")
    );
    post("/models", json!({ "model": model.trim() }), 30_000)
}

pub fn delete(model: &str) -> anyhow::Result<()> {
    delete_at(&base_or_err()?, model)
}

fn delete_at(base: &str, model: &str) -> anyhow::Result<()> {
    let enc: String = model
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    checked(with_key(lenient(30_000).delete(&format!("{base}/models?model={enc}"))).call())?;
    Ok(())
}

// ---------- the context a model was loaded with ----------

/// `n_ctx` of `/props` (per request slot, which is what one chat can use).
fn props_ctx(v: &Value) -> Option<usize> {
    v["default_generation_settings"]["n_ctx"]
        .as_u64()
        .or(v["n_ctx"].as_u64())
        .map(|n| n as usize)
        .filter(|n| *n >= 512)
}

/// The context of a model in router mode from its `GET /models` entry: what it was loaded with
/// (`memory.effective`), or the `-c`/`--ctx-size` of its preset or launch arguments.
pub fn entry_ctx(m: &Value) -> Option<usize> {
    if let Some(n) = m["memory"]["effective"]["n_ctx"].as_u64() {
        return Some(n as usize);
    }
    let args = m["status"]["args"].as_array()?;
    let mut it = args.iter().filter_map(|a| a.as_str());
    while let Some(a) = it.next() {
        let val = match a {
            "-c" | "-ctx" | "--ctx-size" => it.next().map(str::to_string),
            _ => a.strip_prefix("--ctx-size=").map(str::to_string),
        };
        if let Some(n) = val.and_then(|v| v.trim().parse::<usize>().ok()) {
            // 0 means "the model's own maximum": only `/props` knows the number then.
            if n > 0 {
                return Some(n);
            }
        }
    }
    None
}

/// How much `model` can read at once, as the server has it loaded: the window the user gave it
/// in the llama.cpp app (or with `-c`), never a guess. In router mode a model that isn't loaded
/// is loaded first (the chat would load it right after anyway), so its real context can be read.
/// `None` when the server doesn't say.
pub fn context_window(base: &str, model: &str) -> Option<usize> {
    let root = base.trim_end_matches('/');
    let enc = crate::web::encode(model);
    let props = |ms: u64| {
        get_json(&format!("{root}/props?model={enc}&autoload=false"), ms)
            .as_ref()
            .and_then(props_ctx)
    };
    if let Some(n) = props(4_000) {
        return Some(n);
    }
    let entry = get_json(&format!("{root}/models"), 3_000).and_then(|v| {
        v["data"]
            .as_array()?
            .iter()
            .find(|m| m["id"].as_str() == Some(model))
            .cloned()
    });
    let Some(entry) = entry else {
        // A server started with one model (no router): plain `/props`.
        return get_json(&format!("{root}/props"), 4_000)
            .as_ref()
            .and_then(props_ctx);
    };
    let status = entry["status"]["value"]
        .as_str()
        .or_else(|| entry["status"].as_str())
        .unwrap_or("unloaded");
    if status != "loaded" {
        // Load it the way the app would (its preset, its context), then ask.
        let _ = post_at(root, "/models/load", json!({ "model": model }), 600_000);
        for _ in 0..6 {
            if let Some(n) = props(10_000) {
                return Some(n);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    entry_ctx(&entry)
}

// ---------- WorkStudio starts llama-server: address, MCP servers of the family ----------

/// The catalog's llama.cpp entry (or an app the user added that runs `llama-server`).
pub fn is_llamacpp(app: &crate::catalog::AppDef) -> bool {
    app.id == "llamacpp"
        || app.cli == "llama-server"
        || app.start.here().split_whitespace().next() == Some("llama-server")
}

/// True for 127.0.0.1, ::1 and localhost: the only addresses WorkStudio starts llama-server on.
pub fn is_loopback_url(url: &str) -> bool {
    url.parse::<tauri::Url>()
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_matches(['[', ']']).to_string()))
        .map(|h| h == "127.0.0.1" || h == "localhost" || h == "::1")
        .unwrap_or(false)
}

/// Port to start llama-server on: the one in the configured URL when it is local, else 9931.
pub fn local_port() -> u16 {
    let cfg = configured_url();
    if !cfg.is_empty() && is_loopback_url(&cfg) {
        if let Some(p) = cfg.parse::<tauri::Url>().ok().and_then(|u| u.port()) {
            return p;
        }
    }
    DEFAULT_PORTS[0]
}

/// Address of llama.cpp's own web interface (Llama Chat): where it answers now, else where
/// WorkStudio would start it.
pub fn ui_url() -> String {
    let base = find().unwrap_or_else(|| {
        let cfg = configured_url();
        if cfg.is_empty() {
            format!("http://127.0.0.1:{}", local_port())
        } else {
            cfg
        }
    });
    format!("{}/", base.trim_end_matches('/'))
}

/// Settings → Models → llama.cpp: "Add the MCP servers of the WorkStudio family" (on by default).
pub fn mcp_enabled() -> bool {
    crate::settings::load()
        .extra
        .get("llamacpp_mcp")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// `~/.workstudio/mcp/llamacpp.json`, passed with `--mcp-servers-config`.
pub fn mcp_config_path() -> std::path::PathBuf {
    crate::paths::ws_dir().join("mcp").join("llamacpp.json")
}

/// Per-call timeout: OpenCue agents can work for minutes; the rest answer quickly.
fn timeout_for(source: &str) -> u64 {
    if source == "app:opencue" {
        960_000
    } else {
        120_000
    }
}

/// The family's MCP servers (brain, Lumina, OpenBlocks, OpenCue… only the installed and enabled
/// ones) in llama-server's Cursor-compatible format. Each app is its own server, so Llama Chat
/// lists them by name (`brain_search_knowledge`, `lumina_search`…). HTTP servers are left out:
/// llama-server only runs stdio servers.
pub fn family_mcp_json(list: &[crate::mcp::Server]) -> Value {
    let mut servers = serde_json::Map::new();
    for s in list
        .iter()
        .filter(|s| s.active() && !s.is_http() && s.source.starts_with("app:"))
    {
        let mut entry = json!({
            "command": s.command,
            "args": s.args,
            "timeout_ms": timeout_for(&s.source),
        });
        if !s.env.is_empty() {
            entry["env"] = json!(s.env);
        }
        servers.insert(s.name.clone(), entry);
    }
    json!({ "mcpServers": servers })
}

/// Writes the file (called with the rest of the generated MCP configs).
pub fn write_mcp_config(list: &[crate::mcp::Server]) -> anyhow::Result<()> {
    let v = family_mcp_json(list);
    crate::paths::write_atomic(&mcp_config_path(), &serde_json::to_string_pretty(&v)?)?;
    Ok(())
}

/// Whether this `llama-server` knows `--mcp-servers-config` (builds from mid-2026 on).
pub fn supports_mcp() -> bool {
    static CACHE: std::sync::Mutex<Option<(String, bool)>> = std::sync::Mutex::new(None);
    let bin = which::which("llama-server")
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    if bin.is_empty() {
        return false;
    }
    if let Some((b, ok)) = CACHE.lock().unwrap().as_ref() {
        if *b == bin {
            return *ok;
        }
    }
    let ok = std::process::Command::new(&bin)
        .arg("--help")
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            text.contains("--mcp-servers-config")
        })
        .unwrap_or(false);
    *CACHE.lock().unwrap() = Some((bin, ok));
    ok
}

fn quote(arg: &str) -> String {
    if cfg!(windows) {
        format!("'{}'", arg.replace('\'', "''"))
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

/// The command WorkStudio runs to start llama-server: router mode (no model), only on this
/// computer (`--host 127.0.0.1`), and with the family's MCP servers when the build supports it.
/// `--cors-origins localhost` keeps other web pages from calling it (llama-server already does that
/// once MCP servers are on; it is set explicitly so older builds behave the same).
pub fn start_command(with_mcp: bool) -> String {
    let mut cmd = format!("llama-server --host 127.0.0.1 --port {}", local_port());
    if with_mcp {
        cmd.push_str(" --mcp-servers-config ");
        cmd.push_str(&quote(&mcp_config_path().to_string_lossy()));
    }
    cmd
}

/// What `apps::start` runs for llama.cpp.
pub fn start_for_app() -> String {
    let with_mcp = mcp_enabled() && supports_mcp() && {
        let _ = crate::mcp::write_generated();
        mcp_config_path().exists()
    };
    start_command(with_mcp)
}

/// For Settings → Models: what is configured and how to start it by hand.
#[derive(Serialize, Clone, Debug, Default)]
pub struct McpInfo {
    pub enabled: bool,
    pub supported: bool,
    pub path: String,
    pub servers: Vec<String>,
    pub command: String,
    pub ui_url: String,
}

pub fn mcp_info() -> McpInfo {
    let list = crate::mcp::servers();
    let v = family_mcp_json(&list);
    McpInfo {
        enabled: mcp_enabled(),
        supported: supports_mcp(),
        path: mcp_config_path().to_string_lossy().into_owned(),
        servers: v["mcpServers"]
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default(),
        command: start_command(true),
        ui_url: ui_url(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn family_servers_go_to_llama_server_one_per_app() {
        let mk = |name: &str, source: &str, url: &str, ready: bool| crate::mcp::Server {
            name: name.into(),
            command: if url.is_empty() {
                format!("/bin/{name}")
            } else {
                String::new()
            },
            args: vec!["mcp".into()],
            url: url.into(),
            enabled: true,
            ready,
            source: source.into(),
            ..Default::default()
        };
        let list = vec![
            mk("brain", "app:brain", "", true),
            mk("opencue", "app:opencue", "", true),
            mk("lumina", "app:lumina", "", false),
            mk("remote", "app:x", "https://example.com/mcp", true),
            mk("mine", "user", "", true),
        ];
        let v = family_mcp_json(&list);
        let m = v["mcpServers"].as_object().unwrap();
        assert_eq!(
            m.keys().cloned().collect::<Vec<_>>(),
            vec!["brain", "opencue"]
        );
        assert_eq!(m["brain"]["command"], "/bin/brain");
        assert_eq!(m["brain"]["args"][0], "mcp");
        assert_eq!(m["opencue"]["timeout_ms"], 960_000);
        assert!(m["brain"].get("env").is_none());
    }

    #[test]
    fn starts_local_and_in_router_mode() {
        let cmd = start_command(true);
        assert!(cmd.starts_with("llama-server --host 127.0.0.1 --port "));
        assert!(cmd.contains("--mcp-servers-config '"));
        assert!(!start_command(false).contains("mcp"));
        assert!(!cmd.contains(" -m "));
        assert!(is_loopback_url("http://127.0.0.1:9931"));
        assert!(is_loopback_url("http://localhost:8080/"));
        assert!(is_loopback_url("http://[::1]:8080"));
        assert!(!is_loopback_url("http://192.168.1.4:8080"));
        assert!(!is_loopback_url("not a url"));
    }
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A tiny llama-server in router mode: answers the endpoints WorkStudio uses and records requests.
    fn fake_server() -> (String, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = log.clone();
        std::thread::spawn(move || {
            for stream in l.incoming() {
                let Ok(mut st) = stream else { break };
                // Read the headers and then the body, so the client never sees a reset.
                let mut data: Vec<u8> = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = st.read(&mut buf).unwrap_or(0);
                    data.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&data).to_string();
                    if let Some(h) = text.find("\r\n\r\n") {
                        let len = text[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if data.len() >= h + 4 + len {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let req = String::from_utf8_lossy(&data).to_string();
                let line = req.lines().next().unwrap_or("").to_string();
                let body = if line.starts_with("GET /models") {
                    r#"{"data":[{"id":"a/gemma:Q4","status":{"value":"loaded"}},{"id":"b/qwen:Q4","status":{"value":"unloaded"}}]}"#
                } else if line.starts_with("GET /v1/models") {
                    r#"{"data":[{"id":"a/gemma:Q4"}]}"#
                } else {
                    r#"{"success":true}"#
                };
                seen.lock().unwrap().push(line);
                let _ = write!(
                    st,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (base, log)
    }

    /// A router whose model is unloaded until `/models/load`, then loaded with `-c 32768`
    /// (what the llama.cpp app was told): `/props` only answers for a loaded model.
    #[test]
    fn reads_the_context_the_model_was_loaded_with() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let loaded = Arc::new(Mutex::new(false));
        let state = loaded.clone();
        std::thread::spawn(move || {
            for stream in l.incoming() {
                let Ok(mut st) = stream else { break };
                let mut buf = [0u8; 8192];
                let n = st.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or("").to_string();
                let on = *state.lock().unwrap();
                let (code, body) = if line.starts_with("GET /props") {
                    if on {
                        (
                            200,
                            r#"{"default_generation_settings":{"n_ctx":32768}}"#.to_string(),
                        )
                    } else {
                        (400, r#"{"error":"model is not loaded"}"#.to_string())
                    }
                } else if line.starts_with("GET /models") {
                    let st = if on { "loaded" } else { "unloaded" };
                    (
                        200,
                        format!(
                            r#"{{"data":[{{"id":"nvidia/Nemotron:Q4_K_M","status":{{"value":"{st}","args":[]}}}}]}}"#
                        ),
                    )
                } else if line.starts_with("POST /models/load") {
                    *state.lock().unwrap() = true;
                    (200, r#"{"success":true}"#.to_string())
                } else {
                    (404, "{}".to_string())
                };
                let _ = write!(
                    st,
                    "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        assert_eq!(context_window(&base, "nvidia/Nemotron:Q4_K_M"), Some(32768));
        assert!(*loaded.lock().unwrap());
        // Loaded now: answered straight from /props.
        assert_eq!(context_window(&base, "nvidia/Nemotron:Q4_K_M"), Some(32768));
    }

    #[test]
    fn talks_to_a_router_server() {
        let (base, log) = fake_server();
        let st = status_at(&base, true);
        assert!(st.up && st.router && st.installed);
        assert_eq!(st.models.len(), 2);
        assert_eq!(st.models[1].status, "unloaded");
        post_at(&base, "/models/load", json!({"model": "b/qwen:Q4"}), 2000).unwrap();
        post_at(&base, "/models/unload", json!({"model": "b/qwen:Q4"}), 2000).unwrap();
        post_at(&base, "/models", json!({"model": "x/y:Q8"}), 2000).unwrap();
        delete_at(&base, "x/y:Q8").unwrap();
        let seen = log.lock().unwrap().clone();
        assert!(seen.iter().any(|l| l.starts_with("POST /models/load")));
        assert!(seen.iter().any(|l| l.starts_with("POST /models/unload")));
        assert!(seen.iter().any(|l| l.starts_with("POST /models ")));
        // The model id is URL-encoded in the query.
        assert!(seen
            .iter()
            .any(|l| l.starts_with("DELETE /models?model=x%2Fy%3AQ8")));
    }

    #[test]
    fn router_list_has_a_status_per_model() {
        let models = json!({"data": [
            {"id": "ggml-org/gemma-3-4b-it-GGUF:Q4_K_M", "status": {"value": "loaded", "args": []}},
            {"id": "qwen3:Q4", "status": {"value": "unloaded"}}
        ]});
        let (router, list) = parse_models(Some(&models), None);
        assert!(router);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].status, "loaded");
        assert_eq!(list[1].status, "unloaded");
    }

    #[test]
    fn single_model_server_lists_what_v1_says() {
        // Without a router `/models` can be missing or have no status.
        let v1 = json!({"object": "list", "data": [{"id": "../models/llama.gguf"}]});
        let (router, list) = parse_models(None, Some(&v1));
        assert!(!router);
        assert_eq!(
            list,
            vec![LlModel {
                id: "../models/llama.gguf".into(),
                status: "loaded".into()
            }]
        );
        let plain = json!({"data": [{"id": "m"}]});
        assert!(!parse_models(Some(&plain), Some(&plain)).0);
        assert!(parse_models(None, None).1.is_empty());
    }
}
