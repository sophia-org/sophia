// Cross-namespace Xdnd (t361): the runtime half of the drag messages. Every
// method here runs under the runtime lock and takes no fence, policy or hit
// test; the socket half asks those with the lock released and hands back an
// `XdndGate`. Root advertisement, conversion and delivery binding are in
// xdnd_transfer.rs.
impl XAuthorityRuntime {
    pub(crate) fn enable_xdnd(&mut self) {
        self.xdnd.enabled = true;
    }

    pub(crate) fn xdnd_proxy_namespace(&self, window: crate::XResourceId) -> Option<NamespaceId> {
        self.xdnd.proxies.get(&window).map(|proxy| proxy.namespace)
    }

    fn xdnd_atoms(&mut self, atoms: &mut XAtomTable) -> Option<crate::xdnd::XdndAtoms> {
        if self.xdnd.atoms.is_none() {
            self.xdnd.atoms = crate::xdnd::XdndAtoms::intern(atoms);
        }
        self.xdnd.atoms
    }

    /// The target window and its recipient still exist, viewable, where they
    /// were resolved: a departed client's ID reused later inherits nothing.
    fn xdnd_target_alive(&self, target: &crate::xdnd::XdndTarget) -> bool {
        let candidate = target.candidate;
        self.windows.get(candidate.window).is_some_and(|record| {
            record.namespace == candidate.namespace
                && record.surface == candidate.surface
                && record.map_state == crate::XMapState::Viewable
        }) && self
            .resources
            .lookup(candidate.namespace, candidate.recipient, XResourceKind::Window)
            .is_ok()
    }

    fn xdnd_owner_generation(&self, namespace: NamespaceId, window: crate::XResourceId) -> Option<u64> {
        let selection = self.xdnd.atoms?.selection;
        self.selections
            .owner(selection, Some(namespace))
            .filter(|record| record.owner == Some(window))
            .map(|record| record.generation)
    }

    /// A drag lives only before its deadline, while its owner generation, the
    /// X input security epoch, its target and, when given, the portal fence
    /// revision are the ones it began under.
    fn xdnd_session_live(&self, session: &crate::xdnd::XdndSession, revision: Option<u64>) -> bool {
        std::time::Instant::now() < session.deadline
            && self.xdnd_owner_generation(session.namespace, session.window) == Some(session.generation)
            && revision.is_none_or(|revision| revision == session.revision)
            && self.input_authority_mut().security_epoch() == session.input_epoch
            && session.target.is_none_or(|target| self.xdnd_target_alive(&target))
    }

