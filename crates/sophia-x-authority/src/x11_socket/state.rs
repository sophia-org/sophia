/// Authority-owned state shared by every client accepted by one X11 socket
/// listener. Client sequence numbers remain connection-local.
#[cfg(unix)]
#[derive(Clone)]
pub struct X11CoreSocketServerState {
    runtime: Arc<XRuntimeMutex>,
    present_service_demand: Arc<AtomicBool>,
    atoms: Arc<Mutex<XAtomTable>>,
    properties: Arc<Mutex<XPropertyTable>>,
    control_runtime_pending: Arc<AtomicUsize>,
    pixmap_progress: Arc<(Mutex<()>, Condvar)>,
    clients: Arc<Mutex<X11CoreClientLeaseState>>,
    next_transaction_id: Arc<AtomicU64>,
    render_device_provider: Arc<std::sync::OnceLock<Arc<dyn XServerFrontendRenderDeviceProvider>>>,
    pixmap_allocator: Option<Arc<dyn XServerFrontendPixmapAllocator>>,
    legacy_device_formats: Arc<std::sync::OnceLock<Vec<crate::AuthorityDmaBufImportFormat>>>,
    devices: Arc<Mutex<X11DeviceBundles>>,
    connection_device: Option<Option<Arc<crate::XServerFrontendDeviceBundle>>>,
    /// Whether any admitted payload can exceed the recipient INCR threshold.
    clipboard_incr_reachable: Arc<AtomicBool>,
    /// The ceiling both X clipboard adapters advertise to the portal owner.
    clipboard_payload_limit: Arc<AtomicUsize>,
    /// Cross-namespace Xdnd, present only with both a hit test and a portal.
    xdnd: Arc<std::sync::OnceLock<crate::xdnd::XdndPortal>>,
    private_present_request: bool,
}

#[cfg(unix)]
impl core::fmt::Debug for X11CoreSocketServerState {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("X11CoreSocketServerState")
            .field("runtime", &self.runtime)
            .field("atoms", &self.atoms)
            .field("properties", &self.properties)
            .field(
                "control_runtime_pending",
                &self.control_runtime_pending.load(Ordering::Relaxed),
            )
            .field("clients", &self.clients)
            .field(
                "next_transaction_id",
                &self.next_transaction_id.load(Ordering::Relaxed),
            )
            .field(
                "has_render_device_provider",
                &self.has_render_device_provider(),
            )
            .field("has_pixmap_allocator", &self.pixmap_allocator.is_some())
            .finish()
    }
}

/// The small part of socket state that must be serialized across connection
/// setup and teardown. Protocol dispatch itself uses the independent runtime,
/// atom, and property locks above.
#[cfg(unix)]
#[derive(Debug)]
struct X11CoreClientLeaseState {
    ranges: XClientRanges,
    next_client_id: u64,
    client_leases: BTreeMap<AuthorityClientId, (NamespaceId, XServerFrontendClientLease)>,
    /// Windows a client asked to have saved when it departs (ChangeSaveSet):
    /// reparented to the nearest surviving ancestor and re-mapped if they were
    /// mapped, rather than destroyed with the client's own subtree.
    save_sets: BTreeMap<AuthorityClientId, BTreeSet<XResourceId>>,
    retained_ranges: Vec<XRetainedClientRange>,
    /// Connections and retained ranges per namespace. A namespace's root
    /// state lasts while this is nonzero; a connection admitted after it
    /// reached zero begins a new lifetime. Counted under this lock so an
    /// ending and an admission cannot both see the other's old count.
    namespace_lifetimes: BTreeMap<NamespaceId, usize>,
}

