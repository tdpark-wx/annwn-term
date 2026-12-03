#[path = "../remote.rs"]
mod remote;

/// Moves annwn to the next monitor (left to right, wrapping).
fn main() {
    remote::call("next-monitor", "annwn-next-monitor");
}
