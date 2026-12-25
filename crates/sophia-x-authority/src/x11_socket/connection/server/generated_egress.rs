// Service-generated work owns its envelope until ordered egress takes it.
// One slot per producer prevents raster traffic and timed Presents from
// consuming each other's backpressure capacity. Admission order alternates;
// delivery always follows the allocated authority tickets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XGeneratedEgressKind {
    Raster,
    Present,
    /// What the pointer should show. Self-contained: each carries its image.
    Cursor,
    /// A client's first draw that had to wait for policy placement.
    PlacedDraw,
}

impl XGeneratedEgressKind {
    const ALL: [Self; 4] = [Self::Raster, Self::Present, Self::Cursor, Self::PlacedDraw];

    fn index(self) -> usize {
        self as usize
    }
}

struct XGeneratedEgress {
    slots: [Option<XAuthorityBoundedEgressEnvelope>; XGeneratedEgressKind::ALL.len()],
    first: XGeneratedEgressKind,
    admission_passes: u64,
}

impl Default for XGeneratedEgress {
    fn default() -> Self {
        Self { slots: Default::default(), first: XGeneratedEgressKind::Raster, admission_passes: 0 }
    }
}

impl XGeneratedEgress {
    fn admission_order(&mut self) -> [XGeneratedEgressKind; XGeneratedEgressKind::ALL.len()] {
        self.admission_passes = self.admission_passes.saturating_add(1);
        let mut order = XGeneratedEgressKind::ALL;
        order.rotate_left(self.first.index());
        self.first = order[1];
        order
    }

    fn vacant(&self, kind: XGeneratedEgressKind) -> bool {
        self.slots[kind.index()].is_none()
    }

    fn insert(&mut self, kind: XGeneratedEgressKind, envelope: XAuthorityBoundedEgressEnvelope) {
        assert!(self.vacant(kind), "generated authority egress slot overwritten");
        self.slots[kind.index()] = Some(envelope);
    }

    fn pending(&self) -> bool {
        self.slots.iter().flatten().any(|e| !e.cancelled)
    }

    fn try_submit(
        &mut self,
        egress: &XAuthorityOrderedEgress,
        mut placed_draw: impl FnMut(TransactionId) -> Result<Option<AuthorityObservedTransactionBatch>, X11SetupSocketError>,
    ) -> Result<bool, X11SetupSocketError> {
        let mut order = XGeneratedEgressKind::ALL.map(XGeneratedEgressKind::index);
        order.sort_by_key(|&i| self.slots[i].as_ref().map(|e| e.transaction.raw()).unwrap_or(u64::MAX));
        let mut progressed = false;
        for i in order {
            let Some(envelope) = self.slots[i].as_mut().filter(|e| !e.cancelled) else { continue };
            if i == XGeneratedEgressKind::PlacedDraw.index() && envelope.batch.is_none() {
                // An earlier client ticket may still be about to repaint or withdraw.
                if envelope.transaction.raw() > egress.state()?.next_ticket {
                    continue;
                }
                let batch = placed_draw(envelope.transaction)?;
                *envelope = XAuthorityBoundedEgressEnvelope::new(envelope.transaction, batch);
            }
            egress.try_submit(&mut self.slots[i])?;
            progressed |= self.slots[i].is_none();
        }
        Ok(progressed)
    }

    fn cancel(&mut self, egress: &XAuthorityOrderedEgress) -> Vec<String> {
        let mut errors = Vec::new();
        for envelope in self.slots.iter_mut().flatten() {
            if let Err(error) = egress.cancel_envelope(envelope) {
                errors.push(format!("pending generated egress cancellation failed: {error}"));
            }
        }
        errors
    }

    fn take(&mut self) -> impl Iterator<Item = XAuthorityBoundedEgressEnvelope> + '_ {
        self.slots.iter_mut().filter_map(Option::take)
    }
}

/// Answer one density requirement. The ticket is taken under the runtime lock:
/// the answer may drop a variant, so it must follow every draw that patched it.
fn service_raster_requirements(
    state: &X11CoreSocketServerState,
    requirements: &sophia_protocol::SurfaceRasterRequirements,
) -> Result<(TransactionId, Result<crate::XSurfaceRasterOutcome, crate::XAuthorityRuntimeError>), X11SetupSocketError> {
    let mut runtime = state.runtime.lock()
        .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
    let transaction = state.allocate_transaction()?;
    let response = runtime.apply_surface_raster_requirements(transaction, requirements);
    Ok((transaction, response))
}

/// Consume at most one early draw. A repaint or withdrawal before we obtain
/// the runtime lock has already retired the work.
fn service_placed_draw(
    state: &X11CoreSocketServerState,
    routing: &XServerFrontendRouteRegistry,
    transaction: TransactionId,
) -> Result<Option<AuthorityObservedTransactionBatch>, X11SetupSocketError> {
    let mut runtime = state.runtime.lock()
        .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
    let draw = runtime.take_placed_draw().map(|record| (record.id, record.namespace, record.surface));
    routing.placed_draw_pending.store(runtime.has_placed_draw(), Ordering::Release);
    let Some((window, namespace, surface)) = draw else { return Ok(None) };
    let Some(route) = routing.surface_route_observation(surface)
        .map_err(|_| X11SetupSocketError::new("X11 surface registry poisoned"))?
    else {
        return Ok(None);
    };
    runtime.begin_dispatch();
    let batch = runtime.publish_whole_window(transaction, namespace, window)
        .filter(|response| !response.transactions.is_empty())
        .map(|response| {
            let mut batch = crate::observed_batch_from_authority_response(&response);
            batch.client = Some(route.client);
            batch.admission = route.admission;
            batch.surface_routes.push(route);
            batch.cpu_buffer_updates = runtime.take_cpu_buffer_updates();
            batch
        });
    Ok(batch)
}
