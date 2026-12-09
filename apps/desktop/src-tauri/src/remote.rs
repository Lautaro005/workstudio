//! URL access: the `workstudio` hub over HTTP for AIs that can't start a local command (Claude.ai,
//! ChatGPT and other agents on the web), like brain's «Por URL (nube)».
//!
//! WorkStudio starts `workstudio mcp --http` on 127.0.0.1 (port 8771) and, unless the mode is
//! `local`, a tunnel that publishes it: Tailscale Funnel (fixed URL, recommended), ngrok (fixed URL
//! with the account's free domain) or Cloudflare (quick, the URL changes; or named, your domain).
//! A secret token goes in the URL (`/<token>/mcp`) or as `Authorization: Bearer`; without it the
//! server answers 404. Read-only by default: only the tools that read are listed and callable.
//!
//! WorkStudio never downloads Tailscale, ngrok or cloudflared: it finds them (also the cloudflared
//! that brain downloads to `~/.brain/data/bin`). Tokens live in `~/.workstudio/remote.json` (0600)
//! and reach the tunnel through environment variables, never the command line.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 8771;
/// Tailscale Funnel port. brain uses 443, so both can be published from the same computer.
pub const FUNNEL_PORT: u16 = 8443;
pub const MODES: &[&str] = &["local", "tailscale", "ngrok", "quick", "named"];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub mode: String,
    pub token: String,
    pub read_only: bool,
    pub port: u16,
    pub ngrok_authtoken: String,
    pub ngrok_domain: String,
    pub cf_token: String,
    pub cf_hostname: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "tailscale".into(),
            token: String::new(),
            read_only: true,
            port: 0,
            ngrok_authtoken: String::new(),
            ngrok_domain: String::new(),
            cf_token: String::new(),
            cf_hostname: String::new(),
        }
    }
}

fn path() -> PathBuf {
    crate::paths::ws_file("remote.json")
}

pub fn load() -> Config {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(c: &Config) -> anyhow::Result<()> {
    crate::paths::write_atomic(&path(), &serde_json::to_string_pretty(c)?)?;
    Ok(())
}

/// Port of the local HTTP server: `WORKSTUDIO_REMOTE_PORT`, the saved one, or 8771.
pub fn port() -> u16 {
    std::env::var("WORKSTUDIO_REMOTE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .filter(|p| *p > 0)
        .unwrap_or_else(|| match load().port {
            0 => DEFAULT_PORT,
            p => p,
        })
}

pub fn new_token() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("system randomness");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn ensure_token() -> anyhow::Result<Config> {
    let mut c = load();
    if c.token.len() < 32 {
        c.token = new_token();
        save(&c)?;
    }
    Ok(c)
}

// ---------- tools ----------

fn brain_bin(name: &str) -> PathBuf {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    crate::paths::home()
        .join(".brain")
        .join("data")
        .join("bin")
        .join(exe)
}

fn find(bin: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    which::which(bin)
        .ok()
        .or_else(|| extra.iter().find(|p| p.is_file()).cloned())
}

pub fn tool_path(mode: &str) -> Option<PathBuf> {
    match mode {
        "tailscale" => find(
            "tailscale",
            &[
                PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale"),
                PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe"),
            ],
        ),
        "ngrok" => find("ngrok", &[brain_bin("ngrok")]),
        "quick" | "named" => find(
            "cloudflared",
            &[
                brain_bin("cloudflared"),
                PathBuf::from("/opt/homebrew/bin/cloudflared"),
                PathBuf::from("/usr/local/bin/cloudflared"),
            ],
        ),
        _ => None,
    }
}

/// Why a mode can't start yet (a missing program or setting), as a code the UI translates.
pub fn missing(c: &Config) -> Option<&'static str> {
    match c.mode.as_str() {
        "local" => None,
        "tailscale" if tool_path("tailscale").is_none() => Some("no_tailscale"),
        "ngrok" if tool_path("ngrok").is_none() => Some("no_ngrok"),
        "ngrok" if c.ngrok_authtoken.trim().is_empty() => Some("no_ngrok_token"),
        "quick" | "named" if tool_path("quick").is_none() => Some("no_cloudflared"),
        "named" if c.cf_token.trim().is_empty() || c.cf_hostname.trim().is_empty() => {
            Some("no_cf_named")
        }
        _ => None,
    }
}

fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd;
}

