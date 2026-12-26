use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sophia_protocol::{NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile};

use crate::{
    X11SetupSocketError, XServerFrontendAdmissionPolicy, XServerFrontendInjectionPolicy,
    XServerFrontendPixmapAllocator, XServerFrontendRenderDeviceProvider,
    XServerFrontendSetupAuthorization,
};

const DEFAULT_MAX_CONCURRENT_CLIENTS: NonZeroUsize = match NonZeroUsize::new(16) {
    Some(value) => value,
    None => unreachable!(),
};

/// Session's answer to where an Xdnd drag is: the surface its presented
/// scene shows under a root point, from actual pointer hits with compositor
/// occlusion. Called from X dispatch without X locks held; it must not
/// block. X resolves the surface to its own window and client and rechecks it
/// at Position, Drop, Convert and execution.
pub trait XServerFrontendDragTargets: Send + Sync {
    fn presented_surface_at(&self, root_x: i16, root_y: i16) -> Option<sophia_protocol::SurfaceId>;
}

/// What lets the owner admit a policy-managed toplevel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum XMapAdmission {
    Immediate,
    Placement,
    FirstCommit,
}

impl XMapAdmission {
    pub(crate) fn from_deferred(deferred: bool) -> Self {
        if deferred {
            Self::Placement
        } else {
            Self::Immediate
        }
    }
}

#[derive(Clone)]
pub struct XServerFrontendConfig {
    pub(crate) clipboard_portal: Option<crate::XClipboardPortal>,
    pub(crate) drag_targets: Option<Arc<dyn XServerFrontendDragTargets>>,
    pub(crate) drag_idle: std::time::Duration,
    pub(crate) clipboard_incr_threshold: Option<usize>,
    pub(crate) clipboard_streaming: bool,
    pub(crate) service_wake: Option<sophia_wake::WakeSlot>,
    pub(crate) owner_wake: sophia_wake::WakeSlot,
    socket_path: PathBuf,
    pub(crate) additional_listeners: Vec<FrontendListenerConfig>,
    namespace: NamespaceContext,
    setup_authorization: XServerFrontendSetupAuthorization,
    admission_policy: Option<Arc<dyn XServerFrontendAdmissionPolicy>>,
    /// Where an admitted connection gets the means to inject.
    ///
    /// Separate from the admission policy because being admitted to the
    /// instance and being admitted to inject are different decisions: the
    /// private host admits ordinary recipients too, and they must not be able
    /// to fake input at the seat.
    injection_policy: Option<Arc<dyn XServerFrontendInjectionPolicy>>,
    render_device_provider: Option<Arc<dyn XServerFrontendRenderDeviceProvider>>,
    pixmap_allocator: Option<Arc<dyn XServerFrontendPixmapAllocator>>,
    device_bundle: Option<Arc<crate::XServerFrontendDeviceBundle>>,
    max_concurrent_clients: NonZeroUsize,
    output_topology: sophia_protocol::OutputTopologySnapshot,
    xkb_config: crate::XkbRmlvoConfig,
    pub(crate) map_admission: XMapAdmission,
    /// Whether a client places its own mapped toplevels (t189). A session
    /// with a policy -- the native window manager, or an external one taking
    /// deferred maps -- leaves this off, and a mapped toplevel's own move or
    /// resize is answered with a synthetic ConfigureNotify at the placement
    /// the policy chose, as a redirecting window manager answers it. A host
    /// with no window manager at all, the conformance host among them, turns
    /// it on, and the request takes effect as it does on the reference server
    /// without a manager.
    client_toplevel_placement: bool,
    private_present_request: bool,
    /// Directories searched for core fonts, before the built-in element.
    ///
    /// Session configuration, never client configuration: `SetFontPath` is
    /// refused, so nothing a client sends can add a directory here.
    font_path: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub(crate) struct FrontendListenerConfig {
    pub id: crate::AuthorityListenerId,
    pub path: PathBuf,
    pub namespace: NamespaceContext,
}

impl core::fmt::Debug for XServerFrontendConfig {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("XServerFrontendConfig")
            .field("socket_path", &self.socket_path)
            .field("additional_listeners", &self.additional_listeners)
            .field("namespace", &self.namespace)
            .field("setup_authorization", &self.setup_authorization)
            .field("has_admission_policy", &self.admission_policy.is_some())
            .field("has_injection_policy", &self.injection_policy.is_some())
            .field(
                "has_render_device_provider",
                &self.render_device_provider.is_some(),
            )
            .field("has_pixmap_allocator", &self.pixmap_allocator.is_some())
            .field("max_concurrent_clients", &self.max_concurrent_clients)
            .field("output_topology", &self.output_topology)
            .field("xkb_config", &self.xkb_config)
            .field("map_admission", &self.map_admission)
            .field("client_toplevel_placement", &self.client_toplevel_placement)
            .field("private_present_request", &self.private_present_request)
            .field("font_path", &self.font_path)
            .finish()
    }
}

