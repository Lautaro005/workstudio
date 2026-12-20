//! Latest versions from GitHub releases (apps) and the npm registry (agent CLIs).

use serde::Serialize;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug, Default)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub published: String,
    pub notes: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct UpdateInfo {
    pub id: String,
    /// "app" or "cli"
    pub kind: String,
    pub name: String,
    pub current: Option<String>,
    pub latest: Option<String>,
    pub available: bool,
    pub url: String,
    pub notes: String,
    pub published: String,
    pub command: String,
    pub installed: bool,
    /// How the CLI was installed ("brew", "npm", "native", "winget", "apt", "dnf", "apk"; "" =
    /// unknown) and the release channel it follows ("stable" | "latest"), when WorkStudio knows.
    pub via: String,
    pub channel: String,
}

type Cache = Mutex<HashMap<String, (Instant, Option<Release>)>>;

fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent(concat!("AI-WorkStudio/", env!("CARGO_PKG_VERSION")))
        .proxy(None)
        .build()
        .into()
}

pub fn github_latest(repo: &str, force: bool) -> Option<Release> {
    if repo.is_empty() {
        return None;
    }
    let key = format!("gh:{repo}");
    if !force {
        if let Some((t, r)) = cache().lock().unwrap().get(&key) {
            if t.elapsed() < Duration::from_secs(1800) {
                return r.clone();
            }
        }
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let res = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
        .map(|v| {
            let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let notes = clip_notes(&s("body"), NOTES_MAX);
            Release {
                tag: s("tag_name"),
                name: s("name"),
                url: s("html_url"),
                published: s("published_at"),
                notes,
            }
        })
        .filter(|r| !r.tag.is_empty());
    cache()
        .lock()
        .unwrap()
        .insert(key, (Instant::now(), res.clone()));
    res
}

pub fn npm_latest(pkg: &str, force: bool) -> Option<String> {
    if pkg.is_empty() {
        return None;
    }
    let key = format!("npm:{pkg}");
    if !force {
        if let Some((t, r)) = cache().lock().unwrap().get(&key) {
            if t.elapsed() < Duration::from_secs(1800) {
                return r.as_ref().map(|r| r.tag.clone());
            }
        }
    }
    let res = agent()
        .get(&format!("https://registry.npmjs.org/{pkg}/latest"))
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
        .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from));
    cache().lock().unwrap().insert(
        key,
        (
            Instant::now(),
            res.clone().map(|t| Release {
                tag: t,
                ..Default::default()
            }),
        ),
    );
    res
}

/// One npm dist-tag (`latest`, `stable`…) of a package. Claude Code publishes both channels there.
pub fn npm_tag(pkg: &str, tag: &str, force: bool) -> Option<String> {
    if tag == "latest" {
        return npm_latest(pkg, force);
    }
    cached(&format!("npm:{pkg}@{tag}"), force, || {
        agent()
            .get(&format!(
                "https://registry.npmjs.org/-/package/{pkg}/dist-tags"
            ))
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
            .and_then(|v| v.get(tag).and_then(|x| x.as_str()).map(String::from))
    })
}

/// The version a Homebrew cask installs today (what `brew upgrade` would bring).
pub fn brew_cask_version(token: &str, force: bool) -> Option<String> {
    cached(&format!("brew:{token}"), force, || {
        agent()
            .get(&format!("https://formulae.brew.sh/api/cask/{token}.json"))
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
            .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from))
            // "2.1.352,abc…" → "2.1.352"
            .map(|v| v.split(',').next().unwrap_or("").to_string())
            .filter(|v| !v.is_empty())
    })
}

fn cached(key: &str, force: bool, fetch: impl FnOnce() -> Option<String>) -> Option<String> {
    if !force {
        if let Some((t, r)) = cache().lock().unwrap().get(key) {
            if t.elapsed() < Duration::from_secs(1800) {
                return r.as_ref().map(|r| r.tag.clone());
            }
        }
    }
    let res = fetch();
    cache().lock().unwrap().insert(
        key.to_string(),
        (
            Instant::now(),
            res.clone().map(|t| Release {
                tag: t,
                ..Default::default()
            }),
        ),
    );
    res
}