/// The tunnel's command, with its secrets in the environment.
fn tunnel_command(c: &Config, port: u16) -> Option<Command> {
    let bin = tool_path(&c.mode)?;
    let target = format!("http://127.0.0.1:{port}");
    let mut cmd = Command::new(bin);
    match c.mode.as_str() {
        // Foreground: the Funnel lives as long as the process.
        "tailscale" => {
            cmd.args(["funnel", &format!("--https={FUNNEL_PORT}"), &target]);
        }
        "ngrok" => {
            cmd.args(["http", &target, "--log", "stdout", "--log-format", "logfmt"]);
            let d = clean_host(&c.ngrok_domain);
            if !d.is_empty() {
                cmd.arg(format!("--url=https://{d}"));
            }
            cmd.env("NGROK_AUTHTOKEN", c.ngrok_authtoken.trim());
        }
        "quick" => {
            cmd.args(["tunnel", "--no-autoupdate", "--url", &target]);
        }
        "named" => {
            cmd.args(["tunnel", "--no-autoupdate", "run"]);
            cmd.env("TUNNEL_TOKEN", c.cf_token.trim());
        }
        _ => return None,
    }
    Some(cmd)
}

fn clean_host(s: &str) -> String {
    s.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string()
}

/// The first `https://…` in a line, cut at a space, quote or bracket.
fn https_in(line: &str) -> Option<String> {
    let i = line.find("https://")?;
    let url: String = line[i..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '|' | '<' | '>' | ')'))
        .collect();
    Some(url.trim_end_matches(['/', '.', ',']).to_string())
}

/// The public URL a tunnel prints, if this line has it.
pub fn url_in(line: &str, mode: &str) -> Option<String> {
    match mode {
        "tailscale" => https_in(line).filter(|u| u.contains(".ts.net")),
        "ngrok" => {
            if !(line.contains("started tunnel") || line.contains("obj=tunnels")) {
                return None;
            }
            let i = line.find("url=")?;
            let v: String = line[i + 4..]
                .chars()
                .take_while(|c| !c.is_whitespace())
                .collect();
            Some(v.trim_matches('"').to_string()).filter(|u| u.starts_with("https://"))
        }
        "quick" => https_in(line).filter(|u| u.ends_with(".trycloudflare.com")),
        _ => None,
    }
}

/// A line that says reintentar won't help (no session, a wrong token…).
pub fn fatal_in(line: &str, mode: &str) -> bool {
    let l = line.to_ascii_lowercase();
    match mode {
        "tailscale" => {
            l.contains("not logged in")
                || l.contains("needslogin")
                || l.contains("logged out")
                || l.contains("access denied")
                || l.contains("failed to connect to local tailscaled")
        }
        "ngrok" => l.contains("err_ngrok_"),
        "named" => {
            l.contains("unauthorized") || l.contains("invalid tunnel") || l.contains("not valid")
        }
        _ => false,
    }
}

/// `https://<computer>.<tailnet>.ts.net:8443` from `tailscale status --json`.
fn tailscale_base() -> Option<String> {
    let bin = tool_path("tailscale")?;
    let mut cmd = Command::new(bin);
    cmd.args(["status", "--json"]);
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let dns = v
        .pointer("/Self/DNSName")?
        .as_str()?
        .trim_end_matches('.')
        .to_string();
    (!dns.is_empty()).then(|| format!("https://{dns}:{FUNNEL_PORT}"))
}

// ---------- processes ----------