#[cfg(unix)]
impl Default for X11CoreSocketServerState {
    fn default() -> Self {
        let runtime = XAuthorityRuntime::default();
        let present_service_demand = runtime.present_service_demand();
        Self {
            runtime: Arc::new(XRuntimeMutex::new(runtime)),
            present_service_demand,
            atoms: Default::default(),
            properties: Default::default(),
            control_runtime_pending: Default::default(),
            pixmap_progress: Default::default(),
            clients: Arc::new(Mutex::new(X11CoreClientLeaseState {
                ranges: XClientRanges::default(),
                next_client_id: 1,
                client_leases: Default::default(),
                save_sets: Default::default(),
                retained_ranges: Vec::new(),
                namespace_lifetimes: Default::default(),
            })),
            next_transaction_id: Arc::new(AtomicU64::new(1)),
            render_device_provider: Default::default(),
            pixmap_allocator: None,
            legacy_device_formats: Default::default(),
            devices: Default::default(),
            connection_device: None,
            clipboard_incr_reachable: Default::default(),
            clipboard_payload_limit: Arc::new(AtomicUsize::new(
                crate::MAX_CLIPBOARD_TEXT_HANDOFF_BYTES,
            )),
            xdnd: Default::default(),
            private_present_request: false,
        }
    }
}

#[cfg(unix)]
impl X11CoreSocketServerState {
    pub fn new() -> Self {
        Self::default()
    }

    /// See [`XServerFrontendConfig::with_private_present_request`].
    fn with_private_present_request(mut self, offered: bool) -> Self {
        self.private_present_request = offered;
        self
    }

