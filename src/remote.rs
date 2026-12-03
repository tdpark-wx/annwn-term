use gtk4::gio::{self, prelude::*};

const APP_ID: &str = "org.annwn.Terminal";

/// Runs a named action on a running annwn over D-Bus; starts annwn if it isn't running.
pub fn call(name: &str, tag: &str) {
    let app = gio::Application::new(Some(APP_ID), gio::ApplicationFlags::empty());
    if app.register(gio::Cancellable::NONE).is_ok() && app.is_remote() {
        app.activate_action(name, None);
        return;
    }
    drop(app);
    let exe = std::env::current_exe().ok();
    let sibling = exe.as_ref().and_then(|p| p.parent()).map(|d| d.join("annwn"));
    let mut cmd = match sibling {
        Some(p) if p.exists() => std::process::Command::new(p),
        _ => std::process::Command::new("annwn"),
    };
    if let Err(e) = cmd.spawn() {
        eprintln!("{tag}: cannot start annwn: {e}");
        std::process::exit(1);
    }
}
