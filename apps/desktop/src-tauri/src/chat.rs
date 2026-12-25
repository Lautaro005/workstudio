//! The chat: one conversation view over the models the user already has. The agent CLIs (Claude
//! Code, Codex, Gemini) run headless with their own login and get the WorkStudio hub as their only
//! MCP server; Ollama models run here with the hub's tools; OpenCue agents answer through OpenCue's
//! own `send_to_agent` (picked in the model menu or @mentioned in a message). The pills choose what
//! the hub carries: brain, Lumina and the web tools. Chats can belong to a project, work in a folder
//! (read-only or editing), carry attached files and use skills; `prompt.rs` builds the system prompt.

use crate::hub::{Hub, McpChild};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ToolUse {
    pub name: String,
    pub ok: bool,
    /// What it worked on: a file, a query, a command.
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Attachment {
    pub name: String,
    pub path: String,
    /// "text" | "image" | "pdf" | "file"
    pub kind: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Msg {
    /// "user" | "assistant"
    pub role: String,
    pub text: String,
    pub ts: u64,
    pub model: String,
    pub tools: Vec<ToolUse>,
    pub error: bool,
    pub files: Vec<Attachment>,
    /// The model's visible reasoning, when it shares it.
    pub thinking: String,
    /// OpenCue agent the message was handed to with @name.
    pub agent: String,
    /// Skills that were on for this message (names).
    pub skills: Vec<String>,
    /// A note for the user about this answer (the conversation was compacted).
    pub notice: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub created: u64,
    pub updated: u64,
    pub model: String,
    pub tools: Vec<String>,
    pub messages: Vec<Msg>,
    /// Project id ("" = none).
    pub project: String,
    /// Working folder ("" = none) and "read" | "edit".
    pub folder: String,
    pub mode: String,
    /// SKILL.md paths switched on in this chat.
    pub skills: Vec<String>,
    /// Summary of `messages[..summary_upto]`, sent instead of them once the conversation outgrew
    /// a local model's context (autocompact).
    pub summary: String,
    pub summary_upto: usize,
    /// How full the context was on the last answer, in tokens (0 = unknown).
    pub ctx_used: usize,
    pub ctx_window: usize,
    /// From how many tokens the conversation gets summarized (autocompact); 0 = never (the
    /// models behind Claude Code, Codex and Gemini).
    pub ctx_auto: usize,
    /// What `ctx_used` is made of, and whether the model reported it (else it's an estimate).
    pub ctx_parts: crate::context::Parts,
    pub ctx_real: bool,
    /// Settings for local models (Ollama and llama.cpp) in this chat: thinking, sampling, tools.
    pub params: Params,
}

/// How a local model (Ollama or llama.cpp) answers in a chat. Empty fields leave the model's
/// own defaults (what its Modelfile or llama-server's flags say).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Params {
    /// "" = the model decides, "on", "off", or an effort for the models that take one
    /// ("low" | "medium" | "high", like gpt-oss).
    pub think: String,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<u32>,
    pub min_p: Option<f64>,
    pub repeat_penalty: Option<f64>,
    /// Most tokens per answer.
    pub max_tokens: Option<u32>,
    pub seed: Option<i64>,
    /// true = the model gets no tools in this chat (neither the apps' nor the file tools).
    pub no_tools: bool,
}

impl Params {
    /// Out-of-range values are clamped instead of failing the request.
    pub fn clean(mut self) -> Params {
        let fin =
            |v: Option<f64>, lo: f64, hi: f64| v.filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi));
        self.temperature = fin(self.temperature, 0.0, 2.0);
        self.top_p = fin(self.top_p, 0.0, 1.0);
        self.min_p = fin(self.min_p, 0.0, 1.0);
        self.repeat_penalty = fin(self.repeat_penalty, 0.0, 2.0);
        self.top_k = self.top_k.map(|k| k.min(1000));
        self.max_tokens = self.max_tokens.filter(|n| *n > 0).map(|n| n.min(1_000_000));
        if !matches!(
            self.think.as_str(),
            "" | "on" | "off" | "low" | "medium" | "high"
        ) {
            self.think.clear();
        }
        self
    }

    /// Ollama's `options` (with the context window) and `think`.
    fn ollama(&self, body: &mut Value, num_ctx: usize) {
        let mut o = serde_json::Map::new();
        if num_ctx > 0 {
            o.insert("num_ctx".into(), json!(num_ctx));
        }
        let mut put = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                o.insert(k.into(), v);
            }
        };
        put("temperature", self.temperature.map(|v| json!(v)));
        put("top_p", self.top_p.map(|v| json!(v)));
        put("top_k", self.top_k.map(|v| json!(v)));
        put("min_p", self.min_p.map(|v| json!(v)));
        put("repeat_penalty", self.repeat_penalty.map(|v| json!(v)));
        put("num_predict", self.max_tokens.map(|v| json!(v)));
        put("seed", self.seed.map(|v| json!(v)));
        if !o.is_empty() {
            body["options"] = Value::Object(o);
        }
        match self.think.as_str() {
            "on" => body["think"] = json!(true),
            "off" => body["think"] = json!(false),
            "low" | "medium" | "high" => body["think"] = json!(self.think),
            _ => {}
        }
    }

    /// llama-server's `/v1/chat/completions` fields. Thinking goes to the chat template
    /// (`enable_thinking` for Qwen-style templates, `reasoning_effort` for gpt-oss).
    fn openai(&self, body: &mut Value) {
        let mut put = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                body[k] = v;
            }
        };
        put("temperature", self.temperature.map(|v| json!(v)));
        put("top_p", self.top_p.map(|v| json!(v)));
        put("top_k", self.top_k.map(|v| json!(v)));
        put("min_p", self.min_p.map(|v| json!(v)));
        put("repeat_penalty", self.repeat_penalty.map(|v| json!(v)));
        put("max_tokens", self.max_tokens.map(|v| json!(v)));
        put("seed", self.seed.map(|v| json!(v)));
        match self.think.as_str() {
            "on" => body["chat_template_kwargs"] = json!({"enable_thinking": true}),
            "off" => body["chat_template_kwargs"] = json!({"enable_thinking": false}),
            "low" | "medium" | "high" => {
                body["chat_template_kwargs"] = json!({"reasoning_effort": self.think})
            }
            _ => {}
        }
    }
}

#[derive(Serialize, Clone)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub updated: u64,
    pub model: String,
    pub project: String,
    /// Working folder and what it may do there (Settings → Permissions).
    pub folder: String,
    pub mode: String,
}

#[derive(Serialize, Clone)]
pub struct Model {
    /// "claude:sonnet", "codex:", "gemini:", "ollama:llama3.2", "opencue:pacman"
    pub id: String,
    pub name: String,
    /// "Claude Code" | "Codex" | "Gemini" | "Ollama" | "OpenCue"
    pub group: String,
    /// Can use the pills (MCP tools).
    pub tools: bool,
}

