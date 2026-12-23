//! Folder access and the rest of the system permissions (Settings → Permissions).
//!
//! macOS guards the Desktop, Documents, Downloads, external drives and cloud folders: the first
//! program that touches one makes the system ask, and what WorkStudio's child processes touch is
//! asked in WorkStudio's name. Opening the app used to start several of them at once (OpenBlocks
//! with its vault, the MCP servers, the skills scan), and each one brought its own dialog.
//!
//! Two rules fix that:
//! 1. **One question.** Every folder goes through `ensure`: the first caller reads it and the rest
//!    wait for that answer. A "no" is not asked again until the user presses "Give access".
//! 2. **Looking never asks.** `list` only returns what is already known. Reading a protected folder
//!    to find out would be the very question we are avoiding.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// What the system answered the last time, in `~/.workstudio/permissions.json`.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Known {
    /// "granted" | "denied"
    state: String,
    at: u64,
    /// Version that got the answer: without an Apple signature, macOS sees each new version as a
    /// different app and asks again.
    version: String,
}

/// One row of the "System" group.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Permission {
    pub id: String,
    /// "granted" | "denied" | "unknown" | "not_needed"
    pub state: String,
    /// When that answer came (0 = never).
    pub at: u64,
}

/// A folder someone in WorkStudio can use, and who.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct FolderUse {
    /// "chat" | "project" | "automation" | "app"
    pub kind: String,
    pub id: String,
    pub name: String,
    /// "read" | "edit" ("" for the apps: each one has its own)
    pub mode: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub path: String,
    /// The protected place it is in ("desktop"…), "" when the system doesn't guard it.
    pub guard: String,
    pub used_by: Vec<FolderUse>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Report {
    pub os: String,
    pub system: Vec<Permission>,
    pub folders: Vec<Folder>,
}

const GUARDS: [&str; 5] = ["desktop", "documents", "downloads", "volumes", "cloud"];
const MACOS: bool = cfg!(target_os = "macos");

fn file() -> PathBuf {
    crate::paths::ws_file("permissions.json")
}

