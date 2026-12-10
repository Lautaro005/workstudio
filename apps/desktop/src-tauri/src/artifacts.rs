//! Artifacts on the Rust side: reading the `<artifact …>` blocks of the answers (the same format
//! `lib/artifacts.ts` reads), applying edits written as SEARCH/REPLACE blocks, the latest version
//! of each artifact (for the prompt, after a conversation was compacted) and the index of every
//! artifact in every chat (Chat → Artifacts).
//!
//! An edit (`mode="patch"`) changes only the parts it names, like aider's SEARCH/REPLACE blocks:
//! a small local model can fix one line without rewriting (and breaking) the whole file.

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Block {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub language: String,
    pub patch: bool,
    pub body: String,
}

fn attr(tag: &str, name: &str) -> String {
    for q in ['"', '\''] {
        let pat = format!("{name}={q}");
        let mut from = 0;
        while let Some(i) = tag[from..].find(&pat) {
            let at = from + i;
            // A whole attribute name, not the end of another one ("data-id").
            let ok = at == 0 || tag[..at].ends_with(char::is_whitespace);
            let start = at + pat.len();
            if ok {
                if let Some(end) = tag[start..].find(q) {
                    return tag[start..start + end].to_string();
                }
            }
            from = start;
        }
    }
    String::new()
}

/// The type the model wrote, normalised ("text/html" → "html", "document" → "markdown"…).
pub fn norm_kind(t: &str, language: &str) -> String {
    let x = t.to_lowercase();
    if x.contains("html") {
        "html"
    } else if x.contains("svg") {
        "svg"
    } else if x.contains("csv") {
        "csv"
    } else if x.contains("mermaid") {
        "mermaid"
    } else if x.contains("markdown")
        || x == "md"
        || x == "text/plain"
        || x == "text"
        || x == "document"
    {
        "markdown"
    } else if x.contains("code") || !language.is_empty() {
        "code"
    } else if x.is_empty() {
        "markdown"
    } else {
        return x;
    }
    .to_string()
}

/// Every complete artifact block in an answer, in order.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("<artifact") {
        let after = &rest[i + "<artifact".len()..];
        if !after.starts_with(|c: char| c.is_whitespace() || c == '>') {
            rest = after;
            continue;
        }
        let Some(close) = after.find('>') else { break };
        let tag = &after[..close];
        let body_start = &after[close + 1..];
        let Some(end) = body_start.find("</artifact>") else {
            break;
        };
        let mut body = body_start[..end].trim_matches('\n').to_string();
        let t = body.trim();
        if t.starts_with("```") && t.ends_with("```") && t.len() > 6 {
            let inner = &t[3..t.len() - 3];
            body = inner
                .split_once('\n')
                .map(|(_, b)| b)
                .unwrap_or("")
                .trim_end_matches('\n')
                .to_string();
        }
        let language = attr(tag, "language");
        let mode = attr(tag, "mode").to_lowercase();
        out.push(Block {
            id: {
                let id = attr(tag, "id");
                if id.is_empty() {
                    attr(tag, "identifier")
                } else {
                    id
                }
            },
            kind: norm_kind(&attr(tag, "type"), &language),
            title: attr(tag, "title"),
            language,
            patch: mode == "patch" || mode == "edit" || mode == "update",
            body,
        });
        rest = &body_start[end + "</artifact>".len()..];
    }
    out
}

/// The SEARCH/REPLACE pairs of an edit.
pub fn patch_pairs(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lines: Vec<&str> = body.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim_start().starts_with("<<<<<<<") {
            let mut search = Vec::new();
            let mut replace = Vec::new();
            let mut j = i + 1;
            while j < lines.len() && !lines[j].trim_start().starts_with("=======") {
                search.push(lines[j]);
                j += 1;
            }
            j += 1;
            while j < lines.len() && !lines[j].trim_start().starts_with(">>>>>>>") {
                replace.push(lines[j]);
                j += 1;
            }
            out.push((search.join("\n"), replace.join("\n")));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Applies an edit to `base`. Returns the new text and how many blocks didn't match.
pub fn apply_patch(base: &str, body: &str) -> (String, usize) {
    let mut text = base.to_string();
    let mut failed = 0;
    for (search, replace) in patch_pairs(body) {
        if search.trim().is_empty() {
            // An empty SEARCH appends.
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&replace);
            continue;
        }
        if let Some(at) = text.find(&search) {
            text.replace_range(at..at + search.len(), &replace);
            continue;
        }
        // Same lines with different indentation or trailing spaces.
        let want: Vec<&str> = search.lines().map(str::trim).collect();
        let have: Vec<&str> = text.lines().collect();
        let found = (0..have.len().saturating_sub(want.len() - 1)).find(|&s| {
            want.iter()
                .enumerate()
                .all(|(k, w)| have.get(s + k).map(|h| h.trim() == *w).unwrap_or(false))
        });
        match found {
            Some(s) => {
                let mut lines: Vec<String> = have.iter().map(|x| x.to_string()).collect();
                lines.splice(s..s + want.len(), replace.lines().map(String::from));
                let trail = text.ends_with('\n');
                text = lines.join("\n");
                if trail {
                    text.push('\n');
                }
            }
            None => failed += 1,
        }
    }
    (text, failed)
}

#[derive(Clone, Debug, Serialize)]
pub struct Current {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub language: String,
    pub content: String,
    pub versions: usize,
}

/// The latest version of each artifact in these answers, in the order they were first made.
pub fn current<'a>(answers: impl IntoIterator<Item = &'a str>) -> Vec<Current> {
    let mut out: Vec<Current> = Vec::new();
    for a in answers {
        for b in blocks(a) {
            let pos = out.iter().position(|c| c.id == b.id);
            let base = pos.map(|p| out[p].content.clone()).unwrap_or_default();
            let content = if b.patch {
                apply_patch(&base, &b.body).0
            } else {
                b.body.clone()
            };
            match pos {
                Some(p) => {
                    let c = &mut out[p];
                    c.content = content;
                    c.versions += 1;
                    if !b.title.is_empty() {
                        c.title = b.title;
                    }
                    if !b.patch {
                        c.kind = b.kind;
                        c.language = b.language;
                    }
                }
                None => out.push(Current {
                    id: b.id,
                    kind: b.kind,
                    title: b.title,
                    language: b.language,
                    content,
                    versions: 1,
                }),
            }
        }
    }
    out
}

