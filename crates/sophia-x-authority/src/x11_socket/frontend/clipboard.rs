/// Authority-side endpoint for a portal executor. Broker-visible values stop
/// at the grant and payload; retained XIDs, atoms, properties, and event
/// routing remain private to this object.
#[cfg(unix)]
#[derive(Clone)]
pub struct XServerFrontendClipboardExecutor {
    state: X11CoreSocketServerState,
    routing: XServerFrontendRouteRegistry,
}

#[cfg(unix)]
impl XServerFrontendClipboardExecutor {
    /// Registers a protocol-neutral source selected by the trusted owner.
    /// X clients cannot invoke this, and no X owner window is fabricated.
    pub fn register_portal_selection(&self, name: &str, offer: crate::XPortalSelectionOffer)
        -> Result<(), X11SetupSocketError> {
        if !["PRIMARY", "CLIPBOARD"].contains(&name)
            || !offer.source_namespace.is_valid() || offer.generation == 0 {
            return Err(X11SetupSocketError::new("invalid portal selection offer"));
        }
        let selection = self.state.atoms.lock()
            .map_err(|_| X11SetupSocketError::new("atom lock poisoned"))?
            .intern(name, false).map_err(|_| X11SetupSocketError::new("selection atom unavailable"))?
            .expect("intern creates an atom");
        self.state.runtime.lock().map_err(|_| X11SetupSocketError::new("runtime lock poisoned"))?
            .register_portal_selection(selection, offer);
        Ok(())
    }
    /// Called by the trusted frontend owner before serving transfers. Owning
    /// the one payload receiver prevents competing collectors from stealing
    /// each other's replies; this does not grant any cross-namespace access.
    pub fn source_adapter(&self, routes: &mut XServerFrontendRouteBroker,
        namespace: NamespaceId, selection_name: &str) -> Result<crate::XClipboardSource, X11SetupSocketError> {
        if !["PRIMARY", "CLIPBOARD"].contains(&selection_name) {
            return Err(X11SetupSocketError::new("unsupported portal selection"));
        }
        let selection = self.state.atoms.lock()
            .map_err(|_| X11SetupSocketError::new("atom lock poisoned"))?
            .intern(selection_name, false)
            .map_err(|_| X11SetupSocketError::new("selection atom unavailable"))?
            .expect("intern creates an atom");
        let payloads = routes.take_clipboard_payload_receiver()
            .ok_or_else(|| X11SetupSocketError::new("source collector already owned"))?;
        Ok(crate::XClipboardSource {executor: self.clone(), payloads: Mutex::new(payloads),
            selection: Some((namespace, selection))})
    }

    /// The ceiling both X adapters advertise; fixed before a coordinator starts.
    pub(crate) fn clipboard_payload_limit(&self) -> u64 {
        self.state.clipboard_payload_limit() as u64
    }

    pub(crate) fn selection_source_generation(&self, namespace: NamespaceId, selection: crate::XAtom) -> Option<u64> {
        self.state.runtime.lock().ok()?.clipboard_selection_generation(namespace, selection)
    }

    pub(crate) fn request_selection_source(&self, grant: &sophia_protocol::PortalGrant,
        selection: crate::XAtom, target_name: &str, limit: usize) -> Result<crate::ClipboardSelectionProxy, X11SetupSocketError> {
        let target = self.state.atoms.lock()
            .map_err(|_| X11SetupSocketError::new("atom lock poisoned"))?
            .intern(target_name, false)
            .map_err(|_| X11SetupSocketError::new("target atom unavailable"))?
            .expect("intern creates an atom");
        let proxy = self.state.runtime.lock()
            .map_err(|_| X11SetupSocketError::new("runtime lock poisoned"))?
            .begin_clipboard_source_selection(grant, selection, target, 0, limit)
            .map_err(|_| X11SetupSocketError::new("selection source changed"))?;
        self.route_source_request(proxy)
    }
    /// Read owner facts without disclosing X resource identities to policy.
    pub fn source_generation(
        &self,
        request: &sophia_protocol::PortalRequest,
    ) -> Option<u64> {
        self.state.runtime.lock().ok()?.clipboard_source_generation(request)
    }

    pub(crate) fn clipboard_offer(&self, request: &sophia_protocol::PortalRequest,
        revision: u64) -> Result<Option<Arc<[String]>>, sophia_9p::Errno> {
        self.state.runtime.lock().map_err(|_| sophia_9p::Errno::EIO)?.clipboard_offer(request, revision)
    }

