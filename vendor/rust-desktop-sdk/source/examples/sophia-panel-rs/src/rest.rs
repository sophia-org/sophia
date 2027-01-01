//! The end of each pass: sleep until Session has news or a pause ends.
use sophia_shell_client::ShellConnection;
use sophia_shell_protocol::ShellContentRecord;
use std::{error::Error, time::Duration};

/// Objects arrive after their events, apart from the journal, and an unread one
/// ends every wait at once. `facts` is the generation of the outputs in use.
pub fn rest(
    connection: &mut ShellConnection,
    facts: u64,
    sleep: Duration,
) -> Result<(), Box<dyn Error>> {
    while let Some((_, record)) = connection.take_content()? {
        match record {
            ShellContentRecord::OutputFacts(new) if new.facts_generation == facts => {}
            ShellContentRecord::OutputFacts(_) => {
                return Err("the outputs changed, so the panel must start again".into());
            }
            _ => return Err("unexpected content".into()),
        }
    }
    // Workspace indicators, which this panel does not draw.
    while connection.take_indicators()?.is_some() {}
    connection.wait_for_io(sleep)?;
    Ok(())
}
