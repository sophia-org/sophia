use super::{
    AuthorityObservedTransactionBatch, SessionQuiescence, x_frontend::service::FrontendService,
};
use sophia_protocol::{AuthorityServiceCommand, SurfaceId, SurfaceRasterRequirements};
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{Receiver, SendError, TryRecvError, TrySendError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AuthorityIngressState {
    Open,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AuthorityWorkWait {
    Service,
    Receive,
}

/// Names the cycle the owner runs when no client batch is waiting.
///
/// A focus-only cycle settles no transaction. Its batch is empty and has no
/// client, so nothing commits or accounts the invalid identity.
pub(super) fn coordinator_transaction(
    wm_update: Option<sophia_protocol::TransactionId>,
    released_content: Option<sophia_protocol::TransactionId>,
    focus_frame_owed: bool,
) -> Option<sophia_protocol::TransactionId> {
    wm_update
        .or(released_content)
        .or(focus_frame_owed.then_some(sophia_protocol::TransactionId::INVALID))
}

/// Selects accepted work without polling the frontend or bypassing owner service.
pub(super) fn take_authority_work(
    initial: &mut Option<AuthorityObservedTransactionBatch>,
    queued: &mut VecDeque<AuthorityObservedTransactionBatch>,
    coordinator: Option<sophia_protocol::TransactionId>,
    ingress: AuthorityIngressState,
    owner_service_required: bool,
) -> Result<AuthorityObservedTransactionBatch, AuthorityWorkWait> {
    if owner_service_required {
        return Err(AuthorityWorkWait::Service);
    }
    // EOF closes ingress, not the owner's accepted-work queues. In particular,
    // final removal batches must still retire routes, buffers, and layout state.
    initial
        .take()
        .or_else(|| queued.pop_front())
        .or_else(|| coordinator.map(super::wm_update_coordinator_batch))
        .ok_or(match ingress {
            AuthorityIngressState::Open => AuthorityWorkWait::Receive,
            AuthorityIngressState::Disconnected => AuthorityWorkWait::Service,
        })
}

/// Buffers immediately available batches without blocking.
///
/// A disconnected receiver is not itself a failure. During quiescence it is
/// the frontend's positive drain signal; before quiescence the owner still
/// treats it as a fatal authority loss. Keep that policy in
/// `observe_authority_ingress` so blocking and opportunistic receives cannot
/// classify the same channel state differently.
pub(super) fn drain_queued_authority_batches(
    receiver: &Receiver<AuthorityObservedTransactionBatch>,
    queued: &mut VecDeque<AuthorityObservedTransactionBatch>,
    capacity: usize,
    budget: Duration,
    ingress: AuthorityIngressState,
) -> AuthorityIngressState {
    if ingress == AuthorityIngressState::Disconnected {
        return ingress;
    }
    let started = Instant::now();
    while queued.len() < capacity && started.elapsed() < budget {
        match receiver.try_recv() {
            Ok(batch) => queued.push_back(batch),
            Err(TryRecvError::Empty) => return AuthorityIngressState::Open,
            Err(TryRecvError::Disconnected) => return AuthorityIngressState::Disconnected,
        }
    }
    AuthorityIngressState::Open
}

pub(super) fn observe_authority_ingress(
    state: AuthorityIngressState,
    quiescence: &mut Option<SessionQuiescence>,
    now: Instant,
) -> Result<(), &'static str> {
    if state == AuthorityIngressState::Open {
        return Ok(());
    }
    let Some(quiescence) = quiescence.as_mut() else {
        return Err("persistent X authority transaction channel disconnected");
    };
    if !quiescence.frontend_authority_drained {
        quiescence.mark_frontend_authority_drained();
        crate::session_println!(
            "sophia_live_session_quiescence schema=3 status=frontend_drained reason={} elapsed_msec={}",
            quiescence.reason,
            quiescence.elapsed(now).as_millis(),
        );
    }
    Ok(())
}

/// Sends pending raster requirements, keeping what a full route returns.
///
/// The frontend may return at any point in an owner cycle, so during
/// quiescence this can find the route closed before
/// `observe_authority_ingress` has seen the drain. Nothing is left to rerender
/// then; a frontend that failed instead is reported when its thread is joined.
pub(super) fn route_pending_raster(
    pending: &mut BTreeMap<SurfaceId, SurfaceRasterRequirements>,
    quiescing: bool,
    mut try_route: impl FnMut(
        SurfaceRasterRequirements,
    ) -> Result<(), TrySendError<SurfaceRasterRequirements>>,
) -> Result<(), &'static str> {
    while let Some((surface, requirements)) = pending.pop_first() {
        match try_route(requirements) {
            Ok(()) => {}
            Err(TrySendError::Full(requirements)) => {
                pending.insert(surface, requirements);
                break;
            }
            Err(TrySendError::Disconnected(_)) if quiescing => pending.clear(),
            Err(TrySendError::Disconnected(_)) => {
                return Err("X Authority raster route disconnected");
            }
        }
    }
    Ok(())
}

fn send_frontend_stop(
    sender: FrontendService<'_>,
    stopped: &mut bool,
    command: AuthorityServiceCommand,
) -> Result<(), SendError<AuthorityServiceCommand>> {
    if *stopped {
        return Ok(());
    }
    sender.send(command)?;
    *stopped = true;
    Ok(())
}

/// Stops frontend admission once. Fatal cleanup terminates clients separately.
pub(super) fn stop_frontend_intake(
    sender: FrontendService<'_>,
    stopped: &mut bool,
) -> Result<(), SendError<AuthorityServiceCommand>> {
    send_frontend_stop(sender, stopped, AuthorityServiceCommand::StopAccepting)
}

/// Closes client streams without cancelling their accepted ordered work.
/// Merely closing admission leaves a live browser holding quiescence open.
pub(super) fn disconnect_frontend_for_drain(
    sender: FrontendService<'_>,
    stopped: &mut bool,
) -> Result<(), SendError<AuthorityServiceCommand>> {
    send_frontend_stop(sender, stopped, AuthorityServiceCommand::DrainAndDisconnect)
}

/// Close optional publication before the frontend can consume its drain request.
/// A failed send remains fatal and never reopens the publisher.
pub(super) fn begin_frontend_quiescence(
    publisher: &mut super::window_allocation::LiveWindowAllocationPublisher,
    sender: FrontendService<'_>,
    stopped: &mut bool,
) -> Result<(), SendError<AuthorityServiceCommand>> {
    publisher.begin_quiescence();
    disconnect_frontend_for_drain(sender, stopped)
}

/// Recheck at the recovery boundary: draining the old owner can itself consume
/// the remaining runtime budget. Seat notifications never extend that budget.
pub(super) fn native_recovery_allowed(
    deadline: Option<Instant>,
    now: Instant,
    quiescing: bool,
    draining_keys: bool,
) -> bool {
    !quiescing && !draining_keys && deadline.is_none_or(|deadline| now < deadline)
}
