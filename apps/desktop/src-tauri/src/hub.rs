//! One MCP server for every agent: `workstudio mcp` starts the servers of the user's apps (brain,
//! Lumina, OpenCue and the ones added by hand), merges their tools under one name and routes each call
//! to the server it came from. Agents see a single server instead of a long list.
//!
//! Tools are exposed as `<server>__<tool>` (brain and OpenCue both have `read_file`, for example).
//! `--only brain,lumina,web` limits the hub to some servers; `web` adds WorkStudio's own web tools.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PROTOCOL: &str = "2025-06-18";

/// A running MCP server we talk to over stdio.
pub struct McpChild {
    pub name: String,
    proc: Mutex<Child>,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, Sender<Value>>>>,
    next: AtomicU64,
    pub instructions: String,
    pub tools: Vec<Value>,
}

impl Drop for McpChild {
    fn drop(&mut self) {
        if let Ok(mut p) = self.proc.lock() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}

fn write_line(w: &Mutex<ChildStdin>, msg: &Value) -> std::io::Result<()> {
    let mut w = w.lock().unwrap();
    writeln!(w, "{msg}")?;
    w.flush()
}

impl McpChild {
    pub fn start(s: &crate::mcp::Server, timeout: Duration) -> anyhow::Result<McpChild> {
        anyhow::ensure!(!s.is_http(), "{}: HTTP servers are not proxied", s.name);
        let log = crate::paths::logs_dir().join(format!("mcp-{}.log", s.name));
        let err = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());
        let mut cmd = Command::new(&s.command);
        // Never the folder of whoever started the hub: a chat in ~/Desktop runs Claude Code
        // there, and every MCP server (brain, Lumina, OpenBlocks…) that inherited it made macOS ask
        // for the Desktop again, once per process and per message.
        cmd.args(&s.args)
            .current_dir(crate::paths::home())
            .envs(&s.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(err);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut proc = cmd.spawn()?;
        let stdin = Arc::new(Mutex::new(
            proc.stdin
                .take()
                .ok_or_else(|| anyhow::anyhow!("no stdin"))?,
        ));
        let stdout = proc
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("no stdout"))?;
        let pending: Arc<Mutex<HashMap<u64, Sender<Value>>>> = Arc::default();
        {
            let pending = pending.clone();
            let stdin = stdin.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
                        continue;
                    };
                    match (msg.get("id"), msg.get("method").and_then(|m| m.as_str())) {
                        // An answer to one of our requests.
                        (Some(id), None) => {
                            if let Some(tx) = id
                                .as_u64()
                                .and_then(|id| pending.lock().unwrap().remove(&id))
                            {
                                let _ = tx.send(msg);
                            }
                        }
                        // A request from the server.
                        (Some(id), Some(method)) => {
                            let reply = match method {
                                "ping" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
                                "roots/list" => {
                                    json!({"jsonrpc": "2.0", "id": id, "result": {"roots": []}})
                                }
                                _ => {
                                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "not supported by WorkStudio"}})
                                }
                            };
                            let _ = write_line(&stdin, &reply);
                        }
                        _ => {}
                    }
                }
                // The server is gone: dropping the senders wakes every waiting call.
                pending.lock().unwrap().clear();
            });
        }
        let mut child = McpChild {
            name: s.name.clone(),
            proc: Mutex::new(proc),
            stdin,
            pending,
            next: AtomicU64::new(1),
            instructions: String::new(),
            tools: Vec::new(),
        };
        let init = child.request(
            "initialize",
            json!({"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "ai-workstudio", "version": env!("CARGO_PKG_VERSION")}}),
            timeout,
        )?;
        child.instructions = init
            .get("instructions")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        child.notify("notifications/initialized", json!({}))?;
        let mut cursor: Option<String> = None;
        loop {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let r = child.request("tools/list", params, timeout)?;
            if let Some(list) = r.get("tools").and_then(|t| t.as_array()) {
                child.tools.extend(list.iter().cloned());
            }
            cursor = r
                .get("nextCursor")
                .and_then(|c| c.as_str())
                .map(String::from);
            if cursor.is_none() {
                break;
            }
        }
        Ok(child)
    }

    fn notify(&self, method: &str, params: Value) -> anyhow::Result<()> {
        write_line(
            &self.stdin,
            &json!({"jsonrpc": "2.0", "method": method, "params": params}),
        )?;
        Ok(())
    }

    fn request(&self, method: &str, params: Value, timeout: Duration) -> anyhow::Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = channel();
        self.pending.lock().unwrap().insert(id, tx);
        write_line(
            &self.stdin,
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        )?;
        match rx.recv_timeout(timeout) {
            Ok(msg) => {
                if let Some(err) = msg.get("error") {
                    anyhow::bail!(
                        "{}: {}",
                        self.name,
                        err.get("message")
                            .and_then(|m| m.as_str())
                            .unwrap_or("error")
                    );
                }
                Ok(msg.get("result").cloned().unwrap_or(json!({})))
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                self.pending.lock().unwrap().remove(&id);
                anyhow::bail!("{}: no answer to {method}", self.name)
            }
            Err(_) => anyhow::bail!("{}: the server closed", self.name),
        }
    }

    pub fn call(&self, tool: &str, args: Value, timeout: Duration) -> anyhow::Result<Value> {
        self.request(
            "tools/call",
            json!({"name": tool, "arguments": args}),
            timeout,
        )
    }
}

