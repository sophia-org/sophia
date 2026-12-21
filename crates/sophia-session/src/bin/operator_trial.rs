//! Standalone conformance host. This is never a desktop CLI command.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    sophia_session::run_operator_trial()
}
