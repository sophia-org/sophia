// Cross-namespace Xdnd (t361): the root advertisement, the one conversion a
// drop permits, its binding through delivery, and retirement of drags that
// lost eligibility.
impl XAuthorityRuntime {
    /// After an XdndSelection owner is accepted: the source namespace's root
    /// names Pt through XdndProxy, and Pt names itself and carries XdndAware,
    /// so a drag over no window of its own addresses the authority. Pt exists
    /// only while this holds; a refusal or a failed write leaves no Pt.
    pub(crate) fn xdnd_advertise(&mut self, namespace: NamespaceId, byte_order: XByteOrder,
        atoms: &mut XAtomTable, properties: &mut XPropertyTable) {
        if !self.xdnd.enabled {
            return;
        }
        let Some(names) = self.xdnd_atoms(atoms) else { return };
        if self.xdnd_root_current(namespace, properties) {
            return;
        }
        self.xdnd_withdraw(namespace, properties);
        let root = crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        // A root a client already made a drop site keeps it: local X wins and
        // the namespace gets no cross-namespace fallback.
        if properties.get(namespace, root, names.aware).is_some()
            || properties.get(namespace, root, names.proxy).is_some() {
            tracing::debug!("sophia_xdnd status=refused stage=advertise reason=root_in_use");
            return;
        }
        let Some(proxy) = self.xdnd.allocate_proxy(namespace, None) else { return };
        let pt = crate::xdnd::raw(proxy);
        // Pt is complete before the root names it; the root's word is last,
        // so a failure leaves only Pt's own words, removed with Pt.
        for (window, property, property_type, value) in [
            (proxy, names.proxy, crate::X_ATOM_WINDOW, pt),
            (proxy, names.aware, X_ATOM_ATOM, crate::xdnd::XDND_VERSION),
            (root, names.proxy, crate::X_ATOM_WINDOW, pt),
        ] {
            if properties.apply_change(namespace, XPropertyChange {
                mode: XPropertyMode::Replace, window, property, property_type, format: 32,
                bytes: crate::xdnd::encode_u32(byte_order, value).to_vec(),
            }).is_err() {
                tracing::debug!("sophia_xdnd status=refused stage=advertise reason=property");
                self.xdnd.proxies.remove(&proxy);
                properties.remove_window(namespace, proxy);
                return;
            }
        }
        self.xdnd.roots.insert(namespace, proxy);
    }

    /// The namespace's Pt is still what its root names, and no client has
    /// made the root a drop site since.
    fn xdnd_root_current(&self, namespace: NamespaceId, properties: &XPropertyTable) -> bool {
        let (Some(names), Some(proxy)) = (self.xdnd.atoms, self.xdnd.roots.get(&namespace)) else {
            return false;
        };
        let root = crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        properties.get(namespace, root, names.aware).is_none()
            && properties.get(namespace, root, names.proxy)
                .is_some_and(|record| names_window(record, crate::xdnd::raw(*proxy)))
    }

    /// Pt stops existing: by XdndSelection leaving its owner (request,
    /// destroy, disconnect), a client taking over the root, or a refused
    /// advertisement. Its words go with it, the root's only if it still
    /// names Pt, and a drag addressed to it ends.
    pub(crate) fn xdnd_withdraw(&mut self, namespace: NamespaceId, properties: &mut XPropertyTable) {
        let (Some(names), Some(proxy)) = (self.xdnd.atoms, self.xdnd.roots.remove(&namespace)) else {
            return;
        };
        self.xdnd.proxies.remove(&proxy);
        properties.remove_window(namespace, proxy);
        let root = crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        if properties.get(namespace, root, names.proxy).is_some_and(|record| names_window(record, crate::xdnd::raw(proxy))) {
            let _ = properties.remove(namespace, root, names.proxy);
        }
        let ended: Vec<u64> = self.xdnd.sessions.iter()
            .filter(|(_, session)| session.namespace == namespace).map(|(id, _)| *id).collect();
        for id in ended {
            let relays = self.xdnd_cancel(id, true, names);
            self.xdnd.outbox.extend(relays);
        }
    }

    /// Called where a window stops being viewable or is destroyed: a drag
    /// whose target, recipient or owner went loses eligibility now, not at
    /// the next sweep. What it owes either side is routed by the next step.
    pub(crate) fn xdnd_retire_ineligible(&mut self) {
        let Some(names) = self.xdnd.atoms else { return };
        let ended: Vec<u64> = self.xdnd.sessions.iter()
            .filter(|(_, session)| !self.xdnd_session_live(session, None)).map(|(id, _)| *id).collect();
        for id in ended {
            let relays = self.xdnd_cancel(id, true, names);
            self.xdnd.outbox.extend(relays);
        }
    }