/// How Claude Code is installed, worked out from where the `claude` command really lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub via: &'static str,
    pub channel: &'static str,
    /// The command that updates this install (each method has its own; `claude update` can't
    /// update a Homebrew or WinGet install).
    pub command: String,
}

/// `path` is the resolved path of `claude` (symlinks followed); `native_channel` is
/// `autoUpdatesChannel` from `~/.claude/settings.json` and `repo` the Linux package repository
/// lines, both only used when they apply.
pub fn claude_install(path: &str, native_channel: &str, repo: &str) -> Install {
    let p = path.replace('\\', "/");
    let l = p.to_ascii_lowercase();
    let mk = |via, channel, command: &str| Install {
        via,
        channel,
        command: command.to_string(),
    };
    let repo_channel = if repo.contains("/latest") {
        "latest"
    } else {
        "stable"
    };
    if l.contains("/caskroom/claude-code@latest/") {
        mk("brew", "latest", "brew upgrade --cask claude-code@latest")
    } else if l.contains("/caskroom/claude-code/") {
        mk("brew", "stable", "brew upgrade --cask claude-code")
    } else if l.contains("/node_modules/") {
        mk(
            "npm",
            "latest",
            "npm install -g @anthropic-ai/claude-code@latest",
        )
    } else if l.contains("/winget/") {
        mk("winget", "stable", "winget upgrade Anthropic.ClaudeCode")
    } else if l.contains("/.local/share/claude/") || l.contains("/.local/bin/claude") {
        let ch = if native_channel == "stable" {
            "stable"
        } else {
            "latest"
        };
        mk("native", ch, "claude update")
    } else if l.starts_with("/usr/bin/") && !repo.is_empty() {
        if repo.contains("/apk/") {
            mk(
                "apk",
                repo_channel,
                "sudo apk update && sudo apk upgrade claude-code",
            )
        } else if repo.contains("/rpm/") {
            mk("dnf", repo_channel, "sudo dnf upgrade claude-code")
        } else {
            mk(
                "apt",
                repo_channel,
                "sudo apt update && sudo apt install --only-upgrade claude-code",
            )
        }
    } else {
        mk("", "latest", "claude update")
    }
}

fn claude_native_channel() -> String {
    std::fs::read_to_string(crate::paths::home().join(".claude").join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            v.get("autoUpdatesChannel")
                .and_then(|x| x.as_str())
                .map(String::from)
        })
        .unwrap_or_default()
}

/// The Claude Code lines of the Linux package repositories, if there are any.
fn claude_repo_lines() -> String {
    if !cfg!(target_os = "linux") {
        return String::new();
    }
    [
        "/etc/apt/sources.list.d/claude-code.list",
        "/etc/yum.repos.d/claude-code.repo",
        "/etc/apk/repositories",
    ]
    .iter()
    .filter_map(|f| std::fs::read_to_string(f).ok())
    .flat_map(|t| {
        t.lines()
            .filter(|l| l.contains("downloads.claude.ai/claude-code/"))
            .map(String::from)
            .collect::<Vec<_>>()
    })
    .collect::<Vec<_>>()
    .join("\n")
}

/// Claude Code's install on this computer, or `None` if `claude` isn't on the PATH.
pub fn detect_claude() -> Option<Install> {
    let bin = which::which("claude").ok()?;
    let real = bin.canonicalize().unwrap_or(bin);
    Some(claude_install(
        &real.to_string_lossy(),
        &claude_native_channel(),
        &claude_repo_lines(),
    ))
}