    fn allocate_transaction(&self) -> Result<TransactionId, X11SetupSocketError> {
        let raw = self
            .next_transaction_id
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                current.checked_add(1)
            })
            .map_err(|_| X11SetupSocketError::new("X11 transaction identity space exhausted"))?;
        Ok(TransactionId::from_raw(raw))
    }

    pub fn with_render_device_provider(
        self,
        provider: Arc<dyn XServerFrontendRenderDeviceProvider>,
    ) -> Self {
        let formats = provider.dma_buf_import_formats();
        // Every clone shares the first provider and its inventory.
        if let Ok(mut runtime) = self.runtime.lock()
            && self.render_device_provider.set(provider).is_ok()
        {
            let _ = self.legacy_device_formats.set(formats.clone());
            runtime.set_dma_buf_import_formats(formats);
        }
        self
    }

    fn with_optional_render_device_provider(
        self,
        provider: Option<Arc<dyn XServerFrontendRenderDeviceProvider>>,
    ) -> Self {
        match provider {
            Some(provider) => self.with_render_device_provider(provider),
            None => self,
        }
    }

    fn open_render_device_fd(&self) -> Result<OwnedFd, XServerFrontendRenderDeviceError> {
        if let Some(pinned) = self.connection_device.as_ref() {
            let bundle = pinned.as_ref().filter(|bundle| bundle.available())
                .ok_or(XServerFrontendRenderDeviceError::Unavailable)?;
            let fd = bundle.provider.open_render_device_fd()?;
            if !bundle.available() { return Err(XServerFrontendRenderDeviceError::Unavailable); }
            return Ok(fd);
        }
        self.render_device_provider.get()
            .ok_or(XServerFrontendRenderDeviceError::Unavailable)?.open_render_device_fd()
    }

    fn has_render_device_provider(&self) -> bool {
        self.connection_device.as_ref().map_or_else(
            || self.render_device_provider.get().is_some(), Option::is_some)
    }

    pub fn with_pixmap_allocator(
        mut self,
        allocator: Arc<dyn XServerFrontendPixmapAllocator>,
    ) -> Self {
        self.pixmap_allocator = Some(allocator);
        self
    }

    fn with_optional_pixmap_allocator(
        mut self,
        allocator: Option<Arc<dyn XServerFrontendPixmapAllocator>>,
    ) -> Self {
        self.pixmap_allocator = allocator;
        self
    }

    fn pixmap_allocator(&self) -> Option<&Arc<dyn XServerFrontendPixmapAllocator>> {
        match self.connection_device.as_ref() {
            Some(Some(bundle)) => bundle.allocator.as_ref(),
            _ => self.pixmap_allocator.as_ref(),
        }
    }

    /// Latches the provider's pixmap-texture capability into the runtime.
    ///
    /// Read once here rather than per request, so the advertisement a client
    /// received cannot disagree with what a later request is answered by.
    fn latch_pixmap_texture_support(&self) -> Result<(), X11SetupSocketError> {
        self.initialize_legacy_device_bundle()?;
        let current = self.devices.lock()
            .map_err(|_| X11SetupSocketError::new("X11 device bundle lock poisoned"))?.current();
        let supported = current.as_ref().map_or_else(
            || self.pixmap_allocator.as_ref().is_some_and(|allocator| allocator.supports_pixmap_textures()),
            |bundle| bundle.supports_pixmap_textures());
        self.devices.lock()
            .map_err(|_| X11SetupSocketError::new("X11 device bundle lock poisoned"))?.pixmap_textures = Some(supported);
        self.runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .set_pixmap_textures_supported(supported);
        Ok(())
    }

    fn set_map_admission(&self, admission: crate::XMapAdmission) -> Result<(), X11SetupSocketError> {
        self.runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .set_map_admission(admission);
        Ok(())
    }

    /// Fail-closed: without both a Session hit test and a clipboard portal no
    /// proxy is advertised and XdndSelection never leaves its namespace.
    fn configure_xdnd(&self, config: &XServerFrontendConfig) -> Result<(), X11SetupSocketError> {
        let (Some(targets), Some(portal)) = (config.drag_targets.clone(), config.clipboard_portal.clone()) else {
            return Ok(());
        };
        let _ = self.xdnd.set(crate::xdnd::XdndPortal { targets, portal, idle: config.drag_idle });
        self.runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .enable_xdnd();
        Ok(())
    }

    pub(crate) fn xdnd(&self) -> Option<&crate::xdnd::XdndPortal> {
        self.xdnd.get()
    }

    /// Set before any clipboard coordinator reads the advertised ceiling.
    fn configure_clipboard(
        &self,
        threshold: Option<usize>,
        streaming: bool,
    ) -> Result<(), X11SetupSocketError> {
        let threshold = threshold.unwrap_or(crate::X_CLIPBOARD_INCR_THRESHOLD_BYTES);
        let limit = if streaming {
            crate::MAX_CLIPBOARD_STREAM_BYTES
        } else {
            crate::MAX_CLIPBOARD_TEXT_HANDOFF_BYTES
        };
        self.runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .set_clipboard_incr_threshold(threshold);
        self.clipboard_payload_limit.store(limit, Ordering::Release);
        self.clipboard_incr_reachable.store(threshold < limit, Ordering::Release);
        Ok(())
    }

    pub(crate) fn clipboard_payload_limit(&self) -> usize {
        self.clipboard_payload_limit.load(Ordering::Acquire)
    }

    fn clipboard_incr_reachable(&self) -> bool {
        self.clipboard_incr_reachable.load(Ordering::Acquire)
    }

    fn set_client_toplevel_placement(&self, client_places: bool) -> Result<(), X11SetupSocketError> {
        self.runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .set_client_toplevel_placement(client_places);
        Ok(())
    }

    pub fn with_output_topology(
        output_topology: sophia_protocol::OutputTopologySnapshot,
    ) -> Result<Self, X11SetupSocketError> {
        let runtime =
            XAuthorityRuntime::with_output_topology(output_topology).map_err(|error| {
                X11SetupSocketError::new(format!("invalid Engine output topology: {error:?}"))
            })?;
        Ok(Self {
            present_service_demand: runtime.present_service_demand(),
            runtime: Arc::new(XRuntimeMutex::new(runtime)),
            ..Self::default()
        })
    }

    pub fn with_output_topology_and_xkb_config(
        output_topology: sophia_protocol::OutputTopologySnapshot,
        xkb_config: &crate::XkbRmlvoConfig,
    ) -> Result<Self, X11SetupSocketError> {
        Self::with_output_topology_xkb_config_and_font_path(output_topology, xkb_config, &[])
    }

    pub fn with_output_topology_xkb_config_and_font_path(
        output_topology: sophia_protocol::OutputTopologySnapshot,
        xkb_config: &crate::XkbRmlvoConfig,
        font_path: &[std::path::PathBuf],
    ) -> Result<Self, X11SetupSocketError> {
        let mut runtime =
            XAuthorityRuntime::with_output_topology_and_xkb_config(output_topology, xkb_config)
                .map_err(|error| X11SetupSocketError::new(error.to_string()))?;
        runtime.index_font_path(font_path);
        Ok(Self {
            present_service_demand: runtime.present_service_demand(),
            runtime: Arc::new(XRuntimeMutex::new(runtime)),
            ..Self::default()
        })
    }

    /// `None` when every client resource range has been given out.
    fn next_client_setup_success(
        &self,
        routing: Option<&XServerFrontendRouteRegistry>,
    ) -> Result<Option<(XServerFrontendClientLease, XSetupSuccess, XClientRangeInSetup)>, X11SetupSocketError> {
        let root_size = self
            .runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
            .output_topology()
            .root_size()
            .map_err(|error| {
                X11SetupSocketError::new(format!(
                    "invalid Engine output topology during setup: {error:?}"
                ))
            })?;
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        let Some((resource_id_range, used_before)) = clients.ranges.take() else {
            tracing::warn!("sophia_x11_setup status=refused cause=client_ranges_exhausted");
            return Ok(None);
        };
        let client = AuthorityClientId::from_raw(clients.next_client_id);
        clients.next_client_id = clients.next_client_id.checked_add(1).ok_or_else(|| {
            X11SetupSocketError::new("Sophia X Server Frontend exhausted client identities")
        })?;
        drop(clients);
        let in_setup = self.range_in_setup(resource_id_range);
        if used_before {
            self.forget_client_range(routing, resource_id_range)?;
        }
        Ok(Some((
            XServerFrontendClientLease {
                client,
                resource_id_range,
                close_down_mode: crate::XCloseDownMode::Destroy,
            },
            XSetupSuccess {
                resource_id_base: resource_id_range.base,
                resource_id_mask: resource_id_range.mask,
                root_size,
                ..XSetupSuccess::client_compatible()
            },
            in_setup,
        )))
    }

    fn register_client(
        &self,
        lease: XServerFrontendClientLease,
        namespace: NamespaceId,
    ) -> Result<(), X11SetupSocketError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        // Refused without replacing the lease already there.
        if clients.client_leases.contains_key(&lease.client) {
            return Err(X11SetupSocketError::new(
                "Sophia X Server Frontend assigned a duplicate client identity",
            ));
        }
        clients.client_leases.insert(lease.client, (namespace, lease));
        // Held by the connection, then by its retained range if it leaves
        // one, and given back when its resources are destroyed.
        *clients.namespace_lifetimes.entry(namespace).or_default() += 1;
        Ok(())
    }

    fn release_client(
        &self,
        client: AuthorityClientId,
    ) -> Result<XServerFrontendClientLease, X11SetupSocketError> {
        self.clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .client_leases
            .remove(&client)
            .map(|(_, lease)| lease)
            .ok_or_else(|| {
                X11SetupSocketError::new("Sophia X Server Frontend lost a client connection lease")
            })
    }

    fn set_close_down_mode(
        &self,
        client: AuthorityClientId,
        mode: crate::XCloseDownMode,
    ) -> Result<(), X11SetupSocketError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        if let Some((_, lease)) = clients.client_leases.get_mut(&client) {
            lease.close_down_mode = mode;
        }
        Ok(())
    }

    fn change_save_set(
        &self,
        client: AuthorityClientId,
        window: XResourceId,
        mode: crate::XSaveSetMode,
    ) -> Result<(), X11SetupSocketError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        let set = clients.save_sets.entry(client).or_default();
        match mode {
            crate::XSaveSetMode::Insert => {
                set.insert(window);
            }
            crate::XSaveSetMode::Delete => {
                set.remove(&window);
            }
        }
        Ok(())
    }

    fn take_save_set(
        &self,
        client: AuthorityClientId,
    ) -> Result<BTreeSet<XResourceId>, X11SetupSocketError> {
        Ok(self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .save_sets
            .remove(&client)
            .unwrap_or_default())
    }

    fn retain_client_range(&self, retained: XRetainedClientRange) -> Result<(), X11SetupSocketError> {
        self.clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .retained_ranges
            .push(retained);
        Ok(())
    }

    /// The lease of a departing client becomes a retained range in one step.
    /// A KillClient finds the one or the other, and never neither.
    fn retain_client_lease(&self, retained: XRetainedClientRange) -> Result<(), X11SetupSocketError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        let lease = clients.client_leases.remove(&retained.client);
        clients.retained_ranges.push(retained);
        lease.map(|_| ()).ok_or_else(|| {
            X11SetupSocketError::new("Sophia X Server Frontend lost a client connection lease")
        })
    }

    fn client_lease(&self, client: AuthorityClientId) -> Result<XServerFrontendClientLease, X11SetupSocketError> {
        self.clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?
            .client_leases
            .get(&client)
            .map(|(_, lease)| *lease)
            .ok_or_else(|| X11SetupSocketError::new("Sophia X Server Frontend lost a client connection lease"))
    }

    /// The namespace's retained range holding `resource`, taken out of
    /// retention.
    fn take_retained_range_for_resource(
        &self,
        namespace: NamespaceId,
        resource: XResourceId,
    ) -> Result<Option<XRetainedClientRange>, X11SetupSocketError> {
        let raw = u32::try_from(resource.local.raw()).ok();
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        let index = raw.and_then(|raw| {
            clients
                .retained_ranges
                .iter()
                .position(|retained| retained.namespace == namespace && retained.range.owns_new_resource(raw))
        });
        Ok(index.map(|index| clients.retained_ranges.remove(index)))
    }

    fn take_retained_temporary_ranges(
        &self,
        namespace: NamespaceId,
    ) -> Result<Vec<XRetainedClientRange>, X11SetupSocketError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        let (temporary, kept): (Vec<_>, Vec<_>) = clients
            .retained_ranges
            .drain(..)
            .partition(|retained| retained.temporary && retained.namespace == namespace);
        clients.retained_ranges = kept;
        Ok(temporary)
    }

    fn has_retained_ranges(&self) -> bool {
        self.clients
            .lock()
            .map(|clients| !clients.retained_ranges.is_empty())
            .unwrap_or(false)
    }

    fn active_client_count(&self) -> usize {
        self.clients
            .lock()
            .map(|clients| clients.client_leases.len())
            .unwrap_or(0)
    }

    /// The namespace's live client whose range `resource` is in. One of
    /// another namespace is answered like a resource nobody holds.
    fn client_for_resource(
        &self,
        namespace: NamespaceId,
        resource: XResourceId,
    ) -> Result<Option<AuthorityClientId>, X11SetupSocketError> {
        let raw = u32::try_from(resource.local.raw()).ok();
        let clients = self
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        Ok(raw.and_then(|raw| {
            clients.client_leases.iter().find_map(|(client, (owner, lease))| {
                (*owner == namespace && lease.resource_id_range.owns_new_resource(raw))
                    .then_some(*client)
            })
        }))
    }
}

