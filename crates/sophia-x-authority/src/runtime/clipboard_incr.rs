/// These text targets need no earlier MIME offer.
const CLIPBOARD_INCR_TEXT_TARGETS: [&str; 3] =
    ["UTF8_STRING", "text/plain", "text/plain;charset=utf-8"];

/// A conversion the source is sending in ICCCM INCR chunks. It lives only
/// as long as its proxy, under the transfer's existing deadline.
#[derive(Debug)]
pub(crate) struct ClipboardIncr {
    received: Vec<u8>,
    lower_bound: usize,
}

/// What the authority did with one source reply on its proxy requestor.
#[derive(Debug)]
pub(crate) enum ClipboardSourceStep {
    /// The conversion ended; its result goes to the collector.
    Done(ClipboardSourcePayload),
    /// The property was deleted; the source may send its next chunk.
    Continue,
}

impl XAuthorityRuntime {
    pub(crate) fn is_clipboard_incr(&self, window: crate::XResourceId) -> bool {
        self.clipboard_incr.contains_key(&window)
    }

    /// Text and offered MIME data can arrive in chunks. TARGETS must be whole.
    pub(crate) fn receive_clipboard_source_reply(
        &mut self,
        requestor: crate::XResourceId,
        property: crate::XAtom,
        atoms: &XAtomTable,
        byte_order: XByteOrder,
        properties: &mut XPropertyTable,
    ) -> Result<ClipboardSourceStep, ClipboardSelectionExecutionError> {
        let proxy = *self
            .clipboard_proxies
            .get(&requestor)
            .ok_or(ClipboardSelectionExecutionError::UnknownTransfer)?;
        let record = (property != X_ATOM_NONE && property == proxy.property)
            .then(|| properties.get(proxy.namespace, requestor, property))
            .flatten();
        if atoms.name(proxy.target) == Some("TARGETS")
            && let Some(record) = record
            && record.property_type == X_ATOM_ATOM
        {
            let result = if record.format != 32 {
                Err(ClipboardSelectionExecutionError::Property)
            } else if !self.clipboard_proxy_owner_current(&proxy) {
                Err(ClipboardSelectionExecutionError::StaleOwnerGeneration)
            } else {
                source_targets(atoms, byte_order, &record.bytes)
            };
            return Ok(self.end_clipboard_source(proxy, properties, result));
        }
        let header = record
            .filter(|record| atoms.name(record.property_type) == Some("INCR"))
            .map(|record| (record.format, record.bytes.clone()));
        let Some((format, bytes)) = header else {
            if atoms.name(proxy.target) == Some("TARGETS") {
                return Ok(self.end_clipboard_source(proxy, properties,
                    Err(ClipboardSelectionExecutionError::UnsupportedTarget)));
            }
            return self
                .capture_clipboard_source_payload(requestor, property, properties)
                .map(ClipboardSourceStep::Done);
        };
        let lower_bound = match <[u8; 4]>::try_from(bytes.as_slice()) {
            Ok(word) if format == 32 => usize::try_from(match byte_order {
                XByteOrder::LittleEndian => u32::from_le_bytes(word),
                XByteOrder::BigEndian => u32::from_be_bytes(word),
            })
            .unwrap_or(usize::MAX),
            _ => return Ok(self.end_clipboard_source(proxy, properties,
                Err(ClipboardSelectionExecutionError::Property))),
        };
        let refusal = if !atoms
            .name(proxy.target)
            .is_some_and(|name| CLIPBOARD_INCR_TEXT_TARGETS.contains(&name)
                || self.pending_clipboard.get(&proxy.transfer).is_some_and(|p|
                    p.offer.is_some() && p.portal_request.failure.target == proxy.target))
        {
            Some(ClipboardSelectionExecutionError::UnsupportedTarget)
        } else if lower_bound > proxy.limit {
            Some(ClipboardSelectionExecutionError::PayloadTooLarge)
        } else if !self.clipboard_proxy_owner_current(&proxy) {
            Some(ClipboardSelectionExecutionError::StaleOwnerGeneration)
        } else {
            None
        };
        if let Some(error) = refusal {
            return Ok(self.end_clipboard_source(proxy, properties, Err(error)));
        }
        properties.remove_window(proxy.namespace, requestor);
        self.clipboard_incr.insert(
            requestor,
            ClipboardIncr { received: Vec::new(), lower_bound },
        );
        Ok(ClipboardSourceStep::Continue)
    }