#[derive(Serialize, Clone)]
struct Event {
    chat: String,
    /// "delta" | "thinking" | "tool" | "tool_detail" | "tool_done" | "notice" | "usage" | "done" | "error"
    kind: String,
    text: String,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dir() -> std::path::PathBuf {
    let d = crate::paths::ws_dir().join("chats");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn safe_id(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

pub fn load(id: &str) -> Option<Chat> {
    std::fs::read_to_string(dir().join(format!("{}.json", safe_id(id))))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn save(c: &Chat) {
    if let Ok(t) = serde_json::to_string(c) {
        let _ = crate::paths::write_atomic(&dir().join(format!("{}.json", safe_id(&c.id))), &t);
    }
}

pub fn list() -> Vec<ChatSummary> {
    let mut out: Vec<ChatSummary> = std::fs::read_dir(dir())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|s| serde_json::from_str::<Chat>(&s).ok())
                .map(|c| ChatSummary {
                    id: c.id,
                    title: c.title,
                    updated: c.updated,
                    model: c.model,
                    project: c.project,
                    folder: c.folder,
                    mode: c.mode,
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|c| std::cmp::Reverse(c.updated));
    out
}

pub fn delete(id: &str) {
    let _ = std::fs::remove_file(dir().join(format!("{}.json", safe_id(id))));
    let _ = std::fs::remove_dir_all(files_dir(id));
}

/// Renames a chat, moves it into (or out of) a project or changes its local model settings.
pub fn update(
    id: &str,
    title: Option<String>,
    project: Option<String>,
    params: Option<Params>,
) -> anyhow::Result<Chat> {
    let mut c = load(id).ok_or_else(|| anyhow::anyhow!("No encontré el chat"))?;
    if let Some(t) = title {
        let t = t.trim();
        if !t.is_empty() {
            c.title = t.chars().take(120).collect();
        }
    }
    if let Some(p) = project {
        c.project = p;
    }
    if let Some(p) = params {
        c.params = p.clean();
    }
    save(&c);
    Ok(c)
}

/// What this chat may do in its folder: "read", "edit" or "" to take the folder away.
pub fn set_folder_mode(id: &str, mode: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !is_running(id),
        crate::settings::tr(
            "Esperá a que termine la respuesta de ese chat",
            "Wait for that chat's answer to finish"
        )
    );
    let mut c = load(id).ok_or_else(|| anyhow::anyhow!("No encontré el chat"))?;
    if mode.is_empty() {
        c.folder.clear();
        c.mode = "read".into();
    } else {
        c.mode = mode.into();
    }
    save(&c);
    Ok(())
}

// ---------- models ----------

fn ollama_models() -> Vec<Model> {
    let Some(v) = crate::apps::http_get_json("http://127.0.0.1:11434/api/tags", 1500) else {
        return Vec::new();
    };
    v.get("models")
        .and_then(|m| m.as_array())
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|m| {
            let name = m.get("name")?.as_str()?.to_string();
            let caps: Vec<String> = m
                .get("capabilities")
                .and_then(|c| c.as_array())
                .map(|c| {
                    c.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if caps.iter().any(|c| c == "embedding") && !caps.iter().any(|c| c == "completion") {
                return None;
            }
            Some(Model {
                id: format!("ollama:{name}"),
                name,
                group: "Ollama".into(),
                tools: caps.is_empty() || caps.iter().any(|c| c == "tools"),
            })
        })
        .collect()
}

/// Models of a running llama.cpp server (router mode lists every model it can load).
fn llamacpp_models() -> Vec<Model> {
    crate::llamacpp::models()
        .into_iter()
        .map(|m| Model {
            id: format!("llamacpp:{}", m.id),
            name: m.id,
            group: "llama.cpp".into(),
            tools: true,
        })
        .collect()
}

/// Claude Code takes the aliases (always the newest of each family) and the full model ids.
const CLAUDE_MODELS: &[(&str, &str)] = &[
    ("opus", "Opus · latest"),
    ("sonnet", "Sonnet · latest"),
    ("haiku", "Haiku · latest"),
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
    ("claude-fable-5-1", "Claude Fable 5.1"),
    ("claude-opus-5", "Claude Opus 5"),
    ("claude-sonnet-5", "Claude Sonnet 5"),
    ("claude-opus-4-8", "Claude Opus 4.8"),
    ("claude-opus-4-7", "Claude Opus 4.7"),
    ("claude-opus-4-6", "Claude Opus 4.6"),
    ("claude-sonnet-4-6", "Claude Sonnet 4.6"),
    ("claude-opus-4-5", "Claude Opus 4.5"),
    ("claude-sonnet-4-5", "Claude Sonnet 4.5"),
    ("claude-haiku-4-5", "Claude Haiku 4.5"),
];

/// Models Codex knows about, used when its own list (~/.codex/models_cache.json) is missing a family.
const CODEX_KNOWN: &[&str] = &[
    "gpt-6.1-sol",
    "gpt-6.1-terra",
    "gpt-6-sol",
    "gpt-6-astra",
    "gpt-6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
    "gpt-5.5",
    "gpt-5.3-codex",
    "gpt-5.2-codex",
    "gpt-5.1-codex-max",
];

/// "gpt-6.1-sol" -> "GPT-6.1-Sol"
fn codex_name(slug: &str) -> String {
    slug.split('-')
        .map(|p| match p {
            "gpt" => "GPT".to_string(),
            _ => {
                let mut c = p.chars();
                match c.next() {
                    Some(f) if f.is_ascii_alphabetic() => f.to_uppercase().chain(c).collect(),
                    _ => p.to_string(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// Version numbers of a slug, to sort newest first: "gpt-6.1-sol" -> [6, 1].
fn codex_version(slug: &str) -> Vec<u32> {
    slug.split('-')
        .nth(1)
        .unwrap_or("")
        .split('.')
        .map(|n| n.parse().unwrap_or(0))
        .collect()
}

/// The family after the version: "gpt-6.1-sol" -> "sol", "gpt-5.3-codex" -> "codex".
fn codex_family(slug: &str) -> String {
    slug.splitn(3, '-').nth(2).unwrap_or("").to_string()
}

/// Codex models: the ones the account lists first, then the other known versions, newest first,
/// with a "latest" entry per family on top.
pub fn codex_models(cache: Option<&Value>) -> Vec<(String, String)> {
    let mut slugs: Vec<(String, String)> = Vec::new();
    if let Some(list) = cache
        .and_then(|v| v.get("models"))
        .and_then(|m| m.as_array())
    {
        let mut listed: Vec<&Value> = list
            .iter()
            .filter(|m| m.get("visibility").and_then(|x| x.as_str()) == Some("list"))
            .collect();
        listed.sort_by_key(|m| m.get("priority").and_then(|x| x.as_i64()).unwrap_or(99));
        for m in listed {
            if let Some(slug) = m.get("slug").and_then(|x| x.as_str()) {
                let name = m
                    .get("display_name")
                    .and_then(|x| x.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| codex_name(slug));
                slugs.push((slug.to_string(), name));
            }
        }
    }
    let account: Vec<String> = slugs.iter().map(|(s, _)| s.clone()).collect();
    for k in CODEX_KNOWN {
        if !slugs.iter().any(|(s, _)| s == k) {
            slugs.push((k.to_string(), codex_name(k)));
        }
    }
    let mut versions = slugs.clone();
    versions.sort_by_key(|a| std::cmp::Reverse(codex_version(&a.0)));
    // "latest" prefers what the account lists, then the newest known.
    let mut ranked: Vec<(usize, &String)> = versions
        .iter()
        .map(|(s, _)| (if account.contains(s) { 0 } else { 1 }, s))
        .collect();
    ranked.sort_by_key(|(r, _)| *r);
    let mut latest: Vec<(String, String)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (_, slug) in ranked {
        let fam = codex_family(slug);
        if fam.is_empty() || seen.contains(&fam) {
            continue;
        }
        seen.push(fam.clone());
        let label = codex_name(&format!("gpt-x-{fam}"));
        let label = label.trim_start_matches("GPT-X-");
        latest.push((slug.clone(), format!("GPT {label} · latest")));
    }
    let mut out = vec![(String::new(), "Codex · predeterminado".to_string())];
    out.extend(latest.into_iter().map(|(s, n)| (format!("latest:{s}"), n)));
    out.extend(versions);
    out
}

pub fn models() -> Vec<Model> {
    let mut out = Vec::new();
    if crate::shellenv::has("claude") {
        for (id, name) in CLAUDE_MODELS {
            out.push(Model {
                id: format!("claude:{id}"),
                name: (*name).into(),
                group: "Claude Code".into(),
                tools: true,
            });
        }
    }
    if crate::shellenv::has("codex") {
        let cache = std::fs::read_to_string(
            crate::paths::home()
                .join(".codex")
                .join("models_cache.json"),
        )
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
        for (id, name) in codex_models(cache.as_ref()) {
            let name = if id.is_empty() {
                crate::settings::tr("Codex · predeterminado", "Codex · default").to_string()
            } else {
                name
            };
            out.push(Model {
                id: format!("codex:{id}"),
                name,
                group: "Codex".into(),
                tools: true,
            });
        }
    }
    if crate::shellenv::has("gemini") {
        out.push(Model {
            id: "gemini:".into(),
            name: "Gemini".into(),
            group: "Gemini".into(),
            tools: true,
        });
    }
    out.extend(ollama_models());
    out.extend(llamacpp_models());
    for a in crate::mcp::opencue_agents() {
        out.push(Model {
            id: format!("opencue:{}", a.name),
            name: a.name,
            group: "OpenCue".into(),
            tools: false,
        });
    }
    out
}

// ---------- attachments ----------

const TEXT_EXT: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "csv",
    "tsv",
    "json",
    "jsonl",
    "yaml",
    "yml",
    "toml",
    "xml",
    "html",
    "htm",
    "css",
    "scss",
    "js",
    "jsx",
    "ts",
    "tsx",
    "mjs",
    "cjs",
    "py",
    "rb",
    "go",
    "rs",
    "java",
    "kt",
    "swift",
    "c",
    "h",
    "cpp",
    "hpp",
    "cc",
    "cs",
    "php",
    "sh",
    "bash",
    "zsh",
    "ps1",
    "sql",
    "r",
    "lua",
    "dart",
    "vue",
    "svelte",
    "ini",
    "cfg",
    "conf",
    "env",
    "log",
    "tex",
    "bib",
    "srt",
    "vtt",
    "rst",
    "org",
    "svg",
    "gradle",
    "dockerfile",
    "makefile",
    "mdx",
    "ipynb",
];
const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];

fn ext_of(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        })
}

/// "text" | "image" | "pdf" | "file"
pub fn kind_of(p: &Path) -> String {
    let ext = ext_of(p);
    if IMAGE_EXT.contains(&ext.as_str()) {
        return "image".into();
    }
    if ext == "pdf" {
        return "pdf".into();
    }
    if TEXT_EXT.contains(&ext.as_str()) {
        return "text".into();
    }
    // Unknown extension: text when the start of the file is valid UTF-8 without NULs.
    if let Ok(mut f) = std::fs::File::open(p) {
        let mut buf = vec![0u8; 8192];
        if let Ok(n) = f.read(&mut buf) {
            buf.truncate(n);
            if n > 0 && !buf.contains(&0) && std::str::from_utf8(&buf).is_ok() {
                return "text".into();
            }
        }
    }
    "file".into()
}

/// Name, kind and size of files the user picked or dropped.
pub fn inspect(paths: &[String]) -> Vec<Attachment> {
    paths
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .map(|p| Attachment {
            name: p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            kind: kind_of(&p),
            size: std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0),
            path: p.to_string_lossy().into_owned(),
        })
        .collect()
}

/// Saves a pasted image (base64) and returns it as an attachment.
pub fn save_blob(name: &str, data: &str) -> anyhow::Result<Attachment> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.split(',').next_back().unwrap_or(data))?;
    anyhow::ensure!(bytes.len() < 30_000_000, "El archivo es muy grande");
    let d = dir().join("files").join("_pasted");
    std::fs::create_dir_all(&d)?;
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let p = d.join(format!("{:x}-{}", now(), clean));
    std::fs::write(&p, &bytes)?;
    Ok(inspect(&[p.to_string_lossy().into_owned()])
        .pop()
        .unwrap_or_default())
}

fn files_dir(chat: &str) -> PathBuf {
    dir().join("files").join(safe_id(chat))
}

/// Copies the attachments next to the chat, so they stay even if the originals move.
fn store_files(chat: &str, files: &[Attachment]) -> Vec<Attachment> {
    let d = files_dir(chat);
    let _ = std::fs::create_dir_all(&d);
    let mut out = Vec::new();
    for f in files {
        let src = Path::new(&f.path);
        if !src.is_file() {
            continue;
        }
        if src.starts_with(&d) {
            out.push(f.clone());
            continue;
        }
        let mut dest = d.join(&f.name);
        let mut n = 1;
        while dest.exists() {
            n += 1;
            let stem = Path::new(&f.name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ext = Path::new(&f.name)
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            dest = d.join(format!("{stem}-{n}{ext}"));
        }
        if std::fs::copy(src, &dest).is_ok() {
            out.push(Attachment {
                path: dest.to_string_lossy().into_owned(),
                kind: if f.kind.is_empty() {
                    kind_of(&dest)
                } else {
                    f.kind.clone()
                },
                ..f.clone()
            });
        }
    }
    out
}

pub fn read_text(p: &str, max: usize) -> Option<String> {
    let bytes = std::fs::read(p).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut t: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        t.push_str("\n…[truncated]");
    }
    Some(t)
}

/// A user message as the model reads it: its text plus the text of the files it carries.
fn user_content(m: &Msg) -> String {
    let mut s = m.text.trim().to_string();
    for f in &m.files {
        if f.kind == "text" {
            if let Some(t) = read_text(&f.path, 100_000) {
                s.push_str(&format!(
                    "\n\n<file name=\"{}\" path=\"{}\">\n{}\n</file>",
                    f.name, f.path, t
                ));
                continue;
            }
        }
        s.push_str(&format!(
            "\n\n<attachment name=\"{}\" kind=\"{}\" path=\"{}\" />",
            f.name, f.kind, f.path
        ));
    }
    s
}

// ---------- running ----------

/// Chats answering now: their cancel flag and the process doing the work.
type Running = Mutex<HashMap<String, (Arc<AtomicBool>, Option<u32>)>>;

fn running() -> &'static Running {
    static R: OnceLock<Running> = OnceLock::new();
    R.get_or_init(Default::default)
}

pub fn stop(chat: &str) {
    if let Some((flag, pid)) = running().lock().unwrap().get(chat).cloned() {
        flag.store(true, Ordering::SeqCst);
        if let Some(pid) = pid {
            kill_pid(pid);
        }
    }
}

fn kill_pid(pid: u32) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .status();
    }
}

