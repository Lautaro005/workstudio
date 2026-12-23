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
/// Tailscale Funnel port: 443, so the URL carries no port (`https://<pc>.<tailnet>.ts.net/…`), like
/// brain's. The other Funnel ports (8443, 10000) gave URLs that cloud AIs often couldn't reach.
/// Tailscale gives one such URL per computer, so one app of the family publishes there at a time:
/// see `funnel_holder` and the claim file.
pub const FUNNEL_PORT: u16 = 443;
/// This app's name in the claim file and in `funnel_taken:<app>`.
const ME: &str = "workstudio";
/// How long a takeover waits for the other app to let go of the Funnel.
const TAKEOVER_WAIT: Duration = Duration::from_secs(20);
/// How many ports after the saved one WorkStudio tries before asking the system for any free one.
const PORT_TRIES: u16 = 30;
/// A server that dies this soon after starting failed to start (port taken, broken install…).
const QUICK_EXIT: Duration = Duration::from_secs(10);
/// Quick failures in a row before the watchdog stops trying and the card shows the error.
const MAX_SERVER_FAILS: u32 = 3;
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

/// Whether the user fixed the port (`WORKSTUDIO_REMOTE_PORT`): then it is never moved.
fn port_pinned() -> bool {
    std::env::var("WORKSTUDIO_REMOTE_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .filter(|p| *p > 0)
        .is_some()
}

/// Nobody listens on `127.0.0.1:port` (binding it is the only sure test; the socket closes at once).
pub fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// The port the server will use: the wanted one when it is free; otherwise, unless it is fixed
/// (a named Cloudflare tunnel points at it, or `WORKSTUDIO_REMOTE_PORT`), the next free one, or
/// any port the system gives. `Err(wanted)` = it is taken and can't move.
pub fn pick_port(wanted: u16, fixed: bool, free: impl Fn(u16) -> bool) -> Result<u16, u16> {
    if free(wanted) {
        return Ok(wanted);
    }
    if fixed {
        return Err(wanted);
    }
    for p in (1..=PORT_TRIES).filter_map(|i| wanted.checked_add(i)) {
        if free(p) {
            return Ok(p);
        }
    }
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
        .ok_or(wanted)
}

/// Ports that Tailscale Serve/Funnel already publishes on this computer (any app, foreground or
/// background), from `tailscale serve status --json`: every port under a `TCP` key.
pub fn serve_ports(v: &serde_json::Value) -> Vec<u16> {
    let mut out = Vec::new();
    fn walk(v: &serde_json::Value, out: &mut Vec<u16>) {
        if let Some(o) = v.as_object() {
            for (k, x) in o {
                if k == "TCP" {
                    if let Some(t) = x.as_object() {
                        out.extend(t.keys().filter_map(|p| p.parse::<u16>().ok()));
                    }
                } else {
                    walk(x, out);
                }
            }
        }
    }
    walk(v, &mut out);
    out.sort_unstable();
    out.dedup();
    out
}

// ---------- one Tailscale URL for the whole family ----------
//
// brain, Spaces, OpenBlocks, Lumina and WorkStudio publish on Funnel port 443, and only one can hold it. The app
// that takes it writes `~/.workstudio-family/funnel.json` (`{"owner": "<app>", "at": <ms>}`);
// every app checks that file from its watchdog and, if another app claimed the Funnel after it
// did, turns its own URL access off and says so on its card. That way taking the URL in one app
// gives it up in the other without the apps talking to each other. brain and Spaces have the
// same code (`remote.py`, `remote.rs`): keep the file, the names and the ports in step.

/// The local port each app's URL server listens on, to tell who is behind a Funnel.
pub fn app_of_port(port: u16, own: u16) -> Option<&'static str> {
    match port {
        p if p == own && own != 0 => Some(ME),
        8770 => Some("brain"),
        47991 => Some("spaces"),
        47890 => Some("openblocks"),
        47790 => Some("lumina"),
        8771..=8801 => Some("workstudio"),
        _ => None,
    }
}

