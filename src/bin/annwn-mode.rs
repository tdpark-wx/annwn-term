#[path = "../remote.rs"]
mod remote;

/// Switches annwn between dropdown and standalone-window mode.
fn main() {
    remote::call("toggle-mode", "annwn-mode");
}
