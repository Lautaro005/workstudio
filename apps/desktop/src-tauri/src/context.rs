//! How much a local model can read at once (its context window) and keeping a conversation inside
//! it ("autocompact"), as OpenBlocks does since its 0.1.7.
//!
//! Ollama starts a model with a few thousand tokens unless it is told otherwise, and llama.cpp
//! with what `-c` said. When a conversation outgrows that, the oldest messages are summarized by
//! the same model and the summary rides along in the system prompt; the user sees a short notice
//! and a ring in the composer shows how full the context is. A single message that can't fit even
//! alone is not sent: the user gets a plain explanation instead.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// The context WorkStudio asks Ollama for (or the model's own maximum when it is smaller): big
/// enough for the tools and a real conversation, small enough for a laptop.
pub const OLLAMA_CTX: usize = 16_384;
/// When the window of a local server can't be read.
pub const LOCAL_DEFAULT: usize = 8_192;

/// A rough token count: about 3.5 characters per token in Spanish and English text, rounded up
/// so the estimate errs on the safe side.
pub fn tokens(s: &str) -> usize {
    (s.chars().count() * 2).div_ceil(7) + 4
}

fn cache() -> &'static Mutex<HashMap<String, usize>> {
    static C: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// What a running server said, for a short while: the user can reload a model with another
/// context in the llama.cpp app (or Ollama's) and the next message should see it.
fn recent() -> &'static Mutex<HashMap<String, (Instant, usize)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, usize)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}
const RECENT: Duration = Duration::from_secs(30);

fn quick() -> ureq::Agent {
    crate::net::agent(Duration::from_secs(2), Duration::from_secs(4))
}

/// The window a local model reads with, and whether it came from the server (`known`) or is
/// [`LOCAL_DEFAULT`] because the server didn't say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub n: usize,
    pub known: bool,
}

/// An Ollama model's own maximum (`/api/show`), remembered per model.
fn ollama_max(model: &str) -> Option<usize> {
    let key = format!("ollama|{model}");
    if let Some(n) = cache().lock().unwrap().get(&key) {
        return Some(*n);
    }
    let max = quick()
        .post("http://127.0.0.1:11434/api/show")
        .send_json(json!({ "model": model }))
        .ok()
        .and_then(|mut r| r.body_mut().read_json::<Value>().ok())
        .and_then(|v| show_max(&v))?;
    cache().lock().unwrap().insert(key, max);
    Some(max)
}

fn show_max(v: &Value) -> Option<usize> {
    v["model_info"].as_object().and_then(|o| {
        o.iter().find_map(|(k, v)| {
            k.ends_with(".context_length")
                .then(|| v.as_u64().map(|n| n as usize))
                .flatten()
        })
    })
}

/// The context Ollama already has `model` loaded with (`/api/ps`), e.g. what the user set in the
/// Ollama app.
fn ollama_loaded(model: &str) -> Option<usize> {
    let v: Value = quick()
        .get("http://127.0.0.1:11434/api/ps")
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    ps_ctx(&v, model)
}

fn ps_ctx(v: &Value, model: &str) -> Option<usize> {
    let same = |n: &str| n == model || n == format!("{model}:latest");
    v["models"].as_array()?.iter().find_map(|m| {
        let name = m["name"].as_str().or(m["model"].as_str())?;
        same(name)
            .then(|| m["context_length"].as_u64().map(|n| n as usize))
            .flatten()
    })
}

/// The context to run an Ollama model with. If it is already loaded with more than
/// [`OLLAMA_CTX`] (the user gave it more in the Ollama app), that; otherwise its own maximum
/// capped at [`OLLAMA_CTX`]. It is sent as `num_ctx`, so this is what the model really reads.
pub fn ollama_window(model: &str) -> Window {
    let max = ollama_max(model);
    let want = max.unwrap_or(OLLAMA_CTX).clamp(2_048, OLLAMA_CTX);
    let n = match ollama_loaded(model) {
        Some(l) if l > want => l.min(max.unwrap_or(l)),
        _ => want,
    };
    Window {
        n,
        known: max.is_some(),
    }
}