    pub fn request_source(
        &self,
        grant: &sophia_protocol::PortalGrant,
    ) -> Result<crate::ClipboardSelectionProxy, X11SetupSocketError> {
        self.request_source_within(grant, crate::MAX_CLIPBOARD_TEXT_HANDOFF_BYTES)
    }

    pub(crate) fn request_source_within(
        &self,
        grant: &sophia_protocol::PortalGrant,
        limit: usize,
    ) -> Result<crate::ClipboardSelectionProxy, X11SetupSocketError> {
        // Runtime then properties, as every recipient effect takes them; both
        // are released before the request is routed.
        let proxy = {
            let mut runtime = self
                .state
                .runtime
                .lock()
                .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
            let properties = (grant.kind == sophia_protocol::PortalTransferKind::DragAndDrop)
                .then(|| self.state.properties.lock())
                .transpose()
                .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
            runtime.begin_clipboard_source_request_within(grant, limit, properties.as_deref())
        }
        .map_err(|error| {
            X11SetupSocketError::new(format!("clipboard source request rejected: {error:?}"))
        })?;
        self.route_source_request(proxy)
    }

    fn route_source_request(&self, proxy: crate::ClipboardSelectionProxy)
        -> Result<crate::ClipboardSelectionProxy, X11SetupSocketError> {
        let target = self
            .state
            .client_for_resource(proxy.namespace, proxy.owner)?
            .ok_or_else(|| X11SetupSocketError::new("clipboard owner disconnected"))?;
        self.state.runtime.lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .bind_clipboard_proxy_client(proxy.requestor, target.raw());
        self.routing
            .route_protocol_contained(
                target,
                XClientEvent::SelectionRequest {
                    sequence: 0,
                    time: proxy.time,
                    owner: proxy.owner,
                    requestor: proxy.requestor,
                    selection: proxy.selection,
                    target: proxy.target,
                    property: proxy.property,
                },
            )
            .map_err(|error| {
                X11SetupSocketError::new(format!(
                    "failed to route clipboard source request: {error}"
                ))
            })?;
        Ok(proxy)
    }

    pub fn execute(
        &self,
        grant: &sophia_protocol::PortalGrant,
        payload: &[u8],
    ) -> Result<crate::ClipboardSelectionExecutionOutcome, X11SetupSocketError> {
        let outcome = self.execute_effect(grant, payload)?;
        self.route_outcome(grant.target_namespace, &outcome)?;
        Ok(outcome)
    }

    /// Property custody has already changed before notification is routed.
    /// A disconnected notification recipient cannot turn that effect into a
    /// claim that no execution happened.
    pub(crate) fn execute_portal(
        &self,
        work: &sophia_portal::files::PortalFileExecution,
        lease: &sophia_portal::coordinator::PortalAccessLease,
    ) -> Result<crate::ClipboardSelectionExecutionOutcome, X11SetupSocketError> {
        if work.grant.kind == sophia_protocol::PortalTransferKind::DragAndDrop
            && !self.drag_target_current(work.grant.transfer) {
            return self.fail(work.grant.transfer, crate::ClipboardSelectionExecutionError::Denied);
        }
        // Release the runtime before checking window ownership under the client lease.
        let pending = if self.state.clipboard_incr_reachable() || work.offered_types.is_some()
            || work.request.transfer.mime_type.as_deref() == Some("TARGETS") {
            let runtime = self.state.runtime.lock()
                .map_err(|_| X11SetupSocketError::new("runtime lock poisoned"))?;
            runtime.pending_clipboard_recipient(work.grant.transfer)
        } else {
            None
        };
        let recipient = pending.and_then(|(namespace, window, client)| {
            client.filter(|client| self.owns_recipient_window(namespace, window, *client))
        });
        let outcome = {
            let mut runtime = self.state.runtime.lock().map_err(|_| X11SetupSocketError::new("runtime lock poisoned"))?;
            let mut atoms = self.state.atoms.lock().map_err(|_| X11SetupSocketError::new("atom lock poisoned"))?;
            let mut properties = self.state.properties.lock().map_err(|_| X11SetupSocketError::new("property lock poisoned"))?;
            runtime.execute_admitted_clipboard_payload(work, lease, recipient,
                &mut || self.start_recipient_incr_sweep(), &mut atoms, &mut properties)
                .map_err(|_| X11SetupSocketError::new("admitted clipboard effect refused"))?
        };
        if let Err(error) = self.route_outcome(work.grant.target_namespace, &outcome) {
            tracing::warn!("portal recipient notification unavailable: {error}");
        }
        Ok(outcome)
    }