fn load() -> BTreeMap<String, Known> {
    std::fs::read_to_string(file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn remember(id: &str, granted: bool) {
    let mut all = load();
    all.insert(
        id.into(),
        Known {
            state: if granted { "granted" } else { "denied" }.into(),
            at: crate::chat::now(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
    );
    if let Ok(t) = serde_json::to_string_pretty(&all) {
        let _ = crate::paths::write_atomic(&file(), &t);
    }
}

/// Which protected place a path belongs to. Only looks at the text of the path: resolving links
/// would already touch the folder.
pub fn guard_of(path: &Path) -> Option<&'static str> {
    guard_in(&crate::paths::home(), path)
}

fn guard_in(home: &Path, path: &Path) -> Option<&'static str> {
    let under = |rel: &str| path.starts_with(home.join(rel));
    if under("Desktop") {
        Some("desktop")
    } else if under("Documents") {
        Some("documents")
    } else if under("Downloads") {
        Some("downloads")
    } else if under("Library/Mobile Documents") || under("Library/CloudStorage") {
        Some("cloud")
    } else if path.starts_with("/Volumes") {
        Some("volumes")
    } else {
        None
    }
}

/// Answers of this run. The lock is held while the system asks, so the callers that come
/// meanwhile wait for the same answer instead of bringing a dialog each.
fn answers() -> &'static Mutex<BTreeMap<&'static str, bool>> {
    static A: OnceLock<Mutex<BTreeMap<&'static str, bool>>> = OnceLock::new();
    A.get_or_init(Default::default)
}

fn denied(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied
}

/// Asks at most once per place and run. `read` is the access that makes the system ask; a folder
/// that is missing says nothing about the permission, so it isn't remembered. Returns the answer
/// and whether it is new.
fn ask(
    answers: &Mutex<BTreeMap<&'static str, bool>>,
    id: &'static str,
    read: impl FnOnce() -> std::io::Result<()>,
) -> (bool, bool) {
    let mut known = answers.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ok) = known.get(id) {
        return (*ok, false);
    }
    let ok = match read() {
        Ok(()) => true,
        Err(e) if denied(&e) => false,
        Err(_) => return (true, false),
    };
    known.insert(id, ok);
    (ok, true)
}

fn ask_system(id: &'static str, read: impl FnOnce() -> std::io::Result<()>) -> bool {
    let (ok, new) = ask(answers(), id, read);
    if new {
        remember(id, ok);
    }
    ok
}

fn read_dir(path: &Path) -> std::io::Result<()> {
    std::fs::read_dir(path).map(|_| ())
}

/// True when WorkStudio may read this folder. In a protected place it waits for the system's
/// answer, so don't call it from the main thread.
pub fn ensure(path: &Path) -> bool {
    if !MACOS {
        return true;
    }
    match guard_of(path) {
        Some(id) => ask_system(id, || read_dir(path)),
        None => true,
    }
}

/// For a folder the user picked by hand: choosing it in the system's dialog opens it even after a
/// "no" to the whole place, so that "no" is checked against the folder itself.
pub fn ensure_picked(path: &Path) -> bool {
    ensure(path) || read_dir(path).is_ok()
}

/// Folders the family's apps keep their things in (from their settings: nothing is opened).
fn app_folders() -> Vec<(&'static str, PathBuf)> {
    let read = |file: PathBuf, key: &str| -> Option<PathBuf> {
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        let p = v.get(key)?.as_str()?;
        (!p.is_empty()).then(|| crate::paths::expand_path(p))
    };
    let spaces = std::env::var("SPACES_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| crate::paths::home().join(".spaces"));
    [
        ("openblocks", crate::skills::openblocks_vault_path()),
        ("spaces", read(spaces.join("settings.json"), "spaces_dir")),
    ]
    .into_iter()
    .filter_map(|(id, p)| p.map(|p| (id, p)))
    .collect()
}

/// Before anything else starts: the folders the apps are about to use are asked here, once, by
/// WorkStudio itself. What it gets also covers the apps it starts.
pub fn prime() {
    for (_, p) in app_folders() {
        ensure(&p);
    }
}

// ---------- Settings → Permissions ----------

fn known_state(k: Option<&Known>, version: &str) -> (String, u64) {
    match k {
        Some(k) if k.version == version && !k.state.is_empty() => (k.state.clone(), k.at),
        _ => ("unknown".into(), 0),
    }
}

/// Full Disk Access has no question of its own: the only way to know is to open a file that is
/// off limits without it. This one never brings a dialog.
fn full_disk() -> bool {
    std::fs::File::open(
        crate::paths::home().join("Library/Application Support/com.apple.TCC/TCC.db"),
    )
    .is_ok()
}

fn system() -> Vec<Permission> {
    let row = |id: &str, state: &str, at: u64| Permission {
        id: id.into(),
        state: state.into(),
        at,
    };
    if !MACOS {
        return GUARDS
            .iter()
            .chain(&["full_disk", "microphone", "speech"])
            .map(|id| row(id, "not_needed", 0))
            .collect();
    }
    let full = full_disk();
    let all = load();
    let mut out: Vec<Permission> = GUARDS
        .iter()
        .map(|id| {
            if full {
                return row(id, "granted", 0);
            }
            let (state, at) = known_state(all.get(*id), env!("CARGO_PKG_VERSION"));
            row(id, &state, at)
        })
        .collect();
    out.push(row(
        "full_disk",
        if full { "granted" } else { "unknown" },
        0,
    ));
    out.push(row("microphone", media::microphone(), 0));
    out.push(row("speech", media::speech(), 0));
    out
}

fn add(out: &mut BTreeMap<String, Folder>, path: &str, who: FolderUse) {
    if path.trim().is_empty() {
        return;
    }
    let full = crate::paths::expand(path);
    let f = out.entry(full.clone()).or_insert_with(|| Folder {
        guard: guard_of(Path::new(&full)).unwrap_or("").into(),
        path: full,
        used_by: Vec::new(),
    });
    f.used_by.push(who);
}

fn folders() -> Vec<Folder> {
    let mut out = BTreeMap::new();
    let mode = |m: &str| if m == "edit" { "edit" } else { "read" }.to_string();
    for p in crate::projects::list() {
        let who = FolderUse {
            kind: "project".into(),
            id: p.id,
            name: p.name,
            mode: mode(&p.mode),
        };
        add(&mut out, &p.folder, who);
    }
    for a in crate::automations::list() {
        let who = FolderUse {
            kind: "automation".into(),
            id: a.id,
            name: a.name,
            mode: mode(&a.mode),
        };
        add(&mut out, &a.folder, who);
    }
    for c in crate::chat::list() {
        let who = FolderUse {
            kind: "chat".into(),
            id: c.id,
            name: c.title,
            mode: mode(&c.mode),
        };
        add(&mut out, &c.folder, who);
    }
    for (id, p) in app_folders() {
        let who = FolderUse {
            kind: "app".into(),
            id: id.into(),
            name: crate::catalog::get(id).map(|a| a.name).unwrap_or_default(),
            mode: String::new(),
        };
        add(&mut out, &p.to_string_lossy(), who);
    }
    out.into_values().collect()
}

pub fn report() -> Report {
    Report {
        os: std::env::consts::OS.into(),
        system: system(),
        folders: folders(),
    }
}

/// "Give access": the only place that asks again after a "no". Returns the new state.
pub fn request(id: &str) -> anyhow::Result<String> {
    if !MACOS {
        return Ok("not_needed".into());
    }
    let home = crate::paths::home();
    let (id, dirs): (&'static str, Vec<PathBuf>) = match id {
        "desktop" => ("desktop", vec![home.join("Desktop")]),
        "documents" => ("documents", vec![home.join("Documents")]),
        "downloads" => ("downloads", vec![home.join("Downloads")]),
        "cloud" => (
            "cloud",
            subdirs(&home.join("Library/CloudStorage"))
                .into_iter()
                .chain([home.join("Library/Mobile Documents/com~apple~CloudDocs")])
                .collect(),
        ),
        // The startup disk is there too, as a link to "/": it isn't protected.
        "volumes" => ("volumes", subdirs(Path::new("/Volumes"))),
        _ => anyhow::bail!("unknown permission"),
    };
    anyhow::ensure!(
        !dirs.is_empty(),
        crate::settings::tr(
            "No hay ningún disco externo ni de red conectado",
            "There is no external or network drive connected"
        )
    );
    answers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(id);
    let ok = ask_system(id, || {
        let mut found = false;
        for d in &dirs {
            match read_dir(d) {
                Ok(()) => found = true,
                Err(e) if denied(&e) => return Err(e),
                Err(_) => {}
            }
        }
        if found {
            Ok(())
        } else {
            Err(std::io::ErrorKind::NotFound.into())
        }
    });
    crate::skills::invalidate();
    Ok(if ok { "granted" } else { "denied" }.into())
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default()
}

/// The page of System Settings where a permission is changed.
pub fn settings_url(id: &str) -> Option<&'static str> {
    Some(match id {
        "desktop" | "documents" | "downloads" | "volumes" | "cloud" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders"
        }
        "full_disk" => "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
        "microphone" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
        }
        "speech" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_SpeechRecognition"
        }
        "notifications" => "x-apple.systempreferences:com.apple.preference.notifications",
        _ => return None,
    })
}