/// The window llama-server has `model` loaded with (what the llama.cpp app was told), see
/// [`crate::llamacpp::context_window`].
pub fn llamacpp_window(base: &str, model: &str) -> Window {
    let key = format!("llamacpp|{base}|{model}");
    if let Some((at, n)) = recent().lock().unwrap().get(&key) {
        if at.elapsed() < RECENT {
            return Window { n: *n, known: true };
        }
    }
    match crate::llamacpp::context_window(base, model) {
        Some(n) => {
            recent().lock().unwrap().insert(key, (Instant::now(), n));
            Window { n, known: true }
        }
        None => Window {
            n: LOCAL_DEFAULT,
            known: false,
        },
    }
}

/// How much the models behind the CLIs read at once (they keep their own context; WorkStudio only
/// shows how full it is). Claude: 200k (1M for the `[1m]` models); Codex (GPT-5): 272k of input;
/// Gemini: 1M.
pub fn cloud_window(kind: &str, model: &str) -> usize {
    let m = model.to_lowercase();
    match kind {
        "claude" if m.contains("[1m]") || m.ends_with("-1m") => 1_000_000,
        "claude" => 200_000,
        "codex" => 272_000,
        "gemini" => 1_048_576,
        _ => 0,
    }
}

/// What takes up the context, in tokens: "messages", "files" (attached or from the project),
/// "artifacts", "summary", "tools", "skills", "instructions" and "cli" (what Claude Code adds
/// on its own, its tools included).
pub type Parts = BTreeMap<String, usize>;

/// How full the context is on an answer: what the composer's ring and its panel show.
#[derive(serde::Serialize, Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub used: usize,
    pub window: usize,
    /// From how many tokens the conversation gets summarized; 0 = never.
    pub auto: usize,
    /// They add up to `used`.
    pub parts: Parts,
    /// `used` is what the model reported, not WorkStudio's estimate.
    pub real: bool,
}

impl Usage {
    /// `sizes` are the blocks inside the system prompt ([`crate::prompt::sizes`]), `system` the
    /// whole of it, `tools` the tool definitions, `convo` the conversation with the new message
    /// and `files` the attachments inside it.
    pub fn new(
        (window, auto): (usize, usize),
        mut sizes: Parts,
        system: usize,
        tools: usize,
        convo: usize,
        files: usize,
    ) -> Usage {
        let files = files.min(convo);
        let blocks: usize = sizes.values().sum();
        for (k, n) in [
            ("instructions", system.saturating_sub(blocks)),
            ("tools", tools),
            ("messages", convo - files),
            ("files", files),
        ] {
            *sizes.entry(k.into()).or_default() += n;
        }
        sizes.retain(|_, n| *n > 0);
        Usage {
            used: sizes.values().sum(),
            window,
            auto,
            parts: sizes,
            real: false,
        }
    }

    /// Adds what Claude Code took on its own in the previous answer, until this one reports it,
    /// so the ring doesn't drop and jump back on every message.
    pub fn expect_cli(&mut self, cli: usize) {
        self.parts.remove("tools");
        self.parts.insert("cli".into(), cli);
        self.used = self.parts.values().sum();
    }

    /// Takes the total the model reported: what WorkStudio didn't send is the CLI's own prompt
    /// and tools.
    pub fn measured(&mut self, total: usize) {
        self.parts.remove("cli");
        self.parts.remove("tools");
        let ours: usize = self.parts.values().sum();
        if total >= ours {
            self.parts.insert("cli".into(), total - ours);
        } else {
            // The estimate was high: shrink every part alike.
            for n in self.parts.values_mut() {
                *n = *n * total / ours;
            }
            let rest = total - self.parts.values().sum::<usize>();
            *self.parts.entry("messages".into()).or_default() += rest;
        }
        self.parts.retain(|_, n| *n > 0);
        self.used = total;
        self.real = true;
    }
}

/// The words for "thousand tokens", rounded: 16384 → "16".
pub fn k(n: usize) -> String {
    let v = n as f32 / 1000.0;
    if v >= 10.0 {
        format!("{}", v.round() as usize)
    } else {
        format!("{v:.1}")
    }
}