    fn execute_effect(
        &self,
        grant: &sophia_protocol::PortalGrant,
        payload: &[u8],
    ) -> Result<crate::ClipboardSelectionExecutionOutcome, X11SetupSocketError> {
        let mut runtime = self
            .state
            .runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
        let mut atoms = self
            .state
            .atoms
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 atom table lock poisoned"))?;
        let mut properties = self
            .state
            .properties
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
        let outcome = runtime
            .execute_clipboard_payload(grant.transfer, grant, payload, &mut atoms, &mut properties)
            .map_err(|error| {
                X11SetupSocketError::new(format!("clipboard executor rejected payload: {error:?}"))
            })?;
        drop(properties);
        drop(atoms);
        drop(runtime);
        Ok(outcome)
    }

    pub fn fail(
        &self,
        transfer: sophia_protocol::PortalTransferId,
        error: crate::ClipboardSelectionExecutionError,
    ) -> Result<crate::ClipboardSelectionExecutionOutcome, X11SetupSocketError> {
        self.discard_source(transfer)?;
        let mut runtime = self
            .state
            .runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
        let requestor = runtime.pending_clipboard_recipient(transfer);
        let outcome = runtime
            .fail_clipboard_transfer(transfer, error)
            .map_err(|error| {
                X11SetupSocketError::new(format!("clipboard failure rejected: {error:?}"))
            })?;
        drop(runtime);
        if let Some((namespace, _, _)) = requestor {
            self.route_outcome(namespace, &outcome)?;
        }
        Ok(outcome)
    }

    pub(crate) fn discard_source(&self, transfer: sophia_protocol::PortalTransferId) -> Result<(), X11SetupSocketError> {
        let proxies = self.state.runtime.lock()
            .map_err(|_| X11SetupSocketError::new("runtime lock poisoned"))?
            .discard_clipboard_proxies(transfer);
        if !proxies.is_empty() {
            let mut properties = self
                .state
                .properties
                .lock()
                .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
            for (namespace, proxy) in proxies {
                properties.remove_window(namespace, proxy);
                self.routing.remove_clipboard_event_window(proxy).map_err(|error| {
                    X11SetupSocketError::new(format!("clipboard subscription cleanup: {error}"))
                })?;
            }
        }
        Ok(())
    }

    /// A drop's target must still be what Session presents at the drop
    /// point. The hit test is asked with the runtime released.
    pub(crate) fn drag_target_current(&self, transfer: sophia_protocol::PortalTransferId) -> bool {
        let execution = {
            let (Ok(runtime), Ok(properties)) = (self.state.runtime.lock(), self.state.properties.lock()) else {
                return false;
            };
            runtime.xdnd_execution(transfer, &properties)
        };
        execution.is_some_and(|drop| self.state.xdnd().is_some_and(|xdnd| xdnd.still_at(drop)))
    }

    /// A drop's conversion is still pending and bound to its live drop. Takes
    /// the runtime only, briefly; no property is read.
    pub(crate) fn drag_collection_live(&self, transfer: sophia_protocol::PortalTransferId) -> bool {
        self.state.runtime.lock().is_ok_and(|runtime| runtime.xdnd_collection_live(transfer))
    }

    pub(crate) fn sweep_xdnd(&self) -> Result<(), X11SetupSocketError> {
        sweep_xdnd(&self.state, &self.routing)
    }

    fn route_outcome(
        &self,
        namespace: NamespaceId,
        outcome: &crate::ClipboardSelectionExecutionOutcome,
    ) -> Result<(), X11SetupSocketError> {
        let notify = match &outcome {
            crate::ClipboardSelectionExecutionOutcome::Handoff(handoff) => handoff.notify,
            crate::ClipboardSelectionExecutionOutcome::Failed { notify, .. } => *notify,
        };
        let target = self
            .state
            .client_for_resource(namespace, notify.requestor)?
            .ok_or_else(|| X11SetupSocketError::new("clipboard requestor disconnected"))?;
        self.routing
            .route_protocol_contained(
                target,
                XClientEvent::SelectionNotify {
                    sequence: 0,
                    synthetic: false,
                    time: notify.time,
                    requestor: notify.requestor,
                    selection: notify.selection,
                    target: notify.target,
                    property: notify.property,
                },
            )
            .map_err(|error| {
                X11SetupSocketError::new(format!("failed to route clipboard notify: {error}"))
            })?;
        Ok(())
    }
}