/// Where an exposed tool goes.
enum Route {
    Child(usize, String),
    Web(&'static str),
}

pub struct Hub {
    children: Vec<McpChild>,
    routes: HashMap<String, Route>,
    pub tools: Vec<Value>,
    pub instructions: String,
    pub problems: Vec<String>,
}

fn exposed_name(server: &str, tool: &str, taken: &HashMap<String, Route>) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    let mut n = format!("{}__{}", clean(server), clean(tool));
    if n.len() > 64 {
        n.truncate(64);
    }
    let base = n.clone();
    let mut i = 2;
    while taken.contains_key(&n) {
        let suffix = format!("_{i}");
        n = format!("{}{}", &base[..base.len().min(64 - suffix.len())], suffix);
        i += 1;
    }
    n
}

impl Hub {
    /// Starts the selected servers in parallel. `only`: server names, plus "web" for the web tools.
    pub fn start(only: Option<&[String]>) -> Hub {
        let want = |name: &str| only.map(|o| o.iter().any(|x| x == name)).unwrap_or(true);
        // Without `--only` (other AIs, terminals, URL access) the hub follows MCP → Use with another
        // AI: the family apps can be left out. The chat always says which servers it wants.
        let base = if only.is_some() {
            crate::mcp::active()
        } else {
            crate::mcp::shared()
        };
        let list: Vec<crate::mcp::Server> = base
            .into_iter()
            .filter(|s| !s.is_http() && want(&s.name))
            .collect();
        let handles: Vec<_> = list
            .into_iter()
            .map(|s| {
                std::thread::spawn(move || {
                    let r = McpChild::start(&s, Duration::from_secs(40));
                    (s.name.clone(), r)
                })
            })
            .collect();
        let mut hub = Hub {
            children: Vec::new(),
            routes: HashMap::new(),
            tools: Vec::new(),
            instructions: String::new(),
            problems: Vec::new(),
        };
        let mut parts = vec![
            "AI WorkStudio joins the tools of the user's apps in this one server. Each tool name starts with the app it belongs to: brain__* (the user's knowledge base and memory), lumina__* (meetings, transcripts and notes), opencue__* (the user's OpenCue agents) and web__* (web search and pages).".to_string(),
        ];
        for h in handles {
            let Ok((name, r)) = h.join() else { continue };
            match r {
                Ok(c) => {
                    let idx = hub.children.len();
                    for t in &c.tools {
                        let Some(orig) = t.get("name").and_then(|n| n.as_str()) else {
                            continue;
                        };
                        let exp = exposed_name(&c.name, orig, &hub.routes);
                        let mut t2 = t.clone();
                        t2["name"] = json!(exp);
                        let desc = t.get("description").and_then(|d| d.as_str()).unwrap_or("");
                        t2["description"] = json!(format!("[{}] {desc}", c.name));
                        hub.tools.push(t2);
                        hub.routes.insert(exp, Route::Child(idx, orig.to_string()));
                    }
                    if !c.instructions.trim().is_empty() {
                        parts.push(format!(
                            "## {} (tools {}__*)\n{}",
                            c.name,
                            c.name,
                            c.instructions.trim()
                        ));
                    }
                    hub.children.push(c);
                }
                Err(e) => hub.problems.push(format!("{name}: {e}")),
            }
        }
        if only.map(|o| o.iter().any(|x| x == "web")).unwrap_or(false) {
            for t in crate::web::tool_defs() {
                let name = t["name"].as_str().unwrap_or("").to_string();
                let route = if name == "web__search" {
                    Route::Web("search")
                } else {
                    Route::Web("fetch")
                };
                hub.routes.insert(name, route);
                hub.tools.push(t);
            }
        }
        hub.instructions = parts.join("\n\n");
        hub
    }

