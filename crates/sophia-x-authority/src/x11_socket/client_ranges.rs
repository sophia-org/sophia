// The resource id ranges clients get: given out, taken back and given out
// again, and the ids XC-MISC answers from a client's own range (t428).

/// Where every range is. One is given out again only when none is unused,
/// the one free longest first, so old ids have the most time to go out of use.
#[cfg(unix)]
#[derive(Debug)]
struct XClientRanges {
    next_unused: u16,
    /// The bases of ranges whose clients have left, in the order they left.
    free: VecDeque<u32>,
    /// The highest generation any surface in a range reached. Session never
    /// shows a retired `SurfaceId` again, so the next client starts above it.
    surface_generations: BTreeMap<u32, u32>,
}

#[cfg(unix)]
impl Default for XClientRanges {
    fn default() -> Self {
        Self { next_unused: 1, free: VecDeque::new(), surface_generations: BTreeMap::new() }
    }
}

#[cfg(unix)]
impl XClientRanges {
    /// A range, and whether an earlier client had it.
    fn take(&mut self) -> Option<(crate::XWireClientResourceRange, bool)> {
        let (base, used_before) = if self.next_unused <= X11_MAX_CLIENT_RESOURCE_RANGES {
            self.next_unused += 1;
            (u32::from(self.next_unused - 1) * X11_CLIENT_RESOURCE_RANGE_SIZE, false)
        } else {
            (self.free.pop_front()?, true)
        };
        Some((crate::XWireClientResourceRange { base, mask: X_SETUP_DEFAULT_RESOURCE_ID_MASK }, used_before))
    }

    fn give_back(&mut self, range: crate::XWireClientResourceRange) {
        // Out of generations: a new window here could not be told from an old.
        if self.surface_generations.get(&range.base) != Some(&u32::MAX) {
            self.free.push_back(range.base);
        }
    }
}

/// A range given to a connection still setting up. Dropped before the client
/// is registered it goes back: nothing was made in it.
#[cfg(unix)]
struct XClientRangeInSetup {
    clients: Arc<Mutex<X11CoreClientLeaseState>>,
    range: Option<crate::XWireClientResourceRange>,
}

#[cfg(unix)]
impl XClientRangeInSetup {
    fn registered(mut self) {
        self.range = None;
    }
}

#[cfg(unix)]
impl Drop for XClientRangeInSetup {
    fn drop(&mut self) {
        if let Some(range) = self.range
            && let Ok(mut clients) = self.clients.lock()
        {
            clients.ranges.give_back(range);
        }
    }
}

#[cfg(unix)]
impl X11CoreSocketServerState {
    fn range_in_setup(&self, range: crate::XWireClientResourceRange) -> XClientRangeInSetup {
        XClientRangeInSetup { clients: self.clients.clone(), range: Some(range) }
    }

    /// The generations a connection's surfaces continue from.
    fn surface_generations(
        &self,
        range: crate::XWireClientResourceRange,
    ) -> Result<X11SurfaceGenerationLedger, X11SetupSocketError> {
        let clients = self.clients.lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        let highest = clients.ranges.surface_generations.get(&range.base).copied().unwrap_or(0);
        Ok(X11SurfaceGenerationLedger { admitted: BTreeMap::new(), before: highest, highest })
    }

    /// Kept before the range can be freed, by this departure or a KillClient.
    fn keep_surface_generations(
        &self,
        range: crate::XWireClientResourceRange,
        surfaces: &X11SurfaceGenerationLedger,
    ) -> Result<(), X11SetupSocketError> {
        self.clients.lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .ranges.surface_generations.insert(range.base, surfaces.highest);
        Ok(())
    }

    /// The range's client has left and nothing it made there remains.
    fn free_client_range(&self, range: crate::XWireClientResourceRange) -> Result<(), X11SetupSocketError> {
        self.clients.lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .ranges.give_back(range);
        Ok(())
    }