/// The instructions for summarizing the older part of a conversation.
pub const SUMMARY_PROMPT: &str = "You condense the earlier part of a conversation between a user and an AI assistant, so the assistant can keep going without the full text. Write a compact summary in the user's language with: what the user wants and asked for, decisions and conclusions, facts, figures, names, paths and links that matter (exact), files and artifacts that were made (by id and title, with what they contain and what is still wrong or pending), and anything still open. Bullet points, no preamble, no commentary. Don't copy artifact contents: they are kept apart.";

/// The notice the user sees when the conversation was compacted (`ok`) or trimmed.
pub fn notice(ok: bool) -> &'static str {
    if ok {
        crate::settings::tr(
            "La conversación se hizo larga para este modelo, así que resumí los mensajes anteriores para poder seguir. Recuerda lo importante, aunque no cada detalle; los artefactos quedan completos. Si cambiás de tema, conviene empezar un chat nuevo.",
            "This conversation got long for this model, so I summarized the earlier messages to keep going. It remembers the important parts, not every detail; artifacts are kept whole. If you change topics, a new chat works better.",
        )
    } else {
        crate::settings::tr(
            "La conversación se hizo larga para este modelo y no pude resumirla, así que dejé afuera los mensajes más viejos. Si algo del principio importa, repetilo o empezá un chat nuevo.",
            "This conversation got long for this model and I couldn't summarize it, so the oldest messages were left out. If something from the beginning matters, repeat it or start a new chat.",
        )
    }
}

/// The explanation for a message that doesn't fit even alone. `known` says whether the window
/// came from the server; `llama` adds how to give the model more context.
pub fn too_long(model: &str, need: usize, window: Window, llama: bool) -> String {
    let en = crate::settings::english();
    let mut s = if en {
        format!("This message is too long for {model}: it needs about {}k tokens and the model can read about {}k at a time. Shorten it, split it into parts, attach fewer or smaller files, or pick a model with a larger context.", k(need), k(window.n))
    } else {
        format!("Este mensaje es demasiado largo para {model}: necesita unos {} mil tokens y el modelo puede leer unos {} mil de una vez. Acortalo, dividilo en partes, adjuntá menos archivos o más chicos, o elegí un modelo con más contexto.", k(need), k(window.n))
    };
    if !window.known {
        s.push_str(if en {
            " (WorkStudio couldn't read this model's context from the server, so it assumed a small one: check that it is running.)"
        } else {
            " (WorkStudio no pudo leer el contexto de este modelo en el servidor y supuso uno chico: fijate que esté corriendo.)"
        });
    } else if llama {
        s.push_str(if en {
            " In the llama.cpp app you can load the model with a larger context (-c)."
        } else {
            " En la app de llama.cpp podés cargar el modelo con más contexto (-c)."
        });
    }
    s
}

/// Cuts `s` to about `max_tokens`, keeping the start.
pub fn clip(s: &str, max_tokens: usize) -> String {
    let max = max_tokens * 7 / 2;
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push_str("\n…");
    out
}

/// Keeps the tool definitions (OpenAI `tools`) of a local model within `budget` tokens, so a
/// small window still has room for the conversation: first the descriptions get shorter (their
/// first sentence), then the tools that come through another app's connections
/// (`brain__gmail__…`) go, then the last ones.
pub fn fit_tools(mut defs: Vec<Value>, budget: usize) -> Vec<Value> {
    let size = |d: &[Value]| tokens(&serde_json::to_string(d).unwrap_or_default());
    if budget == 0 || size(&defs) <= budget {
        return defs;
    }
    for d in defs.iter_mut() {
        let f = &mut d["function"];
        if let Some(desc) = f["description"].as_str() {
            f["description"] = Value::String(first_sentence(desc, 160));
        }
        if let Some(props) = f["parameters"]["properties"].as_object_mut() {
            for p in props.values_mut() {
                if let Some(desc) = p["description"].as_str() {
                    p["description"] = Value::String(first_sentence(desc, 80));
                }
            }
        }
    }
    if size(&defs) <= budget {
        return defs;
    }
    let proxied = |d: &Value| {
        d["function"]["name"]
            .as_str()
            .unwrap_or("")
            .matches("__")
            .count()
            > 1
    };
    defs.retain(|d| !proxied(d));
    while size(&defs) > budget && !defs.is_empty() {
        defs.pop();
    }
    defs
}