    /// Takes one chunk the source wrote to an INCR proxy's property. Returns
    /// None for any other property change.
    pub(crate) fn receive_clipboard_incr_chunk(
        &mut self,
        requestor: crate::XResourceId,
        property: crate::XAtom,
        properties: &mut XPropertyTable,
    ) -> Option<ClipboardSourceStep> {
        let proxy = *self.clipboard_proxies.get(&requestor)?;
        if property != proxy.property || !self.clipboard_incr.contains_key(&requestor) {
            return None;
        }
        let owner_current = self.clipboard_proxy_owner_current(&proxy);
        // Move the chunk out rather than copy it.
        let record = properties.remove(proxy.namespace, requestor, property).ok().flatten();
        properties.remove_window(proxy.namespace, requestor);
        let incr = self.clipboard_incr.get_mut(&requestor)?;
        let outcome = match record {
            _ if !owner_current => Err(ClipboardSelectionExecutionError::StaleOwnerGeneration),
            None => Err(ClipboardSelectionExecutionError::MissingProperty),
            Some(record) if record.format != 8 || record.property_type != proxy.target => {
                Err(ClipboardSelectionExecutionError::UnsupportedTarget)
            }
            Some(record) if incr.received.len() + record.bytes.len() > proxy.limit => {
                Err(ClipboardSelectionExecutionError::PayloadTooLarge)
            }
            Some(record) if record.bytes.is_empty() && incr.received.len() < incr.lower_bound => {
                Err(ClipboardSelectionExecutionError::Property)
            }
            Some(record) if record.bytes.is_empty() => Ok(Some(std::mem::take(&mut incr.received))),
            Some(record) => {
                // Grow geometrically, but never past this conversion's limit.
                let needed = incr.received.len() + record.bytes.len();
                if needed > incr.received.capacity() {
                    let target = needed.max(incr.received.capacity() * 2).min(proxy.limit);
                    incr.received.reserve_exact(target - incr.received.len());
                }
                incr.received.extend_from_slice(&record.bytes);
                Ok(None)
            }
        };
        Some(match outcome {
            Ok(None) => ClipboardSourceStep::Continue,
            Ok(Some(bytes)) => self.end_clipboard_source(proxy, properties, Ok(bytes)),
            Err(error) => self.end_clipboard_source(proxy, properties, Err(error)),
        })
    }

    /// Ends a conversion whose bound source client wrote more than the cap
    /// in one request; the dispatcher refused the write with BadAlloc.
    pub(crate) fn refuse_clipboard_source_write(
        &mut self,
        requestor: crate::XResourceId,
        client: u64,
        properties: &mut XPropertyTable,
    ) -> Option<ClipboardSourceStep> {
        let proxy = *self.clipboard_proxies.get(&requestor)?;
        (proxy.client == Some(client)).then(|| {
            self.end_clipboard_source(
                proxy,
                properties,
                Err(ClipboardSelectionExecutionError::PayloadTooLarge),
            )
        })
    }

    fn clipboard_proxy_owner_current(&self, proxy: &ClipboardSelectionProxy) -> bool {
        self.selections
            .owner(proxy.selection, Some(proxy.namespace))
            .is_some_and(|record| {
                record.owner == Some(proxy.owner) && record.generation == proxy.generation
            })
    }

    fn end_clipboard_source(
        &mut self,
        proxy: ClipboardSelectionProxy,
        properties: &mut XPropertyTable,
        bytes: Result<Vec<u8>, ClipboardSelectionExecutionError>,
    ) -> ClipboardSourceStep {
        self.clipboard_incr.remove(&proxy.requestor);
        self.clipboard_proxies.remove(&proxy.requestor);
        properties.remove_window(proxy.namespace, proxy.requestor);
        ClipboardSourceStep::Done(ClipboardSourcePayload { transfer: proxy.transfer, bytes })
    }
}