    /// Runs a tool and returns an MCP CallToolResult.
    pub fn call(&self, name: &str, args: Value) -> Value {
        let err = |m: String| json!({"content": [{"type": "text", "text": m}], "isError": true});
        match self.routes.get(name) {
            Some(Route::Child(i, orig)) => {
                match self.children[*i].call(orig, args, Duration::from_secs(900)) {
                    Ok(v) => v,
                    Err(e) => err(e.to_string()),
                }
            }
            Some(Route::Web(which)) => {
                let r = if *which == "search" {
                    crate::web::search(
                        args.get("query").and_then(|q| q.as_str()).unwrap_or(""),
                        args.get("max_results")
                            .and_then(|n| n.as_u64())
                            .unwrap_or(8) as usize,
                    )
                } else {
                    crate::web::fetch(
                        args.get("url").and_then(|q| q.as_str()).unwrap_or(""),
                        args.get("offset").and_then(|n| n.as_u64()).unwrap_or(0) as usize,
                    )
                };
                match r {
                    Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                    Err(e) => err(e.to_string()),
                }
            }
            None => err(format!("Unknown tool {name}")),
        }
    }
}

/// True when a tool only reads: its `readOnlyHint` annotation says so or, without one, its name
/// starts like a read (list_, read_, get_, search…). Used by the URL access in read-only mode.
pub fn read_only_tool(t: &Value) -> bool {
    if let Some(h) = t
        .pointer("/annotations/readOnlyHint")
        .and_then(|v| v.as_bool())
    {
        return h;
    }
    let name = t.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let tool = name.split_once("__").map(|(_, t)| t).unwrap_or(name);
    const PREFIXES: &[&str] = &[
        "list_",
        "read_",
        "get_",
        "search",
        "find_",
        "inspect_",
        "view_",
        "show_",
        "lookup",
        "query_",
        "describe_",
    ];
    const EXACT: &[&str] = &[
        "list",
        "search",
        "vault_overview",
        "file_history",
        "memory_history",
        "distill_skill",
    ];
    PREFIXES.iter().any(|p| tool.starts_with(p)) || EXACT.contains(&tool)
}

impl Hub {
    /// The tools a client sees (only the read-only ones when `read_only`).
    pub fn visible_tools(&self, read_only: bool) -> Vec<Value> {
        self.tools
            .iter()
            .filter(|t| !read_only || read_only_tool(t))
            .cloned()
            .collect()
    }

    fn allowed(&self, name: &str, read_only: bool) -> bool {
        !read_only
            || self
                .tools
                .iter()
                .any(|t| t.get("name").and_then(|n| n.as_str()) == Some(name) && read_only_tool(t))
    }
}

/// The answer to one JSON-RPC request (everything but `tools/call`, which can take long).
fn answer(hub: &Hub, id: Value, method: &str, params: &Value, read_only: bool) -> Value {
    match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(PROTOCOL)
                .to_string();
            json!({"jsonrpc": "2.0", "id": id, "result": {
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "workstudio", "version": env!("CARGO_PKG_VERSION")},
                "instructions": hub.instructions,
            }})
        }
        "ping" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
        "tools/list" => {
            json!({"jsonrpc": "2.0", "id": id, "result": {"tools": hub.visible_tools(read_only)}})
        }
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let r = if hub.allowed(name, read_only) {
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                hub.call(name, args)
            } else {
                json!({"content": [{"type": "text", "text": format!("{name} is not available: WorkStudio's URL access is read-only (MCP → Use with another AI).")}], "isError": true})
            };
            json!({"jsonrpc": "2.0", "id": id, "result": r})
        }
        "resources/list" => json!({"jsonrpc": "2.0", "id": id, "result": {"resources": []}}),
        "prompts/list" => json!({"jsonrpc": "2.0", "id": id, "result": {"prompts": []}}),
        _ => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}})
        }
    }
}

