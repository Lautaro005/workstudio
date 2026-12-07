//! Where WorkStudio keeps its files, plus `~` and `{placeholder}` expansion for catalog commands.

use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// `~/.workstudio`, or `WORKSTUDIO_HOME` when set (tests and portable installs).
pub fn ws_dir() -> PathBuf {
    if let Ok(p) = std::env::var("WORKSTUDIO_HOME") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    home().join(".workstudio")
}

pub fn ws_file(name: &str) -> PathBuf {
    let dir = ws_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join(name)
}

pub fn logs_dir() -> PathBuf {
    let d = ws_dir().join("logs");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Folder the agent terminals start in: it holds the generated MCP configs for every CLI.
pub fn workspace_dir() -> PathBuf {
    let d = ws_dir().join("workspace");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Expands a leading `~` to the user's home.
pub fn expand(s: &str) -> String {
    if s == "~" {
        return home().to_string_lossy().into_owned();
    }
    if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        return home().join(rest).to_string_lossy().into_owned();
    }
    s.to_string()
}

pub fn expand_path(s: &str) -> PathBuf {
    PathBuf::from(expand(s))
}

/// The user's `~/Applications` (where the installers of the family put their apps) or `/Applications`.
pub fn find_mac_app(name: &str) -> Option<PathBuf> {
    if name.is_empty() || !cfg!(target_os = "macos") {
        return None;
    }
    [
        home().join("Applications").join(name),
        Path::new("/Applications").join(name),
    ]
    .into_iter()
    .find(|p| p.exists())
}

/// Writes atomically (temp file + rename) so a crash never leaves half a config behind.
/// A file that already exists keeps its permissions (configs of other programs); a new one is
/// created readable only by the user (0600 on macOS/Linux): settings, MCP servers with their
/// environment variables, chats and keys are private.
pub fn write_atomic(path: &Path, data: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("ws-tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path)
}

/// `~/.workstudio` is private: only the user can list or read it (0700 on macOS/Linux). Runs at
/// startup, so folders created by older versions with the default umask get fixed too.
pub fn harden_ws_dir() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = ws_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_files_are_private_and_existing_ones_keep_their_mode() {
        let dir = std::env::temp_dir().join(format!("ws-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("a.json");
        write_atomic(&f, "{}").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
                0o600
            );
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
            write_atomic(&f, "{\"x\":1}").unwrap();
            assert_eq!(
                std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
                0o644
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