impl XServerFrontendConfig {
    pub fn new(
        socket_path: impl Into<PathBuf>,
        namespace: NamespaceId,
    ) -> Result<Self, X11SetupSocketError> {
        let namespace = NamespaceContext::new(
            namespace,
            NamespaceProfile::ClassicShared,
            NamespaceCapabilities::NONE,
        )
        .ok_or_else(|| {
            X11SetupSocketError::new("Sophia X Server Frontend namespace must be valid")
        })?;
        Self::new_with_namespace_context(socket_path, namespace)
    }

    pub fn new_with_namespace_context(
        socket_path: impl Into<PathBuf>,
        namespace: NamespaceContext,
    ) -> Result<Self, X11SetupSocketError> {
        let socket_path = socket_path.into();
        if socket_path.as_os_str().is_empty() {
            return Err(X11SetupSocketError::new(
                "Sophia X Server Frontend socket path must not be empty",
            ));
        }
        if !namespace.is_valid() {
            return Err(X11SetupSocketError::new(
                "Sophia X Server Frontend namespace must be valid",
            ));
        }
        Ok(Self {
            clipboard_portal: None,
            drag_targets: None,
            drag_idle: crate::xdnd::XDND_IDLE,
            clipboard_incr_threshold: None,
            clipboard_streaming: false,
            service_wake: None,
            owner_wake: sophia_wake::WakeSlot::default(),
            socket_path,
            additional_listeners: Vec::new(),
            namespace,
            setup_authorization: XServerFrontendSetupAuthorization::default(),
            admission_policy: None,
            injection_policy: None,
            render_device_provider: None,
            pixmap_allocator: None,
            device_bundle: None,
            max_concurrent_clients: DEFAULT_MAX_CONCURRENT_CLIENTS,
            output_topology: sophia_protocol::OutputTopologySnapshot::deterministic(),
            xkb_config: crate::XkbRmlvoConfig::default(),
            map_admission: XMapAdmission::Immediate,
            client_toplevel_placement: false,
            private_present_request: false,
            // No directories by default. A frontend serves text from the
            // built-in element until a session configures a path, which keeps
            // every test and probe independent of what the host has installed.
            font_path: Vec::new(),
        })
    }

    /// Enable the private file requester with an explicit owner policy.
    pub fn with_clipboard_portal(mut self, portal: crate::XClipboardPortal) -> Self {
        self.clipboard_portal = Some(portal);
        self
    }

    /// Enable cross-namespace Xdnd copy through the clipboard portal's policy
    /// and fence. Without it, and without a clipboard portal, drags stay
    /// within one namespace exactly as before.
    pub fn with_drag_targets(mut self, targets: Arc<dyn XServerFrontendDragTargets>) -> Self {
        self.drag_targets = Some(targets);
        self
    }

    /// Test plumbing: how long an idle drag or unconsumed drop survives.
    #[doc(hidden)]
    pub fn with_drag_idle_for_tests(mut self, idle: std::time::Duration) -> Self {
        self.drag_idle = idle;
        self
    }

