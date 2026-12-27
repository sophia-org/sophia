/// What each client selected on each window, and in which namespace.
#[cfg(unix)]
type XCoreEventSubscriptions =
    Arc<Mutex<BTreeMap<(AuthorityClientId, XResourceId), (NamespaceId, u32)>>>;

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    /// Proxy retirement also removes the connection-local mask. Clearing
    /// only the routing index would retain one mask per completed transfer.
    fn remove_clipboard_event_window(&self, window: XResourceId) -> Result<(), XServerFrontendRouteError> {
        self.remove_core_event_window(window)?;
        let selections = self.clients.lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .values().filter_map(|client| client.connection_state.get()
                .map(|state| state.selections.clone())).collect::<Vec<_>>();
        for selection in selections {
            selection.lock().map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?.remove(window);
        }
        Ok(())
    }
    /// Every namespace has the root under one XID, so a selection carries the
    /// namespace of its client and is found only by asking for it (t468).
    fn select_core_events(
        &self,
        namespace: NamespaceId,
        client: AuthorityClientId,
        window: XResourceId,
        mask: u32,
    ) -> Result<(), XServerFrontendRouteError> {
        let mut subscriptions = self
            .core_event_subscriptions
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let key = (client, window);
        if mask == 0 {
            subscriptions.remove(&key);
        } else {
            subscriptions.insert(key, (namespace, mask));
        }
        Ok(())
    }

    /// The core event mask a client selected on a window, 0 for none.
    fn core_event_mask(
        &self,
        client: AuthorityClientId,
        window: XResourceId,
    ) -> Result<u32, XServerFrontendRouteError> {
        Ok(self
            .core_event_subscriptions
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&(client, window))
            .map_or(0, |(_, mask)| *mask))
    }

    /// `setter` has already written its own table and released it.
    fn set_core_do_not_propagate(
        &self,
        namespace: NamespaceId,
        setter: AuthorityClientId,
        window: XResourceId,
        mask: u32,
    ) -> Result<(), XServerFrontendRouteError> {
        {
            let mut masks = self
                .core_do_not_propagate
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            if mask == 0 {
                masks.remove(&(namespace, window));
            } else {
                masks.insert((namespace, window), mask);
            }
        }
        let others = self.clients.lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .iter().filter(|(client, _)| **client != setter)
            .filter_map(|(_, client)| client.connection_state.get()
                .filter(|state| state.namespace == namespace)
                .map(|state| state.selections.clone())).collect::<Vec<_>>();
        for selections in others {
            selections.lock().map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .observe_do_not_propagate(window, mask);
        }
        Ok(())
    }

    /// Whether the window's do-not-propagate mask names any of `mask`.
    fn core_do_not_propagate(
        &self,
        namespace: NamespaceId,
        window: XResourceId,
        mask: u32,
    ) -> Result<bool, XServerFrontendRouteError> {
        Ok(self
            .core_do_not_propagate
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&(namespace, window))
            .is_some_and(|stopped| stopped & mask != 0))
    }

    fn remove_core_event_window(
        &self,
        window: XResourceId,
    ) -> Result<(), XServerFrontendRouteError> {
        self.core_do_not_propagate
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .retain(|(_, candidate), _| *candidate != window);
        self.core_event_subscriptions
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .retain(|(_, candidate), _| *candidate != window);
        Ok(())
    }

    fn property_change_subscribers(
        &self,
        namespace: NamespaceId,
        window: XResourceId,
    ) -> Result<Vec<AuthorityClientId>, XServerFrontendRouteError> {
        const PROPERTY_CHANGE_MASK: u32 = 1 << 22;
        self.core_event_subscribers(namespace, window, PROPERTY_CHANGE_MASK)
    }

    /// The keys down in the client's namespace, as QueryKeymap reports them:
    /// what a KeymapNotify to it carries.
    fn pressed_keys_of_client(
        &self,
        client: AuthorityClientId,
    ) -> Result<[u8; 32], XServerFrontendRouteError> {
        // A client not registered into a namespace has no keyboard here:
        // nothing is down.
        let Some(namespace) = self
            .clients
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&client)
            .and_then(|senders| senders.namespace)
        else {
            return Ok([0; 32]);
        };
        Ok(self
            .input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .pressed_keys(namespace))
    }

    /// The clients of the namespace the event happened in that selected any
    /// of the mask on the window.
    fn core_event_subscribers(
        &self,
        namespace: NamespaceId,
        window: XResourceId,
        required_mask: u32,
    ) -> Result<Vec<AuthorityClientId>, XServerFrontendRouteError> {
        Ok(self
            .core_event_subscriptions
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .iter()
            .filter_map(|((client, candidate), (selected_in, mask))| {
                (*selected_in == namespace && *candidate == window && *mask & required_mask != 0)
                    .then_some(*client)
            })
            .collect())
    }
}