/// The newest version this install can actually get: a Homebrew cask is behind npm (stable is
/// about a week old and the cask lands a little after), so it is compared with the cask itself.
fn claude_latest(inst: &Install, pkg: &str, force: bool) -> Option<String> {
    match inst.via {
        "brew" => {
            let token = if inst.channel == "latest" {
                "claude-code@latest"
            } else {
                "claude-code"
            };
            brew_cask_version(token, force).or_else(|| npm_tag(pkg, inst.channel, force))
        }
        _ => npm_tag(pkg, inst.channel, force),
    }
}

fn parts(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// Compares versions by their numbers: "v0.03.3.4" == "0.3.3.4", "0.1.10" > "0.1.9".
pub fn compare(a: &str, b: &str) -> Ordering {
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (
            pa.get(i).copied().unwrap_or(0),
            pb.get(i).copied().unwrap_or(0),
        );
        match x.cmp(&y) {
            Ordering::Equal => continue,
            o => return o,
        }
    }
    Ordering::Equal
}

pub fn newer(latest: &str, current: &str) -> bool {
    !parts(latest).is_empty()
        && !parts(current).is_empty()
        && compare(latest, current) == Ordering::Greater
}

/// One row per app of the catalog and per agent CLI.
pub fn check_all(force: bool) -> Vec<UpdateInfo> {
    let mut out = Vec::new();
    for app in crate::catalog::apps() {
        let st = crate::apps::status(&app, true);
        let rel = github_latest(&app.repo, force);
        let latest = rel.as_ref().map(|r| r.tag.clone());
        let available = st.installed
            && match (&latest, &st.version) {
                (Some(l), Some(c)) => newer(l, c),
                _ => false,
            };
        out.push(UpdateInfo {
            via: String::new(),
            channel: String::new(),
            id: app.id.clone(),
            kind: "app".into(),
            name: app.name.clone(),
            current: st.version.clone(),
            latest,
            available,
            url: rel
                .as_ref()
                .map(|r| r.url.clone())
                .unwrap_or_else(|| app.site.clone()),
            notes: rel.as_ref().map(|r| r.notes.clone()).unwrap_or_default(),
            published: rel
                .as_ref()
                .map(|r| r.published.clone())
                .unwrap_or_default(),
            command: if st.installed {
                app.update.here().to_string()
            } else {
                app.install.here().to_string()
            },
            installed: st.installed,
        });
    }
    for cli in crate::catalog::clis() {
        if !cli.app.is_empty() {
            continue; // the app row already covers it
        }
        let installed = crate::shellenv::has(&cli.bin);
        let current = if installed {
            cli_version(&cli.version)
        } else {
            None
        };
        // Claude Code installs in several ways, each with its own channel and update command.
        let inst = (installed && cli.bin == "claude")
            .then(detect_claude)
            .flatten();
        let latest = match &inst {
            Some(i) => claude_latest(i, &cli.npm, force),
            None => npm_latest(&cli.npm, force),
        };
        let available =
            installed && matches!((&latest, &current), (Some(l), Some(c)) if newer(l, c));
        out.push(UpdateInfo {
            id: cli.id.clone(),
            kind: "cli".into(),
            name: cli.name.clone(),
            current,
            latest,
            available,
            url: if cli.npm.is_empty() {
                String::new()
            } else {
                format!("https://www.npmjs.com/package/{}", cli.npm)
            },
            notes: String::new(),
            published: String::new(),
            command: match &inst {
                Some(i) => i.command.clone(),
                None if installed => cli.update.here().to_string(),
                None => cli.install.here().to_string(),
            },
            installed,
            via: inst.as_ref().map(|i| i.via.to_string()).unwrap_or_default(),
            channel: inst
                .as_ref()
                .map(|i| i.channel.to_string())
                .unwrap_or_default(),
        });
    }
    out
}

