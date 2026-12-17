// XFIXES SelectCursorInput: who is told when the shown cursor changes.
//
// x0vncserver selects this and reads the new image with GetCursorImage when
// told (t353). Kept beside the selection subscriptions, whose retirement
// paths also retire these: a window or client that ends takes both with it.

/// Watchers of the shown cursor, keyed by client and the window it named.
/// The value is the namespace the subscription belongs to: a cursor shown
/// over one namespace's window is not reported to another namespace.
#[cfg(unix)]
type XFixesCursorSubscriptions = Arc<Mutex<BTreeMap<(AuthorityClientId, XResourceId), NamespaceId>>>;

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    fn select_xfixes_cursor_input(
        &self,
        client: AuthorityClientId,
        namespace: NamespaceId,
        window: XResourceId,
        mask: u32,
    ) -> Result<(), XServerFrontendRouteError> {
        let mut subscriptions = self
            .xfixes_cursor_subscriptions
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        // DisplayCursor is the only bit; a mask of zero stops watching.
        if mask == 0 {
            subscriptions.remove(&(client, window));
        } else {
            subscriptions.insert((client, window), namespace);
        }
        Ok(())
    }

    /// Send CursorNotify to `namespace`'s watchers for the cursor now shown.
    fn notify_xfixes_cursor_watchers(
        &self,
        namespace: NamespaceId,
        serial: u32,
        name: u32,
    ) -> Result<(), XServerFrontendRouteError> {
        let watchers: Vec<_> = self
            .xfixes_cursor_subscriptions
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .iter()
            .filter(|(_, owner)| **owner == namespace)
            .map(|(key, _)| *key)
            .collect();
        let time = x11_server_time_msec();
        for (client, window) in watchers {
            let event = crate::XClientEvent::XfixesCursorNotify {
                sequence: 0,
                window,
                serial,
                time,
                name,
            };
            match self.route_protocol_to_watcher(client, event) {
                Ok(()) => {}
                // Ended by the identity that stalled, as selection watchers are.
                Err(XServerFrontendWatcherRefusal::Stalled(stalled)) => {
                    self.disconnect_saturated_recipient(stalled)?;
                }
                Err(XServerFrontendWatcherRefusal::Route(error)) => {
                    if !x11_recipient_is_gone(&error) {
                        return Err(error);
                    }
                }
            }
        }
        Ok(())
    }
}