struct Run {
    app: AppHandle,
    chat: String,
    cancel: Arc<AtomicBool>,
    text: String,
    thinking: String,
    tools: Vec<ToolUse>,
    /// Provider ids of the tools, in the same order, to match results to them.
    tool_ids: Vec<String>,
    notice: String,
    usage: crate::context::Usage,
}

fn clean_tool(name: &str) -> String {
    name.trim_start_matches("mcp__workstudio__")
        .trim_start_matches("workstudio__")
        .to_string()
}

impl Run {
    fn emit(&self, kind: &str, text: &str) {
        let _ = self.app.emit(
            "chat-event",
            Event {
                chat: self.chat.clone(),
                kind: kind.into(),
                text: text.into(),
            },
        );
    }
    fn delta(&mut self, t: &str) {
        if t.is_empty() {
            return;
        }
        self.text.push_str(t);
        self.emit("delta", t);
    }
    fn think(&mut self, t: &str) {
        if t.is_empty() {
            return;
        }
        self.thinking.push_str(t);
        self.emit("thinking", t);
    }
    /// A tool started; returns its index.
    fn tool(&mut self, name: &str, id: &str) -> usize {
        let n = clean_tool(name);
        self.tools.push(ToolUse {
            name: n.clone(),
            ok: true,
            detail: String::new(),
        });
        self.tool_ids.push(id.to_string());
        self.emit("tool", &n);
        self.tools.len() - 1
    }
    fn index_of(&self, id: &str) -> Option<usize> {
        if id.is_empty() {
            return None;
        }
        self.tool_ids.iter().position(|x| x == id)
    }
    fn tool_detail(&mut self, i: usize, detail: &str) {
        let d: String = detail
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
        if d.is_empty() {
            return;
        }
        if let Some(t) = self.tools.get_mut(i) {
            t.detail = d.clone();
            self.emit("tool_detail", &json!({"i": i, "detail": d}).to_string());
        }
    }
    fn tool_done(&mut self, i: usize, ok: bool) {
        if let Some(t) = self.tools.get_mut(i) {
            t.ok = ok;
            self.emit("tool_done", &json!({"i": i, "ok": ok}).to_string());
        }
    }
    /// The context this answer takes, for the composer's ring and its panel.
    fn usage(&mut self, u: crate::context::Usage) {
        if let Ok(t) = serde_json::to_string(&u) {
            self.emit("usage", &t);
        }
        self.usage = u;
    }
    fn notice(&mut self, t: &str) {
        self.notice = t.to_string();
        self.emit("notice", t);
    }
    fn set_pid(&self, pid: Option<u32>) {
        if let Some(e) = running().lock().unwrap().get_mut(&self.chat) {
            e.1 = pid;
        }
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// The most useful argument of a tool call, to show next to its name.
fn input_detail(input: &Value) -> String {
    for k in [
        "file_path",
        "path",
        "pattern",
        "query",
        "q",
        "url",
        "command",
        "cmd",
        "notebook_path",
        "name",
        "agent",
    ] {
        if let Some(s) = input.get(k).and_then(|v| v.as_str()) {
            return s.to_string();
        }
        if let Some(a) = input.get(k).and_then(|v| v.as_array()) {
            let parts: Vec<String> = a
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect();
            if !parts.is_empty() {
                return parts.join(" ");
            }
        }
    }
    String::new()
}

/// Everything one answer needs to run.
struct Job {
    kind: String,
    model: String,
    tools: Vec<String>,
    system: String,
    /// The conversation as one prompt (for runners that take a single message).
    prompt: String,
    /// The new message (for Ollama and llama.cpp).
    latest: Msg,
    folder: String,
    mode: String,
    /// Folders the model may read (working folder, attachments, skills).
    roots: Vec<String>,
    /// For local models: the conversation that fits in their context (role, text), without the
    /// new message, and the context to ask for.
    history: Vec<(String, String)>,
    num_ctx: usize,
    /// Tokens the tool definitions may take (local models; 0 = no limit).
    tool_budget: usize,
    /// Thinking and sampling for local models.
    params: Params,
}

/// How much of a long conversation goes in a single prompt, in characters (the end of it).
const TRANSCRIPT_MAX: usize = 120_000;

/// Goes in the prompt: not an error and not empty.
fn usable(m: &Msg) -> bool {
    !m.error && !(m.text.trim().is_empty() && m.files.is_empty())
}

/// The messages that aren't in the summary yet.
fn unsummarized(c: &Chat) -> &[Msg] {
    let from = if c.summary.trim().is_empty() {
        0
    } else {
        c.summary_upto.min(c.messages.len())
    };
    &c.messages[from..]
}

/// The characters of `content` (a message as the model reads it) that are its attachments.
fn attached_chars(m: &Msg, content: &str) -> usize {
    if m.files.is_empty() {
        return 0;
    }
    content
        .chars()
        .count()
        .saturating_sub(m.text.trim().chars().count())
}

/// About how many tokens of [`transcript`] are attachments.
fn transcript_files(c: &Chat, latest: &Msg) -> usize {
    let mut files = attached_chars(latest, &user_content(latest));
    let mut left = TRANSCRIPT_MAX;
    for m in unsummarized(c).iter().rev().filter(|m| usable(m)) {
        let text = history_text(m);
        // Attachments are at the end of their message, the part that stays when it's cut.
        files += attached_chars(m, &text).min(left);
        left = left.saturating_sub(text.chars().count());
        if left == 0 {
            break;
        }
    }
    (files * 2).div_ceil(7)
}

/// The whole conversation as one prompt, for the runners that take a single message.
fn transcript(c: &Chat, latest: &Msg) -> String {
    let en = crate::settings::english();
    let mut hist = String::new();
    for m in unsummarized(c) {
        if !usable(m) {
            continue;
        }
        let who = if m.role == "user" {
            if en {
                "User"
            } else {
                "Usuario"
            }
        } else if !m.agent.is_empty() {
            &m.agent
        } else if en {
            "Assistant"
        } else {
            "Asistente"
        };
        let body = if m.role == "user" {
            user_content(m)
        } else {
            crate::artifacts::stub(m.text.trim())
        };
        hist.push_str(&format!("{who}: {body}\n\n"));
    }
    // Keep the end of long conversations.
    let chars: Vec<char> = hist.chars().collect();
    if chars.len() > TRANSCRIPT_MAX {
        hist = chars[chars.len() - TRANSCRIPT_MAX..].iter().collect();
    }
    let now = user_content(latest);
    if hist.is_empty() {
        return now;
    }
    if en {
        format!("Conversation so far:\n\n{hist}---\nNew message from the user:\n{now}")
    } else {
        format!("Conversación hasta ahora:\n\n{hist}---\nMensaje nuevo del usuario:\n{now}")
    }
}

fn hub_json(tools: &[String]) -> Value {
    let s = crate::mcp::hub_server(Some(tools));
    json!({"mcpServers": {"workstudio": {"type": "stdio", "command": s.command, "args": s.args}}})
}

fn spawn_lines(
    run: &mut Run,
    mut cmd: Command,
    cwd: &Path,
    mut on_line: impl FnMut(&mut Run, &str),
) -> anyhow::Result<(bool, String)> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    run.set_pid(Some(child.id()));
    let mut err_pipe = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err_pipe.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            on_line(run, &line);
        }
    }
    let status = child.wait()?;
    run.set_pid(None);
    let err = err_thread.join().unwrap_or_default();
    Ok((status.success(), err))
}

fn cwd_for(job: &Job) -> PathBuf {
    if !job.folder.is_empty() {
        let p = crate::paths::expand_path(&job.folder);
        if p.is_dir() {
            return p;
        }
    }
    crate::paths::workspace_dir()
}

/// Claude Code's tools for the chat: reading tools when there is something to read, editing
/// tools only in a folder the user opened for editing.
pub fn claude_tools(read: bool, edit: bool) -> Vec<&'static str> {
    let mut t = Vec::new();
    if read || edit {
        t.extend(["Read", "Glob", "Grep"]);
    }
    if edit {
        t.extend(["Edit", "Write", "MultiEdit", "NotebookEdit", "Bash"]);
    }
    t
}