    /// Advertise the 1 MiB clipboard profile for both X adapters.
    /// Session opts in with --clipboard-v2. Directional policy still applies.
    pub fn with_clipboard_streaming_trial(mut self, enabled: bool) -> Self {
        self.clipboard_streaming = enabled;
        self
    }

    /// Test plumbing only (feature `test-clipboard-incr`). Lowers the size
    /// above which an X recipient receives clipboard text through ICCCM INCR,
    /// so the bounded payload can exercise it. Production keeps the
    /// maximum-request threshold, which no v1 payload reaches.
    #[cfg(feature = "test-clipboard-incr")]
    pub fn with_clipboard_incr_threshold_for_tests(mut self, bytes: usize) -> Self {
        self.clipboard_incr_threshold = Some(bytes);
        self
    }

    /// All service command producers must notify this slot after publication.
    /// Bare-channel callers retain the established bounded polling service.
    pub fn with_service_wake(mut self, wake: sophia_wake::WakeSlot) -> Self {
        self.service_wake = Some(wake);
        self
    }

    /// Adds a transport candidate; admission still selects the client's authority.
    /// All listeners share state, setup authorization and the global worker limit.
    pub fn with_listener(
        mut self,
        id: crate::AuthorityListenerId,
        path: impl Into<PathBuf>,
        namespace: NamespaceContext,
    ) -> Result<Self, X11SetupSocketError> {
        let path = path.into();
        if id == crate::AuthorityListenerId::PRIMARY
            || path.as_os_str().is_empty()
            || path == self.socket_path
            || !namespace.is_valid()
            || self.additional_listeners.len() >= 63
            || self
                .additional_listeners
                .iter()
                .any(|entry| entry.id == id || entry.path == path)
        {
            return Err(X11SetupSocketError::new(
                "invalid or duplicate X11 listener (maximum 64)",
            ));
        }
        self.additional_listeners.push(FrontendListenerConfig {
            id,
            path,
            namespace,
        });
        Ok(self)
    }

    pub fn with_owner_wake(self, wake: sophia_wake::Notifier) -> Self {
        self.owner_wake.set(wake);
        self
    }

    pub fn with_setup_authorization(
        mut self,
        setup_authorization: XServerFrontendSetupAuthorization,
    ) -> Self {
        self.setup_authorization = setup_authorization;
        self
    }

    pub fn with_admission_policy(
        mut self,
        admission_policy: Arc<dyn XServerFrontendAdmissionPolicy>,
    ) -> Self {
        self.admission_policy = Some(admission_policy);
        self
    }

    /// Where this frontend gets the means to inject, if it offers any.
    ///
    /// Absent is the ordinary shape and is what every session that is not an
    /// explicitly admitted private instance uses: XTEST is then absent from
    /// discovery and every guessed opcode answers BadAccess.
    pub fn with_injection_policy(
        mut self,
        injection_policy: Arc<dyn XServerFrontendInjectionPolicy>,
    ) -> Self {
        self.injection_policy = Some(injection_policy);
        self
    }

    pub fn with_render_device_provider(
        mut self,
        provider: Arc<dyn XServerFrontendRenderDeviceProvider>,
    ) -> Self {
        self.render_device_provider = Some(provider);
        self
    }

    pub fn with_pixmap_allocator(
        mut self,
        allocator: Arc<dyn XServerFrontendPixmapAllocator>,
    ) -> Self {
        self.pixmap_allocator = Some(allocator);
        self
    }

    pub fn with_device_bundle(mut self, bundle: Arc<crate::XServerFrontendDeviceBundle>) -> Self {
        self.device_bundle = Some(bundle);
        self
    }

    /// The configured first generation, handed over exactly once. The
    /// frontend's retained configuration must not keep it alive: after it is
    /// superseded, only connection and backing leases may (t069).
    pub(crate) fn take_device_bundle(&mut self) -> Option<Arc<crate::XServerFrontendDeviceBundle>> {
        self.device_bundle.take()
    }