#[derive(Default)]
struct State {
    server: Option<Child>,
    tunnel: Option<Child>,
    /// Bumped on every start, so readers of an old tunnel stop writing here.
    generation: u64,
    base: Option<String>,
    action_url: Option<String>,
    fatal: Option<String>,
    log: VecDeque<String>,
    server_started: Option<Instant>,
    tunnel_started: Option<Instant>,
    watchdog: bool,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Mutex::default)
}

fn push_log(st: &mut State, line: &str) {
    // Tokens never reach the log: the tunnel only knows the port, and secrets go by env.
    st.log.push_back(line.chars().take(400).collect());
    while st.log.len() > 200 {
        st.log.pop_front();
    }
}

fn stop_child(child: Option<Child>) {
    let Some(mut c) = child else { return };
    #[cfg(unix)]
    {
        // SIGTERM first: `tailscale funnel` removes its Funnel when it is asked to quit.
        let _ = Command::new("kill")
            .args(["-TERM", &c.id().to_string()])
            .status();
        for _ in 0..30 {
            if matches!(c.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = c.kill();
    let _ = c.wait();
}

fn spawn_server(st: &mut State, port: u16) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let log = crate::paths::logs_dir().join("remote-server.log");
    let err = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let mut cmd = Command::new(exe);
    cmd.args(["mcp", "--http", "--port", &port.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err);
    hide_window(&mut cmd);
    st.server = Some(cmd.spawn()?);
    st.server_started = Some(Instant::now());
    Ok(())
}

fn spawn_tunnel(st: &mut State, c: &Config, port: u16) -> anyhow::Result<()> {
    st.base = None;
    st.action_url = None;
    st.fatal = None;
    if c.mode == "local" {
        return Ok(());
    }
    let mut cmd = tunnel_command(c, port).ok_or_else(|| anyhow::anyhow!("no tunnel"))?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut cmd);
    let mut child = cmd.spawn()?;
    st.generation += 1;
    let gen = st.generation;
    let file = crate::paths::logs_dir().join("remote-tunnel.log");
    let readers: Vec<Box<dyn std::io::Read + Send>> = [
        child
            .stdout
            .take()
            .map(|o| Box::new(o) as Box<dyn std::io::Read + Send>),
        child
            .stderr
            .take()
            .map(|o| Box::new(o) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    .collect();
    for r in readers {
        let mode = c.mode.clone();
        let file = file.clone();
        std::thread::spawn(move || {
            use std::io::Write;
            let mut out = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file)
                .ok();
            for line in BufReader::new(r).lines() {
                let Ok(line) = line else { break };
                if let Some(f) = out.as_mut() {
                    let _ = writeln!(f, "{line}");
                }
                let mut st = state().lock().unwrap();
                if st.generation != gen {
                    break;
                }
                push_log(&mut st, &line);
                if let Some(u) = url_in(&line, &mode) {
                    st.base = Some(u);
                } else if mode == "tailscale" {
                    if let Some(u) = https_in(&line).filter(|u| u.contains("login.tailscale.com")) {
                        st.action_url = Some(u);
                    }
                }
                if fatal_in(&line, &mode) {
                    st.fatal = Some(line.chars().take(300).collect());
                }
            }
        });
    }
    st.tunnel = Some(child);
    st.tunnel_started = Some(Instant::now());
    Ok(())
}

/// Starts (or restarts) the server and the tunnel and remembers that the access is on.
pub fn start() -> anyhow::Result<()> {
    let mut c = ensure_token()?;
    anyhow::ensure!(MODES.contains(&c.mode.as_str()), "unknown mode {}", c.mode);
    if let Some(code) = missing(&c) {
        anyhow::bail!("{code}");
    }
    c.enabled = true;
    save(&c)?;
    let port = port();
    let (server, tunnel) = {
        let mut st = state().lock().unwrap();
        st.generation += 1;
        st.log.clear();
        (st.server.take(), st.tunnel.take())
    };
    stop_child(tunnel);
    stop_child(server);
    let mut st = state().lock().unwrap();
    spawn_server(&mut st, port)?;
    spawn_tunnel(&mut st, &c, port)?;
    if !st.watchdog {
        st.watchdog = true;
        std::thread::spawn(watchdog);
    }
    Ok(())
}

/// Turns the access off (and remembers it).
pub fn stop() -> anyhow::Result<()> {
    let mut c = load();
    c.enabled = false;
    save(&c)?;
    shutdown();
    Ok(())
}

/// Stops the processes without changing the setting (WorkStudio is quitting).
pub fn shutdown() {
    let (server, tunnel) = {
        let mut st = state().lock().unwrap();
        st.generation += 1;
        st.base = None;
        st.action_url = None;
        (st.server.take(), st.tunnel.take())
    };
    stop_child(tunnel);
    stop_child(server);
}

/// At startup: turns the access back on if the user left it on.
pub fn boot() {
    if load().enabled {
        std::thread::spawn(|| {
            if let Err(e) = start() {
                eprintln!("remote: {e}");
            }
        });
    }
}

/// The MCP list changed: the HTTP server restarts to carry the new tools (the tunnel stays).
pub fn refresh() {
    if !load().enabled {
        return;
    }
    std::thread::spawn(|| {
        let old = state().lock().unwrap().server.take();
        stop_child(old);
        let mut st = state().lock().unwrap();
        if st.server.is_none() {
            let _ = spawn_server(&mut st, port());
        }
    });
}

fn exited(c: &mut Option<Child>) -> bool {
    match c {
        Some(ch) => matches!(ch.try_wait(), Ok(Some(_))),
        None => true,
    }
}

/// Brings back a server or tunnel that died (after sleep, a crash…), at most once every 30 s, and
/// never a tunnel that failed for a reason reintentar won't fix.
fn watchdog() {
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let c = load();
        if !c.enabled {
            continue;
        }
        let port = port();
        let mut st = state().lock().unwrap();
        let old = |t: Option<Instant>| {
            t.map(|t| t.elapsed() > Duration::from_secs(30))
                .unwrap_or(true)
        };
        if exited(&mut st.server) && old(st.server_started) {
            push_log(
                &mut st,
                "[workstudio] the MCP server stopped; starting it again",
            );
            let _ = spawn_server(&mut st, port);
        }
        if c.mode != "local"
            && st.fatal.is_none()
            && exited(&mut st.tunnel)
            && old(st.tunnel_started)
            && missing(&c).is_none()
        {
            push_log(&mut st, "[workstudio] the tunnel stopped; opening it again");
            let _ = spawn_tunnel(&mut st, &c, port);
        }
    }
}

// ---------- status for the UI ----------

#[derive(Serialize)]
pub struct Tools {
    pub tailscale: bool,
    pub ngrok: bool,
    pub cloudflared: bool,
}

#[derive(Serialize)]
pub struct Status {
    pub enabled: bool,
    pub mode: String,
    pub read_only: bool,
    pub port: u16,
    pub funnel_port: u16,
    pub has_ngrok_token: bool,
    pub ngrok_domain: String,
    pub has_cf_token: bool,
    pub cf_hostname: String,
    pub server_running: bool,
    pub server_ready: bool,
    pub tunnel_running: bool,
    /// The address to paste in the other AI (with the token), when it is known.
    pub url: String,
    pub local_url: String,
    pub action_url: String,
    pub fatal: String,
    pub missing: String,
    pub tools: Tools,
    pub log: Vec<String>,
}

fn listening(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(300),
    )
    .is_ok()
}

pub fn status() -> Status {
    let c = load();
    let port = port();
    let (server_running, tunnel_running, mut base, action_url, fatal, log) = {
        let mut st = state().lock().unwrap();
        let s = !exited(&mut st.server);
        let t = !exited(&mut st.tunnel);
        (
            s,
            t,
            st.base.clone(),
            st.action_url.clone().unwrap_or_default(),
            st.fatal.clone().unwrap_or_default(),
            st.log.iter().rev().take(40).rev().cloned().collect(),
        )
    };
    if c.enabled && tunnel_running {
        match c.mode.as_str() {
            "tailscale" if base.is_none() => {
                base = tailscale_base();
                if base.is_some() {
                    state().lock().unwrap().base = base.clone();
                }
            }
            "ngrok" if base.is_none() && !clean_host(&c.ngrok_domain).is_empty() => {
                base = Some(format!("https://{}", clean_host(&c.ngrok_domain)))
            }
            "named" => base = Some(format!("https://{}", clean_host(&c.cf_hostname))),
            _ => {}
        }
    }
    let local_url = if c.token.is_empty() {
        String::new()
    } else {
        format!("http://127.0.0.1:{port}/{}/mcp", c.token)
    };
    let url = if !c.enabled {
        String::new()
    } else if c.mode == "local" {
        local_url.clone()
    } else {
        base.map(|b| format!("{}/{}/mcp", b.trim_end_matches('/'), c.token))
            .unwrap_or_default()
    };
    Status {
        enabled: c.enabled,
        mode: c.mode.clone(),
        read_only: c.read_only,
        port,
        funnel_port: FUNNEL_PORT,
        has_ngrok_token: !c.ngrok_authtoken.trim().is_empty(),
        ngrok_domain: c.ngrok_domain.clone(),
        has_cf_token: !c.cf_token.trim().is_empty(),
        cf_hostname: c.cf_hostname.clone(),
        server_running,
        server_ready: server_running && listening(port),
        tunnel_running,
        url,
        local_url,
        action_url,
        fatal,
        missing: missing(&c).unwrap_or("").into(),
        tools: Tools {
            tailscale: tool_path("tailscale").is_some(),
            ngrok: tool_path("ngrok").is_some(),
            cloudflared: tool_path("quick").is_some(),
        },
        log,
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Changes {
    pub mode: Option<String>,
    pub read_only: Option<bool>,
    /// `None` keeps the saved one, `""` deletes it.
    pub ngrok_authtoken: Option<String>,
    pub ngrok_domain: Option<String>,
    pub cf_token: Option<String>,
    pub cf_hostname: Option<String>,
}

/// Saves settings; if the access is on, it restarts with them.
pub fn update(ch: Changes) -> anyhow::Result<()> {
    let mut c = load();
    if let Some(m) = ch.mode {
        anyhow::ensure!(MODES.contains(&m.as_str()), "unknown mode {m}");
        c.mode = m;
    }
    if let Some(v) = ch.read_only {
        c.read_only = v;
    }
    if let Some(v) = ch.ngrok_authtoken {
        c.ngrok_authtoken = v.trim().to_string();
    }
    if let Some(v) = ch.ngrok_domain {
        c.ngrok_domain = clean_host(&v);
    }
    if let Some(v) = ch.cf_token {
        c.cf_token = v.trim().to_string();
    }
    if let Some(v) = ch.cf_hostname {
        c.cf_hostname = clean_host(&v);
    }
    save(&c)?;
    if c.enabled {
        // read_only is read on every request; everything else needs a new server or tunnel.
        start()?;
    }
    Ok(())
}

/// A new token: the old URL stops working at once (the server reads it on every request).
pub fn regenerate() -> anyhow::Result<()> {
    let mut c = load();
    c.token = new_token();
    save(&c)?;
    Ok(())
}

#[derive(Serialize)]
pub struct TestResult {
    pub ok: bool,
    pub code: String,
    pub tools: usize,
    pub detail: String,
}

/// `initialize` + `tools/list` through the URL, as a cloud AI would do it.
pub fn selftest(url: &str) -> TestResult {
    let fail = |code: &str, detail: String| TestResult {
        ok: false,
        code: code.into(),
        tools: 0,
        detail: detail.chars().take(300).collect(),
    };
    let agent = crate::net::lenient_agent(Duration::from_secs(10), Duration::from_secs(60));
    let post = |body: serde_json::Value| -> Result<(u16, String), ureq::Error> {
        let mut res = agent
            .post(url)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json")
            .send(body.to_string())?;
        let code = res.status().as_u16();
        Ok((code, res.body_mut().read_to_string().unwrap_or_default()))
    };
    let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": crate::hub::PROTOCOL, "capabilities": {},
        "clientInfo": {"name": "workstudio-selftest", "version": env!("CARGO_PKG_VERSION")}}});
    let classify = |e: ureq::Error| {
        let m = e.to_string();
        let l = m.to_ascii_lowercase();
        let code = if l.contains("dns") || l.contains("resolve") || l.contains("lookup") {
            "dns"
        } else if l.contains("timeout") || l.contains("timed out") {
            "timeout"
        } else if l.contains("tls") || l.contains("certificate") {
            "tls"
        } else {
            "connect"
        };
        fail(code, m)
    };
    let check = |code: u16, body: &str| -> Option<TestResult> {
        match code {
            200..=299 => None,
            404 => Some(fail("bad_token", format!("HTTP {code}"))),
            502 | 503 | 504 | 530 => Some(fail("tunnel_down", format!("HTTP {code}"))),
            300..=399 => Some(fail("redirect", format!("HTTP {code}"))),
            _ => Some(fail("http", format!("HTTP {code}: {body}"))),
        }
    };
    let (code, body) = match post(init) {
        Ok(r) => r,
        Err(e) => return classify(e),
    };
    if let Some(f) = check(code, &body) {
        return f;
    }
    if serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.pointer("/result/serverInfo").cloned())
        .is_none()
    {
        return fail("bad_body", body);
    }
    let (code, body) =
        match post(serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})) {
            Ok(r) => r,
            Err(e) => return classify(e),
        };
    if let Some(f) = check(code, &body) {
        return f;
    }
    let n = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/result/tools")
                .and_then(|t| t.as_array())
                .map(|a| a.len())
        });
    match n {
        Some(n) => TestResult {
            ok: true,
            code: String::new(),
            tools: n,
            detail: String::new(),
        },
        None => fail("bad_body", body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_from_tunnel_output() {
        assert_eq!(
            url_in(
                "Available on the internet:\nhttps://pc.tail1234.ts.net:8443/",
                "tailscale"
            )
            .as_deref(),
            Some("https://pc.tail1234.ts.net:8443")
        );
        assert_eq!(
            url_in(
                "t=2026 lvl=info msg=\"started tunnel\" obj=tunnels name=command_line addr=http://127.0.0.1:8771 url=https://abc.ngrok-free.app",
                "ngrok"
            )
            .as_deref(),
            Some("https://abc.ngrok-free.app")
        );
        assert_eq!(url_in("url=https://abc.ngrok-free.app", "ngrok"), None);
        assert_eq!(
            url_in(
                "2026 INF |  https://quiet-river-1234.trycloudflare.com  |",
                "quick"
            )
            .as_deref(),
            Some("https://quiet-river-1234.trycloudflare.com")
        );
        assert_eq!(
            url_in("https://www.cloudflare.com/website-terms/", "quick"),
            None
        );
    }

    #[test]
    fn fatal_lines() {
        assert!(fatal_in(
            "ERROR:  authentication failed: ERR_NGROK_4018",
            "ngrok"
        ));
        assert!(fatal_in("Logged out.", "tailscale"));
        assert!(!fatal_in("Registered tunnel connection", "quick"));
    }

    #[test]
    fn tokens_are_long_and_different() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 48);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn hosts_are_cleaned() {
        assert_eq!(clean_host(" https://mcp.example.com/ "), "mcp.example.com");
    }
}