fn run_claude(run: &mut Run, job: &Job) -> anyhow::Result<()> {
    let cfg = crate::paths::ws_dir()
        .join("mcp")
        .join(format!("chat-{}.json", safe_id(&run.chat)));
    crate::paths::write_atomic(&cfg, &serde_json::to_string(&hub_json(&job.tools))?)?;
    let edit = job.mode == "edit" && !job.folder.is_empty();
    let builtin = claude_tools(!job.roots.is_empty(), edit);
    let mut cmd = Command::new("claude");
    cmd.args([
        "-p",
        &job.prompt,
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
    ])
    .args([
        "--model",
        if job.model.is_empty() {
            "sonnet"
        } else {
            &job.model
        },
    ]);
    // A plain chat replaces Claude Code's coding persona; editing a folder keeps it and adds ours.
    if edit {
        cmd.args(["--append-system-prompt", &job.system]);
    } else {
        cmd.args(["--system-prompt", &job.system]);
    }
    cmd.args([
        "--tools",
        &builtin.join(","),
        "--disable-slash-commands",
        "--strict-mcp-config",
    ]);
    for r in &job.roots {
        cmd.args(["--add-dir", r]);
    }
    let mut allowed: Vec<String> = builtin.iter().map(|s| s.to_string()).collect();
    if !job.tools.is_empty() {
        cmd.args(["--mcp-config", &cfg.to_string_lossy()]);
        allowed.push("mcp__workstudio".into());
    }
    if !allowed.is_empty() {
        cmd.args(["--allowedTools", &allowed.join(",")]);
    }
    if edit {
        cmd.args(["--permission-mode", "acceptEdits"]);
    }
    let mut result_err = String::new();
    let mut texted = false;
    let cwd = cwd_for(job);
    let (ok, err) = spawn_lines(run, cmd, &cwd, |run, line| {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match v["type"].as_str().unwrap_or("") {
            "stream_event" => {
                let ev = &v["event"];
                match ev["type"].as_str().unwrap_or("") {
                    // The first request is this conversation with Claude Code's own prompt and
                    // tools; the next ones add what the tools answered, which isn't kept.
                    "message_start" if !run.usage.real => {
                        let total = prompt_tokens(&ev["message"]["usage"]);
                        if total > 0 && run.usage.window > 0 {
                            let mut u = run.usage.clone();
                            u.measured(total);
                            run.usage(u);
                        }
                    }
                    "content_block_start" => {
                        let b = &ev["content_block"];
                        if b["type"] == "tool_use" || b["type"] == "server_tool_use" {
                            run.tool(
                                b["name"].as_str().unwrap_or("tool"),
                                b["id"].as_str().unwrap_or(""),
                            );
                        } else if b["type"] == "text" && texted && !run.text.ends_with("\n\n") {
                            run.delta("\n\n");
                        }
                    }
                    "content_block_delta" => match ev["delta"]["type"].as_str().unwrap_or("") {
                        "text_delta" => {
                            texted = true;
                            run.delta(ev["delta"]["text"].as_str().unwrap_or(""));
                        }
                        "thinking_delta" => {
                            run.think(ev["delta"]["thinking"].as_str().unwrap_or(""));
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            // Whole messages: the inputs of the tools it called, and their results.
            "assistant" => {
                if let Some(blocks) = v["message"]["content"].as_array() {
                    for b in blocks {
                        if b["type"] == "tool_use" {
                            if let Some(i) = run.index_of(b["id"].as_str().unwrap_or("")) {
                                let d = input_detail(&b["input"]);
                                run.tool_detail(i, &d);
                            }
                        }
                    }
                }
            }
            "user" => {
                if let Some(blocks) = v["message"]["content"].as_array() {
                    for b in blocks {
                        if b["type"] == "tool_result" {
                            if let Some(i) = run.index_of(b["tool_use_id"].as_str().unwrap_or("")) {
                                run.tool_done(i, !b["is_error"].as_bool().unwrap_or(false));
                            }
                        }
                    }
                }
            }
            "result" => {
                if v["is_error"].as_bool().unwrap_or(false) {
                    result_err = v["result"]
                        .as_str()
                        .unwrap_or("Claude Code failed")
                        .to_string();
                } else if !texted {
                    run.delta(v["result"].as_str().unwrap_or(""));
                }
            }
            _ => {}
        }
    })?;
    let _ = std::fs::remove_file(&cfg);
    if !result_err.is_empty() {
        anyhow::bail!(result_err);
    }
    if !ok && !run.cancelled() && run.text.is_empty() {
        anyhow::bail!(last_lines(&err, "Claude Code"));
    }
    Ok(())
}

/// The tokens Claude read in a request: new, written to the cache and read from it.
fn prompt_tokens(usage: &Value) -> usize {
    [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .filter_map(|k| usage[k].as_u64())
    .sum::<u64>() as usize
}

fn last_lines(err: &str, who: &str) -> String {
    let l: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
    if l.is_empty() {
        format!("{who} terminó con un error.")
    } else {
        l[l.len().saturating_sub(4)..].join("\n")
    }
}

fn run_codex(run: &mut Run, job: &Job) -> anyhow::Result<()> {
    let edit = job.mode == "edit" && !job.folder.is_empty();
    let mut cmd = Command::new("codex");
    cmd.args([
        "exec",
        "--json",
        "--skip-git-repo-check",
        "-s",
        if edit { "workspace-write" } else { "read-only" },
    ]);
    cmd.args(["-c", "approval_policy=\"never\""]);
    let cwd = cwd_for(job);
    cmd.args(["-C", &cwd.to_string_lossy()]);
    let model = job.model.strip_prefix("latest:").unwrap_or(&job.model);
    if !model.is_empty() {
        cmd.args(["-m", model]);
    }
    if !job.tools.is_empty() {
        for f in crate::mcp::codex_flags(&[crate::mcp::hub_server(Some(&job.tools))]) {
            cmd.args(["-c", &f]);
        }
    }
    for f in job.latest.files.iter().filter(|f| f.kind == "image") {
        cmd.args(["-i", &f.path]);
    }
    cmd.arg(format!(
        "<instructions>\n{}\n</instructions>\n\n{}",
        job.system, job.prompt
    ));
    let mut fail = String::new();
    let (ok, err) = spawn_lines(run, cmd, &cwd, |run, line| {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let item = &v["item"];
        let id = item["id"].as_str().unwrap_or("");
        match (
            v["type"].as_str().unwrap_or(""),
            item["type"].as_str().unwrap_or(""),
        ) {
            ("item.started", "mcp_tool_call") => {
                let i = run.tool(item["tool"].as_str().unwrap_or("tool"), id);
                let d = input_detail(&item["arguments"]);
                run.tool_detail(i, &d);
            }
            ("item.started", "web_search") => {
                let i = run.tool("web search", id);
                run.tool_detail(i, item["query"].as_str().unwrap_or(""));
            }
            ("item.started", "command_execution") => {
                let i = run.tool("shell", id);
                run.tool_detail(i, item["command"].as_str().unwrap_or(""));
            }
            ("item.completed", "file_change") => {
                let i = run.tool("edit", id);
                let paths: Vec<String> = item["changes"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|c| c["path"].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                run.tool_detail(i, &paths.join(", "));
                run.tool_done(i, item["status"].as_str() != Some("failed"));
            }
            ("item.completed", "mcp_tool_call")
            | ("item.completed", "command_execution")
            | ("item.completed", "web_search") => {
                if let Some(i) = run.index_of(id) {
                    let st = item["status"].as_str().unwrap_or("");
                    run.tool_done(i, st != "failed" && st != "declined");
                }
            }
            ("item.completed", "reasoning") => {
                let t = item["text"].as_str().unwrap_or("");
                if !run.thinking.is_empty() {
                    run.think("\n\n");
                }
                run.think(t);
            }
            ("item.completed", "agent_message") => {
                if !run.text.is_empty() {
                    run.delta("\n\n");
                }
                run.delta(item["text"].as_str().unwrap_or(""));
            }
            ("error", _) | ("turn.failed", _) => {
                fail = v["message"]
                    .as_str()
                    .or_else(|| v["error"]["message"].as_str())
                    .unwrap_or("Codex failed")
                    .to_string();
            }
            _ => {}
        }
    })?;
    if !fail.is_empty() && run.text.is_empty() {
        anyhow::bail!(fail);
    }
    if !ok && !run.cancelled() && run.text.is_empty() {
        anyhow::bail!(last_lines(&err, "Codex"));
    }
    Ok(())
}

fn run_gemini(run: &mut Run, job: &Job) -> anyhow::Result<()> {
    // Gemini CLI reads its MCP servers from .gemini/settings.json in the folder it runs in.
    let folder = crate::paths::ws_dir().join("chat-gemini");
    let s = crate::mcp::hub_server(Some(&job.tools));
    let settings = if job.tools.is_empty() {
        json!({})
    } else {
        json!({"mcpServers": {"workstudio": {"command": s.command, "args": s.args, "trust": true}}})
    };
    crate::paths::write_atomic(
        &folder.join(".gemini").join("settings.json"),
        &serde_json::to_string_pretty(&settings)?,
    )?;
    let edit = job.mode == "edit" && !job.folder.is_empty();
    let mut cmd = Command::new("gemini");
    if !job.model.is_empty() {
        cmd.args(["-m", &job.model]);
    }
    cmd.args(["-p", &format!("{}\n\n{}", job.system, job.prompt)]);
    if !job.roots.is_empty() {
        cmd.args(["--include-directories", &job.roots.join(",")]);
    }
    if !job.tools.is_empty() {
        cmd.args(["--allowed-mcp-server-names", "workstudio"]);
    }
    if edit {
        cmd.arg("-y");
    } else if !job.roots.is_empty() {
        cmd.args([
            "--allowed-tools",
            "read_file,read_many_files,list_directory,glob,search_file_content",
        ]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir(&folder);
    let mut child = cmd.spawn()?;
    run.set_pid(Some(child.id()));
    let mut out = child.stdout.take();
    let mut buf = [0u8; 2048];
    let mut pending: Vec<u8> = Vec::new();
    if let Some(o) = out.as_mut() {
        while let Ok(n) = o.read(&mut buf) {
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n]);
            // Emit only complete UTF-8.
            let cut = match std::str::from_utf8(&pending) {
                Ok(_) => pending.len(),
                Err(e) => e.valid_up_to(),
            };
            let chunk = String::from_utf8_lossy(&pending[..cut]).into_owned();
            pending.drain(..cut);
            run.delta(&chunk);
        }
    }
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let status = child.wait()?;
    run.set_pid(None);
    if !status.success() && !run.cancelled() && run.text.trim().is_empty() {
        anyhow::bail!(last_lines(&err, "Gemini"));
    }
    Ok(())
}

/// Hubs for Ollama stay alive between messages (brain takes a few seconds to start).
fn cached_hub(tools: &[String]) -> Arc<Hub> {
    type Cached = Mutex<Option<(String, Arc<Hub>)>>;
    static H: OnceLock<Cached> = OnceLock::new();
    let key = tools.join(",");
    let mut g = H.get_or_init(Default::default).lock().unwrap();
    if let Some((k, h)) = g.as_ref() {
        if *k == key {
            return h.clone();
        }
    }
    crate::shellenv::extend_path();
    let h = Arc::new(Hub::start(Some(tools)));
    *g = Some((key, h.clone()));
    h
}

// ---------- read-only file tools for Ollama ----------

fn fs_tool_defs() -> Vec<Value> {
    vec![
        json!({"type": "function", "function": {
            "name": "fs__list",
            "description": "List the files and folders in a directory (the working folder, attachments or skills).",
            "parameters": {"type": "object", "properties": {"path": {"type": "string", "description": "Absolute path, or relative to the working folder."}}, "required": ["path"]}
        }}),
        json!({"type": "function", "function": {
            "name": "fs__read",
            "description": "Read a UTF-8 text file. Returns numbered lines.",
            "parameters": {"type": "object", "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer", "description": "1-based first line (default 1)"},
                "limit": {"type": "integer", "description": "Lines to read (default 400)"}
            }, "required": ["path"]}
        }}),
        json!({"type": "function", "function": {
            "name": "fs__search",
            "description": "Find lines containing some text in the files under a folder (case-insensitive).",
            "parameters": {"type": "object", "properties": {
                "text": {"type": "string"},
                "path": {"type": "string", "description": "Folder to search (default: the working folder)"}
            }, "required": ["text"]}
        }}),
    ]
}

/// Resolves a path and checks it stays inside one of the allowed folders.
fn inside(roots: &[String], base: &str, p: &str) -> Option<PathBuf> {
    let raw = crate::paths::expand_path(p);
    let full = if raw.is_absolute() || base.is_empty() {
        raw
    } else {
        crate::paths::expand_path(base).join(raw)
    };
    let full = full.canonicalize().ok()?;
    roots
        .iter()
        .filter_map(|r| crate::paths::expand_path(r).canonicalize().ok())
        .any(|r| full.starts_with(&r))
        .then_some(full)
}

pub fn fs_call(roots: &[String], base: &str, name: &str, args: &Value) -> (String, bool) {
    let path = args["path"]
        .as_str()
        .unwrap_or(if base.is_empty() { "" } else { "." });
    let denied = || {
        (
            "Not allowed: that path is outside the folders this chat can read.".to_string(),
            false,
        )
    };
    match name {
        "fs__list" => {
            let Some(p) = inside(roots, base, path) else {
                return denied();
            };
            let Ok(rd) = std::fs::read_dir(&p) else {
                return ("Not a folder.".into(), false);
            };
            let mut items: Vec<String> = rd
                .flatten()
                .map(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if e.path().is_dir() {
                        format!("{n}/")
                    } else {
                        n
                    }
                })
                .collect();
            items.sort();
            items.truncate(500);
            (items.join("\n"), true)
        }
        "fs__read" => {
            let Some(p) = inside(roots, base, path) else {
                return denied();
            };
            let Ok(text) = std::fs::read_to_string(&p) else {
                return ("Can't read that file as text.".into(), false);
            };
            let off = args["offset"].as_u64().unwrap_or(1).max(1) as usize;
            let lim = args["limit"].as_u64().unwrap_or(400).clamp(1, 2000) as usize;
            let out: Vec<String> = text
                .lines()
                .enumerate()
                .skip(off - 1)
                .take(lim)
                .map(|(i, l)| format!("{:>5}  {l}", i + 1))
                .collect();
            (out.join("\n"), true)
        }
        "fs__search" => {
            let Some(p) = inside(roots, base, path) else {
                return denied();
            };
            let needle = args["text"].as_str().unwrap_or("").to_lowercase();
            if needle.is_empty() {
                return ("Say what to search for.".into(), false);
            }
            let mut hits = Vec::new();
            let mut stack = vec![p];
            let mut seen = 0;
            while let Some(d) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&d) else {
                    continue;
                };
                for e in rd.flatten() {
                    let ep = e.path();
                    let n = e.file_name().to_string_lossy().into_owned();
                    if n.starts_with('.') || n == "node_modules" || n == "target" {
                        continue;
                    }
                    if ep.is_dir() {
                        stack.push(ep);
                        continue;
                    }
                    seen += 1;
                    if seen > 5000 || hits.len() >= 200 {
                        break;
                    }
                    if let Ok(t) = std::fs::read_to_string(&ep) {
                        for (i, l) in t.lines().enumerate() {
                            if l.to_lowercase().contains(&needle) {
                                hits.push(format!("{}:{}: {}", ep.display(), i + 1, l.trim()));
                                if hits.len() >= 200 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if hits.is_empty() {
                ("No matches.".into(), true)
            } else {
                (hits.join("\n"), true)
            }
        }
        _ => ("Unknown tool".into(), false),
    }
}

fn run_ollama(run: &mut Run, job: &Job) -> anyhow::Result<()> {
    use base64::Engine;
    let hub = if job.tools.is_empty() {
        None
    } else {
        Some(cached_hub(&job.tools))
    };
    let mut messages = vec![json!({"role": "system", "content": job.system})];
    for (role, content) in &job.history {
        messages.push(json!({"role": role, "content": content}));
    }
    let images: Vec<String> = job
        .latest
        .files
        .iter()
        .filter(|f| f.kind == "image")
        .filter_map(|f| std::fs::read(&f.path).ok())
        .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
        .collect();
    let mut last = json!({"role": "user", "content": user_content(&job.latest)});
    if !images.is_empty() {
        last["images"] = json!(images);
    }
    messages.push(last);
    let tool_defs = function_defs(hub.as_deref(), !job.roots.is_empty(), job.tool_budget);
    let agent = crate::net::streaming_agent(Duration::from_secs(5), Duration::from_secs(600));
    for _round in 0..12 {
        let mut body = json!({"model": job.model, "messages": messages, "stream": true});
        job.params.ollama(&mut body, job.num_ctx);
        if !tool_defs.is_empty() {
            body["tools"] = json!(tool_defs);
        }
        let mut res = agent
            .post("http://127.0.0.1:11434/api/chat")
            .send_json(body)
            .map_err(|e| anyhow::anyhow!("Ollama: {e}"))?;
        if let Some((_, body)) = crate::net::failure(&mut res) {
            anyhow::bail!(body);
        }
        let mut content = String::new();
        let mut calls: Vec<Value> = Vec::new();
        for line in BufReader::new(res.into_body().into_reader()).lines() {
            if run.cancelled() {
                return Ok(());
            }
            let Ok(line) = line else { break };
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
                anyhow::bail!("Ollama: {e}");
            }
            if let Some(t) = v["message"]["thinking"].as_str() {
                run.think(t);
            }
            if let Some(t) = v["message"]["content"].as_str() {
                content.push_str(t);
                run.delta(t);
            }
            if let Some(tc) = v["message"]["tool_calls"].as_array() {
                calls.extend(tc.iter().cloned());
            }
        }
        if calls.is_empty() {
            return Ok(());
        }
        messages.push(json!({"role": "assistant", "content": content, "tool_calls": calls}));
        for call in &calls {
            let name = call["function"]["name"].as_str().unwrap_or("");
            let mut args = call["function"]["arguments"].clone();
            if let Some(s) = args.as_str() {
                args = serde_json::from_str(s).unwrap_or(json!({}));
            }
            let i = run.tool(name, "");
            run.tool_detail(i, &input_detail(&args));
            let (text, ok) = if name.starts_with("fs__") {
                fs_call(&job.roots, &job.folder, name, &args)
            } else if let Some(h) = hub.as_ref() {
                let r = h.call(name, args);
                let text: String = r["content"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_else(|| r.to_string());
                (text, !r["isError"].as_bool().unwrap_or(false))
            } else {
                ("Unknown tool".into(), false)
            };
            run.tool_done(i, ok);
            let clipped: String = text.chars().take(24_000).collect();
            messages.push(json!({"role": "tool", "content": clipped, "tool_name": name}));
        }
        if !run.text.is_empty() && !run.text.ends_with("\n\n") {
            run.delta("\n\n");
        }
    }
    Ok(())
}

/// The hub's tools (and the file tools) as function definitions for Ollama and OpenAI-style APIs.
fn function_defs(hub: Option<&Hub>, fs: bool, budget: usize) -> Vec<Value> {
    let mut defs: Vec<Value> = hub
        .map(|h| {
            h.tools
                .iter()
                .map(|t| {
                    json!({"type": "function", "function": {
                        "name": t["name"],
                        "description": t["description"],
                        "parameters": t.get("inputSchema").cloned().unwrap_or(json!({"type": "object", "properties": {}})),
                    }})
                })
                .collect()
        })
        .unwrap_or_default();
    // The file tools go first: they are few and the model needs them to read what's attached.
    if fs {
        let mut all = fs_tool_defs();
        all.extend(defs);
        defs = all;
    }
    crate::context::fit_tools(defs, budget)
}

/// Joins the pieces of streamed OpenAI tool calls (`delta.tool_calls[]`, keyed by `index`) into
/// `(id, name, arguments)` triples.
fn merge_tool_calls(delta: &Value, calls: &mut Vec<(String, String, String)>) {
    let Some(tcs) = delta["tool_calls"].as_array() else {
        return;
    };
    for tc in tcs {
        let i = tc["index"].as_u64().unwrap_or(0) as usize;
        while calls.len() <= i {
            calls.push((String::new(), String::new(), String::new()));
        }
        if let Some(id) = tc["id"].as_str() {
            calls[i].0 = id.to_string();
        }
        if let Some(n) = tc["function"]["name"].as_str() {
            calls[i].1.push_str(n);
        }
        if let Some(a) = tc["function"]["arguments"].as_str() {
            calls[i].2.push_str(a);
        }
    }
}

/// llama.cpp's `llama-server` (and any OpenAI-compatible server): `/v1/chat/completions` with streaming
/// and tool calls. The hub's tools and the read-only file tools go in as OpenAI `tools`.
fn run_openai(run: &mut Run, job: &Job) -> anyhow::Result<()> {
    use base64::Engine;
    let base = crate::llamacpp::find().ok_or_else(|| {
        anyhow::anyhow!(crate::settings::tr(
            "llama.cpp no está corriendo. Iniciá llama-server (sin indicar un modelo) y probá de nuevo.",
            "llama.cpp isn't running. Start llama-server (without a model) and try again."
        ))
    })?;
    let key = crate::settings::load()
        .extra
        .get("llamacpp_key")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let hub = if job.tools.is_empty() {
        None
    } else {
        Some(cached_hub(&job.tools))
    };
    let mut messages = vec![json!({"role": "system", "content": job.system})];
    for (role, content) in &job.history {
        messages.push(json!({"role": role, "content": content}));
    }
    let images: Vec<String> = job
        .latest
        .files
        .iter()
        .filter(|f| f.kind == "image")
        .filter_map(|f| {
            let ext = Path::new(&f.path)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_lowercase();
            let mime = if ext == "jpg" {
                "jpeg".to_string()
            } else {
                ext
            };
            let bytes = std::fs::read(&f.path).ok()?;
            Some(format!(
                "data:image/{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ))
        })
        .collect();
    let text = user_content(&job.latest);
    if images.is_empty() {
        messages.push(json!({"role": "user", "content": text}));
    } else {
        let mut parts = vec![json!({"type": "text", "text": text})];
        parts.extend(
            images
                .iter()
                .map(|u| json!({"type": "image_url", "image_url": {"url": u}})),
        );
        messages.push(json!({"role": "user", "content": parts}));
    }
    let tool_defs = function_defs(hub.as_deref(), !job.roots.is_empty(), job.tool_budget);
    let agent = crate::net::streaming_agent(Duration::from_secs(5), Duration::from_secs(900));
    for _round in 0..12 {
        let mut body = json!({"model": job.model, "messages": messages, "stream": true});
        job.params.openai(&mut body);
        if !tool_defs.is_empty() {
            body["tools"] = json!(tool_defs);
        }
        let mut req = agent.post(&format!("{base}/v1/chat/completions"));
        if !key.is_empty() {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        let mut res = req
            .send_json(body)
            .map_err(|e| anyhow::anyhow!("llama.cpp: {e}"))?;
        if let Some((code, body)) = crate::net::failure(&mut res) {
            let msg = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(String::from))
                .unwrap_or(body);
            anyhow::bail!("llama.cpp ({code}): {msg}");
        }
        let mut content = String::new();
        // Tool calls arrive in pieces, keyed by their index.
        let mut calls: Vec<(String, String, String)> = Vec::new();
        for line in BufReader::new(res.into_body().into_reader()).lines() {
            if run.cancelled() {
                return Ok(());
            }
            let Ok(line) = line else { break };
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data == "[DONE]" {
                break;
            }
            let Ok(v) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if let Some(e) = v["error"]["message"].as_str() {
                anyhow::bail!("llama.cpp: {e}");
            }
            let d = &v["choices"][0]["delta"];
            if let Some(t) = d["reasoning_content"].as_str().filter(|t| !t.is_empty()) {
                run.think(t);
            }
            if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
                content.push_str(t);
                run.delta(t);
            }
            merge_tool_calls(d, &mut calls);
        }
        calls.retain(|c| !c.1.is_empty());
        if calls.is_empty() {
            return Ok(());
        }
        for (n, c) in calls.iter_mut().enumerate() {
            if c.0.is_empty() {
                c.0 = format!("call_{n}");
            }
        }
        let tcs: Vec<Value> = calls
            .iter()
            .map(|(id, name, args)| {
                json!({"id": id, "type": "function", "function": {"name": name, "arguments": if args.is_empty() { "{}" } else { args.as_str() }}})
            })
            .collect();
        messages.push(json!({"role": "assistant", "content": content, "tool_calls": tcs}));
        for (id, name, raw) in &calls {
            let args: Value = serde_json::from_str(raw).unwrap_or(json!({}));
            let i = run.tool(name, "");
            run.tool_detail(i, &input_detail(&args));
            let (text, ok) = if name.starts_with("fs__") {
                fs_call(&job.roots, &job.folder, name, &args)
            } else if let Some(h) = hub.as_ref() {
                let r = h.call(name, args);
                let text: String = r["content"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_else(|| r.to_string());
                (text, !r["isError"].as_bool().unwrap_or(false))
            } else {
                ("Unknown tool".into(), false)
            };
            run.tool_done(i, ok);
            let clipped: String = text.chars().take(24_000).collect();
            messages.push(json!({"role": "tool", "tool_call_id": id, "content": clipped}));
        }
        if !run.text.is_empty() && !run.text.ends_with("\n\n") {
            run.delta("\n\n");
        }
    }
    Ok(())
}

fn run_opencue(run: &mut Run, agent: &str, prompt: &str) -> anyhow::Result<()> {
    let agents = crate::mcp::opencue_agents();
    let target = agents
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(agent))
        .ok_or_else(|| anyhow::anyhow!("No encontré el agente {agent} en OpenCue"))?;
    // OpenCue delivers the message from another agent; any other one works as the sender.
    let from = agents
        .iter()
        .find(|a| a.id != target.id)
        .unwrap_or(target)
        .id
        .clone();
    // The OpenCue app does the work: make sure it is open.
    if let Some(app) = crate::catalog::get("opencue") {
        if !crate::apps::status(&app, false).running {
            let _ = crate::apps::start(&app);
            std::thread::sleep(Duration::from_secs(4));
        }
    }
    crate::shellenv::extend_path();
    let cli = which::which("opencue")
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "opencue".into());
    let server = crate::mcp::Server {
        name: "opencue".into(),
        command: cli,
        args: vec!["mcp-serve".into(), "--agent".into(), from],
        ..Default::default()
    };
    let child = McpChild::start(&server, Duration::from_secs(30))?;
    let i = run.tool(&format!("OpenCue → {}", target.name), "");
    let r = child.call(
        "send_to_agent",
        json!({"agent": target.name, "message": prompt}),
        Duration::from_secs(1800),
    )?;
    let text: String = r["content"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let bad = r["isError"].as_bool().unwrap_or(false);
    run.tool_done(i, !bad);
    if bad {
        anyhow::bail!(text);
    }
    let prefix = format!("[{}]:", target.name);
    run.delta(
        text.trim()
            .strip_prefix(&prefix)
            .unwrap_or(text.trim())
            .trim(),
    );
    Ok(())
}

// ---------- sending ----------

/// What the composer sends.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SendOpts {
    pub chat: Option<String>,
    pub text: String,
    pub model: String,
    pub tools: Vec<String>,
    pub files: Vec<Attachment>,
    /// SKILL.md paths on for this chat.
    pub skills: Vec<String>,
    pub project: String,
    pub folder: String,
    pub mode: String,
    /// OpenCue agent @mentioned: the message goes to it.
    pub agent: String,
    /// Keep only this many messages before adding the new one (edit or regenerate).
    pub truncate: Option<usize>,
    pub client: crate::prompt::Client,
    /// Local model settings for this chat (None = keep the chat's).
    pub params: Option<Params>,
}

/// What a local model gets: the system prompt, the part of the conversation that fits, the
/// context window, how much of it is used and, when it was compacted, the new summary.
struct Fitted {
    system: String,
    history: Vec<(String, String)>,
    window: usize,
    compact: Option<(String, usize)>,
}

/// The window of a local model, read from the server that runs it.
fn local_window(kind: &str, model: &str) -> crate::context::Window {
    use crate::context;
    if kind == "ollama" {
        context::ollama_window(model)
    } else {
        crate::llamacpp::find()
            .map(|b| context::llamacpp_window(&b, model))
            .unwrap_or(context::Window {
                n: context::LOCAL_DEFAULT,
                known: false,
            })
    }
}

/// A message as a local model reads it in the history.
fn history_text(m: &Msg) -> String {
    if m.role == "user" {
        user_content(m)
    } else {
        crate::artifacts::stub(&m.text)
    }
}

/// Fits the conversation in a local model's context (Ollama, llama.cpp). When it doesn't fit,
/// the oldest messages are summarized by the same model ("autocompact") and the user gets a
/// notice; a message that can't fit even alone is not sent.
fn fit_local(
    run: &mut Run,
    kind: &str,
    model: &str,
    prior: &Chat,
    latest: &Msg,
    // The model's window and how many tokens its tool definitions take.
    (win, tool_tokens): (crate::context::Window, usize),
    build: &dyn Fn(&str, usize, usize) -> (String, crate::context::Parts),
) -> anyhow::Result<Fitted> {
    use crate::context::{self, tokens, Usage};
    let window = win.n;
    // Room for the answer, and for the current artifacts and the project's files in the prompt.
    let reserve = (window / 5).clamp(768, 8_192);
    let mut art_budget = (window / 4).max(600);
    let mut know_budget = window / 4;
    // A message in tokens, and how many of them are its attachments.
    let attached = |m: &Msg, text: &str| (attached_chars(m, text) * 2).div_ceil(7);
    let latest_text = user_content(latest);
    let latest_t = tokens(&latest_text);
    let latest_files = attached(latest, &latest_text);
    let n = prior.messages.len();
    let mut summary = prior.summary.clone();
    let mut upto = if summary.trim().is_empty() {
        0
    } else {
        prior.summary_upto.min(n)
    };
    let (mut sys, mut sizes) = build(&summary, art_budget, know_budget);
    let fixed = |sys: &str| tokens(sys) + tool_tokens + latest_t + reserve;
    let auto = window - reserve;
    if fixed(&sys) > window {
        let (bare_sys, bare_sizes) = build("", 0, 0);
        let bare = fixed(&bare_sys);
        let need = bare - reserve;
        if need > window {
            run.usage(Usage::new(
                (window, auto),
                bare_sizes,
                tokens(&bare_sys),
                tool_tokens,
                latest_t,
                latest_files,
            ));
            anyhow::bail!(context::too_long(model, need, win, kind == "llamacpp"));
        }
        // The summary, the artifacts or the project's files are what's too big: share what's
        // left between them, keeping a tenth of the window for the conversation.
        let room = window.saturating_sub(bare + window / 10);
        summary = context::clip(&summary, 300.min(room / 4));
        let room = room.saturating_sub(tokens(&summary));
        know_budget = know_budget.min(room * 3 / 5);
        art_budget = art_budget.min(room - know_budget);
        (sys, sizes) = build(&summary, art_budget, know_budget);
    }
    let hist_of = |from: usize| -> Vec<(String, String)> {
        prior.messages[from..]
            .iter()
            .filter(|m| usable(m))
            .map(|m| {
                (
                    if m.role == "user" {
                        "user"
                    } else {
                        "assistant"
                    }
                    .to_string(),
                    history_text(m),
                )
            })
            .collect()
    };
    let size = |h: &[(String, String)]| h.iter().map(|(_, t)| tokens(t) + 4).sum::<usize>();
    let mut history = hist_of(upto);
    let budget = window.saturating_sub(fixed(&sys));
    let mut compact = None;
    if size(&history) > budget {
        // Keep the newest messages that fit in half the room, starting on a user message, and
        // condense everything before them.
        let mut keep_from = n;
        let mut used = 0;
        for i in (upto..n).rev() {
            if !usable(&prior.messages[i]) {
                continue;
            }
            let t = tokens(&history_text(&prior.messages[i])) + 4;
            if used + t > budget / 2 {
                break;
            }
            used += t;
            keep_from = i;
        }
        while keep_from < n && prior.messages[keep_from].role != "user" {
            keep_from += 1;
        }
        let old: Vec<&Msg> = prior.messages[upto..keep_from]
            .iter()
            .filter(|m| usable(m))
            .collect();
        let max_summary = (budget / 3).clamp(200, 1_500);
        let (new_summary, ok) = match summarize(kind, model, &summary, &old, window, max_summary) {
            Ok(t) if !t.trim().is_empty() => (t, true),
            _ => (summary.clone(), false),
        };
        summary = context::clip(&new_summary, max_summary);
        upto = keep_from;
        run.notice(context::notice(ok));
        compact = Some((summary.clone(), upto));
        (sys, sizes) = build(&summary, art_budget, know_budget);
        history = hist_of(upto);
        // Still too big (a huge last answer): drop from the oldest kept.
        let budget = window.saturating_sub(fixed(&sys));
        while size(&history) > budget && !history.is_empty() {
            history.remove(0);
        }
    }
    // Chat templates want the conversation to start with the user.
    while history.first().map(|h| h.0 != "user").unwrap_or(false) {
        history.remove(0);
    }
    // `history` is the end of the usable messages.
    let files: usize = prior.messages[upto..]
        .iter()
        .rev()
        .filter(|m| usable(m))
        .zip(history.iter().rev())
        .map(|(m, (_, text))| attached(m, text))
        .sum();
    run.usage(Usage::new(
        (window, auto),
        sizes,
        tokens(&sys),
        tool_tokens,
        latest_t + size(&history),
        latest_files + files,
    ));
    Ok(Fitted {
        system: sys,
        history,
        window,
        compact,
    })
}

/// Condenses `old` (and the summary there already was) with the same model, without tools.
fn summarize(
    kind: &str,
    model: &str,
    prev: &str,
    old: &[&Msg],
    window: usize,
    max_tokens: usize,
) -> anyhow::Result<String> {
    use crate::context::{self, tokens};
    let en = crate::settings::english();
    let room = window.saturating_sub(max_tokens + tokens(context::SUMMARY_PROMPT) + 512);
    let mut convo = String::new();
    for m in old {
        let who = if m.role == "user" {
            "User"
        } else {
            "Assistant"
        };
        let mut t = crate::artifacts::stub(m.text.trim());
        for f in &m.files {
            t.push_str(&format!("\n[attached: {}]", f.name));
        }
        convo.push_str(&format!("{who}: {t}\n\n"));
    }
    let mut body = String::new();
    if !prev.trim().is_empty() {
        body.push_str(&format!(
            "Summary of what came before:\n{}\n\n",
            prev.trim()
        ));
    }
    // Newest last; if it doesn't all fit, the oldest part goes (the previous summary covers it).
    let max_chars = (room * 7 / 2).saturating_sub(body.len()).max(2_000);
    if convo.len() > max_chars {
        let mut st = convo.len() - max_chars;
        while !convo.is_char_boundary(st) {
            st += 1;
        }
        convo = format!("[…]\n{}", &convo[st..]);
    }
    body.push_str("Conversation to condense:\n\n");
    body.push_str(&convo);
    body.push_str(&format!(
        "\n\nWrite the summary now, in {}, in at most about {} words.",
        if en { "English" } else { "Spanish" },
        max_tokens * 3 / 4
    ));
    complete(kind, model, context::SUMMARY_PROMPT, &body, window)
}

/// One answer from a local model, without streaming or tools.
fn complete(
    kind: &str,
    model: &str,
    system: &str,
    user: &str,
    window: usize,
) -> anyhow::Result<String> {
    let agent = crate::net::agent(Duration::from_secs(5), Duration::from_secs(240));
    let messages =
        json!([{"role": "system", "content": system}, {"role": "user", "content": user}]);
    let text = if kind == "ollama" {
        let v: Value = agent
            .post("http://127.0.0.1:11434/api/chat")
            .send_json(json!({"model": model, "messages": messages, "stream": false, "options": {"num_ctx": window}}))?
            .body_mut()
            .read_json()?;
        v["message"]["content"].as_str().unwrap_or("").to_string()
    } else {
        let base = crate::llamacpp::find().ok_or_else(|| anyhow::anyhow!("llama.cpp"))?;
        let key = crate::settings::load()
            .extra
            .get("llamacpp_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let mut req = agent.post(&format!("{base}/v1/chat/completions"));
        if !key.is_empty() {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        let v: Value = req
            .send_json(json!({"model": model, "messages": messages, "stream": false}))?
            .body_mut()
            .read_json()?;
        v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    // Reasoning models may think out loud first.
    let text = match text.find("</think>") {
        Some(i) => text[i + "</think>".len()..].to_string(),
        None => text,
    };
    Ok(text.trim().to_string())
}

/// Can this model run tools (the hub, file reading)?
fn runner_tools(kind: &str) -> bool {
    matches!(kind, "claude" | "codex" | "gemini" | "ollama" | "llamacpp")
}

/// Adds the user's message, answers it in the background and returns the chat id at once.
pub fn send(app: AppHandle, o: SendOpts) -> anyhow::Result<String> {
    let text = o.text.trim().to_string();
    anyhow::ensure!(
        !text.is_empty() || !o.files.is_empty(),
        "Escribí un mensaje"
    );
    let mut c = o.chat.as_deref().and_then(load).unwrap_or_else(|| Chat {
        id: format!("{:x}", now()),
        created: now(),
        project: o.project.clone(),
        ..Default::default()
    });
    anyhow::ensure!(
        !running().lock().unwrap().contains_key(&c.id),
        "Esperá a que termine la respuesta"
    );
    if let Some(n) = o.truncate {
        c.messages.truncate(n);
        // The summary covered messages that are gone now: start over.
        if c.summary_upto > c.messages.len() {
            c.summary.clear();
            c.summary_upto = 0;
        }
    }
    if c.title.is_empty() {
        let first = if text.is_empty() {
            o.files.first().map(|f| f.name.clone()).unwrap_or_default()
        } else {
            text.clone()
        };
        c.title = first
            .lines()
            .next()
            .unwrap_or("")
            .trim_start_matches('@')
            .chars()
            .take(60)
            .collect();
    }
    let project = crate::projects::get(&c.project);
    // Folder and mode: the chat's, else the project's.
    c.folder = if !o.folder.is_empty() {
        o.folder.clone()
    } else if o.chat.is_none() {
        project
            .as_ref()
            .map(|p| p.folder.clone())
            .unwrap_or_default()
    } else {
        o.folder.clone()
    };
    if !c.folder.is_empty() {
        let dir = crate::paths::expand_path(&c.folder);
        anyhow::ensure!(
            crate::permissions::ensure_picked(&dir) || !dir.exists(),
            "{} {}",
            crate::settings::tr(
                "macOS no deja leer esta carpeta. Dale acceso en Ajustes → Permisos:",
                "macOS doesn't let WorkStudio read this folder. Give it access in Settings → Permissions:"
            ),
            c.folder
        );
    }
    c.mode = if o.mode.is_empty() {
        project
            .as_ref()
            .map(|p| p.mode.clone())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "read".into())
    } else {
        o.mode.clone()
    };
    c.skills = o.skills.clone();
    if let Some(p) = o.params.clone() {
        c.params = p.clean();
    }
    let prior = c.clone();
    let files = store_files(&c.id, &o.files);
    // Skills on: the project's plus the chat's.
    let mut skill_paths: Vec<String> = project
        .as_ref()
        .map(|p| p.skills.clone())
        .unwrap_or_default();
    for s in &o.skills {
        if !skill_paths.contains(s) {
            skill_paths.push(s.clone());
        }
    }
    let off = crate::skills::disabled_paths();
    let active: Vec<(String, String)> = skill_paths
        .iter()
        .filter(|p| !off.contains(p))
        .filter_map(|p| crate::skills::content(p))
        .collect();
    let latest = Msg {
        role: "user".into(),
        text: text.clone(),
        ts: now(),
        files,
        agent: o.agent.clone(),
        skills: active.iter().map(|(n, _)| n.clone()).collect(),
        ..Default::default()
    };
    if o.agent.is_empty() {
        c.model = o.model.clone();
        c.tools = o.tools.clone();
    }
    c.updated = now();
    c.messages.push(latest.clone());
    save(&c);
    let id = c.id.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    running()
        .lock()
        .unwrap()
        .insert(id.clone(), (cancel.clone(), None));
    let model = o.model.clone();
    let tools = o.tools.clone();
    let agent = o.agent.clone();
    let client = o.client.clone();
    std::thread::spawn(move || {
        let mut run = Run {
            app,
            chat: c.id.clone(),
            cancel,
            text: String::new(),
            thinking: String::new(),
            tools: Vec::new(),
            tool_ids: Vec::new(),
            notice: String::new(),
            usage: Default::default(),
        };
        let (kind, name) = model.split_once(':').unwrap_or((model.as_str(), ""));
        let prompt = transcript(&prior, &latest);
        let mut compacted: Option<(String, usize)> = None;
        let mut fit_error: Option<anyhow::Error> = None;
        let res = if !agent.is_empty() {
            run_opencue(&mut run, &agent, &prompt)
        } else {
            let local_kind = matches!(kind, "ollama" | "llamacpp");
            // The chat's settings can turn tools off for a local model.
            let can = runner_tools(kind) && !(local_kind && c.params.no_tools);
            // Folders the model may read.
            let mut roots: Vec<String> = Vec::new();
            if !c.folder.is_empty() {
                roots.push(crate::paths::expand(&c.folder));
            }
            let has_files = c.messages.iter().any(|m| !m.files.is_empty());
            let att_dir = has_files.then(|| files_dir(&c.id).to_string_lossy().into_owned());
            if let Some(d) = &att_dir {
                roots.push(d.clone());
            }
            let catalog = if can {
                crate::skills::list_enabled(Some(&c.folder))
            } else {
                Vec::new()
            };
            for k in &catalog {
                let sp = Path::new(&k.path);
                // `<skills>/<name>/SKILL.md` opens its skills folder; a flat `<skills>/<name>.md` its parent.
                let root = if sp.file_name().map(|n| n == "SKILL.md").unwrap_or(false) {
                    sp.parent().and_then(|d| d.parent())
                } else {
                    sp.parent()
                };
                if let Some(d) = root {
                    let d = d.to_string_lossy().into_owned();
                    if !roots.contains(&d) {
                        roots.push(d);
                    }
                }
            }
            let fs_access = can && !roots.is_empty();
            if !fs_access {
                roots.clear();
            }
            let knowledge: Vec<(String, String)> = project
                .as_ref()
                .map(|p| {
                    p.files
                        .iter()
                        .filter(|f| kind_of(Path::new(&f.path)) == "text")
                        .filter_map(|f| read_text(&f.path, 60_000).map(|t| (f.name.clone(), t)))
                        .collect()
                })
                .unwrap_or_default();
            let agents: Vec<String> = crate::mcp::opencue_agents()
                .into_iter()
                .map(|a| a.name)
                .collect();
            let tools_on = if can { tools.clone() } else { Vec::new() };
            // The latest version of each artifact goes in the prompt whole, once; the history
            // only says where each one was made (see `artifacts::stub`).
            let arts = crate::artifacts::current(
                prior
                    .messages
                    .iter()
                    .filter(|m| m.role == "assistant" && !m.error)
                    .map(|m| m.text.as_str()),
            );
            let build = |summary: &str, art_budget: usize, know_budget: usize| {
                let ctx = crate::prompt::Ctx {
                    summary,
                    artifacts: &arts,
                    artifact_budget: art_budget,
                    knowledge_budget: know_budget,
                    runner: kind,
                    model: name,
                    tools: &tools_on,
                    project: project.as_ref(),
                    folder: &c.folder,
                    mode: &c.mode,
                    fs_access,
                    attachments_dir: att_dir.clone(),
                    active_skills: &active,
                    catalog: &catalog,
                    knowledge: &knowledge,
                    agents: &agents,
                    client: &client,
                };
                (crate::prompt::build(&ctx), crate::prompt::sizes(&ctx))
            };
            let local = matches!(kind, "ollama" | "llamacpp");
            let mut history = Vec::new();
            let mut num_ctx = 0;
            let mut tool_budget = 0;
            let system = if local {
                let fs = !roots.is_empty();
                let hub = (!tools_on.is_empty()).then(|| cached_hub(&tools_on));
                // The real window the server has the model loaded with (or will load it with).
                let win = local_window(kind, name);
                // Tool definitions get at most a quarter of it, so the conversation has room.
                tool_budget = (win.n / 4).max(400);
                let tool_tokens = crate::context::tokens(
                    &serde_json::to_string(&function_defs(hub.as_deref(), fs, tool_budget))
                        .unwrap_or_default(),
                );
                match fit_local(
                    &mut run,
                    kind,
                    name,
                    &prior,
                    &latest,
                    (win, tool_tokens),
                    &build,
                ) {
                    Ok(f) => {
                        history = f.history;
                        num_ctx = f.window;
                        if let Some(cmp) = f.compact {
                            compacted = Some(cmp);
                        }
                        f.system
                    }
                    Err(e) => {
                        fit_error = Some(e);
                        String::new()
                    }
                }
            } else {
                let (sys, sizes) = build(&prior.summary, 30_000, 34_000);
                // Claude Code, Codex and Gemini keep their own context: only show how full it is.
                let window = crate::context::cloud_window(kind, name);
                if window > 0 {
                    let mut u = crate::context::Usage::new(
                        (window, 0),
                        sizes,
                        crate::context::tokens(&sys),
                        0,
                        crate::context::tokens(&prompt),
                        transcript_files(&prior, &latest),
                    );
                    if kind == "claude" && prior.ctx_real && prior.model.starts_with("claude:") {
                        u.expect_cli(prior.ctx_parts.get("cli").copied().unwrap_or(0));
                    }
                    run.usage(u);
                }
                sys
            };
            let job = Job {
                kind: kind.to_string(),
                model: name.to_string(),
                tools: tools_on,
                system,
                prompt,
                latest,
                folder: crate::paths::expand(&c.folder),
                mode: c.mode.clone(),
                roots,
                history,
                num_ctx,
                tool_budget,
                params: c.params.clone(),
            };
            if let Some(e) = fit_error.take() {
                Err(e)
            } else {
                match job.kind.as_str() {
                    "claude" => run_claude(&mut run, &job),
                    "codex" => run_codex(&mut run, &job),
                    "gemini" => run_gemini(&mut run, &job),
                    "ollama" => run_ollama(&mut run, &job),
                    "llamacpp" => run_openai(&mut run, &job),
                    "opencue" => run_opencue(&mut run, &job.model, &job.prompt),
                    _ => Err(anyhow::anyhow!("Elegí un modelo")),
                }
            }
        };
        let (msg_text, error) = match res {
            Ok(()) if run.cancelled() && run.text.is_empty() => (
                crate::settings::tr("Respuesta cancelada.", "Answer cancelled.").to_string(),
                true,
            ),
            Ok(()) => (run.text.clone(), false),
            Err(e) => {
                let mut t = run.text.clone();
                if !t.is_empty() {
                    t.push_str("\n\n");
                }
                t.push_str(&e.to_string());
                (t, true)
            }
        };
        if let Some(mut saved) = load(&c.id) {
            saved.messages.push(Msg {
                role: "assistant".into(),
                text: msg_text.clone(),
                ts: now(),
                model: if agent.is_empty() {
                    model.clone()
                } else {
                    format!("opencue:{agent}")
                },
                tools: run.tools.clone(),
                error,
                thinking: run.thinking.clone(),
                agent: agent.clone(),
                notice: run.notice.clone(),
                ..Default::default()
            });
            if let Some((sum, upto)) = compacted {
                saved.summary = sum;
                saved.summary_upto = upto;
            }
            if run.usage.window > 0 {
                saved.ctx_used = run.usage.used;
                saved.ctx_window = run.usage.window;
                saved.ctx_auto = run.usage.auto;
                saved.ctx_parts = run.usage.parts.clone();
                saved.ctx_real = run.usage.real;
            }
            saved.updated = now();
            save(&saved);
        }
        running().lock().unwrap().remove(&c.id);
        run.emit(if error { "error" } else { "done" }, &msg_text);
    });
    Ok(id)
}

pub fn is_running(chat: &str) -> bool {
    running().lock().unwrap().contains_key(chat)
}

// ---------- artifacts ----------

fn artifacts_dir() -> PathBuf {
    let d = crate::paths::ws_dir().join("artifacts");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Stores an HTML artifact so the `wsart:` protocol can serve it in a sandboxed frame.
pub fn artifact_put(html: &str) -> anyhow::Result<String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    html.hash(&mut h);
    let key = format!("{:016x}", h.finish());
    let p = artifacts_dir().join(format!("{key}.html"));
    if !p.exists() {
        std::fs::write(&p, html)?;
    }
    Ok(key)
}

pub fn artifact_get(key: &str) -> Option<Vec<u8>> {
    let k: String = key.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if k.is_empty() {
        return None;
    }
    std::fs::read(artifacts_dir().join(format!("{k}.html"))).ok()
}

/// Writes an artifact to a file the system can open (browser, editor).
pub fn artifact_export(name: &str, content: &str) -> anyhow::Result<PathBuf> {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let d = artifacts_dir().join("export");
    std::fs::create_dir_all(&d)?;
    let p = d.join(if clean.is_empty() {
        "artifact.txt".to_string()
    } else {
        clean
    });
    std::fs::write(&p, content)?;
    Ok(p)
}

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn codex_list_puts_account_models_and_latest_first() {
        let cache = json!({"models": [
            {"slug": "gpt-5.6-luna", "display_name": "GPT-5.6-Luna", "visibility": "list", "priority": 9},
            {"slug": "gpt-6-luna", "display_name": "GPT-6-Luna", "visibility": "list", "priority": 5},
            {"slug": "gpt-reserve", "visibility": "hide", "priority": 4}
        ]});
        let m = codex_models(Some(&cache));
        assert_eq!(m[0].0, "");
        assert!(m
            .iter()
            .any(|(id, n)| id == "latest:gpt-6-luna" && n == "GPT Luna · latest"));
        assert!(m.iter().any(|(id, _)| id == "latest:gpt-6.1-sol"));
        assert!(!m.iter().any(|(id, _)| id.contains("reserve")));
        assert_eq!(codex_name("gpt-5.1-codex-max"), "GPT-5.1-Codex-Max");
        // Versions come newest first.
        let v: Vec<&str> = m
            .iter()
            .filter(|(id, _)| !id.is_empty() && !id.starts_with("latest:"))
            .map(|(id, _)| id.as_str())
            .collect();
        assert_eq!(v[0], "gpt-6.1-sol");
    }

    #[test]
    fn attachments_are_counted_apart_from_the_text() {
        let f = std::env::temp_dir().join(format!("ws-att-{}.txt", std::process::id()));
        std::fs::write(&f, "x".repeat(7_000)).unwrap();
        let msg = |text: &str, file: bool| Msg {
            role: "user".into(),
            text: text.into(),
            files: file
                .then(|| Attachment {
                    name: "a.txt".into(),
                    path: f.to_string_lossy().into_owned(),
                    kind: "text".into(),
                    size: 7_000,
                })
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let mut c = Chat::default();
        assert_eq!(transcript_files(&c, &msg("hola", false)), 0);
        let one = transcript_files(&c, &msg("hola", true));
        assert!((2_000..2_100).contains(&one), "{one}");
        c.messages = vec![msg("antes", true)];
        // Rounded up once, not once per file: the length of the path decides if they differ by one.
        let two = transcript_files(&c, &msg("hola", true));
        assert!((one * 2 - 1..=one * 2).contains(&two), "{two}");
        // Cut out by newer, longer messages: it isn't in the prompt any more.
        c.messages.push(msg(&"y".repeat(TRANSCRIPT_MAX), false));
        assert_eq!(transcript_files(&c, &msg("hola", false)), 0);
        let _ = std::fs::remove_file(&f);
        let u = json!({"input_tokens": 3, "cache_creation_input_tokens": 4000, "cache_read_input_tokens": 9000, "output_tokens": 1});
        assert_eq!(prompt_tokens(&u), 13_003);
    }

    #[test]
    fn file_tools_stay_inside_their_folders() {
        let root = std::env::temp_dir().join(format!("ws-fs-{}", now()));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("a.txt"), "hola\nmundo").unwrap();
        let roots = vec![root.to_string_lossy().into_owned()];
        let base = roots[0].clone();
        let (out, ok) = fs_call(&roots, &base, "fs__read", &json!({"path": "sub/a.txt"}));
        assert!(ok && out.contains("mundo"));
        let (out, ok) = fs_call(&roots, &base, "fs__search", &json!({"text": "MUNDO"}));
        assert!(ok && out.contains("a.txt:2"));
        let (_, ok) = fs_call(
            &roots,
            &base,
            "fs__read",
            &json!({"path": "../../etc/passwd"}),
        );
        assert!(!ok);
        let (out, _) = fs_call(&roots, &base, "fs__list", &json!({"path": "."}));
        assert_eq!(out, "sub/");
        assert_eq!(kind_of(&root.join("sub").join("a.txt")), "text");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn streamed_tool_calls_are_joined_by_index() {
        let mut calls = Vec::new();
        let chunks = [
            json!({"tool_calls": [{"index": 0, "id": "c1", "function": {"name": "brain__search", "arguments": "{\"q\":"}}]}),
            json!({"tool_calls": [{"index": 0, "function": {"arguments": "\"hola\"}"}}]}),
            json!({"tool_calls": [{"index": 1, "id": "c2", "function": {"name": "fs__list", "arguments": "{}"}}]}),
            json!({"content": "x"}),
        ];
        for c in &chunks {
            merge_tool_calls(c, &mut calls);
        }
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[0],
            (
                "c1".into(),
                "brain__search".into(),
                "{\"q\":\"hola\"}".into()
            )
        );
        assert_eq!(calls[1].1, "fs__list");
    }

    #[test]
    fn claude_gets_edit_tools_only_when_editing() {
        assert!(claude_tools(false, false).is_empty());
        assert_eq!(claude_tools(true, false), vec!["Read", "Glob", "Grep"]);
        assert!(claude_tools(true, true).contains(&"Edit"));
        assert_eq!(input_detail(&json!({"file_path": "src/a.rs"})), "src/a.rs");
        assert_eq!(input_detail(&json!({"query": "tauri"})), "tauri");
    }

    #[test]
    fn local_params_reach_ollama_and_llamacpp() {
        let p = Params {
            think: "off".into(),
            temperature: Some(5.0),
            top_k: Some(40),
            max_tokens: Some(0),
            seed: Some(7),
            ..Default::default()
        }
        .clean();
        assert_eq!(p.temperature, Some(2.0));
        assert_eq!(p.max_tokens, None);
        let mut b = json!({});
        p.ollama(&mut b, 8192);
        assert_eq!(b["options"]["num_ctx"], 8192);
        assert_eq!(b["options"]["temperature"], 2.0);
        assert_eq!(b["options"]["top_k"], 40);
        assert_eq!(b["options"]["seed"], 7);
        assert!(b["options"].get("num_predict").is_none());
        assert_eq!(b["think"], false);
        let mut o = json!({});
        p.openai(&mut o);
        assert_eq!(o["temperature"], 2.0);
        assert_eq!(o["chat_template_kwargs"]["enable_thinking"], false);
        // Nothing set: the request stays as it was.
        let mut e = json!({});
        Params::default().ollama(&mut e, 0);
        Params::default().openai(&mut e);
        assert_eq!(e, json!({}));
        let g = Params {
            think: "high".into(),
            ..Default::default()
        };
        let mut b = json!({});
        g.ollama(&mut b, 0);
        assert_eq!(b["think"], "high");
        assert_eq!(
            Params {
                think: "weird".into(),
                ..Default::default()
            }
            .clean()
            .think,
            ""
        );
    }
}