fn parse_only(args: &[String]) -> Option<Vec<String>> {
    args.iter()
        .position(|a| a == "--only")
        .and_then(|i| args.get(i + 1))
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        })
}

/// `workstudio mcp [--only a,b] [--http]`: the hub as an MCP server on stdin/stdout, or over HTTP
/// for the URL access (see `remote.rs`).
pub fn serve(args: &[String]) {
    crate::shellenv::extend_path();
    // Claude Code starts the hub in the chat's working folder (it can be ~/Desktop or
    // ~/Documents): the hub doesn't need it, and staying there makes macOS ask for that folder.
    let _ = std::env::set_current_dir(crate::paths::home());
    if args.iter().any(|a| a == "--http") {
        let port = args
            .iter()
            .position(|a| a == "--port")
            .and_then(|i| args.get(i + 1))
            .and_then(|p| p.parse().ok())
            .unwrap_or_else(crate::remote::port);
        if let Err(e) = serve_http(port) {
            eprintln!("workstudio mcp --http: {e}");
            std::process::exit(1);
        }
        return;
    }
    let only = parse_only(args);
    let hub = Arc::new(Hub::start(only.as_deref()));
    for p in &hub.problems {
        eprintln!("workstudio mcp: {p}");
    }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let send = |out: &Arc<Mutex<std::io::Stdout>>, v: Value| {
        let mut o = out.lock().unwrap();
        let _ = writeln!(o, "{v}");
        let _ = o.flush();
    };
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let Some(id) = msg.get("id").cloned() else {
            continue; // notifications
        };
        let method = msg
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        if method == "tools/call" {
            let hub = hub.clone();
            let out = out.clone();
            std::thread::spawn(move || send(&out, answer(&hub, id, &method, &params, false)));
        } else {
            send(&out, answer(&hub, id, &method, &params, false));
        }
    }
}

// ---------- HTTP (URL access) ----------

const MAX_BODY: usize = 4 * 1024 * 1024;
/// The whole request (headers, chunk sizes and body): anyone can reach this before the token check.
const MAX_REQUEST: u64 = MAX_BODY as u64 + 256 * 1024;

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &mut std::net::TcpStream) -> Option<Request> {
    use std::io::Read;
    let mut r = BufReader::new(stream.try_clone().ok()?.take(MAX_REQUEST));
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        if headers.len() > 100 {
            return None;
        }
    }
    let mut body = Vec::new();
    let chunked = headers
        .get("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    if chunked {
        loop {
            let mut size = String::new();
            r.read_line(&mut size).ok()?;
            let n = usize::from_str_radix(size.trim().split(';').next()?.trim(), 16).ok()?;
            if n == 0 {
                let mut end = String::new();
                let _ = r.read_line(&mut end);
                break;
            }
            if n > MAX_BODY - body.len() {
                return None;
            }
            let mut chunk = vec![0; n];
            r.read_exact(&mut chunk).ok()?;
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            r.read_exact(&mut crlf).ok()?;
        }
    } else if let Some(n) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if n > MAX_BODY {
            return None;
        }
        body = vec![0; n];
        r.read_exact(&mut body).ok()?;
    }
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

fn respond(
    stream: &mut std::net::TcpStream,
    code: u16,
    reason: &str,
    extra: &[(&str, &str)],
    body: &str,
) {
    let mut head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n",
        body.len()
    );
    if !body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

/// Compares without stopping at the first different byte, so timing says nothing about the token.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// True when the request carries the current token: in the path (`/<token>/mcp`) or as
/// `Authorization: Bearer <token>` on `/mcp`. The token is read on every request, so making a new
/// one cuts the old URL at once.
fn authorized(req: &Request, token: &str) -> bool {
    if token.len() < 16 {
        return false;
    }
    let path = req
        .path
        .split('?')
        .next()
        .unwrap_or("")
        .trim_end_matches('/');
    if let Some(rest) = path.strip_prefix('/') {
        if let Some((t, tail)) = rest.split_once('/') {
            if tail == "mcp" && same(t, token) {
                return true;
            }
        }
        if rest == "mcp" {
            if let Some(b) = req
                .headers
                .get("authorization")
                .and_then(|v| v.split_once(' '))
                .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
                .map(|(_, b)| b)
            {
                return same(b.trim(), token);
            }
        }
    }
    false
}

