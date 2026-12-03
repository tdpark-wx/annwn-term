#[path = "../remote.rs"]
mod remote;

fn main() {
    remote::call("toggle", "annwn-toggle");
}