/// Changes what a chat, project or automation may do in its folder: "read", "edit" or "" to take
/// the folder away.
pub fn set_folder_mode(kind: &str, id: &str, mode: &str) -> anyhow::Result<()> {
    anyhow::ensure!(matches!(mode, "" | "read" | "edit"), "unknown mode");
    let missing = || {
        anyhow::anyhow!(crate::settings::tr(
            "Ya no existe",
            "It doesn't exist anymore"
        ))
    };
    let apply = |folder: &mut String, m: &mut String| {
        if mode.is_empty() {
            folder.clear();
            *m = "read".into();
        } else {
            *m = mode.into();
        }
    };
    match kind {
        "chat" => crate::chat::set_folder_mode(id, mode)?,
        "project" => {
            let mut p = crate::projects::get(id).ok_or_else(missing)?;
            apply(&mut p.folder, &mut p.mode);
            crate::projects::save(p)?;
        }
        "automation" => {
            let mut a = crate::automations::list()
                .into_iter()
                .find(|a| a.id == id)
                .ok_or_else(missing)?;
            apply(&mut a.folder, &mut a.mode);
            crate::automations::save(a)?;
        }
        _ => anyhow::bail!("unknown kind"),
    }
    Ok(())
}

/// Microphone and speech recognition: macOS says how they are without asking.
#[cfg(target_os = "macos")]
mod media {
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{class, msg_send};

