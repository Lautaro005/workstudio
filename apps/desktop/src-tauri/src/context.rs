//! How much a local model can read at once (its context window) and keeping a conversation inside
//! it ("autocompact"), as OpenBlocks does since its 0.1.7.
//!
//! Ollama starts a model with a few thousand tokens unless it is told otherwise, and llama.cpp
//! with what `-c` said. When a conversation outgrows that, the oldest messages are summarized by
//! the same model and the summary rides along in the system prompt; the user sees a short notice
//! and a ring in the composer shows how full the context is. A single message that can't fit even
//! alone is not sent: the user gets a plain explanation instead.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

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

fn quick() -> ureq::Agent {
    crate::net::agent(Duration::from_secs(2), Duration::from_secs(4))
}

/// The context to run an Ollama model with: its own maximum (from `/api/show`), capped at
/// [`OLLAMA_CTX`]. Remembered per model.
pub fn ollama_window(model: &str) -> usize {
    let key = format!("ollama|{model}");
    if let Some(n) = cache().lock().unwrap().get(&key) {
        return *n;
    }
    let max = quick()
        .post("http://127.0.0.1:11434/api/show")
        .send_json(json!({ "model": model }))
        .ok()
        .and_then(|mut r| r.body_mut().read_json::<Value>().ok())
        .and_then(|v| {
            v["model_info"].as_object().and_then(|o| {
                o.iter().find_map(|(k, v)| {
                    k.ends_with(".context_length")
                        .then(|| v.as_u64().map(|n| n as usize))
                        .flatten()
                })
            })
        });
    let n = max.unwrap_or(OLLAMA_CTX).clamp(2_048, OLLAMA_CTX);
    if max.is_some() {
        cache().lock().unwrap().insert(key, n);
    }
    n
}

/// The window of a llama-server: `/props` (`?model=` in router mode).
pub fn llamacpp_window(base: &str, model: &str) -> usize {
    let key = format!("llamacpp|{base}|{model}");
    if let Some(n) = cache().lock().unwrap().get(&key) {
        return *n;
    }
    let get = |url: String| -> Option<usize> {
        let v: Value = quick().get(&url).call().ok()?.body_mut().read_json().ok()?;
        v["default_generation_settings"]["n_ctx"]
            .as_u64()
            .or(v["n_ctx"].as_u64())
            .map(|n| n as usize)
    };
    let root = base.trim_end_matches('/');
    let found = get(format!("{root}/props?model={}", crate::web::encode(model)))
        .or_else(|| get(format!("{root}/props")))
        .filter(|n| *n >= 1_024);
    if let Some(n) = found {
        cache().lock().unwrap().insert(key, n);
    }
    found.unwrap_or(LOCAL_DEFAULT)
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

/// The explanation for a message that doesn't fit even alone.
pub fn too_long(model: &str, need: usize, window: usize) -> String {
    if crate::settings::english() {
        format!("This message is too long for {model}: it needs about {}k tokens and the model can read about {}k at a time. Shorten it, split it into parts, attach fewer or smaller files, or pick a model with a larger context.", k(need), k(window))
    } else {
        format!("Este mensaje es demasiado largo para {model}: necesita unos {} mil tokens y el modelo puede leer unos {} mil de una vez. Acortalo, dividilo en partes, adjuntá menos archivos o más chicos, o elegí un modelo con más contexto.", k(need), k(window))
    }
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
}