pub fn cli_version(cmd: &str) -> Option<String> {
    let out = crate::shellenv::capture(&crate::paths::expand(cmd), Duration::from_secs(6))?;
    let first = out.lines().next().unwrap_or("");
    // "2.1.4 (Claude Code)" / "codex-cli 0.50.0" / "0.12.0"
    first
        .split_whitespace()
        .find(|w| {
            w.chars()
                .next()
                .map(|c| c.is_ascii_digit() || c == 'v')
                .unwrap_or(false)
                && w.contains('.')
        })
        .map(|w| w.trim_start_matches('v').to_string())
        .or_else(|| Some(first.to_string()))
}

/// Release notes are shown as Markdown in a scrolling box; keep them whole up to this size.
const NOTES_MAX: usize = 8000;

/// Cuts release notes at a line break (never in the middle of a Markdown line or code fence) and
/// drops a code fence left open by the cut, so the box never shows raw Markdown.
pub fn clip_notes(text: &str, max: usize) -> String {
    let text = text.replace("\r\n", "\n");
    if text.chars().count() <= max {
        return text.trim().to_string();
    }
    let mut out = String::new();
    for line in text.lines() {
        if out.chars().count() + line.chars().count() + 1 > max {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    if out.matches("```").count() % 2 == 1 {
        out.push_str("```\n");
    }
    out.push_str("\n…");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notes_are_cut_on_a_line_and_close_fences() {
        let long = format!("# Title\n\n```\n{}\n```\n", "x\n".repeat(50));
        let out = clip_notes(&long, 40);
        assert!(out.ends_with('…'));
        assert_eq!(out.matches("```").count() % 2, 0);
        assert!(out.lines().all(|l| l.len() <= 40));
        assert_eq!(clip_notes("  short  ", 40), "short");
    }
    #[test]
    fn claude_install_follows_the_method() {
        let i = claude_install("/opt/homebrew/Caskroom/claude-code/2.1.352/claude", "", "");
        assert_eq!((i.via, i.channel), ("brew", "stable"));
        assert_eq!(i.command, "brew upgrade --cask claude-code");
        let i = claude_install(
            "/usr/local/Caskroom/claude-code@latest/2.1.353/claude",
            "",
            "",
        );
        assert_eq!((i.via, i.channel), ("brew", "latest"));
        assert!(i.command.ends_with("claude-code@latest"));
        let i = claude_install(
            "/Users/a/.local/share/claude/versions/2.1.353",
            "stable",
            "",
        );
        assert_eq!(
            (i.via, i.channel, i.command.as_str()),
            ("native", "stable", "claude update")
        );
        let i = claude_install("/Users/a/.local/share/claude/versions/2.1.353", "", "");
        assert_eq!(i.channel, "latest");
        let i = claude_install(
            "/Users/a/.npm-global/lib/node_modules/@anthropic-ai/claude-code/bin/claude.exe",
            "",
            "",
        );
        assert_eq!(i.via, "npm");
        let i = claude_install(
            r"C:\Users\a\AppData\Local\Microsoft\WinGet\Packages\Anthropic.ClaudeCode_x\claude.exe",
            "",
            "",
        );
        assert_eq!(i.via, "winget");
        let i = claude_install(
            "/usr/bin/claude",
            "",
            "deb [signed-by=/etc/apt/keyrings/claude-code.asc] https://downloads.claude.ai/claude-code/apt/latest latest main",
        );
        assert_eq!((i.via, i.channel), ("apt", "latest"));
        let i = claude_install(
            "/usr/bin/claude",
            "",
            "baseurl=https://downloads.claude.ai/claude-code/rpm/stable",
        );
        assert_eq!((i.via, i.channel), ("dnf", "stable"));
        assert_eq!(claude_install("/somewhere/claude", "", "").via, "");
    }

    #[test]
    fn compares_like_people_do() {
        assert!(newer("v0.03.3.4", "v0.03.3.3"));
        assert!(!newer("v0.03.3.4", "0.3.3.4"));
        assert!(newer("0.1.10", "0.1.9"));
        assert!(!newer("v0.5.2", "0.5.2"));
        assert!(!newer("", "1.0"));
    }
}
