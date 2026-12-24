// The per-connection side of input recovery: which exact connection an entry
// is for, what it holds for that connection, and how that connection is
// disconnected.
//
// SEPARATED FROM THE TICKET LEDGER BY SUBJECT. Tickets are about deliveries;
// this is about the connection a number names, which is reissued, so every
// act here that was decided earlier than it runs has to be able to ask
// whether the entry it reached is still the one it meant.

#[cfg(unix)]
struct InputRecoveryConnection {
    /// Which exact connection this entry belongs to, when publication said.
    ///
    /// THE ENTRY IS KEYED BY NUMBER AND THE NUMBER IS REISSUED. A disconnect
    /// that reaches this entry long after it captured the failing endpoint --
    /// a saturated queue noticed after the row went, a delivery that failed
    /// after a successor published -- has to be able to ask whether this is
    /// still the connection it meant. `None` is an entry nobody published a
    /// connection for, which no exact disconnect can act on.
    occupant: Option<std::sync::Weak<std::sync::OnceLock<PrivateAppliedClientState>>>,
    lifecycle: Option<PrivateLifecycleGate>,
    // A distinct descriptor for the SAME socket. shutdown interrupts every
    // writer without acquiring the mutex protecting output serialization.
    socket: Option<UnixStream>,
    revoked: bool,
}

#[cfg(unix)]
impl InputRecoveryConnection {
    /// Whether this entry is the one published for `occupant`.
    fn belongs_to(&self, occupant: &Arc<std::sync::OnceLock<PrivateAppliedClientState>>) -> bool {
        self.occupant
            .as_ref()
            .is_some_and(|held| std::ptr::eq(held.as_ptr(), Arc::as_ptr(occupant)))
    }
}

#[cfg(unix)]
impl InputRecovery {
    /// Start a fresh entry for this number.
    ///
    /// THIS REPLACES WHATEVER ENTRY THE NUMBER HAD: its gate, its socket and
    /// its revocation all go. Publication takes the number's claim before
    /// calling this, so the entry replaced is never a live connection's; a
    /// caller that has not established that is disarming whoever holds the
    /// number. `occupant` names the connection this entry is for, and is what
    /// an exact disconnect compares against.
    fn register(
        &self,
        client: AuthorityClientId,
        occupant: Option<&Arc<std::sync::OnceLock<PrivateAppliedClientState>>>,
    ) -> Result<(), XServerFrontendRouteError> {
        self.state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .connections
            .insert(
                client,
                InputRecoveryConnection {
                    occupant: occupant.map(Arc::downgrade),
                    lifecycle: None,
                    socket: None,
                    revoked: false,
                },
            );
        Ok(())
    }

    fn attach_lifecycle(
        &self,
        client: AuthorityClientId,
        gate: PrivateLifecycleGate,
    ) -> Result<(), XServerFrontendRouteError> {
        let mut held = self
            .state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let entry = held
            .connections
            .get_mut(&client)
            .ok_or(XServerFrontendRouteError::UnknownClient { client })?;
        if entry.revoked {
            gate.close();
        }
        entry.lifecycle = Some(gate);
        Ok(())
    }

