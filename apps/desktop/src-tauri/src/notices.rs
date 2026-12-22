//! System notifications with the logo of the app they come from: brain's notices carry brain's
//! logo, Lumina's Lumina's… and WorkStudio's own (MCP, updates of CLIs, tests) WorkStudio's.
//!
//! - **Linux**: the notification's icon.
//! - **Windows**: the toast's app logo.
//! - **macOS**: the system always draws the icon of the app that notifies (WorkStudio) on the left
//!   and doesn't let anyone change it, so the logo of the other app goes on the right.

use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// The app whose logo a notice carries: `app_id` when it has one, WorkStudio otherwise.
fn logo_of(app_id: &str) -> (&'static str, &'static [u8]) {
    macro_rules! logo {
        ($id:literal) => {
            (
                $id,
                include_bytes!(concat!("../icons/notify/", $id, ".png")).as_slice(),
            )
        };
    }
    match app_id {
        "brain" => logo!("brain"),
        "lumina" => logo!("lumina"),
        "opencue" => logo!("opencue"),
        "openblocks" => logo!("openblocks"),
        "spaces" => logo!("spaces"),
        "llamacpp" => logo!("llamacpp"),
        _ => logo!("workstudio"),
    }
}

/// The logo as a file (notification servers want a path), in `~/.workstudio/logos/`. Written
/// again only when it's missing or a new version of WorkStudio changed it.
fn logo_file(app_id: &str) -> Option<PathBuf> {
    let (id, png) = logo_of(app_id);
    let dir = crate::paths::ws_dir().join("logos");
    let path = dir.join(format!("{id}.png"));
    if std::fs::read(&path).is_ok_and(|have| have == png) {
        return Some(path);
    }
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(&path, png).ok()?;
    Some(path)
}

/// Shows a system notification. Never blocks and never fails: without a logo it goes out plain.
pub fn show(app: &AppHandle, app_id: &str, title: &str, body: &str) {
    let logo = logo_file(app_id);
    #[cfg(any(target_os = "macos", windows))]
    if let Some(path) = logo {
        let (app, title, body) = (app.clone(), title.to_string(), body.to_string());
        let own = logo_of(app_id).0 == "workstudio";
        // Delivering can wait for the system up to two seconds.
        std::thread::spawn(move || {
            if !native(&app, own, &path, &title, &body) {
                plain(&app, None, &title, &body);
            }
        });
        return;
    }
    plain(app, logo, title, body);
}

fn plain(app: &AppHandle, logo: Option<PathBuf>, title: &str, body: &str) {
    let mut n = app.notification().builder().title(title).body(body);
    if let Some(p) = logo {
        n = n.icon(p.to_string_lossy());
    }
    let _ = n.show();
}

#[cfg(target_os = "macos")]
fn native(app: &AppHandle, own: bool, logo: &std::path::Path, title: &str, body: &str) -> bool {
    // The same identity the notification plugin uses. It can only be set once: later calls fail
    // and that's fine.
    let _ = mac_notification_sys::set_application(if tauri::is_dev() {
        "com.apple.Terminal"
    } else {
        &app.config().identifier
    });
    let logo = logo.to_string_lossy();
    let mut n = mac_notification_sys::Notification::new();
    n.title(title).message(body).asynchronous(true);
    // WorkStudio's own notices already have its icon on the left.
    if !own {
        n.content_image(&logo);
    }
    n.send().is_ok()
}

#[cfg(windows)]
fn native(app: &AppHandle, _own: bool, logo: &std::path::Path, title: &str, body: &str) -> bool {
    use tauri_winrt_notification::{IconCrop, Toast};
    // Only an installed app has its own identity (the shortcut the installer makes).
    let id = if tauri::is_dev() {
        Toast::POWERSHELL_APP_ID
    } else {
        &app.config().identifier
    };
    Toast::new(id)
        .icon(logo, IconCrop::Square, "")
        .title(title)
        .text1(body)
        .show()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_family_app_has_its_logo_and_the_rest_use_workstudios() {
        for a in crate::catalog::apps().iter().filter(|a| a.builtin) {
            assert_eq!(logo_of(&a.id).0, a.id, "{} has no notification logo", a.id);
        }
        for id in ["", "claude", "my-own-app"] {
            assert_eq!(logo_of(id).0, "workstudio");
        }
        for id in ["brain", "workstudio", "spaces"] {
            assert!(logo_of(id).1.starts_with(b"\x89PNG"));
        }
    }
}