fn handle_http(hub: &Hub, mut stream: std::net::TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let Some(req) = read_request(&mut stream) else {
        respond(&mut stream, 400, "Bad Request", &[], "");
        return;
    };
    let cfg = crate::remote::load();
    if !authorized(&req, &cfg.token) {
        // Same answer as a page that doesn't exist: the URL says nothing without the token.
        respond(&mut stream, 404, "Not Found", &[], "");
        return;
    }
    if req.method != "POST" {
        // No Server-Sent Events: quick tunnels don't carry them, and every answer fits in the POST.
        respond(
            &mut stream,
            405,
            "Method Not Allowed",
            &[("Allow", "POST")],
            "",
        );
        return;
    }
    let Ok(msg) = serde_json::from_slice::<Value>(&req.body) else {
        let e = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}});
        respond(&mut stream, 400, "Bad Request", &[], &e.to_string());
        return;
    };
    let one = |m: &Value| -> Option<Value> {
        let id = m.get("id").cloned()?;
        let method = m.get("method").and_then(|x| x.as_str()).unwrap_or("");
        let params = m.get("params").cloned().unwrap_or(json!({}));
        Some(answer(hub, id, method, &params, cfg.read_only))
    };
    let out: Option<Value> = match &msg {
        Value::Array(list) => {
            let r: Vec<Value> = list.iter().filter_map(one).collect();
            (!r.is_empty()).then_some(Value::Array(r))
        }
        m => one(m),
    };
    match out {
        Some(v) => respond(&mut stream, 200, "OK", &[], &v.to_string()),
        None => respond(&mut stream, 202, "Accepted", &[], ""),
    }
}

/// The hub over Streamable HTTP, stateless and with JSON answers, on 127.0.0.1 only. A tunnel
/// (Tailscale Funnel, ngrok, Cloudflare) publishes it; the token keeps everyone else out.
pub fn serve_http(port: u16) -> anyhow::Result<()> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    let hub = Arc::new(Hub::start(None));
    for p in &hub.problems {
        eprintln!("workstudio mcp: {p}");
    }
    eprintln!(
        "workstudio mcp: {} tools on http://127.0.0.1:{port} (read-only: {})",
        hub.tools.len(),
        crate::remote::load().read_only
    );
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let hub = hub.clone();
        std::thread::spawn(move || handle_http(&hub, stream));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_prefixed_and_unique() {
        let mut taken = HashMap::new();
        let a = exposed_name("brain", "read_file", &taken);
        assert_eq!(a, "brain__read_file");
        taken.insert(a, Route::Web("search"));
        assert_eq!(
            exposed_name("brain", "read_file", &taken),
            "brain__read_file_2"
        );
        let long = exposed_name("brain", &"x".repeat(80), &HashMap::new());
        assert!(long.len() <= 64);
    }

    #[test]
    fn read_only_tools() {
        assert!(read_only_tool(&json!({"name": "brain__read_file"})));
        assert!(read_only_tool(&json!({"name": "brain__search_knowledge"})));
        assert!(read_only_tool(&json!({"name": "brain__vault_overview"})));
        assert!(!read_only_tool(&json!({"name": "brain__write_file"})));
        assert!(!read_only_tool(&json!({"name": "opencue__send_to_agent"})));
        assert!(read_only_tool(
            &json!({"name": "x__do", "annotations": {"readOnlyHint": true}})
        ));
        assert!(!read_only_tool(
            &json!({"name": "x__list_things", "annotations": {"readOnlyHint": false}})
        ));
    }

    fn req(path: &str, auth: Option<&str>) -> Request {
        let mut headers = HashMap::new();
        if let Some(a) = auth {
            headers.insert("authorization".to_string(), a.to_string());
        }
        Request {
            method: "POST".into(),
            path: path.into(),
            headers,
            body: Vec::new(),
        }
    }

    #[test]
    fn token_in_path_or_header() {
        let t = "0123456789abcdef0123456789abcdef";
        assert!(authorized(&req(&format!("/{t}/mcp"), None), t));
        assert!(authorized(&req(&format!("/{t}/mcp/"), None), t));
        assert!(authorized(&req("/mcp", Some(&format!("Bearer {t}"))), t));
        assert!(!authorized(&req("/mcp", None), t));
        assert!(!authorized(
            &req("/wrong0123456789abcdef0123456789/mcp", None),
            t
        ));
        assert!(!authorized(&req(&format!("/{t}/other"), None), t));
        assert!(!authorized(&req("/x/mcp", None), "short"));
    }
}