    fn attach(
        &self,
        client: AuthorityClientId,
        socket: UnixStream,
    ) -> Result<(), XServerFrontendRouteError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let connection = state
            .connections
            .get_mut(&client)
            .ok_or(XServerFrontendRouteError::UnknownClient { client })?;
        if connection.revoked {
            socket
                .shutdown(Shutdown::Both)
                .or_else(|error| {
                    if error.kind() == ErrorKind::NotConnected {
                        Ok(())
                    } else {
                        Err(error)
                    }
                })
                .map_err(|_| XServerFrontendRouteError::RecoveryShutdownFailed { client })?;
            return Ok(());
        }
        connection.socket = Some(socket);
        Ok(())
    }

    /// A failed queue push follows bind. Disconnect may already have answered
    /// and the observer may have freed the ticket before routing returns.
    fn reject_bound_route(
        &self,
        client: AuthorityClientId,
        id: Option<AuthorityInputDeliveryId>,
    ) -> Result<(), XServerFrontendRouteError> {
        let Some(delivery) = id else { return Ok(()) };
        let mut state = self
            .state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        if state.tickets.get(&delivery).is_some_and(|entry| entry.ticket.client == Some(client)) {
            self.terminal_locked(
                &mut state,
                AuthorityClientInputDelivery {
                    client,
                    delivery,
                    outcome: AuthorityInputDeliveryOutcome::RouteRejected,
                },
            );
        }
        Ok(())
    }

    fn disconnect_locked(
        &self,
        state: &mut InputRecoveryState,
        client: AuthorityClientId,
        outcome: AuthorityInputDeliveryOutcome,
        rejected: Option<AuthorityInputDeliveryId>,
    ) -> Result<(), XServerFrontendRouteError> {
        if let Some(connection) = state.connections.get_mut(&client) {
            // Revocation and shutdown precede terminal settlement. The ledger
            // lock arbitrates this transition against a successful writer.
            if let Some(gate) = &connection.lifecycle {
                gate.close();
            }
            connection.revoked = true;
            if let Some(socket) = &connection.socket
                && let Err(error) = socket.shutdown(Shutdown::Both)
                && error.kind() != ErrorKind::NotConnected
            {
                return Err(XServerFrontendRouteError::RecoveryShutdownFailed { client });
            }
            // Keep only the revoked identity tombstone, never a dead socket FD.
            connection.socket.take();
        }
        let pending: Vec<_> = state
            .tickets
            .values()
            .filter(|entry| entry.ticket.client == Some(client) && entry.terminal.is_none())
            .map(|entry| entry.ticket.delivery)
            .collect();
        for delivery in pending {
            let outcome = if Some(delivery) == rejected {
                AuthorityInputDeliveryOutcome::RouteRejected
            } else {
                outcome
            };
            self.terminal_locked(
                state,
                AuthorityClientInputDelivery {
                    client,
                    delivery,
                    outcome,
                },
            );
        }
        Ok(())
    }

    fn disconnect(
        &self,
        client: AuthorityClientId,
        outcome: AuthorityInputDeliveryOutcome,
    ) -> Result<(), XServerFrontendRouteError> {
        self.disconnect_rejecting(client, outcome, None)
    }

    fn disconnect_rejecting(
        &self,
        client: AuthorityClientId,
        outcome: AuthorityInputDeliveryOutcome,
        rejected: Option<AuthorityInputDeliveryId>,
    ) -> Result<(), XServerFrontendRouteError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let disconnected = self.disconnect_locked(&mut state, client, outcome, rejected);
        let finished = self.finish_disconnect_under(&state, client, disconnected);
        drop(state);
        finished
    }

    /// Disconnect this number only if its entry is still `occupant`'s.
    ///
    /// FOR AN ACT THAT WAS DECIDED EARLIER THAN IT RUNS. A route captured its
    /// sender while the connection was live and found it saturated or gone
    /// later; a cleanup began under one claim and acts under it. In between,
    /// the number can have been given back and taken by a successor whose
    /// entry now sits here. This compares under the same acquisition it acts
    /// under, so there is no interval between deciding the entry is the right
    /// one and revoking it.
    ///
    /// `Ok(false)` is not a failure: the entry is another connection's, or
    /// nobody's, and nothing was done. `Ok(true)` is the disconnect that was
    /// asked for.
    fn disconnect_exact(
        &self,
        client: AuthorityClientId,
        occupant: &Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
        outcome: AuthorityInputDeliveryOutcome,
        rejected: Option<AuthorityInputDeliveryId>,
    ) -> Result<bool, XServerFrontendRouteError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        if !state
            .connections
            .get(&client)
            .is_some_and(|connection| connection.belongs_to(occupant))
        {
            return Ok(false);
        }
        let disconnected = self.disconnect_locked(&mut state, client, outcome, rejected);
        // THE LEGACY AUTHORITY CLEANUP IS PART OF THE SAME ACT, and runs under
        // the same acquisition. Releasing the ledger first and cleaning the
        // authority afterwards left an interval in which a successor could
        // publish and install its own grab under this number, which the
        // by-number cleanup then erased. The identity check above protects
        // only what happens while the ledger is held.
        let finished = self.finish_disconnect_under(&state, client, disconnected);
        drop(state);
        finished.map(|()| true)
    }

    /// The rest of a disconnect, under the ledger acquisition that decided it.
    ///
    /// THE AUTHORITY KEYS ITS GRABS BY NUMBER AND NOTHING ELSE. A grab carries
    /// `owner: u64`, so no identity can travel into `cleanup_owner`; what
    /// makes the cleanup reach only the connection that was disconnected is
    /// that the ledger -- whose entry named that connection, and which every
    /// publication must take to replace it -- is still held while the
    /// authority is cleaned. A successor cannot publish inside this act.
    ///
    /// LOCK ORDER: the recovery ledger, then the input authority. Audited
    /// across the crate: no path takes the ledger while holding the authority
    /// (`recover` released the ledger before the authority and now keeps the
    /// same order as this; the dispatcher's teardown holds pointer state then
    /// the authority and reads only a `OnceLock` of this ledger; the lifecycle
    /// boundary's closures do not touch the ledger). The `_ledger` parameter
    /// is a guard, not a reference to what a guard protects: a caller cannot
    /// satisfy it without holding SOME `InputRecoveryState` mutex, because a
    /// `MutexGuard` cannot be made any other way. It does not establish by
    /// type that the guard is this recovery's `self.state`; that is visible
    /// at the two call sites, each of which passes the guard it just took on
    /// `self.state`. A `&InputRecoveryState` would have let a detached
    /// default value stand in for any acquisition at all.
    ///
    /// The private lifecycle branch is unchanged: the gate was closed under
    /// the ledger, and origin drive performs that path's cleanup.
    fn finish_disconnect_under(
        &self,
        _ledger: &std::sync::MutexGuard<'_, InputRecoveryState>,
        client: AuthorityClientId,
        disconnected: Result<(), XServerFrontendRouteError>,
    ) -> Result<(), XServerFrontendRouteError> {
        if self.lifecycle.get().is_some() {
            // Also reached by registration Drop. The exact gate was closed
            // under recovery state; origin drive performs cleanup separately.
            return disconnected;
        }
        disconnected?;
        self.authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .cleanup_owner(client.raw());
        Ok(())
    }
}

/// Whether `route` is a pointer event, described at debug level when it is.
///
/// Debug level, so only under --verbose. Not named `sophia_`, so the
/// retained-evidence filter refuses the line. Here rather than in the ledger
/// file, which is at its size limit.
#[cfg(unix)]
fn verbose_pointer_admission(
    route: &AuthorityRoutedInput,
    delivery: AuthorityInputDeliveryId,
) -> bool {
    let pointer = matches!(
        route.request.kind,
        InputEventKind::PointerMotion
            | InputEventKind::PointerButton { .. }
            | InputEventKind::PointerAxis { .. }
    );
    if pointer {
        let (g, l) = (route.request.global_position, route.request.local_position);
        tracing::debug!(
            target: "verbose_pointer_route",
            "verbose_x11_pointer_route status=admitted delivery={} origin={:?} surface={} global={:.1},{:.1} local={:.1},{:.1}",
            delivery.raw(),
            route.origin,
            route.request.target_surface.index(),
            g.x,
            g.y,
            l.x,
            l.y,
        );
    }
    pointer
}
