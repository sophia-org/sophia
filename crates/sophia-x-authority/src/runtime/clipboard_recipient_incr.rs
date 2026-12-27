/// The size above which an X recipient receives clipboard text through ICCCM
/// INCR: the largest ChangeProperty payload a client could itself send, as
/// real owners decide. Every revision 1 payload stays one property; only the
/// opted-in larger profile reaches INCR outside tests.
pub const X_CLIPBOARD_INCR_THRESHOLD_BYTES: usize =
    crate::X_SETUP_DEFAULT_MAX_REQUEST_UNITS as usize * 4 - 24;
const _: () = assert!(crate::MAX_CLIPBOARD_TEXT_HANDOFF_BYTES < X_CLIPBOARD_INCR_THRESHOLD_BYTES);

const CLIPBOARD_RECIPIENT_INCR_CHUNK: usize = 16 * 1024;
const MAX_CLIPBOARD_RECIPIENT_INCR: usize = 16;
/// Retained recipient copies per frontend, checked before any header.
const MAX_CLIPBOARD_RECIPIENT_INCR_BYTES: usize = 4 << 20;

/// An admitted install's lease, the requesting client when it still owns
/// the requestor window, and the sweep starter.
pub(crate) type ClipboardRecipientAdmission<'a> = (
    &'a sophia_portal::coordinator::PortalAccessLease,
    Option<u64>,
    &'a mut dyn FnMut() -> bool,
    &'a sophia_portal::files::PortalFileExecution,
);

/// The recipient property one delivery writes: namespace, window, property.
pub(crate) type ClipboardRecipientKey = (NamespaceId, crate::XResourceId, crate::XAtom);

/// What the sweep and a delete need from one delivery.
pub(crate) struct ClipboardRecipientDelivery {
    pub(crate) key: ClipboardRecipientKey,
    pub(crate) transfer: sophia_protocol::PortalTransferId,
    pub(crate) client: u64,
    pub(crate) lease: sophia_portal::coordinator::PortalAccessLease,
}

/// Clipboard data an X recipient is reading in INCR chunks. Only the client
/// that requested the conversion may advance it, and each chunk is written
/// under the transfer's access lease.
pub(crate) struct ClipboardRecipientIncr {
    transfer: sophia_protocol::PortalTransferId,
    client: u64,
    target: crate::XAtom,
    bytes: Vec<u8>,
    offset: usize,
    lease: sophia_portal::coordinator::PortalAccessLease,
}

impl std::fmt::Debug for ClipboardRecipientIncr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipboardRecipientIncr")
            .field("transfer", &self.transfer)
            .field("client", &self.client)
            .field("offset", &self.offset)
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

impl XAuthorityRuntime {
    pub(crate) fn set_clipboard_incr_threshold(&mut self, bytes: usize) {
        self.clipboard_incr_threshold = bytes;
    }

    /// The requestor window and requesting client of a pending conversion.
    pub(crate) fn pending_clipboard_recipient(
        &self,
        transfer: sophia_protocol::PortalTransferId,
    ) -> Option<(NamespaceId, crate::XResourceId, Option<u64>)> {
        self.pending_clipboard
            .get(&transfer)
            .map(|pending| (pending.namespace, pending.portal_request.failure.requestor, pending.client))
    }

    /// Ends a delivery and releases its retained conversion without any
    /// notice: the recipient already holds the header.
    pub(crate) fn drop_clipboard_recipient_incr(&mut self, key: ClipboardRecipientKey) -> bool {
        let Some(incr) = self.clipboard_recipient_incr.remove(&key) else {
            return false;
        };
        self.pending_clipboard.remove(&incr.transfer);
        true
    }

    /// Ends a delivery only if it is still the one the caller examined.
    pub(crate) fn expire_clipboard_recipient_incr(
        &mut self,
        key: ClipboardRecipientKey,
        transfer: sophia_protocol::PortalTransferId,
    ) {
        if self.clipboard_recipient_incr.get(&key).is_some_and(|incr| incr.transfer == transfer) {
            self.drop_clipboard_recipient_incr(key);
        }
    }