#[cfg(unix)]
fn release_x11_client_lease_with_control(
    state: &X11CoreSocketServerState,
    namespace: NamespaceId,
    lease: XServerFrontendClientLease,
    save_set: &[XResourceId],
    control: Option<&PrivateControlClientSource>,
) -> Result<crate::XAuthorityClientResourceRelease, X11SetupSocketError> {
    let release = release_x11_client_range(state, namespace, lease, save_set, |lease, release| {
        control.map_or(Ok(()), |source| source.record_removal(state, lease, release))
    })?;
    if let Some(source) = control {
        source.teardown.lock().map_err(|_| X11SetupSocketError::new("control teardown unavailable"))?.properties_removed = true;
    }
    Ok(release)
}

/// Destroy a departed range's resources and end its hold on the namespace.
///
/// The hold ends exactly once, when the resources are destroyed, whatever
/// `record` then answers: a receipt that cannot be written is reported and
/// does not leave a hold with nothing behind it, and the properties of the
/// windows that went are removed before that refusal is returned. If the
/// destruction itself fails it may have gone part of the way: the hold is
/// left as it is and the error is returned. Nothing here offers that range
/// for another attempt, because what was and was not destroyed is not known.
#[cfg(unix)]
fn release_x11_client_range(
    state: &X11CoreSocketServerState,
    namespace: NamespaceId,
    lease: XServerFrontendClientLease,
    save_set: &[XResourceId],
    record: impl FnOnce(
        &XServerFrontendClientLease,
        &crate::XAuthorityClientResourceRelease,
    ) -> Result<(), X11SetupSocketError>,
) -> Result<crate::XAuthorityClientResourceRelease, X11SetupSocketError> {
    // Keep authority resource destruction and property removal together. X11
    // request dispatch acquires the runtime lock before the property lock, so
    // this prevents another client observing a destroyed window with stale
    // properties between the two cleanup steps.
    let mut runtime = state
        .runtime
        .lock()
        .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
    runtime.release_client_colors(namespace, lease.client.raw());
    runtime.cancel_client_prepared_presents(lease.client.raw());
    let release = match runtime.release_client_resource_range_with_save_set(
        namespace,
        lease.resource_id_range,
        save_set,
    ) {
        Ok(release) => release,
        Err(error) => {
            return Err(X11SetupSocketError::new(format!(
                "failed to release X11 client resources: {error:?}"
            )));
        }
    };
    // This range's hold on the namespace ends with its resources. Decided
    // and acted on under both locks: an admission to the same namespace is
    // either counted before this and keeps the root, or begins anew after.
    let hold = {
        let mut clients = state
            .clients
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 client lease lock poisoned"))?;
        match clients.namespace_lifetimes.get(&namespace).copied() {
            Some(1) => {
                clients.namespace_lifetimes.remove(&namespace);
                runtime.end_namespace_cursors(namespace);
                Ok(())
            }
            Some(held) if held > 1 => {
                clients.namespace_lifetimes.insert(namespace, held - 1);
                Ok(())
            }
            // A range nobody counted. The root is left as it is: resetting
            // it on a count this code cannot account for could take a live
            // namespace's cursor.
            _ => Err(X11SetupSocketError::new(
                "X11 client range released without a namespace hold",
            )),
        }
    };
    // Asked now and reported at the end: what follows is this state's own
    // cleanup and is owed whatever the receipt answered.
    let receipt = record(&lease, &release);
    // Atoms before properties, matching the order request dispatch takes
    // them in. The last client leaving is the one moment the protocol says
    // client-interned atoms become undefined, and the authority outlives its
    // connections, so nothing else would ever say so.
    let forgotten = if state.active_client_count() == 0 && !state.has_retained_ranges() {
        state
            .atoms
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 atom table lock poisoned"))?
            .forget_client_interned()
    } else {
        Vec::new()
    };
    let mut properties = state
        .properties
        .lock()
        .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
    for window in &release.destroyed_windows {
        properties.remove_window(namespace, *window);
    }
    // The records keyed by those atoms go with them. A row under a name
    // nothing can intern again is unreachable, and the authority's own
    // advertisement is rewritten from scratch by the next connection.
    if !forgotten.is_empty() {
        properties.remove_atoms(&forgotten);
    }
    receipt?;
    hold?;
    Ok(release)
}