    /// One Xdnd message a client sent to Pt or Ps. Returns what to relay, or
    /// the gate a Position or Drop must pass with the runtime released.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn xdnd_receive(&mut self, inbound: crate::xdnd::XdndInbound, owns_source: bool,
        revision: u64, atoms: &mut XAtomTable, properties: &mut XPropertyTable,
        now: std::time::Instant, idle: std::time::Duration) -> crate::xdnd::XdndStep {
        use crate::xdnd::{XdndGate, XdndStep};
        let done = XdndStep::Done(Vec::new());
        let Some(names) = self.xdnd_atoms(atoms) else { return done };
        let Some(record) = self.xdnd.proxies.get(&inbound.proxy).copied() else { return done };
        let data = inbound.data;
        if let Some(id) = record.session {
            if self.xdnd.sessions.get(&id).is_some_and(|s| !self.xdnd_session_live(s, Some(revision))) {
                return XdndStep::Done(self.xdnd_cancel(id, true, names));
            }
            return XdndStep::Done(self.xdnd_from_target(id, inbound, names));
        }
        // Pt speaks only while its root names it: a withdrawn, refused or
        // taken-over Pt relays nothing.
        if !self.xdnd_root_current(inbound.namespace, properties)
            || self.xdnd.roots.get(&inbound.namespace) != Some(&inbound.proxy) {
            return done;
        }
        if inbound.message_type == names.enter {
            return XdndStep::Done(self.xdnd_enter(inbound, owns_source, revision, names, atoms,
                properties, now, idle));
        }
        // Only the client whose window owns XdndSelection reaches its drag.
        let Some((&id, session)) = self.xdnd.sessions.iter().find(|(_, session)| {
            session.namespace == inbound.namespace && session.client == inbound.client
                && crate::xdnd::raw(session.window) == data[0]
        }) else { return done };
        let generation = session.generation;
        if !self.xdnd_session_live(session, Some(revision)) {
            return XdndStep::Done(self.xdnd_cancel(id, true, names));
        }
        let session = self.xdnd.sessions.get_mut(&id).expect("found above");
        if inbound.message_type == names.position {
            // One Position at a time: the next waits for this one's Status.
            if session.dropped.is_some() || session.target.is_some_and(|t| t.awaiting) {
                return done;
            }
            session.deadline = now + idle;
            session.addressed = inbound.window;
            session.time = data[3];
            if data[4] != names.copy {
                // Move, link and ask are refused: no target keeps the drag.
                let mut relays = self.xdnd_retarget(id, None, names, properties);
                relays.push(self.xdnd_status_to_source(id, false, names));
                return XdndStep::Done(relays);
            }
            let point = ((data[2] >> 16) as u16 as i16, data[2] as u16 as i16);
            return XdndStep::Gate(XdndGate { session: id, epoch: session.epoch,
                namespace: session.namespace, generation, point, drop: false });
        }
        if inbound.message_type == names.drop {
            let Some(target) = session.target
                .filter(|t| t.accepted && !t.awaiting && session.dropped.is_none()) else {
                return XdndStep::Done(self.xdnd_cancel(id, true, names));
            };
            session.deadline = now + idle;
            session.time = data[2];
            return XdndStep::Gate(XdndGate { session: id, epoch: session.epoch,
                namespace: session.namespace, generation, point: target.point, drop: true });
        }
        if inbound.message_type == names.leave {
            return XdndStep::Done(self.xdnd_cancel(id, false, names));
        }
        done
    }

    #[allow(clippy::too_many_arguments)]
    fn xdnd_enter(&mut self, inbound: crate::xdnd::XdndInbound, owns_source: bool, revision: u64,
        names: crate::xdnd::XdndAtoms, atoms: &XAtomTable, properties: &mut XPropertyTable,
        now: std::time::Instant, idle: std::time::Duration) -> Vec<crate::xdnd::XdndRelay> {
        let data = inbound.data;
        let window = crate::XResourceId::new(u64::from(data[0]), 1);
        let version = data[1] >> 24;
        let Some(generation) = self.xdnd_owner_generation(inbound.namespace, window) else {
            return Vec::new();
        };
        // The drag must start from a held physical press this client's
        // surface took, inside the grab that press began.
        if !owns_source || !crate::xdnd::XdndState::accepts_version(version)
            || self.input_authority_mut().gesture_client(inbound.namespace) != Some(inbound.client) {
            tracing::debug!("sophia_xdnd status=refused stage=enter content=redacted");
            return Vec::new();
        }
        let listed: Vec<crate::XAtom> = if data[1] & 1 != 0 {
            properties.get(inbound.namespace, window, names.type_list)
                .filter(|record| record.format == 32 && record.property_type == X_ATOM_ATOM)
                // One excess item proves overflow without copying an entire property.
                .map(|record| record.bytes.as_chunks::<4>().0.iter().take(crate::xdnd::MAX_LISTED_TYPES + 1)
                    .map(|word| inbound.byte_order.u32(word)).collect())
                .unwrap_or_default()
        } else {
            data[2..5].to_vec()
        };
        let mut types = Vec::new();
        let mut type_atoms = Vec::new();
        for &atom in listed.iter().take(crate::xdnd::MAX_LISTED_TYPES) {
            if let Some(name) = atoms.name(atom)
                && crate::xdnd::offered_type(name) && !types.iter().any(|t: &String| t == name) {
                types.push(name.to_owned());
                type_atoms.push(atom);
                if types.len() > sophia_portal::MAX_DRAG_AND_DROP_TYPES {
                    break;
                }
            }
        }
        // An offer is carried whole or not at all: a target never sees a
        // shortened list it would take for the source's.
        let oversized = listed.len() > crate::xdnd::MAX_LISTED_TYPES
            || types.len() > sophia_portal::MAX_DRAG_AND_DROP_TYPES;
        if oversized {
            tracing::debug!("sophia_xdnd status=refused stage=enter reason=offer_bound content=redacted");
            types.clear();
        }
        // A newer drag from the namespace replaces its older one, dropped or not.
        let mut relays = Vec::new();
        let older: Vec<u64> = self.xdnd.sessions.iter()
            .filter(|(_, session)| session.namespace == inbound.namespace).map(|(id, _)| *id).collect();
        for id in older {
            relays.extend(self.xdnd_cancel(id, false, names));
        }
        if types.is_empty() {
            return relays;
        }
        let input_epoch = self.input_authority_mut().security_epoch();
        let _ = self.xdnd.open(crate::xdnd::XdndSession {
            epoch: 0, namespace: inbound.namespace, client: inbound.client, window, generation,
            revision, input_epoch, addressed: inbound.window,
            version: version.min(crate::xdnd::XDND_VERSION), types: types.into(), type_atoms,
            time: 0, target: None, dropped: None, converted: None, delivered: false,
            deadline: now + idle,
        });
        relays
    }

    fn xdnd_from_target(&mut self, id: u64, inbound: crate::xdnd::XdndInbound,
        names: crate::xdnd::XdndAtoms) -> Vec<crate::xdnd::XdndRelay> {
        let data = inbound.data;
        let Some(session) = self.xdnd.sessions.get_mut(&id) else { return Vec::new() };
        // Only the client the current target's messages go to may answer,
        // and only about that target, through that drag's Ps.
        let Some(target) = session.target.as_mut().filter(|target| target.proxy == inbound.proxy
            && target.client == inbound.client
            && data[0] == crate::xdnd::raw(target.candidate.window)) else { return Vec::new() };
        if inbound.message_type == names.status {
            // One Status answers the one outstanding Position.
            if session.dropped.is_some() || !target.awaiting {
                return Vec::new();
            }
            target.awaiting = false;
            target.accepted = data[1] & 1 != 0 && data[4] == names.copy;
            let accepted = target.accepted;
            return vec![self.xdnd_status_to_source(id, accepted, names)];
        }
        if inbound.message_type == names.finished && session.dropped.is_some() {
            // Success is the target's word only once its bytes were delivered.
            let success = data[1] & 1 != 0 && data[2] == names.copy && session.delivered;
            let mut relays = vec![self.xdnd_finished_to_source(id, success, names)];
            relays.extend(self.xdnd_cancel(id, false, names));
            return relays;
        }
        Vec::new()
    }

    /// Resolve the hit test's surface to a target X may address: a viewable
    /// window of another namespace that is XdndAware, directly or through an
    /// XdndProxy in its own namespace that names itself.
    pub(crate) fn xdnd_resolve(&self, source: NamespaceId, surface: sophia_protocol::SurfaceId,
        properties: &XPropertyTable) -> Option<crate::xdnd::XdndCandidate> {
        // A client may reclaim its root between the drop and the next sweep.
        if !self.xdnd_root_current(source, properties) {
            return None;
        }
        let names = self.xdnd.atoms?;
        let record = self.windows.presentation_for_surface(surface)?;
        if record.namespace == source || record.map_state != crate::XMapState::Viewable {
            return None;
        }
        let namespace = record.namespace;
        let word = |window, property, property_type| properties.get(namespace, window, property)
            .filter(|p| p.format == 32 && p.property_type == property_type && p.bytes.len() >= 4)
            .map(|p| [p.bytes[0], p.bytes[1], p.bytes[2], p.bytes[3]]);
        let named = |bytes: [u8; 4]| [u32::from_le_bytes(bytes), u32::from_be_bytes(bytes)];
        let recipient = word(record.id, names.proxy, crate::X_ATOM_WINDOW)
            .map(|bytes| named(bytes).into_iter().map(|raw| crate::XResourceId::new(u64::from(raw), 1))
                .find(|proxy| self.resources.lookup(namespace, *proxy, XResourceKind::Window).is_ok()
                    && word(*proxy, names.proxy, crate::X_ATOM_WINDOW)
                        .is_some_and(|b| named(b).contains(&crate::xdnd::raw(*proxy)))))
            .unwrap_or(Some(record.id))?;
        let aware = word(recipient, names.aware, X_ATOM_ATOM)?;
        let (version, byte_order) = match (u32::from_le_bytes(aware), u32::from_be_bytes(aware)) {
            (le, _) if (1..=255).contains(&le) => (le, XByteOrder::LittleEndian),
            (_, be) if (1..=255).contains(&be) => (be, XByteOrder::BigEndian),
            _ => return None,
        };
        crate::xdnd::XdndState::accepts_version(version).then_some(crate::xdnd::XdndCandidate {
            namespace, window: record.id, recipient, surface,
            version: version.min(crate::xdnd::XDND_VERSION), byte_order,
        })
    }

    /// The second half of a Position or Drop, after the unlocked gate. A
    /// session that moved on since the gate was taken is left alone.
    pub(crate) fn xdnd_apply(&mut self, gate: crate::xdnd::XdndGate,
        admitted: Option<(crate::xdnd::XdndCandidate, u64)>, revision: u64,
        atoms: &mut XAtomTable, properties: &mut XPropertyTable) -> Vec<crate::xdnd::XdndRelay> {
        let Some(names) = self.xdnd_atoms(atoms) else { return Vec::new() };
        let Some(session) = self.xdnd.sessions.get(&gate.session).filter(|s| s.epoch == gate.epoch) else {
            return Vec::new();
        };
        // Revalidated here: a target unmapped or a proxy dropped since the
        // hit test is not addressed.
        let admitted = admitted.filter(|(candidate, _)| {
            self.xdnd_resolve(gate.namespace, candidate.surface, properties) == Some(*candidate)
        });
        if session.generation != gate.generation || !self.xdnd_session_live(session, Some(revision)) {
            return self.xdnd_cancel(gate.session, true, names);
        }
        if gate.drop {
            let target = session.target.filter(|target| target.accepted && !target.awaiting
                && admitted.is_some_and(|(c, client)| c == target.candidate && client == target.client));
            let Some(target) = target else {
                return self.xdnd_cancel(gate.session, true, names);
            };
            let time = session.time;
            let session = self.xdnd.sessions.get_mut(&gate.session).expect("checked above");
            session.dropped = Some(revision);
            session.epoch += 1;
            return vec![crate::xdnd::message(target.client, crate::xdnd::raw(target.candidate.window),
                names.drop, [crate::xdnd::raw(target.proxy), 0, time, 0, 0])];
        }
        let mut relays = self.xdnd_retarget(gate.session, admitted, names, properties);
        let session = self.xdnd.sessions.get_mut(&gate.session).expect("retarget keeps the drag");
        session.epoch += 1;
        match session.target.as_mut() {
            Some(target) => {
                target.point = gate.point;
                target.awaiting = true;
                target.accepted = false;
                let packed = (u32::from(gate.point.0 as u16) << 16) | u32::from(gate.point.1 as u16);
                relays.push(crate::xdnd::message(target.client, crate::xdnd::raw(target.candidate.window),
                    names.position, [crate::xdnd::raw(target.proxy), 0, packed, session.time, names.copy]));
            }
            None => relays.push(self.xdnd_status_to_source(gate.session, false, names)),
        }
        relays
    }

    /// Leave the old target and enter the new one when they differ.
    fn xdnd_retarget(&mut self, id: u64, next: Option<(crate::xdnd::XdndCandidate, u64)>,
        names: crate::xdnd::XdndAtoms, properties: &mut XPropertyTable) -> Vec<crate::xdnd::XdndRelay> {
        let Some(session) = self.xdnd.sessions.get(&id) else { return Vec::new() };
        let current = session.target;
        if current.zip(next).is_some_and(|(target, (candidate, client))|
            target.candidate == candidate && target.client == client) {
            return Vec::new();
        }
        let mut relays = Vec::new();
        if let Some(old) = current {
            relays.push(crate::xdnd::message(old.client, crate::xdnd::raw(old.candidate.window),
                names.leave, [crate::xdnd::raw(old.proxy), 0, 0, 0, 0]));
            self.xdnd.proxies.remove(&old.proxy);
            properties.remove_window(old.candidate.namespace, old.proxy);
        }
        let more = session.type_atoms.len() > 3;
        let list = session.type_atoms.clone();
        let mut target = next.and_then(|(candidate, client)| {
            let proxy = self.xdnd.allocate_proxy(candidate.namespace, Some(id))?;
            Some(crate::xdnd::XdndTarget { candidate, client, proxy, point: (0, 0),
                awaiting: false, accepted: false })
        });
        // The Ps a target is told of carries the whole list first; if the
        // property table cannot take it, this target is not entered.
        if let Some(entered) = target.filter(|_| more) {
            let bytes = list.iter()
                .flat_map(|atom| crate::xdnd::encode_u32(entered.candidate.byte_order, *atom)).collect();
            if properties.apply_change(entered.candidate.namespace, XPropertyChange {
                mode: XPropertyMode::Replace, window: entered.proxy, property: names.type_list,
                property_type: X_ATOM_ATOM, format: 32, bytes,
            }).is_err() {
                tracing::debug!("sophia_xdnd status=refused stage=enter_target reason=property content=redacted");
                self.xdnd.proxies.remove(&entered.proxy);
                target = None;
            }
        }
        let session = self.xdnd.sessions.get_mut(&id).expect("checked above");
        session.target = target;
        if let Some(target) = target {
            let first = |index: usize| session.type_atoms.get(index).copied().unwrap_or(0);
            let version = session.version.min(target.candidate.version);
            relays.push(crate::xdnd::message(target.client, crate::xdnd::raw(target.candidate.window),
                names.enter, [crate::xdnd::raw(target.proxy), (version << 24) | u32::from(more),
                    first(0), first(1), first(2)]));
        }
        relays
    }

    fn xdnd_status_to_source(&self, id: u64, accepted: bool, names: crate::xdnd::XdndAtoms) -> crate::xdnd::XdndRelay {
        let session = &self.xdnd.sessions[&id];
        // No rectangle and no target identity: accepted copy or nothing.
        crate::xdnd::message(session.client, crate::xdnd::raw(session.window), names.status,
            [session.addressed, u32::from(accepted) | 2, 0, 0, if accepted { names.copy } else { 0 }])
    }

    fn xdnd_finished_to_source(&self, id: u64, success: bool, names: crate::xdnd::XdndAtoms) -> crate::xdnd::XdndRelay {
        let session = &self.xdnd.sessions[&id];
        crate::xdnd::message(session.client, crate::xdnd::raw(session.window), names.finished,
            [session.addressed, u32::from(success), if success { names.copy } else { 0 }, 0, 0])
    }

    /// End a drag, and with it any conversion still bound to it: the target
    /// is left unless it already has the drop, and a source still waiting on
    /// the outcome is told it failed. A retired Ps stops existing at once;
    /// its properties go at the next flush.
    fn xdnd_cancel(&mut self, id: u64, notify_source: bool, names: crate::xdnd::XdndAtoms)
        -> Vec<crate::xdnd::XdndRelay> {
        let mut relays = Vec::new();
        if notify_source && self.xdnd.sessions.contains_key(&id) {
            relays.push(self.xdnd_finished_to_source(id, false, names));
        }
        let Some(session) = self.xdnd.sessions.remove(&id) else { return relays };
        if let Some(target) = session.target {
            if session.dropped.is_none() {
                relays.push(crate::xdnd::message(target.client, crate::xdnd::raw(target.candidate.window),
                    names.leave, [crate::xdnd::raw(target.proxy), 0, 0, 0, 0]));
            }
            self.xdnd.proxies.remove(&target.proxy);
            self.xdnd.stale.push((target.candidate.namespace, target.proxy));
        }
        relays
    }
}