    /// A destroyed window, including every window of a departing client,
    /// ends its deliveries.
    fn retire_clipboard_recipient_window(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) {
        self.clipboard_offers.retain(|(n, w, _), _| (*n, *w) != (namespace, window));
        // A later window with the same XID cannot inherit a queued conversion.
        self.pending_clipboard.retain(|_, pending| {
            pending.namespace != namespace || pending.portal_request.failure.requestor != window
        });
        let keys = self
            .clipboard_recipient_incr
            .keys()
            .filter(|(owner, candidate, _)| *owner == namespace && *candidate == window)
            .copied()
            .collect::<Vec<_>>();
        for key in keys {
            self.drop_clipboard_recipient_incr(key);
        }
    }

    pub(crate) fn clipboard_recipient_delivery(
        &self,
        key: ClipboardRecipientKey,
    ) -> Option<ClipboardRecipientDelivery> {
        self.clipboard_recipient_incr.get(&key).map(|incr| ClipboardRecipientDelivery {
            key,
            transfer: incr.transfer,
            client: incr.client,
            lease: incr.lease.clone(),
        })
    }

    /// Every live delivery for the sweep. When none is left the sweep is
    /// marked stopped here, under the same lock an install starts it under.
    pub(crate) fn clipboard_recipient_sweep(&mut self) -> Option<Vec<ClipboardRecipientDelivery>> {
        if self.clipboard_recipient_incr.is_empty() {
            self.clipboard_incr_sweeping = false;
            return None;
        }
        Some(
            self.clipboard_recipient_incr
                .keys()
                .filter_map(|key| self.clipboard_recipient_delivery(*key))
                .collect(),
        )
    }

    /// Admits an INCR header for an install: the requesting client is known,
    /// a delivery slot is free and the sweep runs. Starting the sweep happens
    /// before any header exists, so a failure leaves nothing to clean.
    fn admit_clipboard_recipient_incr(
        &mut self,
        start_sweep: &mut dyn FnMut() -> bool,
        len: usize,
    ) -> Result<(), ClipboardSelectionExecutionError> {
        let retained: usize =
            self.clipboard_recipient_incr.values().map(|incr| incr.bytes.len()).sum();
        if self.clipboard_recipient_incr.len() >= MAX_CLIPBOARD_RECIPIENT_INCR
            || retained + len > MAX_CLIPBOARD_RECIPIENT_INCR_BYTES
        {
            return Err(ClipboardSelectionExecutionError::ExecutorFailure);
        }
        if !self.clipboard_incr_sweeping {
            if !start_sweep() {
                return Err(ClipboardSelectionExecutionError::ExecutorFailure);
            }
            self.clipboard_incr_sweeping = true;
        }
        Ok(())
    }

    /// Writes the next chunk after the recipient's delete, under the caller's
    /// lease check. The empty chunk after the last one ends the delivery.
    /// Returns true when a property was written and its PropertyNotify is owed.
    pub(crate) fn write_clipboard_recipient_chunk(
        &mut self,
        key: ClipboardRecipientKey,
        transfer: sophia_protocol::PortalTransferId,
        properties: &mut XPropertyTable,
    ) -> bool {
        let (namespace, window, property) = key;
        let Some(incr) = self
            .clipboard_recipient_incr
            .get_mut(&key)
            .filter(|incr| incr.transfer == transfer)
        else {
            return false;
        };
        // A property that exists again was not deleted by the recipient.
        if properties.get(namespace, window, property).is_some() {
            return false;
        }
        let end = (incr.offset + CLIPBOARD_RECIPIENT_INCR_CHUNK).min(incr.bytes.len());
        let chunk = incr.bytes[incr.offset..end].to_vec();
        let last = chunk.is_empty();
        let written = properties
            .apply_change(
                namespace,
                XPropertyChange {
                    mode: XPropertyMode::Replace,
                    window,
                    property,
                    property_type: incr.target,
                    format: 8,
                    bytes: chunk,
                },
            )
            .is_ok();
        incr.offset = end;
        if last || !written {
            self.drop_clipboard_recipient_incr(key);
        }
        written
    }
}