    /// Orphan cleanup with no further activity: expiry, a lost owner, an
    /// input epoch, a target gone, a fence revision change; and roots whose
    /// namespace no longer owns XdndSelection.
    pub(crate) fn xdnd_sweep(&mut self, revision: u64, properties: &mut XPropertyTable)
        -> Vec<crate::xdnd::XdndRelay> {
        if let Some(names) = self.xdnd.atoms {
            let ended: Vec<u64> = self.xdnd.sessions.iter()
                .filter(|(_, session)| !self.xdnd_session_live(session, Some(revision)))
                .map(|(id, _)| *id).collect();
            for id in ended {
                let relays = self.xdnd_cancel(id, true, names);
                self.xdnd.outbox.extend(relays);
            }
            let inactive: Vec<NamespaceId> = self.xdnd.roots.keys().copied()
                .filter(|namespace| self.selection_owner(*namespace, names.selection).is_none()
                    || !self.xdnd_root_current(*namespace, properties)).collect();
            for namespace in inactive {
                self.xdnd_withdraw(namespace, properties);
            }
        }
        self.xdnd_flush(properties)
    }

    /// Drain what retirements owe: messages to route, proxy properties to drop.
    pub(crate) fn xdnd_flush(&mut self, properties: &mut XPropertyTable) -> Vec<crate::xdnd::XdndRelay> {
        for (namespace, proxy) in self.xdnd.stale.drain(..) {
            properties.remove_window(namespace, proxy);
        }
        std::mem::take(&mut self.xdnd.outbox)
    }

    pub(crate) fn xdnd_active(&self) -> bool {
        !self.xdnd.sessions.is_empty() || !self.xdnd.roots.is_empty()
            || !self.xdnd.outbox.is_empty() || !self.xdnd.stale.is_empty()
    }

    /// ConvertSelection of XdndSelection. The one client a drop was delivered
    /// to spends that drop's single permit, into a window of its own; anyone
    /// else keeps ordinary X semantics inside its namespace and never reaches
    /// another namespace's owner.
    pub(crate) fn apply_xdnd_selection_request(&mut self, packet: XAuthorityRequestPacket,
        client: u64, properties: &XPropertyTable) -> XAuthorityResponsePacket {
        let XAuthorityRequestKind::RequestSelection {
            requestor, selection, target, ref target_name, property, time, transfer,
        } = packet.kind else {
            return self.apply(packet);
        };
        let namespace = packet.namespace;
        let mut permits: Vec<u64> = self.xdnd.sessions.iter().filter(|(_, session)| {
            session.dropped.is_some() && session.converted.is_none()
                && session.target.is_some_and(|t| t.candidate.namespace == namespace && t.client == client)
                && self.xdnd_session_live(session, None)
        }).map(|(id, _)| *id).collect();
        // Two drops on one client, or a drop and a drag local to the target's
        // namespace, are told apart by the Drop's timestamp, which the target
        // repeats; never chosen between arbitrarily.
        let local = self.selection_owner(namespace, selection).is_some();
        if permits.len() > 1 || local {
            permits.retain(|id| self.xdnd.sessions[id].time == time);
        }
        let failure = ClipboardSelectionFailureRequest { transfer, requestor, selection, target, time };
        let refuse = |transaction| {
            let mut response = XAuthorityResponsePacket::accepted(transaction);
            response.selection_artifacts.push(XAuthoritySelectionArtifact::Failure(
                clipboard_selection_failure_notify(failure)));
            response
        };
        let id = match permits.as_slice() {
            [id] => *id,
            [] if local => return self.apply(packet),
            _ => return refuse(packet.transaction),
        };
        let session = &self.xdnd.sessions[&id];
        let target_state = session.target.expect("a permit has a target");
        // The recipient as it resolves now, not as it was at the drop.
        if self.xdnd_resolve(session.namespace, target_state.candidate.surface, properties)
            != Some(target_state.candidate) {
            return refuse(packet.transaction);
        }
        // The requestor must be the converting client's own window, the
        // client whose recipient took the drop.
        let range = !u64::from(crate::X_SETUP_DEFAULT_RESOURCE_ID_MASK);
        if self.resources.lookup(namespace, requestor, XResourceKind::Window).is_err()
            || requestor.local.raw() & range != target_state.candidate.recipient.local.raw() & range
            || property == X_ATOM_NONE
            || !session.types.iter().any(|name| name == target_name)
            || self.pending_clipboard.len() >= 64 {
            return refuse(packet.transaction);
        }
        let request = sophia_portal::ClipboardTransferRequest {
            transfer, source_namespace: session.namespace, target_namespace: namespace,
            target: sophia_portal::ClipboardTarget::Mime(target_name.clone()),
            byte_size: 0, generation: session.generation,
        };
        let portal = sophia_protocol::PortalTransfer {
            transfer, source_namespace: session.namespace, target_namespace: namespace,
            kind: sophia_protocol::PortalTransferKind::DragAndDrop,
            mime_type: Some(target_name.clone()), byte_size: 0,
            decision: sophia_protocol::PortalDecision::Pending, generation: session.generation,
        };
        let offer = crate::clipboard::ClipboardMimeOffer {
            client, generation: session.generation,
            revision: session.dropped.expect("a permit was dropped"), types: session.types.clone(),
        };
        self.pending_clipboard.insert(transfer, PendingClipboardSelection {
            namespace,
            portal_request: crate::ClipboardSelectionPortalRequest { request, failure, property },
            byte_order: XByteOrder::LittleEndian, external_source: false, delivering: false,
            client: Some(client), offer: Some(offer),
            drag: Some(crate::xdnd::XdndExecution { session: id, candidate: target_state.candidate,
                client, surface: target_state.candidate.surface, point: target_state.point }),
        });
        self.xdnd.sessions.get_mut(&id).expect("found above").converted = Some(transfer);
        let mut response = XAuthorityResponsePacket::accepted(packet.transaction);
        response.portal_commands.push(XAuthorityPortalCommand::PromptClipboardTransfer(portal));
        response
    }