/// An answer with the body of every artifact replaced by a short note (for history that only
/// needs to know an artifact was made, while its current content travels apart).
pub fn stub(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("<artifact") {
        let after = &rest[i..];
        let Some(close) = after.find('>') else { break };
        let Some(end) = after.find("</artifact>") else {
            break;
        };
        out.push_str(&rest[..i]);
        out.push_str(&after[..=close]);
        out.push_str("[content omitted here: the current version is in the system prompt]");
        out.push_str("</artifact>");
        rest = &after[end + "</artifact>".len()..];
    }
    out.push_str(rest);
    out
}

/// The text a page shows: without styles, scripts and tags.
fn visible_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["style", "script", "head", "title"] {
        loop {
            let low = s.to_lowercase();
            let Some(a) = low.find(&format!("<{tag}")) else {
                break;
            };
            let close = format!("</{tag}>");
            let b = low[a..]
                .find(&close)
                .map(|i| a + i + close.len())
                .unwrap_or(s.len());
            s.replace_range(a..b, " ");
        }
    }
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                out.push(' ');
            }
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Serialize)]
pub struct Indexed {
    pub chat: String,
    pub chat_title: String,
    pub project: String,
    pub updated: u64,
    pub id: String,
    pub kind: String,
    pub title: String,
    pub language: String,
    pub versions: usize,
    pub size: usize,
    pub preview: String,
}

/// Every artifact of every saved chat, newest chat first (Chat → Artifacts).
pub fn index() -> Vec<Indexed> {
    let mut out = Vec::new();
    for s in crate::chat::list() {
        let Some(c) = crate::chat::load(&s.id) else {
            continue;
        };
        let answers: Vec<&str> = c
            .messages
            .iter()
            .filter(|m| m.role == "assistant" && !m.error)
            .map(|m| m.text.as_str())
            .collect();
        for a in current(answers) {
            let text = if a.kind == "html" || a.kind == "svg" {
                visible_text(&a.content)
            } else {
                a.content.clone()
            };
            let preview: String = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('<') && !l.starts_with("```"))
                .take(2)
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(140)
                .collect();
            out.push(Indexed {
                chat: c.id.clone(),
                chat_title: c.title.clone(),
                project: c.project.clone(),
                updated: c.updated,
                id: a.id,
                kind: a.kind,
                title: a.title,
                language: a.language,
                versions: a.versions,
                size: a.content.len(),
                preview,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_blocks_and_applies_patches() {
        let a = "Hola\n<artifact id=\"app\" type=\"text/html\" title=\"App\">\n<p>uno</p>\n<script>\n  let x = 1;\n</script>\n</artifact>\nchau";
        let b = "<artifact id=\"app\" mode=\"patch\">\n<<<<<<< SEARCH\nlet x = 1;\n=======\nlet x = 2;\n>>>>>>> REPLACE\n<<<<<<< SEARCH\n<p>uno</p>\n=======\n<p>dos</p>\n>>>>>>> REPLACE\n</artifact>";
        let bl = blocks(a);
        assert_eq!(bl.len(), 1);
        assert_eq!(bl[0].kind, "html");
        assert!(!bl[0].patch);
        let cur = current([a, b]);
        assert_eq!(cur.len(), 1);
        assert_eq!(cur[0].versions, 2);
        assert!(cur[0].content.contains("let x = 2;"));
        assert!(cur[0].content.contains("<p>dos</p>"));
        assert!(
            cur[0].content.contains("  let x = 2;"),
            "keeps the indentation"
        );
        let (_, failed) = apply_patch("abc", "<<<<<<< SEARCH\nzzz\n=======\nq\n>>>>>>> REPLACE");
        assert_eq!(failed, 1);
    }

    #[test]
    fn stubs_keep_the_tag() {
        let s = stub("x <artifact id=\"a\" type=\"code\">long body</artifact> y");
        assert!(s.contains("<artifact id=\"a\" type=\"code\">"));
        assert!(!s.contains("long body"));
        assert!(s.ends_with(" y"));
    }

    #[test]
    fn page_text_without_code() {
        let t = visible_text("<html><head><style>body{x:1}</style></head><body><h1>Repaso</h1><script>let a=1</script><p>Hola</p></body></html>");
        assert_eq!(t, "Repaso Hola");
    }

    #[test]
    fn whole_attribute_names() {
        assert_eq!(attr(" data-id=\"x\" id=\"y\"", "id"), "y");
        assert_eq!(norm_kind("document", ""), "markdown");
        assert_eq!(norm_kind("", "python"), "code");
    }
}