/// The local ports that Serve/Funnel on port 443 proxies to (any app, foreground or background).
pub fn proxies_443(v: &serde_json::Value) -> Vec<u16> {
    let mut out = Vec::new();
    fn walk(v: &serde_json::Value, out: &mut Vec<u16>) {
        let Some(o) = v.as_object() else { return };
        for (k, x) in o {
            if k == "Web" {
                for (host, web) in x.as_object().into_iter().flatten() {
                    if !host.ends_with(":443") {
                        continue;
                    }
                    let handlers = web.get("Handlers").and_then(|h| h.as_object());
                    for h in handlers.into_iter().flatten().map(|(_, h)| h) {
                        if let Some(p) =
                            h.get("Proxy").and_then(|p| p.as_str()).and_then(proxy_port)
                        {
                            out.push(p);
                        }
                    }
                }
            } else {
                walk(x, out);
            }
        }
    }
    walk(v, &mut out);
    out
}

/// `http://127.0.0.1:8770/` → 8770.
fn proxy_port(target: &str) -> Option<u16> {
    let rest = target.split("://").last()?;
    let hostport = rest.split('/').next()?;
    hostport.rsplit(':').next()?.parse().ok()
}

/// Who publishes on Funnel port 443 now, from `tailscale serve status --json`: `None` = free,
/// otherwise the app (`brain`, `spaces`, `workstudio`, `openblocks`, `lumina`), the claim's owner when the
/// port says nothing, or `other`.
pub fn funnel_holder(v: &serde_json::Value, own: u16, claim: Option<&Claim>) -> Option<String> {
    if !serve_ports(v).contains(&443) {
        return None;
    }
    let by_port = proxies_443(v).into_iter().find_map(|p| app_of_port(p, own));
    Some(
        by_port
            .map(str::to_string)
            .or_else(|| claim.map(|c| c.owner.clone()).filter(|o| !o.is_empty()))
            .unwrap_or_else(|| "other".into()),
    )
}

