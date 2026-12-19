impl XAuthorityRuntime {
     pub(crate) fn register_portal_selection(&mut self, selection: crate::XAtom,
         offer: crate::XPortalSelectionOffer) {
         self.external_clipboard_offers.insert(selection, offer);
     }

     fn prepare_external_clipboard_request(&self, target_namespace: NamespaceId,
         request: crate::XSelectionRequest, transfer: sophia_protocol::PortalTransferId,
         offer: crate::XPortalSelectionOffer) -> Result<ClipboardSelectionDispatch, crate::ClipboardSelectionRequestError> {
         if offer.source_namespace == target_namespace {
             return Err(crate::ClipboardSelectionRequestError::SameNamespace);
         }
         let portal_request = crate::ClipboardSelectionPortalRequest {
             request: sophia_portal::ClipboardTransferRequest {transfer,
                 source_namespace: offer.source_namespace, target_namespace,
                 target: sophia_portal::ClipboardTarget::Atom(request.target_name),
                 byte_size: 0, generation: offer.generation},
             failure: ClipboardSelectionFailureRequest {transfer, requestor: request.requestor,
                 selection: request.selection, target: request.target, time: request.time},
             property: request.property,
         };
         let command = sophia_portal::PortalCommand::PromptClipboardTransfer(
             sophia_portal::ClipboardPortal::prepare_import(&portal_request.request)
                 .map_err(crate::ClipboardSelectionRequestError::Portal)?);
         Ok(ClipboardSelectionDispatch::CrossNamespace {portal_request, command})
     }
     pub(crate) fn clipboard_selection_generation(&self, namespace: NamespaceId, selection: crate::XAtom) -> Option<u64> {
         self.selections.owner(selection, Some(namespace))
             .filter(|record| record.owner.is_some()).map(|record| record.generation)
     }
     /// Resolve a retained conversion to the current owner of its exact X
     /// selection. PRIMARY and CLIPBOARD may have different generations in
     /// the same namespace; a requester cannot choose either by naming a
     /// namespace or supplying a newer generation.
     pub fn clipboard_source_generation(
         &self,
         request: &sophia_protocol::PortalRequest,
     ) -> Option<u64> {
         let transfer = &request.transfer;
         let pending = self.pending_clipboard.get(&transfer.transfer)?;
         let retained = &pending.portal_request.request;
         if transfer.kind != pending_kind(pending)
             || transfer.source_namespace != retained.source_namespace
             || transfer.target_namespace != retained.target_namespace
             || transfer.generation != retained.generation
             || transfer.byte_size != retained.byte_size
             || transfer.mime_type.as_deref() != Some(retained.target.as_str())
         {
             return None;
         }
         self.pending_source_generation(pending)
     }

     fn pending_source_generation(&self, pending: &PendingClipboardSelection) -> Option<u64> {
         let retained = &pending.portal_request.request;
         let selection = pending.portal_request.failure.selection;
         // A newer owner in another namespace also supersedes the offer. A
         // drop is bound to its own source namespace's owner instead: drags
         // in other namespaces, or local to the target's, leave it alone.
         if pending.drag.is_none()
             && (pending.offer.is_some() || retained.target.as_str() == "TARGETS")
             && self.selections.current_owner_for_selection(selection)?.generation != retained.generation
         {
             return None;
         }
         self.clipboard_selection_generation(retained.source_namespace, selection)
     }

     /// Returns the core X11 selection owner visible inside one admitted
     /// namespace. Classic shared-X clients use the same namespace; confined
     /// clients cannot discover an owner from another namespace.
     pub fn selection_owner(
         &self,
         namespace: NamespaceId,
         selection: crate::XAtom,
     ) -> Option<crate::XResourceId> {
         self.selections
             .owner(selection, Some(namespace))
             .and_then(|record| record.owner)
     }

     /// A refresh or typed choice spends this client's previous offer.
     pub(crate) fn set_pending_clipboard_requestor(
         &mut self,
         transfer: sophia_protocol::PortalTransferId,
         byte_order: XByteOrder,
         client: u64,
     ) {
         if let Some(pending) = self.pending_clipboard.get_mut(&transfer) {
             pending.byte_order = byte_order;
             pending.client = Some(client);
             let failure = pending.portal_request.failure;
             let key = (pending.namespace, failure.requestor, failure.selection);
             if (pending.offer.is_some() || pending.portal_request.request.target.as_str() == "TARGETS")
                 && self.clipboard_offers.get(&key).is_some_and(|offer| offer.client == client)
             {
                 self.clipboard_offers.remove(&key);
             }
         }
     }
 
     pub fn begin_clipboard_source_request(
         &mut self,
         grant: &sophia_protocol::PortalGrant,
     ) -> Result<ClipboardSelectionProxy, ClipboardSelectionExecutionError> {
         self.begin_clipboard_source_request_within(grant, crate::MAX_CLIPBOARD_TEXT_HANDOFF_BYTES, None)
     }

     /// `limit` is the owner-selected ceiling for this one conversion. With
     /// the property table, a drop's recipient is resolved again before its
     /// source is asked.
     pub(crate) fn begin_clipboard_source_request_within(
         &mut self,
         grant: &sophia_protocol::PortalGrant,
         limit: usize,
         properties: Option<&XPropertyTable>,
     ) -> Result<ClipboardSelectionProxy, ClipboardSelectionExecutionError> {
         let pending = self
             .pending_clipboard
             .get(&grant.transfer)
             .ok_or(ClipboardSelectionExecutionError::UnknownTransfer)?;
         if grant.state != sophia_protocol::PortalGrantState::Active
             || grant.kind != pending_kind(pending)
             || grant.source_generation != pending.portal_request.request.generation
             || grant.source_namespace != pending.portal_request.request.source_namespace
             || grant.target_namespace != pending.portal_request.request.target_namespace
         {
             return Err(ClipboardSelectionExecutionError::StaleOwnerGeneration);
         }
         // A drop's source is asked only while that drop is still current.
         if pending.drag.is_some_and(|drag| !self.xdnd_transfer_current(&drag, grant.transfer, properties)) {
             return Err(ClipboardSelectionExecutionError::StaleOwnerGeneration);
         }
         let failure = pending.portal_request.failure;
         self.begin_clipboard_source_selection(grant, failure.selection, failure.target, failure.time, limit)
     }

     pub(crate) fn begin_clipboard_source_selection(
         &mut self,
         grant: &sophia_protocol::PortalGrant,
         selection: crate::XAtom,
         target: crate::XAtom,
         time: crate::XTimestamp,
         limit: usize,
     ) -> Result<ClipboardSelectionProxy, ClipboardSelectionExecutionError> {
         // A drag grant reaches only the pending drop it was made for.
         if !matches!(grant.kind, sophia_protocol::PortalTransferKind::Clipboard
                 | sophia_protocol::PortalTransferKind::DragAndDrop)
             || grant.state != sophia_protocol::PortalGrantState::Active {
             return Err(ClipboardSelectionExecutionError::Denied);
         }
         let owner_record = self
             .selections
             .owner(
                 selection,
                 Some(grant.source_namespace),
             )
             .filter(|record| record.owner.is_some())
             .ok_or(ClipboardSelectionExecutionError::StaleOwnerGeneration)?;
         if owner_record.generation != grant.source_generation {
             return Err(ClipboardSelectionExecutionError::StaleOwnerGeneration);
         }
         let owner = owner_record
             .owner
             .ok_or(ClipboardSelectionExecutionError::StaleOwnerGeneration)?;
         let raw = crate::clipboard::CLIPBOARD_PROXY_XIDS.start
             .checked_add(self.next_clipboard_proxy)
             .filter(|raw| crate::clipboard::CLIPBOARD_PROXY_XIDS.contains(raw))
             .ok_or(ClipboardSelectionExecutionError::ExecutorFailure)?;
         self.next_clipboard_proxy = self.next_clipboard_proxy.saturating_add(1);
         let proxy = ClipboardSelectionProxy {
             client: None,
             transfer: grant.transfer,
             namespace: grant.source_namespace,
             owner,
             generation: grant.source_generation,
             requestor: crate::XResourceId::new(u64::from(raw), 1),
             selection,
             target,
             property: target,
             time,
             limit,
         };
         self.clipboard_proxies.insert(proxy.requestor, proxy);
         Ok(proxy)
     }
 
     pub fn is_clipboard_proxy(&self, namespace: NamespaceId, window: crate::XResourceId) -> bool {
         self.clipboard_proxies
             .get(&window)
             .is_some_and(|proxy| proxy.namespace == namespace)
     }

     pub(crate) fn clipboard_proxy(&self, window: crate::XResourceId) -> Option<&ClipboardSelectionProxy> {
         self.clipboard_proxies.get(&window)
     }

     pub(crate) fn bind_clipboard_proxy_client(&mut self, window: crate::XResourceId, client: u64) {
         if let Some(proxy) = self.clipboard_proxies.get_mut(&window) {
             proxy.client = Some(client);
         }
     }
 
     pub fn capture_clipboard_source_payload(
         &mut self,
         requestor: crate::XResourceId,
         property: crate::XAtom,
         properties: &mut XPropertyTable,
     ) -> Result<ClipboardSourcePayload, ClipboardSelectionExecutionError> {
         let proxy = self
             .clipboard_proxies
             .remove(&requestor)
             .ok_or(ClipboardSelectionExecutionError::UnknownTransfer)?;
         self.clipboard_incr.remove(&requestor);
         // Move the reply out; a whole-object property may be the full limit.
         let record = (property != X_ATOM_NONE && property == proxy.property)
             .then(|| properties.remove(proxy.namespace, proxy.requestor, property).ok().flatten());
         properties.remove_window(proxy.namespace, proxy.requestor);
         let bytes = match record {
             None => Err(ClipboardSelectionExecutionError::ExecutorFailure),
             Some(None) => Err(ClipboardSelectionExecutionError::MissingProperty),
             Some(Some(record)) if record.format != 8 || record.property_type != proxy.target => {
                 Err(ClipboardSelectionExecutionError::UnsupportedTarget)
             }
             Some(Some(record)) if record.bytes.len() > proxy.limit => {
                 Err(ClipboardSelectionExecutionError::PayloadTooLarge)
             }
             Some(Some(record)) => Ok(record.bytes),
         };
         Ok(ClipboardSourcePayload { transfer: proxy.transfer, bytes })
     }
 
     pub fn discard_clipboard_proxies(
         &mut self,
         transfer: sophia_protocol::PortalTransferId,
     ) -> Vec<(NamespaceId, crate::XResourceId)> {
         let removed = self
             .clipboard_proxies
             .values()
             .filter(|proxy| proxy.transfer == transfer)
             .map(|proxy| (proxy.namespace, proxy.requestor))
             .collect::<Vec<_>>();
         self.clipboard_proxies
             .retain(|_, proxy| proxy.transfer != transfer);
         for (_, requestor) in &removed {
             self.clipboard_incr.remove(requestor);
         }
         removed
     }
 
     /// Completes one broker-approved clipboard transfer. X11 request context
     /// stays in the authority; the executor supplies only a correlated,
     /// bounded payload.
     pub fn execute_clipboard_payload(
         &mut self,
         transfer: sophia_protocol::PortalTransferId,
         grant: &sophia_protocol::PortalGrant,
         payload: &[u8],
         atoms: &mut XAtomTable,
         properties: &mut XPropertyTable,
     ) -> Result<ClipboardSelectionExecutionOutcome, ClipboardSelectionExecutionError> {
         self.execute_clipboard_payload_inner(transfer, grant, payload, atoms, properties, None)
     }

     /// Offers, MIME choices and INCR require continued requestor ownership.
     /// `start_sweep` runs before an INCR header is written.
     pub(crate) fn execute_admitted_clipboard_payload(&mut self,
         work: &sophia_portal::files::PortalFileExecution,
         lease: &sophia_portal::coordinator::PortalAccessLease,
         recipient: Option<u64>,
         start_sweep: &mut dyn FnMut() -> bool,
         atoms: &mut XAtomTable, properties: &mut XPropertyTable,
     ) -> Result<ClipboardSelectionExecutionOutcome, ClipboardSelectionExecutionError> {
         if lease.grant() != &work.grant {
             return Err(ClipboardSelectionExecutionError::Denied);
         }
         self.execute_clipboard_payload_inner(work.grant.transfer, &work.grant,
             &work.payload, atoms, properties, Some((lease, recipient, start_sweep, work)))
     }

     fn execute_clipboard_payload_inner(&mut self,
         transfer: sophia_protocol::PortalTransferId, grant: &sophia_protocol::PortalGrant,
         payload: &[u8], atoms: &mut XAtomTable, properties: &mut XPropertyTable,
         admission: Option<ClipboardRecipientAdmission<'_>>,
     ) -> Result<ClipboardSelectionExecutionOutcome, ClipboardSelectionExecutionError> {
         let admitted = admission.is_some();
         // A delivering INCR transfer installs once; its chunks follow deletes.
         if self.pending_clipboard.get(&transfer).is_some_and(|pending| pending.delivering) {
             return Err(ClipboardSelectionExecutionError::UnknownTransfer);
         }
         let pending = self
             .pending_clipboard
             .remove(&transfer)
             .ok_or(ClipboardSelectionExecutionError::UnknownTransfer)?;
         let failure = pending.portal_request.failure;
         let fail = |error| ClipboardSelectionExecutionOutcome::Failed {
             error,
             notify: ClipboardSelectionNotify {
                 time: failure.time,
                 requestor: failure.requestor,
                 selection: failure.selection,
                 target: failure.target,
                 property: X_ATOM_NONE,
             },
         };
         if grant.kind != pending_kind(&pending) {
             return Ok(fail(ClipboardSelectionExecutionError::Denied));
         }
         if grant.transfer != transfer
             || grant.state != sophia_protocol::PortalGrantState::Active
             || grant.source_generation != pending.portal_request.request.generation
             || grant.source_namespace != pending.portal_request.request.source_namespace
             || grant.target_namespace != pending.portal_request.request.target_namespace
         {
             return Ok(fail(ClipboardSelectionExecutionError::StaleOwnerGeneration));
         }
         if pending.external_source {
             if !admitted || !self.external_clipboard_offers.get(&failure.selection).is_some_and(|offer|
                 offer.source_namespace == grant.source_namespace && offer.generation == grant.source_generation) {
                 return Ok(fail(ClipboardSelectionExecutionError::StaleOwnerGeneration));
             }
         } else if self.pending_source_generation(&pending) != Some(grant.source_generation) {
             return Ok(fail(ClipboardSelectionExecutionError::StaleOwnerGeneration));
         }
         if pending.portal_request.property == X_ATOM_NONE {
             return Ok(fail(ClipboardSelectionExecutionError::MissingProperty));
         }
         // Only an admitted install, which can deliver INCR, takes the
         // owner-selected profile; the legacy executor stays one property.
         let limit = admission.as_ref().map_or(crate::MAX_CLIPBOARD_TEXT_HANDOFF_BYTES, |(lease, ..)| {
             usize::try_from(lease.clipboard_payload_limit()).unwrap_or(usize::MAX)
         });
         if payload.len() > limit {
             return Ok(fail(ClipboardSelectionExecutionError::PayloadTooLarge));
         }
         let selection_name = atoms.name(failure.selection);
         // Revalidated under the runtime immediately before the effect.
         let selection_allowed = if let Some(drag) = pending.drag {
             selection_name == Some("XdndSelection")
                 && self.xdnd_transfer_current(&drag, transfer, Some(properties))
         } else {
             selection_name == Some("PRIMARY") || selection_name == Some("CLIPBOARD")
         };
         if !selection_allowed {
             return Ok(fail(ClipboardSelectionExecutionError::UnsupportedTarget));
         }
         let target_name = pending.portal_request.request.target.as_str();
         if let Some(offer) = &pending.offer
             && !admission.as_ref().is_some_and(|(_, recipient, _, work)| {
                 *recipient == Some(offer.client)
                     && pending.client == *recipient
                     && work.authority_revision == offer.revision
                     && work.offered_types.as_deref() == Some(offer.types.as_ref())
                     && work.request.transfer.mime_type.as_deref() == Some(target_name)
                     && offer.types.iter().any(|ty| ty == target_name)
             })
         {
             return Ok(fail(ClipboardSelectionExecutionError::Denied));
         }
         let key = (pending.namespace, failure.requestor, pending.portal_request.property);
         // Any new reply on this property ends an older delivery to it.
         self.drop_clipboard_recipient_incr(key);
         let mut incr = None;
         let mut next_offer = None;
         let (property_type, format, bytes) = match target_name {
             "TARGETS" => {
                 let targets = if pending.external_source || !admitted {
                     vec!["TARGETS", "UTF8_STRING", "text/plain;charset=utf-8"]
                 } else {
                     let Some((_, Some(client), _, work)) = admission.as_ref() else {
                         return Ok(fail(ClipboardSelectionExecutionError::Denied));
                     };
                     let Some(targets) = clipboard_targets(payload) else {
                         return Ok(fail(ClipboardSelectionExecutionError::Property));
                     };
                     let types: Arc<[String]> = targets.iter().filter(|t| t.contains('/'))
                         .map(|t| (*t).to_owned()).collect();
                     if !types.is_empty() {
                         self.clipboard_offers.retain(|_, offer| offer.revision == work.authority_revision);
                         if self.clipboard_offers.len() >= MAX_CLIPBOARD_OFFERS {
                             return Ok(fail(ClipboardSelectionExecutionError::ExecutorFailure));
                         }
                         next_offer = Some(crate::clipboard::ClipboardMimeOffer {
                             client: *client,
                             generation: grant.source_generation,
                             revision: work.authority_revision,
                             types,
                         });
                     }
                     targets
                 };
                 let mut bytes = Vec::with_capacity(targets.len() * 4);
                 for name in targets {
                     let atom = atoms
                         .intern(name, false)
                         .map_err(|_| ClipboardSelectionExecutionError::Property)?
                         .expect("intern without only-if-exists returns an atom");
                     match pending.byte_order {
                         XByteOrder::LittleEndian => bytes.extend_from_slice(&atom.to_le_bytes()),
                         XByteOrder::BigEndian => bytes.extend_from_slice(&atom.to_be_bytes()),
                     }
                 }
                 (X_ATOM_ATOM, 32, bytes)
             }
             name if pending.offer.is_some() || CLIPBOARD_INCR_TEXT_TARGETS.contains(&name) => {
                 if (name == "UTF8_STRING" && core::str::from_utf8(payload).is_err())
                     || sophia_portal::handlers::validate_mime_bytes(name, payload).is_err() {
                     return Ok(fail(ClipboardSelectionExecutionError::InvalidUtf8));
                 }
                 // A drop is one property: Finished success follows its write.
                 match admission.filter(|_| pending.drag.is_none() && payload.len() > self.clipboard_incr_threshold) {
                     None => (failure.target, 8, payload.to_vec()),
                     Some((lease, recipient, start_sweep, _)) => {
                         // Never one oversized property on a window its requester lost.
                         let Some(client) = recipient else {
                             return Ok(fail(ClipboardSelectionExecutionError::ExecutorFailure));
                         };
                         if let Err(error) = self.admit_clipboard_recipient_incr(start_sweep, payload.len()) {
                             return Ok(fail(error));
                         }
                         let incr_atom = atoms
                             .intern("INCR", false)
                             .map_err(|_| ClipboardSelectionExecutionError::Property)?
                             .expect("intern without only-if-exists returns an atom");
                         let size = u32::try_from(payload.len())
                             .map_err(|_| ClipboardSelectionExecutionError::PayloadTooLarge)?;
                         let header = match pending.byte_order {
                             XByteOrder::LittleEndian => size.to_le_bytes(),
                             XByteOrder::BigEndian => size.to_be_bytes(),
                         };
                         incr = Some(ClipboardRecipientIncr {
                             transfer,
                             client,
                             target: failure.target,
                             bytes: payload.to_vec(),
                             offset: 0,
                             lease: lease.clone(),
                         });
                         (incr_atom, 32, header.to_vec())
                     }
                 }
             }
             _ => return Ok(fail(ClipboardSelectionExecutionError::UnsupportedTarget)),
         };
         if properties
             .apply_change(
                 pending.namespace,
                 XPropertyChange {
                     mode: XPropertyMode::Replace,
                     window: failure.requestor,
                     property: pending.portal_request.property,
                     property_type,
                     format,
                     bytes: bytes.clone(),
                 },
             )
             .is_err()
         {
             return Ok(fail(ClipboardSelectionExecutionError::Property));
         }
         let property = pending.portal_request.property;
         if let Some(drag) = &pending.drag {
             self.xdnd_note_delivered(drag);
         }
         if let Some(offer) = next_offer {
             self.clipboard_offers.insert((pending.namespace, failure.requestor, failure.selection), offer);
         }
         if let Some(incr) = incr {
             self.clipboard_recipient_incr.insert(key, incr);
             self.pending_clipboard.insert(transfer, PendingClipboardSelection { delivering: true, ..pending });
         }
         Ok(ClipboardSelectionExecutionOutcome::Handoff(
             ClipboardSelectionHandoff {
                 transfer,
                 property: ClipboardTextProperty {
                     requestor: failure.requestor,
                     property,
                     target: failure.target,
                     bytes,
                 },
                 notify: ClipboardSelectionNotify {
                     time: failure.time,
                     requestor: failure.requestor,
                     selection: failure.selection,
                     target: failure.target,
                     property,
                 },
             },
         ))
     }
 
     pub fn fail_clipboard_transfer(
         &mut self,
         transfer: sophia_protocol::PortalTransferId,
         error: ClipboardSelectionExecutionError,
     ) -> Result<ClipboardSelectionExecutionOutcome, ClipboardSelectionExecutionError> {
         // The requestor already holds an INCR header; a late failure notice
         // would contradict it. The delivery ends through its own cleanup.
         if self.pending_clipboard.get(&transfer).is_some_and(|pending| pending.delivering) {
             return Err(ClipboardSelectionExecutionError::UnknownTransfer);
         }
         let pending = self
             .pending_clipboard
             .remove(&transfer)
             .ok_or(ClipboardSelectionExecutionError::UnknownTransfer)?;
         let request = pending.portal_request.failure;
         Ok(ClipboardSelectionExecutionOutcome::Failed {
             error,
             notify: ClipboardSelectionNotify {
                 time: request.time,
                 requestor: request.requestor,
                 selection: request.selection,
                 target: request.target,
                 property: X_ATOM_NONE,
             },
         })
     }
}

fn pending_kind(pending: &PendingClipboardSelection) -> sophia_protocol::PortalTransferKind {
    if pending.drag.is_some() {
        sophia_protocol::PortalTransferKind::DragAndDrop
    } else {
        sophia_protocol::PortalTransferKind::Clipboard
    }
}
