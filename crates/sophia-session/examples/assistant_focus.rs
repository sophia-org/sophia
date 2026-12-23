//! End the approved grant as soon as the focus change is observed.
#[path = "assistant_focus/client.rs"]
mod client;

fn main() -> std::process::ExitCode {
    client::start(|s, commands, view| client::focus(s, commands, view).map(|_| ()))
}