fn tailscale_holder(own: u16) -> Option<String> {
    let bin = tool_path("tailscale")?;
    let mut cmd = Command::new(bin);
    cmd.args(["serve", "status", "--json"]);
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    let v = serde_json::from_slice::<serde_json::Value>(&out.stdout).ok()?;
    funnel_holder(&v, own, read_claim().as_ref())
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Claim {
    pub owner: String,
    /// Unix time in milliseconds.
    pub at: u64,
}

fn claim_path() -> PathBuf {
    crate::paths::home()
        .join(".workstudio-family")
        .join("funnel.json")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn read_claim() -> Option<Claim> {
    std::fs::read_to_string(claim_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

/// Marks the Funnel as WorkStudio's; returns the time written.
fn write_claim() -> u64 {
    let at = now_ms();
    let c = Claim {
        owner: ME.into(),
        at,
    };
    if let Ok(s) = serde_json::to_string(&c) {
        let _ = crate::paths::write_atomic(&claim_path(), &s);
    }
    at
}

/// Another app claimed the Funnel after we did (`mine` = when we claimed it; 0 = we never did).
pub fn displaced_by(claim: Option<&Claim>, mine: u64) -> Option<String> {
    let c = claim?;
    (mine != 0 && c.owner != ME && !c.owner.is_empty() && c.at > mine).then(|| c.owner.clone())
}

/// A Tailscale line saying the Funnel port is taken by another Funnel/Serve.
pub fn port_taken_in(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.contains("listener already exists for port")
        || (l.contains("port") && l.contains("is already serving"))
        || l.contains("address already in use")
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
fn tunnel_command(c: &Config, port: u16, funnel: u16) -> Option<Command> {
    let bin = tool_path(&c.mode)?;
    let target = format!("http://127.0.0.1:{port}");
    let mut cmd = Command::new(bin);
    match c.mode.as_str() {
        // Foreground: the Funnel lives as long as the process.
        "tailscale" => {
            cmd.args(["funnel", &format!("--https={funnel}"), &target]);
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

/// `https://<computer>.<tailnet>.ts.net` from `tailscale status --json`.
fn tailscale_base(funnel: u16) -> Option<String> {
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
    (!dns.is_empty()).then(|| {
        if funnel == 443 {
            format!("https://{dns}")
        } else {
            format!("https://{dns}:{funnel}")
        }
    })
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
    /// The local port the server really uses (0 = none yet).
    port: u16,
    /// The Funnel port of the running tunnel.
    funnel_port: u16,
    /// When WorkStudio claimed the Funnel (0 = it doesn't hold it).
    claimed_at: u64,
    /// The app that took the Funnel and so turned this URL access off.
    displaced_by: Option<String>,
    /// Why the server can't start (a code the UI translates, or the last line of its log).
    server_error: Option<String>,
    server_fails: u32,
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
    st.port = port;
    Ok(())
}

/// Picks a free port and starts the server there; a port that is taken and can't move is shown
/// on the card instead of retried in silence.
fn start_server(st: &mut State, c: &Config) -> anyhow::Result<u16> {
    let wanted = port();
    let fixed = c.mode == "named" || port_pinned();
    match pick_port(wanted, fixed, port_free) {
        Ok(p) => {
            if p != wanted {
                push_log(
                    st,
                    &format!("[workstudio] port {wanted} is taken by another program; using {p}"),
                );
            }
            st.server_error = None;
            spawn_server(st, p)?;
            Ok(p)
        }
        Err(p) => {
            st.port = 0;
            // The watchdog looks again in 30 s, without filling the log every 5 s.
            st.server_started = Some(Instant::now());
            st.server_error = Some(format!("port_busy:{p}"));
            push_log(
                st,
                &format!(
                    "[workstudio] port {p} is taken by another program and this mode can't move it"
                ),
            );
            anyhow::bail!("port_busy")
        }
    }
}

/// The last line the server wrote to its log (why it stopped).
fn server_last_error() -> Option<String> {
    let text = std::fs::read_to_string(crate::paths::logs_dir().join("remote-server.log")).ok()?;
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.chars().take(300).collect())
}

fn spawn_tunnel(st: &mut State, c: &Config, port: u16) -> anyhow::Result<()> {
    st.base = None;
    st.action_url = None;
    st.fatal = None;
    if c.mode == "local" {
        return Ok(());
    }
    if c.mode == "tailscale" {
        // Never take the Funnel from another app here: that is the user's choice (start(true)).
        if let Some(o) = tailscale_holder(port).filter(|o| o != ME) {
            st.fatal = Some(format!("funnel_taken:{o}"));
            push_log(
                st,
                &format!("[workstudio] the Tailscale URL (port 443) is in use by {o}"),
            );
            return Ok(());
        }
        st.funnel_port = FUNNEL_PORT;
        st.claimed_at = write_claim();
    }
    let mut cmd =
        tunnel_command(c, port, st.funnel_port).ok_or_else(|| anyhow::anyhow!("no tunnel"))?;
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
                if mode == "tailscale" && port_taken_in(&line) {
                    st.fatal = Some("funnel_taken:other".into());
                    continue;
                }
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
/// `takeover`: with Tailscale, take the URL from the app of the family that has it (it lets go of
/// it on its own when it sees the claim); without it, a taken URL shows on the card instead.
pub fn start(takeover: bool) -> anyhow::Result<()> {
    let mut c = ensure_token()?;
    anyhow::ensure!(MODES.contains(&c.mode.as_str()), "unknown mode {}", c.mode);
    if let Some(code) = missing(&c) {
        anyhow::bail!("{code}");
    }
    c.enabled = true;
    save(&c)?;
    let (server, tunnel) = {
        let mut st = state().lock().unwrap();
        st.generation += 1;
        st.log.clear();
        st.server_fails = 0;
        st.server_error = None;
        st.fatal = None;
        st.displaced_by = None;
        st.claimed_at = 0;
        (st.server.take(), st.tunnel.take())
    };
    stop_child(tunnel);
    stop_child(server);
    // If the other app doesn't let go, the server still starts and the card says who has the URL.
    let taken = if takeover && c.mode == "tailscale" {
        take_funnel()
    } else {
        Ok(())
    };
    let mut st = state().lock().unwrap();
    if !st.watchdog {
        st.watchdog = true;
        std::thread::spawn(watchdog);
    }
    // A taken port is shown on the card (status → server_error); the switch stays on so the
    // watchdog starts it as soon as the port is free.
    if let Ok(port) = start_server(&mut st, &c) {
        spawn_tunnel(&mut st, &c, port)?;
    }
    taken
}

/// Claims the Funnel and waits until the app that had it lets go (its watchdog sees the claim).
fn take_funnel() -> anyhow::Result<()> {
    let Some(other) = tailscale_holder(0).filter(|o| o != ME) else {
        return Ok(());
    };
    write_claim();
    let until = Instant::now() + TAKEOVER_WAIT;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1000));
        if tailscale_holder(0).filter(|o| o != ME).is_none() {
            return Ok(());
        }
    }
    // An older version of that app doesn't know the claim: the user turns it off there.
    anyhow::bail!("funnel_kept:{other}")
}

/// Turns the access off (and remembers it).
pub fn stop() -> anyhow::Result<()> {
    let mut c = load();
    c.enabled = false;
    save(&c)?;
    shutdown();
    if read_claim().map(|c| c.owner == ME).unwrap_or(false) {
        let _ = std::fs::remove_file(claim_path());
    }
    Ok(())
}

/// Stops the processes without changing the setting (WorkStudio is quitting).
pub fn shutdown() {
    let (server, tunnel) = {
        let mut st = state().lock().unwrap();
        st.generation += 1;
        st.base = None;
        st.action_url = None;
        st.port = 0;
        st.server_error = None;
        st.claimed_at = 0;
        (st.server.take(), st.tunnel.take())
    };
    stop_child(tunnel);
    stop_child(server);
}

/// At startup: turns the access back on if the user left it on.
pub fn boot() {
    if load().enabled {
        std::thread::spawn(|| {
            // The server starts every app's MCP: none of them until the folders are settled.
            crate::permissions::prime();
            if let Err(e) = start(false) {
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
            // The same port when it is free again, so the tunnel keeps pointing at it.
            let p = st.port;
            let c = load();
            if p != 0 && port_free(p) {
                let _ = spawn_server(&mut st, p);
            } else if let Ok(p) = start_server(&mut st, &c) {
                if c.mode != "local" {
                    let t = st.tunnel.take();
                    drop(st);
                    stop_child(t);
                    let mut st = state().lock().unwrap();
                    let _ = spawn_tunnel(&mut st, &c, p);
                }
            }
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
/// never a tunnel that failed for a reason reintentar won't fix. A server that dies right after
/// starting (its port was taken, say) moves to a free port; after a few quick failures in a row
/// it stops and the card shows why, instead of trying forever in silence.
fn watchdog() {
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let c = load();
        if !c.enabled {
            continue;
        }
        let mine = state().lock().unwrap().claimed_at;
        if let Some(app) = displaced_by(read_claim().as_ref(), mine) {
            // Another app of the family took the Tailscale URL: let go of it and say so.
            let mut c = c;
            c.enabled = false;
            let _ = save(&c);
            shutdown();
            let mut st = state().lock().unwrap();
            push_log(
                &mut st,
                &format!("[workstudio] {app} took the Tailscale URL: URL access is off"),
            );
            st.displaced_by = Some(app);
            continue;
        }
        let mut st = state().lock().unwrap();
        let old = |t: Option<Instant>| {
            t.map(|t| t.elapsed() > Duration::from_secs(30))
                .unwrap_or(true)
        };
        let mut restart_tunnel = false;
        if st.server.is_some() && exited(&mut st.server) {
            let quick = st
                .server_started
                .map(|t| t.elapsed() < QUICK_EXIT)
                .unwrap_or(false);
            st.server = None;
            if quick {
                st.server_fails += 1;
                let why = server_last_error().unwrap_or_else(|| "exited".into());
                push_log(
                    &mut st,
                    &format!("[workstudio] the MCP server stopped right away: {why}"),
                );
                if st.server_fails >= MAX_SERVER_FAILS {
                    st.server_error = Some(why);
                    push_log(
                        &mut st,
                        "[workstudio] not trying again: see the error on the card",
                    );
                }
            } else {
                st.server_fails = 0;
            }
            st.server_started = Some(Instant::now());
        }
        let may_start = st
            .server_error
            .as_deref()
            .map(|e| e.starts_with("port_busy"))
            .unwrap_or(true)
            && st.server_fails < MAX_SERVER_FAILS;
        if st.server.is_none() && may_start && (st.server_fails > 0 || old(st.server_started)) {
            let before = st.port;
            push_log(&mut st, "[workstudio] starting the MCP server again");
            if let Ok(p) = start_server(&mut st, &c) {
                restart_tunnel = p != before;
            }
        }
        let port = st.port;
        if c.mode != "local"
            && port != 0
            && st.fatal.is_none()
            && missing(&c).is_none()
            && (restart_tunnel || (exited(&mut st.tunnel) && old(st.tunnel_started)))
        {
            push_log(&mut st, "[workstudio] opening the tunnel again");
            let t = st.tunnel.take();
            drop(st);
            stop_child(t);
            let mut st = state().lock().unwrap();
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
    /// Why the local server can't run: `port_busy:<port>` or the last line of its log.
    pub server_error: String,
    /// The port the user (or the default) asked for, when the server had to use another one.
    pub wanted_port: u16,
    pub missing: String,
    /// The app of the family that took the Tailscale URL and so turned this access off.
    pub displaced_by: String,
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
    let wanted = port();
    let (
        server_running,
        tunnel_running,
        mut base,
        action_url,
        fatal,
        log,
        live_port,
        funnel,
        server_error,
        displaced,
    ) = {
        let mut st = state().lock().unwrap();
        let s = !exited(&mut st.server);
        let t = !exited(&mut st.tunnel);
        (
            s,
            t,
            st.base.clone(),
            st.action_url.clone().unwrap_or_default(),
            st.fatal.clone().unwrap_or_default(),
            st.log
                .iter()
                .rev()
                .take(40)
                .rev()
                .cloned()
                .collect::<Vec<String>>(),
            st.port,
            st.funnel_port,
            st.server_error.clone().unwrap_or_default(),
            st.displaced_by.clone().unwrap_or_default(),
        )
    };
    let port = if live_port != 0 { live_port } else { wanted };
    let funnel = if funnel != 0 { funnel } else { FUNNEL_PORT };
    if c.enabled && tunnel_running {
        match c.mode.as_str() {
            "tailscale" if base.is_none() => {
                base = tailscale_base(funnel);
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
        funnel_port: funnel,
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
        server_error,
        wanted_port: if port != wanted { wanted } else { 0 },
        missing: missing(&c).unwrap_or("").into(),
        displaced_by: displaced,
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

/// Do these two settings give the same tunnel?
fn same_tunnel(a: &Config, b: &Config) -> bool {
    let key = |c: &Config| {
        [
            c.mode.clone(),
            c.ngrok_authtoken.clone(),
            c.ngrok_domain.clone(),
            c.cf_token.clone(),
            c.cf_hostname.clone(),
        ]
    };
    key(a) == key(b)
}

/// Saves settings; if the access is on, it restarts with them.
pub fn update(ch: Changes) -> anyhow::Result<()> {
    let mut c = load();
    let before = c.clone();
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
    // read_only is read on every request: restarting for it would cut the tunnel, and a quick one
    // would come back with another URL. Everything else needs a new server or tunnel.
    if c.enabled && !same_tunnel(&before, &c) {
        start(false)?;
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
                "Available on the internet:\nhttps://pc.tail1234.ts.net/",
                "tailscale"
            )
            .as_deref(),
            Some("https://pc.tail1234.ts.net")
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
    fn a_taken_port_moves_unless_it_is_fixed() {
        let taken = [8771u16, 8772];
        let free = |p: u16| !taken.contains(&p);
        assert_eq!(pick_port(8771, false, free), Ok(8773));
        assert_eq!(pick_port(8771, true, free), Err(8771));
        assert_eq!(pick_port(8780, true, free), Ok(8780));
        // Everything near it taken: the system gives one.
        let p = pick_port(8771, false, |p| p > 9000).unwrap();
        assert!(p > 0);
    }

    #[test]
    fn a_really_taken_port_is_seen() {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let p = l.local_addr().unwrap().port();
        assert!(!port_free(p));
        let got = pick_port(p, false, port_free).unwrap();
        assert_ne!(got, p);
    }

    #[test]
    fn who_holds_the_tailscale_url() {
        let none = serde_json::json!({});
        assert_eq!(funnel_holder(&none, 0, None), None);
        // brain in the foreground, on 443.
        let brain = serde_json::json!({"Foreground": {"abc": {
            "TCP": {"443": {"HTTPS": true}},
            "Web": {"pc.tail.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8770"}}}},
            "AllowFunnel": {"pc.tail.ts.net:443": true}
        }}});
        assert_eq!(funnel_holder(&brain, 0, None).as_deref(), Some("brain"));
        // Our own server on a moved port.
        let ws = serde_json::json!({
            "TCP": {"443": {"HTTPS": true}},
            "Web": {"pc.tail.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9123/"}}}}
        });
        assert_eq!(
            funnel_holder(&ws, 9123, None).as_deref(),
            Some("workstudio")
        );
        let claim = Claim {
            owner: "spaces".into(),
            at: 1,
        };
        assert_eq!(
            funnel_holder(&ws, 0, Some(&claim)).as_deref(),
            Some("spaces")
        );
        assert_eq!(funnel_holder(&ws, 0, None).as_deref(), Some("other"));
        for (port, app) in [(47991, "spaces"), (47890, "openblocks"), (47790, "lumina")] {
            assert_eq!(app_of_port(port, 8771), Some(app));
        }
        // Another Funnel port doesn't take ours.
        let other_port = serde_json::json!({"TCP": {"8443": {"HTTPS": true}}});
        assert_eq!(funnel_holder(&other_port, 0, None), None);
    }

    #[test]
    fn a_newer_claim_from_another_app_lets_go() {
        let c = |owner: &str, at| Claim {
            owner: owner.into(),
            at,
        };
        assert_eq!(
            displaced_by(Some(&c("brain", 20)), 10).as_deref(),
            Some("brain")
        );
        assert_eq!(displaced_by(Some(&c("brain", 5)), 10), None);
        assert_eq!(displaced_by(Some(&c("workstudio", 20)), 10), None);
        // Never held it: nothing to let go of.
        assert_eq!(displaced_by(Some(&c("brain", 20)), 0), None);
        assert_eq!(displaced_by(None, 10), None);
    }

    #[test]
    fn serve_ports_and_taken_lines() {
        let v = serde_json::json!({
            "TCP": {"443": {"HTTPS": true}},
            "Web": {"pc.tail.ts.net:443": {}},
            "Foreground": {"abc": {"TCP": {"8443": {"HTTPS": true}}}}
        });
        assert_eq!(serve_ports(&v), vec![443, 8443]);
        assert!(port_taken_in(
            "error: foreground listener already exists for port 8443"
        ));
        assert!(port_taken_in(
            "want to serve \"tcp\", but port 8443 is already serving \"https\""
        ));
        assert!(!port_taken_in("Available on the internet:"));
    }

    #[test]
    fn tokens_are_long_and_different() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 48);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn read_only_keeps_the_tunnel() {
        let a = Config::default();
        let mut b = a.clone();
        b.read_only = !a.read_only;
        assert!(same_tunnel(&a, &b));
        b.mode = "quick".into();
        assert!(!same_tunnel(&a, &b));
    }

    #[test]
    fn hosts_are_cleaned() {
        assert_eq!(clean_host(" https://mcp.example.com/ "), "mcp.example.com");
    }
}