fn first_sentence(s: &str, max: usize) -> String {
    let s = s.trim();
    let cut = s
        .find(". ")
        .map(|i| i + 1)
        .or_else(|| s.find('\n'))
        .unwrap_or(s.len());
    let t: String = s[..cut].chars().take(max).collect();
    t.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates() {
        assert!(tokens("hola") >= 1);
        let t = tokens(&"a".repeat(3500));
        assert!((1000..1100).contains(&t));
        assert_eq!(k(16_384), "16");
        assert_eq!(k(8_192), "8.2");
        assert!(clip(&"x".repeat(1000), 10).chars().count() < 60);
    }

    #[test]
    fn the_parts_add_up_to_what_is_used() {
        let sum = |u: &Usage| u.parts.values().sum::<usize>();
        let sizes = Parts::from([("tools".into(), 100), ("files".into(), 200)]);
        let mut u = Usage::new((16_384, 13_107), sizes, 1_000, 500, 900, 300);
        assert_eq!((u.used, sum(&u)), (2_400, 2_400));
        assert_eq!(u.parts["instructions"], 700);
        assert_eq!(u.parts["tools"], 600);
        assert_eq!(u.parts["files"], 500);
        assert_eq!(u.parts["messages"], 600);
        assert!(!u.parts.contains_key("summary") && !u.real);
        u.expect_cli(4_000);
        assert_eq!((u.used, sum(&u)), (5_800, 5_800));
        u.measured(9_000);
        assert_eq!((u.used, sum(&u), u.real), (9_000, 9_000, true));
        assert_eq!(u.parts["cli"], 7_200);
        // Less than estimated: everything still adds up.
        u.measured(1_001);
        assert_eq!((u.used, sum(&u)), (1_001, 1_001));
        assert!(!u.parts.contains_key("cli"));
    }

    #[test]
    fn reads_the_window_servers_report() {
        let ps = json!({"models": [{"name": "qwen3:latest", "context_length": 32768}]});
        assert_eq!(ps_ctx(&ps, "qwen3"), Some(32768));
        assert_eq!(ps_ctx(&ps, "llama3.2"), None);
        let show =
            json!({"model_info": {"general.architecture": "qwen3", "qwen3.context_length": 40960}});
        assert_eq!(show_max(&show), Some(40960));
        let loaded = json!({"id": "a/b:Q4", "status": {"value": "loaded", "args": ["llama-server", "-c", "32768"]}});
        assert_eq!(crate::llamacpp::entry_ctx(&loaded), Some(32768));
        let eff = json!({"memory": {"effective": {"n_ctx": 65536}}, "status": {"value": "loaded", "args": ["llama-server", "--ctx-size", "0"]}});
        assert_eq!(crate::llamacpp::entry_ctx(&eff), Some(65536));
        let zero = json!({"status": {"value": "unloaded", "args": ["--ctx-size=0"]}});
        assert_eq!(crate::llamacpp::entry_ctx(&zero), None);
        assert_eq!(cloud_window("claude", "sonnet"), 200_000);
        assert_eq!(cloud_window("claude", "opus[1m]"), 1_000_000);
        assert_eq!(cloud_window("ollama", "x"), 0);
    }

    #[test]
    fn tools_fit_a_small_window() {
        let tool = |name: &str| json!({"type": "function", "function": {"name": name, "description": format!("{}. {}", "Does a thing", "More words here. ".repeat(60)), "parameters": {"type": "object", "properties": {"q": {"type": "string", "description": "The query. ".repeat(20)}}}}});
        let defs: Vec<Value> = (0..30)
            .map(|i| tool(&format!("brain__t{i}")))
            .chain((0..30).map(|i| tool(&format!("brain__gmail__t{i}"))))
            .collect();
        let all = tokens(&serde_json::to_string(&defs).unwrap());
        assert_eq!(fit_tools(defs.clone(), all + 10).len(), 60);
        let short = fit_tools(defs.clone(), all / 3);
        assert!(tokens(&serde_json::to_string(&short).unwrap()) <= all / 3);
        assert_eq!(short[0]["function"]["description"], "Does a thing.");
        let tight = fit_tools(defs, 600);
        assert!(!tight.is_empty());
        assert!(tight
            .iter()
            .all(|d| !d["function"]["name"].as_str().unwrap().contains("gmail")));
    }
}