/// Free each of these retained ranges, each attempted at most once. If one
/// fails, the ranges not yet attempted go back as they were, with their
/// holds and modes, and the failure is returned.
#[cfg(unix)]
fn free_x11_retained_ranges(
    state: &X11CoreSocketServerState,
    ranges: Vec<XRetainedClientRange>,
    mut free: impl FnMut(XRetainedClientRange) -> Result<(), X11SetupSocketError>,
) -> Result<(), X11SetupSocketError> {
    let mut ranges = ranges.into_iter();
    while let Some(retained) = ranges.next() {
        if let Err(error) = free(retained) {
            for unattempted in ranges {
                state.retain_client_range(unattempted)?;
            }
            return Err(error);
        }
    }
    Ok(())
}

/// Keep a departing client's range, with its hold on the namespace, and end
/// its lease.
///
/// The range is stored before anything that can fail is reported, so the
/// hold its connection took always has a range a KillClient can find.
#[cfg(unix)]
fn retain_x11_client_range(
    state: &X11CoreSocketServerState,
    namespace: NamespaceId,
    lease: &XServerFrontendClientLease,
    save_set: &[XResourceId],
    temporary: bool,
    record: impl FnOnce(&crate::XAuthorityClientResourceRelease) -> Result<(), X11SetupSocketError>,
) -> Result<crate::XAuthorityClientResourceRelease, X11SetupSocketError> {
    let retained = state
        .runtime
        .lock()
        .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
        .retain_client_resource_range(namespace, lease.resource_id_range, save_set);
    state.retain_client_lease(XRetainedClientRange {
        client: lease.client,
        namespace,
        range: lease.resource_id_range,
        temporary,
    })?;
    let release = retained.map_err(|error| {
        X11SetupSocketError::new(format!("failed to retain X11 client resources: {error:?}"))
    })?;
    record(&release)?;
    Ok(release)
}
