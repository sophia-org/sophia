//! Service the submitting contexts after any combined renders, before sleeping.
use super::*;

pub(super) fn service<D: AsFd>(
    context: Option<&mut NativeGbmRenderedScanoutContext<D>>,
    wait: Option<Option<Instant>>,
) -> Option<Option<Instant>> {
    let Some(context) = context.filter(|c| c.panel_read_pending()) else {
        return wait;
    };
    let pending = context.poll_panel_reads().unwrap_or_else(|detail| {
        // A failed bind abandons that read and wakes its owner. Other outputs may still need service.
        tracing::error!(?detail, "panel read observation failed");
        context.panel_read_pending()
    });
    cap(wait, pending, Instant::now())
}

fn cap(wait: Option<Option<Instant>>, pending: bool, now: Instant) -> Option<Option<Instant>> {
    if !pending {
        return wait;
    }
    let tick = now + Duration::from_millis(4);
    Some(Some(wait.flatten().map_or(tick, |due| due.min(tick))))
}

#[cfg(not(any(
    feature = "experimental-combined-frame-job",
    feature = "experimental-shell-capture"
)))]
pub(super) fn next(
    receive: &Receiver<WorkerCommand>,
    wait: Option<Option<Instant>>,
) -> Result<Option<WorkerCommand>, ()> {
    let Some(by) = wait.flatten() else {
        return receive.recv().map(Some).map_err(|_| ());
    };
    match receive.recv_timeout(by.saturating_duration_since(Instant::now())) {
        Ok(command) => Ok(Some(command)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Err(()),
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/support/renderer_worker_panel_reads.rs"]
mod tests;