    #[link(name = "AVFoundation", kind = "framework")]
    extern "C" {}
    #[link(name = "Speech", kind = "framework")]
    extern "C" {}

    pub fn microphone() -> &'static str {
        let Some(device) = AnyClass::get(c"AVCaptureDevice") else {
            return "unknown";
        };
        // AVMediaTypeAudio is the string "soun".
        let status: isize = unsafe {
            let audio: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: c"soun".as_ptr()];
            msg_send![device, authorizationStatusForMediaType: audio]
        };
        match status {
            3 => "granted",
            1 | 2 => "denied",
            _ => "unknown",
        }
    }

    pub fn speech() -> &'static str {
        let Some(recognizer) = AnyClass::get(c"SFSpeechRecognizer") else {
            return "unknown";
        };
        let status: isize = unsafe { msg_send![recognizer, authorizationStatus] };
        match status {
            3 => "granted",
            1 | 2 => "denied",
            _ => "unknown",
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod media {
    pub fn microphone() -> &'static str {
        "not_needed"
    }
    pub fn speech() -> &'static str {
        "not_needed"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn knows_the_protected_places() {
        let h = Path::new("/Users/ana");
        let guard_of = |p: &Path| guard_in(h, p);
        assert_eq!(guard_of(&h.join("Desktop/notas")), Some("desktop"));
        assert_eq!(guard_of(&h.join("Documents")), Some("documents"));
        assert_eq!(guard_of(&h.join("Downloads/x")), Some("downloads"));
        assert_eq!(
            guard_of(&h.join("Library/CloudStorage/Dropbox")),
            Some("cloud")
        );
        assert_eq!(guard_of(Path::new("/Volumes/USB/x")), Some("volumes"));
        assert_eq!(guard_of(&h.join("Desktop2")), None);
        assert_eq!(guard_of(&h.join("code")), None);
    }

    #[test]
    fn asks_once_even_with_everybody_at_the_door() {
        let answers = Mutex::new(BTreeMap::new());
        let asked = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..5 {
                s.spawn(|| {
                    let (ok, _) = ask(&answers, "desktop", || {
                        asked.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        Err(std::io::ErrorKind::PermissionDenied.into())
                    });
                    assert!(!ok);
                });
            }
        });
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_missing_folder_is_not_a_no() {
        let answers = Mutex::new(BTreeMap::new());
        let missing = || Err(std::io::ErrorKind::NotFound.into());
        assert_eq!(ask(&answers, "volumes", missing), (true, false));
        assert!(answers.lock().unwrap().is_empty());
    }

    #[test]
    fn an_answer_to_another_version_is_unknown() {
        let k = Known {
            state: "granted".into(),
            at: 7,
            version: "0.1.0".into(),
        };
        assert_eq!(known_state(Some(&k), "0.1.0"), ("granted".into(), 7));
        assert_eq!(known_state(Some(&k), "0.1.1"), ("unknown".into(), 0));
        assert_eq!(known_state(None, "0.1.0").0, "unknown");
    }
}
