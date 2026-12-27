/// How often the frontend's INCR sweep rechecks live deliveries.
#[cfg(unix)]
const CLIPBOARD_RECIPIENT_INCR_SWEEP: std::time::Duration = std::time::Duration::from_millis(100);

#[cfg(unix)]
impl XServerFrontendClipboardExecutor {
    /// Whether `client`, of `namespace`, still owns `window`'s resource range.
    fn owns_recipient_window(&self, namespace: NamespaceId, window: crate::XResourceId, client: u64) -> bool {
        self.state
            .client_for_resource(namespace, window)
            .ok()
            .flatten()
            .is_some_and(|owner| owner.raw() == client)
    }

    /// The recipient `client` deleted its delivery property. Writes the next
    /// chunk and returns its PropertyNotify, or retires the delivery when the
    /// deleting client, window owner or lease no longer admit it. No guard is
    /// held while the lease checks the fence, source and policy; the write
    /// takes the runtime and property guards inside that check.
    pub(crate) fn advance_recipient_incr(
        &self,
        key: crate::runtime::ClipboardRecipientKey,
        client: u64,
    ) -> Result<Option<XClientEvent>, X11SetupSocketError> {
        let lock = || {
            self.state
                .runtime
                .lock()
                .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))
        };
        let Some(delivery) = lock()?.clipboard_recipient_delivery(key) else {
            return Ok(None);
        };
        let admitted = delivery.client == client && self.owns_recipient_window(key.0, key.1, client);
        let written = admitted
            .then(|| {
                delivery.lease.with_access(|| {
                    let Ok(mut runtime) = self.state.runtime.lock() else {
                        return false;
                    };
                    let Ok(mut properties) = self.state.properties.lock() else {
                        return false;
                    };
                    runtime.write_clipboard_recipient_chunk(key, delivery.transfer, &mut properties)
                })
            })
            .flatten();
        match written {
            Some(true) => Ok(Some(XClientEvent::PropertyNotify {
                sequence: 0,
                window: key.1,
                atom: key.2,
                time: x11_server_time_msec(),
                new_value: true,
            })),
            Some(false) => Ok(None),
            None => {
                lock()?.expire_clipboard_recipient_incr(key, delivery.transfer);
                Ok(None)
            }
        }
    }

    /// Starts this frontend's one INCR sweep. Called under the runtime lock
    /// only when no sweep runs, before a header is written; the sweep stops
    /// itself under that lock once no delivery is left, so at most one runs
    /// and none outlives the last delivery's lease by more than a tick.
    pub(crate) fn start_recipient_incr_sweep(&self) -> bool {
        let executor = self.clone();
        std::thread::Builder::new()
            .name("x-clipboard-incr".into())
            .spawn(move || loop {
                std::thread::sleep(CLIPBOARD_RECIPIENT_INCR_SWEEP);
                let Some(deliveries) = executor
                    .state
                    .runtime
                    .lock()
                    .ok()
                    .and_then(|mut runtime| runtime.clipboard_recipient_sweep())
                else {
                    return;
                };
                for delivery in deliveries {
                    let live = executor.owns_recipient_window(delivery.key.0, delivery.key.1, delivery.client)
                        && delivery.lease.with_access(|| ()).is_some();
                    if !live && let Ok(mut runtime) = executor.state.runtime.lock() {
                        runtime.expire_clipboard_recipient_incr(delivery.key, delivery.transfer);
                    }
                }
            })
            .is_ok()
    }
}