    pub fn with_max_concurrent_clients(mut self, max_concurrent_clients: NonZeroUsize) -> Self {
        self.max_concurrent_clients = max_concurrent_clients;
        self
    }

    pub fn with_output_topology(
        mut self,
        output_topology: sophia_protocol::OutputTopologySnapshot,
    ) -> Result<Self, X11SetupSocketError> {
        output_topology.validate().map_err(|error| {
            X11SetupSocketError::new(format!("invalid Engine output topology: {error:?}"))
        })?;
        self.output_topology = output_topology;
        Ok(self)
    }

    pub fn output_topology(&self) -> &sophia_protocol::OutputTopologySnapshot {
        &self.output_topology
    }

    pub fn with_xkb_config(
        mut self,
        xkb_config: crate::XkbRmlvoConfig,
    ) -> Result<Self, X11SetupSocketError> {
        xkb_config.validate().map_err(|error| {
            X11SetupSocketError::new(format!("invalid XKB configuration: {error}"))
        })?;
        self.xkb_config = xkb_config;
        Ok(self)
    }

    pub const fn xkb_config(&self) -> &crate::XkbRmlvoConfig {
        &self.xkb_config
    }

    pub fn with_policy_map_deferred(mut self, deferred: bool) -> Self {
        self.map_admission = XMapAdmission::from_deferred(deferred);
        self
    }

    /// Defer mapping, but forward the first draw to an owner that needs a
    /// committed surface to issue AdmitSurface.
    pub fn with_commit_driven_maps(mut self) -> Self {
        self.map_admission = XMapAdmission::FirstCommit;
        self
    }

    pub fn with_client_toplevel_placement(mut self, client_places: bool) -> Self {
        self.client_toplevel_placement = client_places;
        self
    }

    /// Offer the private pixmap request, which only proofs and tests use.
    /// Without this it is in no discovery answer and its opcode is unassigned.
    pub fn with_private_present_request(mut self) -> Self {
        self.private_present_request = true;
        self
    }

    pub(crate) const fn private_present_request(&self) -> bool {
        self.private_present_request
    }

    pub const fn client_toplevel_placement(&self) -> bool {
        self.client_toplevel_placement
    }

    /// Replace the font path this frontend serves.
    ///
    /// An empty path is not an error: the built-in element always answers, so
    /// a session configured with no directories still renders text.
    #[must_use]
    pub fn with_font_path(mut self, font_path: Vec<PathBuf>) -> Self {
        self.font_path = font_path;
        self
    }

    pub fn font_path(&self) -> &[PathBuf] {
        &self.font_path
    }

    pub const fn policy_map_deferred(&self) -> bool {
        !matches!(self.map_admission, XMapAdmission::Immediate)
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    pub const fn namespace(&self) -> NamespaceId {
        self.namespace.id
    }

    pub const fn namespace_context(&self) -> NamespaceContext {
        self.namespace
    }

    pub const fn setup_authorization(&self) -> &XServerFrontendSetupAuthorization {
        &self.setup_authorization
    }

    pub(crate) fn admission_policy(&self) -> Option<Arc<dyn XServerFrontendAdmissionPolicy>> {
        self.admission_policy.clone()
    }

    pub(crate) fn injection_policy(&self) -> Option<Arc<dyn XServerFrontendInjectionPolicy>> {
        self.injection_policy.clone()
    }

    pub(crate) fn render_device_provider(
        &self,
    ) -> Option<Arc<dyn XServerFrontendRenderDeviceProvider>> {
        self.render_device_provider.clone()
    }

    pub(crate) fn pixmap_allocator(&self) -> Option<Arc<dyn XServerFrontendPixmapAllocator>> {
        self.pixmap_allocator.clone()
    }

    pub const fn max_concurrent_clients(&self) -> NonZeroUsize {
        self.max_concurrent_clients
    }
}