    /// Before a range is given out again: what the clients still here had
    /// asked of the old windows in it goes. Done now rather than when the old
    /// client left, so no event it still owed them lost its reader.
    fn forget_client_range(
        &self,
        routing: Option<&XServerFrontendRouteRegistry>,
        range: crate::XWireClientResourceRange,
    ) -> Result<(), X11SetupSocketError> {
        for saved in self.clients.lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .save_sets.values_mut()
        {
            saved.retain(|window| !range.names(*window));
        }
        self.runtime.lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .forget_client_range(range);
        routing.map_or(Ok(()), |routing| routing.forget_client_range(range))
            .map_err(|error| X11SetupSocketError::new(format!("failed to clear a reused X11 client range: {error}")))
    }
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    fn forget_client_range(&self, range: crate::XWireClientResourceRange) -> Result<(), XServerFrontendRouteError> {
        let poison = || XServerFrontendRouteError::RegistryPoisoned;
        self.window_parents.lock().map_err(|_| poison())?.retain(|(_, window), _| !range.names(*window));
        self.core_event_subscriptions.lock().map_err(|_| poison())?.retain(|(_, window), _| !range.names(*window));
        self.core_do_not_propagate.lock().map_err(|_| poison())?.retain(|(_, window), _| !range.names(*window));
        self.randr_subscriptions.lock().map_err(|_| poison())?.retain(|_, (window, _)| !range.names(*window));
        self.xfixes_selection_subscriptions.lock().map_err(|_| poison())?.retain(|(_, window, _), _| !range.names(*window));
        self.xfixes_cursor_subscriptions.lock().map_err(|_| poison())?.retain(|(_, window), _| !range.names(*window));
        self.present_subscriptions.lock().map_err(|_| poison())?.retain(|_, subscription| !range.names(subscription.window));
        self.pending_msc_notifies.lock().map_err(|_| poison())?.retain(|(_, window, _, _)| !range.names(*window));
        let connections = self.clients.lock().map_err(|_| poison())?
            .values()
            .filter_map(|client| client.connection_state.get().map(|state| state.selections.clone()))
            .collect::<Vec<_>>();
        for selections in connections {
            selections.lock().map_err(|_| poison())?.forget_client_range(range);
        }
        Ok(())
    }

    /// The ids the client gave its Present event selections.
    fn present_event_ids(&self, client: AuthorityClientId) -> Result<Vec<u32>, XServerFrontendRouteError> {
        Ok(self.present_subscriptions.lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .keys()
            .filter(|(owner, _)| *owner == client)
            .filter_map(|(_, id)| u32::try_from(id.local.raw()).ok())
            .collect())
    }
}

/// Fills in an XC-MISC reply with ids of the client's own range that name
/// nothing now, as the reference server does.
#[cfg(unix)]
fn answer_x11_unused_ids(
    outputs: &mut [crate::XClientOutput],
    requested: u32,
    range: crate::XWireClientResourceRange,
    in_use: &BTreeSet<u32>,
) {
    for output in outputs {
        match output {
            crate::XClientOutput::Reply(crate::XClientReply::XCMiscGetXIDRange { start_id, count, .. }) => {
                (*start_id, *count) = longest_unused_x11_ids(range, in_use);
            }
            crate::XClientOutput::Reply(crate::XClientReply::XCMiscGetXIDList { ids, .. }) => {
                // Bounded before it is honoured: the request carries a CARD32,
                // and the reply is a list this process has to hold.
                *ids = (range.base..=range.base | range.mask)
                    .filter(|id| !in_use.contains(id))
                    .take(requested.min(crate::X_XC_MISC_MAX_XID_LIST) as usize)
                    .collect();
            }
            _ => {}
        }
    }
}

/// The longest run of unused ids, as its first id and its length. A full
/// range is (0, 1): what the reference server sends and xcb reads as "none".
#[cfg(unix)]
fn longest_unused_x11_ids(range: crate::XWireClientResourceRange, in_use: &BTreeSet<u32>) -> (u32, u32) {
    let end = (range.base | range.mask) + 1;
    let mut longest = (0, 0);
    let mut start = range.base;
    for id in in_use.iter().copied().chain([end]) {
        if id - start > longest.1 {
            longest = (start, id - start);
        }
        start = id + 1;
    }
    if longest.1 == 0 { (0, 1) } else { longest }
}