    /// A drag transfer may proceed only while the drop that spent its permit
    /// is live, unexpired, undelivered, and still aimed at the same target
    /// and recipient client under the same owner generation and input epoch.
    ///
    /// With the property table, the target is resolved again, so any
    /// XdndProxy or XdndAware change since the drop, even by the target's own
    /// client, ends it.
    pub(crate) fn xdnd_transfer_current(&self, drag: &crate::xdnd::XdndExecution,
        transfer: sophia_protocol::PortalTransferId, properties: Option<&XPropertyTable>) -> bool {
        self.xdnd.sessions.get(&drag.session).is_some_and(|session| {
            session.dropped.is_some() && session.converted == Some(transfer) && !session.delivered
                && session.target.is_some_and(|t| t.candidate == drag.candidate && t.client == drag.client)
                && self.xdnd_session_live(session, None)
                && properties.is_none_or(|properties| {
                    self.xdnd_resolve(session.namespace, drag.candidate.surface, properties) == Some(drag.candidate)
                })
        })
    }

    pub(crate) fn xdnd_transfer(&self, transfer: sophia_protocol::PortalTransferId) -> bool {
        self.pending_clipboard.get(&transfer).is_some_and(|pending| pending.drag.is_some())
    }

    /// A drop's conversion whose pending entry or drop has gone is over.
    pub(crate) fn xdnd_collection_live(&self, transfer: sophia_protocol::PortalTransferId) -> bool {
        self.pending_clipboard.get(&transfer).and_then(|pending| pending.drag)
            .is_some_and(|drag| self.xdnd_transfer_current(&drag, transfer, None))
    }

    fn xdnd_note_delivered(&mut self, drag: &crate::xdnd::XdndExecution) {
        if let Some(session) = self.xdnd.sessions.get_mut(&drag.session) {
            session.delivered = true;
        }
    }

    /// The presented target a pending drag transfer must still be at, if the
    /// drop it belongs to is still current.
    pub(crate) fn xdnd_execution(&self, transfer: sophia_protocol::PortalTransferId,
        properties: &XPropertyTable) -> Option<Result<crate::xdnd::XdndExecution, ()>> {
        let drag = self.pending_clipboard.get(&transfer)?.drag?;
        Some(if self.xdnd_transfer_current(&drag, transfer, Some(properties)) { Ok(drag) } else { Err(()) })
    }
}

fn names_window(record: &crate::XPropertyRecord, window: u32) -> bool {
    record.property_type == crate::X_ATOM_WINDOW && record.bytes.len() == 4 && {
        let bytes: [u8; 4] = record.bytes[..4].try_into().expect("four bytes");
        u32::from_le_bytes(bytes) == window || u32::from_be_bytes(bytes) == window
    }
}
