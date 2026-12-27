//! Admitting one client's first transaction before a second client starts.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use sophia_config::namespace_policy::NamespaceRecipeProfile;
use sophia_protocol::AuthorityObservedTransactionBatch;

use super::PersistentXtermSessionConfig;

/// How long to wait for the primary client's first committed surface.
const STARTUP_FRAME_DEADLINE: Duration = Duration::from_secs(5);

/// Holds the second client back until the first has committed a surface.
///
/// Optimized startup otherwise lets two clients race for the first committed
/// surface, and initial focus lands on whichever wins. An observer has no
/// X endpoint. Waiting for its first frame can time out the metadata broker.
///
/// Whether missing the frame is fatal is a second and separate question, and
/// the startup-proof predicate was quietly answering both. A proof run that
/// never saw a startup frame has lost the thing it was measuring and should
/// say so. An ordinary session has only lost determinism, which is what it had
/// before this barrier existed, so it proceeds. Making the deadline fatal for
/// every session would put a five second clock on the ordinary path, where
/// load alone could end a session.
pub(super) fn await_primary_startup_frame(
    config: &PersistentXtermSessionConfig,
    primary_profile: Option<NamespaceRecipeProfile>,
    authority_receiver: &Receiver<AuthorityObservedTransactionBatch>,
    mut progress: impl FnMut(),
) -> Result<Option<AuthorityObservedTransactionBatch>, String> {
    if !(config.secondary_terminal || config.applications.startup.len() > 1) {
        return Ok(None);
    }
    // Neither has an X window to wait for.
    if matches!(
        primary_profile,
        Some(NamespaceRecipeProfile::Observer | NamespaceRecipeProfile::Native)
    ) && !config.startup_proof_requested()
    {
        return Ok(None);
    }
    let deadline = std::time::Instant::now() + STARTUP_FRAME_DEADLINE;
    let result = loop {
        progress();
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match authority_receiver.recv_timeout(remaining.min(Duration::from_millis(10))) {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                if std::time::Instant::now() < deadline => {}
            result => break result,
        }
    };
    match result {
        Ok(batch) => Ok(Some(batch)),
        Err(error) if config.startup_proof_requested() => Err(format!(
            "primary xterm did not publish a startup frame: {error}"
        )),
        Err(error) => {
            crate::session_println!(
                "sophia_live_session_lifecycle schema=1 status=startup_barrier_elapsed reason={error}"
            );
            Ok(None)
        }
    }
}
