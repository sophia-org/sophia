//! A separate image lets Session grant the broker just its loader, libraries
//! and 9P socket. Use the same broker loop as the ordinary Sophia command.
#[path = "commands/runtime/brokers/files.rs"]
mod files;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    files::run()
}
