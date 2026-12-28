use std::collections::{BTreeMap, BTreeSet};
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use sophia_protocol::{
    AuthoritySurface, NamespaceId, OutputTopologyError, OutputTopologySnapshot, Rect, Region, Size,
    TransactionId,
};

use crate::{
    AuthorityCpuBufferUpdate, ClipboardSelectionDispatch, ClipboardSelectionExecutionError,
    ClipboardSelectionExecutionOutcome, ClipboardSelectionFailureRequest,
    ClipboardSelectionHandoff, ClipboardSelectionNotify, ClipboardSelectionProxy,
    ClipboardSourcePayload, ClipboardTextProperty, PendingClipboardSelection, X_ATOM_ATOM,
    X_ATOM_NONE, XAtomTable, XAuthorityPortalCommand, XAuthorityRasterCommand,
    XAuthorityRasterStore, XAuthorityRequestKind, XAuthorityRequestPacket,
    XAuthorityResponsePacket, XAuthorityRuntimeError, XAuthoritySelectionArtifact, XByteOrder,
    XDrawingUpdate, XFontHandle, XGraphicsContextTable, XGraphicsContextValues, XOwnedTextDraw,
    XPoint, XPropertyChange, XPropertyMode, XPropertyTable, XPutImageSemantics, XRasterPoint,
    XRasterUnsupportedKind, XResourceKind, XResourceTable, XSelectionEvent, XSelectionMonitor,
    XShmSegmentTable, XSoftwareBufferStore, XTextDraw, XWindowLifecycleEvent, XWindowTable,
    clipboard_selection_failure_notify, surface_transaction_from_drawing_update,
};

include!("runtime/clipboard.rs");
include!("runtime/xdnd.rs");
include!("runtime/xdnd_transfer.rs");
include!("runtime/clipboard_targets.rs");
include!("runtime/clipboard_recipient_incr.rs");
include!("runtime/clipboard_incr.rs");
include!("runtime/color.rs");
include!("runtime/drawing.rs");
include!("runtime/graphics_contexts.rs");
include!("runtime/drawing/copy_plane.rs");
include!("runtime/drawing/image_ops.rs");
include!("runtime/drawing/window_background.rs");
include!("runtime/drawing/include_inferiors.rs");
include!("runtime/drawing/presentation.rs");
include!("runtime/render_resources.rs");
include!("runtime/present_pixmap.rs");
include!("runtime/present_copy.rs");
include!("runtime/prepared_present.rs");
include!("runtime/present_schedule.rs");
include!("runtime/present_service_demand.rs");
include!("runtime/present_admission.rs");
include!("runtime/present_admission_recovery.rs");
include!("runtime/dmabuf_capabilities.rs");
include!("runtime/device_connections.rs");
include!("runtime/render_pictures.rs");
include!("runtime/render_picture_lifetime.rs");
include!("runtime/pixmap_publication.rs");
include!("runtime/render_glyphs.rs");
include!("runtime/render_traps.rs");
include!("runtime/xfixes_regions.rs");
include!("runtime/shape.rs");
include!("runtime/sync.rs");
include!("runtime/windows.rs");
include!("runtime/window_allocation.rs");
include!("runtime/window_cursors.rs");
include!("runtime/cursor_objects.rs");
include!("runtime/window_gravity.rs");
include!("runtime/glx_resources.rs");
include!("runtime/pointer_query.rs");
include!("runtime/input_focus.rs");
include!("runtime/visibility.rs");
include!("runtime/client_ids.rs");

/// Effects of releasing every currently supported resource allocated from one
/// X11 client connection's setup range.
/// One window a departing client's save-set carried to a survivor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XSaveSetReparent {
    pub window: crate::XResourceId,
    pub old_parent: crate::XResourceId,
    /// Equal to `old_parent` when the window was not an inferior of the
    /// departing client's windows and only needed mapping.
    pub new_parent: crate::XResourceId,
    /// Mapped before the walk; the walk leaves every saved window mapped.
    pub was_mapped: bool,
    pub input_only: bool,
    pub x: i16,
    pub y: i16,
    pub override_redirect: bool,
    pub surface: Option<AuthoritySurface>,
}

/// A colormap attribute or installation change, routed by the frontend to
/// this window's selectors. Cleanup carries these with its own release.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XColormapChange {
    pub window: crate::XResourceId,
    pub colormap: u32,
    pub new: bool,
    pub installed: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct XAuthorityClientResourceRelease {
    pub colormap_changes: Vec<XColormapChange>,
    /// X11 windows whose properties must be removed from the frontend table.
    pub destroyed_windows: Vec<crate::XResourceId>,
    /// Windows the departing client had saved (ChangeSaveSet), given to the
    /// nearest ancestor outside its range and mapped if they were not,
    /// each owed UnmapNotify, ReparentNotify and MapNotify as applicable.
    pub save_set_reparents: Vec<crate::XSaveSetReparent>,
    /// Selection ownerships this client's departure ended.
    ///
    /// Carried out with the release rather than left on the runtime's shared
    /// queue: that queue is drained by whichever request next reaches it, so
    /// another connection could take these, reorder them against this
    /// teardown, or route them before this release has finished.
    pub retired_selection_ownerships: Vec<crate::XSelectionOwnerUpdate>,
    /// Sophia surfaces that must be removed from Engine's committed snapshot.
    pub removed_surfaces: Vec<sophia_protocol::SurfaceId>,
    pub released_pixmaps: usize,
    pub released_fonts: usize,
    pub released_cursors: usize,
    pub released_colormaps: usize,
    pub released_graphics_contexts: usize,
    pub released_shm_segments: usize,
    pub released_glx_contexts: usize,
    pub released_glx_windows: usize,
    /// Renderer-visible DRI3 sources released by disconnect cleanup.
    pub released_dma_bufs: Vec<sophia_protocol::BufferHandle>,
    /// Renderer-visible xshmfences released by disconnect cleanup.
    pub released_fences: Vec<sophia_protocol::FenceHandle>,
}

#[derive(Clone, Debug)]
struct XShmPixmapBinding {
    offset: u32,
    size: Size,
    mapping: Arc<sophia_sysv_shm::ClientMapping>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct XPixmapRecord {
    size: Size,
    depth: u8,
}

/// How many DRI3 buffers, and how many fences, clients may have the renderer
/// hold at once. It ends the session past its own limit, so none is sent.
pub const X_DRI3_RENDERER_LIMIT: usize = 256;

/// The descriptors handed to the renderer that anything still holds. The
/// renderer lets go later than the client does, so names do not tell.
#[derive(Clone, Debug, Default)]
pub(crate) struct HeldByRenderer(Vec<std::sync::Weak<OwnedFd>>);

impl HeldByRenderer {
    pub(crate) fn has_room(&mut self) -> bool {
        self.0.retain(|held| held.strong_count() != 0);
        self.0.len() < X_DRI3_RENDERER_LIMIT
    }

    pub(crate) fn gave(&mut self, descriptor: &Arc<OwnedFd>) {
        self.0.push(Arc::downgrade(descriptor));
    }
}

/// One DRI3-imported pixmap: the facts it was imported with, and the plane
/// descriptors it was imported from.
///
/// The descriptors are kept because DRI3 asks for them back. A client that
/// imported a pixmap may call `BuffersFromPixmap` to recover the same buffer,
/// and the authority cannot borrow the renderer's copy to answer: the renderer
/// import boundary owns keeping its handles out of protocol authorities. So the
/// authority keeps its own, for exactly as long as the pixmap lives.
#[derive(Clone, Debug)]
struct XDri3PixmapRecord {
    descriptor: sophia_protocol::DmaBufDescriptor,
    plane_fds: Vec<Arc<OwnedFd>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct XFontRecord {
    face: XFontHandle,
    /// Opened by the name `cursor`, the standard cursor font.
    standard_cursor: bool,
}

/// What kind of thing a drawable id names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XDrawableKind {
    Root,
    Window,
    Pixmap,
    /// An offscreen GLX surface. It answers geometry, and nothing draws into it.
    GlxPbuffer,
}

/// The facts every drawable can answer, whatever kind it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XDrawableFacts {
    pub kind: XDrawableKind,
    pub geometry: Rect,
    pub depth: u8,
}

/// One GLX drawable's bookkeeping.
///
/// GLX owns no pixels here. A window alias borrows its geometry from the X window
/// it names; anything else has to carry its own, because nothing else does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct XGlxDrawableRecord {
    owner: NamespaceId,
    fbconfig: u32,
    backing: XGlxDrawableBacking,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum XGlxDrawableBacking {
    Window(crate::XResourceId),
    /// An offscreen surface. Sophia stores no pixels for it, so it carries the
    /// extent it was created with; nothing else knows one.
    Pbuffer(Size),
    /// A GLX drawable over an X pixmap, and the texture target it binds to.
    ///
    /// It names the backing rather than copying its extent, so a pixmap that
    /// outlives its XID keeps answering through the one record that retained
    /// it, and a GLX pixmap cannot drift from the pixels it wraps. The target
    /// is resolved once here, because the extent that admits it is the extent
    /// at creation.
    Pixmap {
        pixmap: crate::XResourceId,
        texture: crate::XGlxPixmapTexture,
    },
}

#[derive(Debug)]
pub struct XAuthorityRuntime {
    resources: XResourceTable,
    windows: XWindowTable,
    /// The visibility each viewable window was last reported with, so a
    /// hierarchy change reports only what changed (VisibilityNotify).
    visibility_reported: BTreeMap<crate::XResourceId, u8>,
    /// Windows some client selected VisibilityChange on: the only ones
    /// whose occlusion is computed after a hierarchy change.
    visibility_interest: BTreeSet<crate::XResourceId>,
    shm_segments: XShmSegmentTable,
    selections: XSelectionMonitor,
    external_clipboard_offers: BTreeMap<crate::XAtom, crate::XPortalSelectionOffer>,
    pending_clipboard: BTreeMap<sophia_protocol::PortalTransferId, PendingClipboardSelection>,
    clipboard_offers: BTreeMap<ClipboardRecipientKey, crate::clipboard::ClipboardMimeOffer>,
    clipboard_proxies: BTreeMap<crate::XResourceId, ClipboardSelectionProxy>,
    clipboard_recipient_incr: BTreeMap<ClipboardRecipientKey, ClipboardRecipientIncr>,
    clipboard_incr_threshold: usize,
    clipboard_incr_sweeping: bool,
    clipboard_incr: BTreeMap<crate::XResourceId, ClipboardIncr>,
    next_clipboard_proxy: u32,
    xdnd: crate::xdnd::XdndState,
    software_buffers: XSoftwareBufferStore,
    raster_store: XAuthorityRasterStore,
    pending_raster_command: Option<XAuthorityRasterCommand>,
    /// The window a draw is going through the inferiors of, while it runs.
    /// Its buffer then holds what is on screen over its inferiors too, so
    /// presenting it must not lay their stale pixels back over the draw.
    drawing_through: Option<crate::XResourceId>,
    pixmaps: BTreeMap<crate::XResourceId, XPixmapRecord>,
    fonts: BTreeMap<crate::XResourceId, XFontRecord>,
    /// The font path and the faces loaded from it. Indexed once at startup
    /// and never changed by a client request.
    font_catalog: crate::XFontCatalog,
    shm_pixmaps: BTreeMap<crate::XResourceId, XShmPixmapBinding>,
    shm_mappings: BTreeMap<u32, Weak<sophia_sysv_shm::ClientMapping>>,
    /// The live mapping for each attached segment (SysV is mapped lazily).
    ///
    /// Held here rather than on the segment record because a record is cloned
    /// and compared, and a mapping is neither. Dropped when the segment is
    /// detached or its client goes away, which is what unmaps it.
    shm_segment_mappings: BTreeMap<crate::XResourceId, Arc<sophia_sysv_shm::ClientMapping>>,
    /// Descriptors a `CreateSegment` reply still owes its client, held only
    /// until the socket layer puts them on the wire.
    shm_reply_descriptors: BTreeMap<crate::XResourceId, std::os::fd::OwnedFd>,
    dri3_pixmaps: BTreeMap<crate::XResourceId, XDri3PixmapRecord>,
    next_dma_buf_handle: u64,
    dri3_fences: BTreeMap<crate::XResourceId, sophia_protocol::FenceHandle>,
    sync_counters: BTreeMap<crate::XResourceId, i64>,
    xfixes_regions: BTreeMap<crate::XResourceId, Region>,
    render_pictures: BTreeMap<crate::XResourceId, XRenderPictureRecord>,
    retained_pixmap_backings: BTreeMap<crate::XResourceId, XRetainedPixmapBacking>,
    prepared_presents: BTreeMap<TransactionId, XQueuedPresent>,
    present_copy: Option<XPresentCopyInFlight>,
    present_copy_turns: XPresentCopyTurns,
    /// Starts the worker; a field so that tests can have it fail.
    present_copy_spawn: fn(XPresentCopyWork) -> std::io::Result<()>,
    /// Pixels to hand back to the worker, while its images are put in place.
    present_copy_spent: Option<Vec<Arc<Vec<u8>>>>,
    present_copies_given_up: BTreeMap<u64, (std::time::Instant, u64)>,
    prepared_msc_notifies: BTreeMap<TransactionId, XQueuedMscNotify>,
    prepared_present_schedules: BTreeMap<crate::XResourceId, XPreparedWindowSchedule>,
    present_clock_interests: XPresentClockInterests,
    present_timing_statistics: XPresentTimingStatistics,
    present_service_demand: Arc<std::sync::atomic::AtomicBool>,
    present_fence_descriptors: BTreeMap<sophia_protocol::FenceHandle, Arc<OwnedFd>>,
    pub(crate) renderer_buffers: HeldByRenderer,
    pub(crate) renderer_fences: HeldByRenderer,
    next_render_backing: u64,
    /// Renderer registrations owed a release once their backing was dropped.
    ///
    /// Queued rather than released here: the provider call must leave the
    /// runtime lock, and an owed release is retried rather than discarded.
    pending_backing_releases: std::collections::VecDeque<sophia_protocol::BufferHandle>,
    provider_pixmap_backings: std::collections::BTreeSet<sophia_protocol::BufferHandle>,
    /// Per-backing publication state: what it owes, and the one update in the
    /// air for it.
    pixmap_publications: BTreeMap<sophia_protocol::BufferHandle, XPixmapPublication>,
    pixmap_export_handles: BTreeMap<crate::XResourceId, sophia_protocol::BufferHandle>,
    pixmap_publication_targets: BTreeMap<u64, XPixmapPublicationTarget>,
    next_pixmap_publication_target: u64,
    retired_pixmap_registrations: BTreeMap<NamespaceId, Vec<sophia_protocol::BufferHandle>>,
    /// Selection ownerships ended by a window or client going away, waiting to
    /// be told to the watchers that asked about them.
    ///
    /// These transitions happen inside the runtime rather than through a
    /// request of their own, so they are collected here and drained by the
    /// layer that knows who subscribed.
    retired_selection_ownerships: Vec<crate::XSelectionOwnerUpdate>,
    /// Glyph-set resource ids, each naming a shared store. Two ids name one
    /// store after `ReferenceGlyphSet`.
    render_glyphsets: BTreeMap<crate::XResourceId, u64>,
    render_glyph_stores: BTreeMap<u64, XRenderGlyphStore>,
    /// Cursor images a client supplied through RENDER. Stored so the resource
    /// is real and FreeCursor means something; display stays config-driven.
    cursors: BTreeMap<crate::XResourceId, Arc<XCursorObject>>,
    next_cursor_identity: u64,
    cursor_total: Arc<XCursorAccount>,
    cursor_namespaces: BTreeMap<NamespaceId, Arc<XCursorAccount>>,
    window_shapes: BTreeMap<crate::XResourceId, XWindowShapeState>,
    /// Which client is watching which window's shape, mirrored here so the
    /// `InputSelected` reply can be answered from dispatch.
    shape_selections: BTreeSet<(u64, crate::XResourceId)>,
    next_glyph_store: u64,
    next_fence_handle: u64,
    graphics_contexts: XGraphicsContextTable,
    /// What each window is painted with when it becomes viewable. A window
    /// with no entry has an undefined background, which is the protocol's
    /// default and means it is not painted at all.
    window_backgrounds: BTreeMap<crate::XResourceId, crate::XWindowBackground>,
    /// Map paint waits for the client's first frame, even if it changes the attribute meanwhile.
    pending_map_paint: BTreeMap<crate::XResourceId, crate::XWindowBackground>,
    /// A client drew after requesting a map but before policy placed the window.
    early_map_draws: BTreeSet<crate::XResourceId>,
    /// Engine resizes the client has not yet drawn over (t369).
    pending_engine_resizes: BTreeMap<crate::XResourceId, PendingEngineResize>,
    window_visuals: BTreeMap<crate::XResourceId, (u8, u32, crate::XResourceId)>,
    /// A window's win-gravity where it is not NorthWest, the default (t199).
    window_gravities: BTreeMap<crate::XResourceId, u8>,
    window_bit_gravities: BTreeMap<crate::XResourceId, u8>,
    /// The cursor each window asks for, absent when it shows its parent's.
    window_cursors: BTreeMap<(NamespaceId, crate::XResourceId), Arc<XCursorObject>>,
    /// Windows created InputOnly. They take input and geometry requests but
    /// have no pixels, so the drawing family refuses them.
    input_only_windows: BTreeSet<crate::XResourceId>,
    /// Border widths as asked for: read back, never drawn.
    window_allocation: XWindowAllocationState,
    colormaps: BTreeMap<crate::XResourceId, u32>,
    /// One installed map per namespace screen; absence means the default.
    installed_colormaps: BTreeMap<NamespaceId, crate::XResourceId>,
    color_allocations: BTreeMap<(NamespaceId, u64, crate::XResourceId), [BTreeMap<u8, u64>; 3]>,
    glx_contexts: BTreeMap<crate::XResourceId, (NamespaceId, u32, bool)>,
    glx_drawables: BTreeMap<crate::XResourceId, XGlxDrawableRecord>,
    last_cpu_buffer_updates: Vec<AuthorityCpuBufferUpdate>,
    /// A retained CPU image can outlive the frame it supplied.
    cpu_publications: BTreeMap<crate::XResourceId, CpuPublication>,
    /// The windows whose last frame is a buffer of the client's own. What the
    /// CPU path keeps of them is older and must not be shown again.
    client_buffer_frames: BTreeSet<crate::XResourceId>,
    output_topology: OutputTopologySnapshot,
    input_focus: BTreeMap<NamespaceId, (crate::XResourceId, u8)>,
    /// The last-focus-change time, kept per namespace beside the focus it
    /// orders rather than once for the whole server as the protocol
    /// describes it. The protocol has one focus so it has one time; we have
    /// one focus per namespace, and a single shared time would let a change
    /// in one namespace make an honest request in another look stale.
    last_focus_change: BTreeMap<NamespaceId, crate::XTimestamp>,
    /// Focus changes the server made by itself because the focus window
    /// stopped being viewable, oldest first, each as the transition it was.
    ///
    /// Left here for the same reason as the active-window queue below: the
    /// runtime owns the focus and knows when a window stops being viewable,
    /// but it cannot reach a client's socket or its event selections. The
    /// layer that can drains this and generates the FocusIn and FocusOut the
    /// reversion owes.
    focus_reversions: Vec<(NamespaceId, Vec<crate::XFocusTransitionEvent>)>,
    /// Focus changes not yet published as `_NET_ACTIVE_WINDOW`, oldest first.
    /// Left here because the runtime does not hold the property table; the
    /// layer that does drains this after each request or focus command.
    active_window_changes: Vec<(NamespaceId, u32)>,
    #[cfg(unix)]
    private_focus_source: Option<crate::x11_socket::XPrivateFocusRuntimeSource>,
    map_admission: crate::XMapAdmission,
    /// A client places its own mapped toplevels (t189): a host with no
    /// window manager, the conformance host among them. Off wherever a
    /// policy owns placement.
    client_places_toplevels: bool,
    /// Whether the provider keeps pixmap backings a GL client can sample.
    ///
    /// Set once when the frontend is built and never again: `GetFBConfigs` and
    /// `QueryExtensionsString` are answered once per client, so a value that
    /// moved would leave clients holding configurations no longer honoured.
    pixmap_textures_supported: bool,
    dma_buf_import_formats: Option<BTreeMap<u32, Vec<u64>>>,
    device_connections: BTreeMap<u64, Option<std::sync::Arc<crate::XServerFrontendDeviceBundle>>>,
    xkb_keymap: crate::XkbKeymapSnapshot,
    input_authority: Arc<Mutex<crate::XInputAuthorityState>>,
    /// Advisory: what a client set and reads back, acted on by nothing here.
    controls: crate::XServerControls,
    /// The core keyboard mapping clients read and may rewrite; starts as
    /// the snapshot's.
    keyboard_map: crate::XCoreKeyboardMap,
}

impl Default for XAuthorityRuntime {
    fn default() -> Self {
        let keymap = crate::XkbKeymapSnapshot::new(&crate::XkbRmlvoConfig::default())
            .expect("the deterministic default XKB keymap must compile");
        let keyboard_map = crate::XCoreKeyboardMap::from_snapshot(&keymap);
        Self {
            resources: Default::default(),
            windows: Default::default(),
            visibility_reported: BTreeMap::new(),
            visibility_interest: BTreeSet::new(),
            shm_segments: Default::default(),
            selections: Default::default(),
            external_clipboard_offers: Default::default(),
            pending_clipboard: Default::default(),
            clipboard_offers: Default::default(),
            clipboard_proxies: Default::default(),
            clipboard_recipient_incr: Default::default(),
            clipboard_incr_threshold: X_CLIPBOARD_INCR_THRESHOLD_BYTES,
            clipboard_incr_sweeping: false,
            clipboard_incr: Default::default(),
            next_clipboard_proxy: 0,
            xdnd: Default::default(),
            software_buffers: Default::default(),
            raster_store: Default::default(),
            pending_raster_command: None,
            drawing_through: None,
            pixmaps: Default::default(),
            fonts: Default::default(),
            font_catalog: crate::XFontCatalog::builtin_only(),
            shm_pixmaps: Default::default(),
            shm_mappings: Default::default(),
            shm_segment_mappings: Default::default(),
            shm_reply_descriptors: Default::default(),
            dri3_pixmaps: Default::default(),
            next_dma_buf_handle: 1,
            dri3_fences: Default::default(),
            sync_counters: Default::default(),
            xfixes_regions: Default::default(),
            render_pictures: Default::default(),
            retained_pixmap_backings: Default::default(),
            prepared_presents: Default::default(),
            present_copy: None,
            present_copy_turns: Default::default(),
            present_copy_spawn: spawn_present_copy,
            present_copy_spent: None,
            present_copies_given_up: Default::default(),
            prepared_msc_notifies: Default::default(),
            prepared_present_schedules: Default::default(),
            present_clock_interests: Default::default(),
            present_timing_statistics: Default::default(),
            present_service_demand: Default::default(),
            present_fence_descriptors: Default::default(),
            renderer_buffers: Default::default(),
            renderer_fences: Default::default(),
            pending_backing_releases: Default::default(),
            provider_pixmap_backings: Default::default(),
            pixmap_publications: Default::default(),
            pixmap_export_handles: Default::default(),
            pixmap_publication_targets: Default::default(),
            next_pixmap_publication_target: 1,
            retired_pixmap_registrations: Default::default(),
            retired_selection_ownerships: Default::default(),
            next_render_backing: u64::from(u32::MAX) + 1,
            render_glyphsets: Default::default(),
            render_glyph_stores: Default::default(),
            cursors: Default::default(),
            next_cursor_identity: 0,
            cursor_total: Default::default(),
            cursor_namespaces: Default::default(),
            window_shapes: Default::default(),
            shape_selections: Default::default(),
            next_glyph_store: 1,
            next_fence_handle: 1,
            graphics_contexts: Default::default(),
            window_backgrounds: Default::default(),
            pending_map_paint: Default::default(),
            early_map_draws: Default::default(),
            pending_engine_resizes: Default::default(),
            window_visuals: Default::default(),
            window_gravities: Default::default(),
            window_bit_gravities: Default::default(),
            window_cursors: Default::default(),
            input_only_windows: Default::default(),
            window_allocation: Default::default(),
            colormaps: Default::default(),
            installed_colormaps: Default::default(),
            color_allocations: Default::default(),
            glx_contexts: Default::default(),
            glx_drawables: Default::default(),
            last_cpu_buffer_updates: Vec::new(),
            cpu_publications: BTreeMap::new(),
            client_buffer_frames: BTreeSet::new(),
            output_topology: OutputTopologySnapshot::deterministic(),
            input_focus: Default::default(),
            last_focus_change: Default::default(),
            focus_reversions: Vec::new(),
            active_window_changes: Vec::new(),
            #[cfg(unix)]
            private_focus_source: None,
            map_admission: crate::XMapAdmission::Immediate,
            client_places_toplevels: false,
            pixmap_textures_supported: false,
            dma_buf_import_formats: None,
            device_connections: BTreeMap::new(),
            xkb_keymap: keymap,
            input_authority: Arc::new(Mutex::new(crate::XInputAuthorityState::default())),
            controls: crate::XServerControls::default(),
            keyboard_map,
        }
    }
}

impl XAuthorityRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_xkb_config(
        config: &crate::XkbRmlvoConfig,
    ) -> Result<Self, crate::XkbKeyboardError> {
        let keymap = crate::XkbKeymapSnapshot::new(config)?;
        Ok(Self {
            keyboard_map: crate::XCoreKeyboardMap::from_snapshot(&keymap),
            xkb_keymap: keymap,
            ..Self::default()
        })
    }

    pub const fn xkb_keymap(&self) -> &crate::XkbKeymapSnapshot {
        &self.xkb_keymap
    }

    pub const fn keyboard_map(&self) -> &crate::XCoreKeyboardMap {
        &self.keyboard_map
    }

    pub const fn keyboard_map_mut(&mut self) -> &mut crate::XCoreKeyboardMap {
        &mut self.keyboard_map
    }

    pub const fn controls(&self) -> &crate::XServerControls {
        &self.controls
    }

    pub const fn controls_mut(&mut self) -> &mut crate::XServerControls {
        &mut self.controls
    }

    pub fn set_policy_map_deferred(&mut self, deferred: bool) {
        self.set_map_admission(crate::XMapAdmission::from_deferred(deferred));
    }

    pub(crate) fn set_map_admission(&mut self, admission: crate::XMapAdmission) {
        self.map_admission = admission;
    }

    pub fn set_client_toplevel_placement(&mut self, client_places: bool) {
        self.client_places_toplevels = client_places;
    }

    pub fn set_pixmap_textures_supported(&mut self, supported: bool) {
        self.pixmap_textures_supported = supported;
    }

    pub const fn pixmap_textures_supported(&self) -> bool {
        self.pixmap_textures_supported
    }

    pub fn input_authority_mut(&self) -> MutexGuard<'_, crate::XInputAuthorityState> {
        self.input_authority
            .lock()
            .expect("X11 input authority lock poisoned")
    }

    pub fn set_input_authority(
        &mut self,
        input_authority: Arc<Mutex<crate::XInputAuthorityState>>,
    ) {
        self.input_authority = input_authority;
    }

    pub(crate) fn shared_input_authority(&self) -> Arc<Mutex<crate::XInputAuthorityState>> {
        self.input_authority.clone()
    }

    pub fn with_output_topology(
        output_topology: OutputTopologySnapshot,
    ) -> Result<Self, OutputTopologyError> {
        output_topology.validate()?;
        Ok(Self {
            output_topology,
            ..Self::default()
        })
    }

    /// Index a font path into this runtime's catalog.
    ///
    /// Done once, at construction, from session configuration. The catalog is
    /// never reindexed afterwards, so a directory changing underneath a
    /// running session cannot change what a client resolves.
    pub fn index_font_path(&mut self, font_path: &[std::path::PathBuf]) {
        self.font_catalog = crate::XFontCatalog::index(font_path);
    }

    pub fn with_output_topology_and_xkb_config(
        output_topology: OutputTopologySnapshot,
        xkb_config: &crate::XkbRmlvoConfig,
    ) -> Result<Self, String> {
        output_topology
            .validate()
            .map_err(|error| format!("invalid Engine output topology: {error:?}"))?;
        let keymap = crate::XkbKeymapSnapshot::new(xkb_config)
            .map_err(|error| format!("invalid XKB configuration: {error}"))?;
        Ok(Self {
            output_topology,
            keyboard_map: crate::XCoreKeyboardMap::from_snapshot(&keymap),
            xkb_keymap: keymap,
            ..Self::default()
        })
    }

    pub fn output_topology(&self) -> &OutputTopologySnapshot {
        &self.output_topology
    }

    pub fn update_output_topology(
        &mut self,
        output_topology: OutputTopologySnapshot,
    ) -> Result<bool, OutputTopologyError> {
        output_topology.validate()?;
        if output_topology.generation <= self.output_topology.generation {
            return Ok(false);
        }
        self.output_topology = output_topology;
        Ok(true)
    }

    pub fn begin_dispatch(&mut self) {
        self.last_cpu_buffer_updates.clear();
        self.pending_raster_command = None;
    }

    /// Takes every immutable CPU-buffer mutation produced by one authority
    /// dispatch. A surface transaction may publish multiple density variants,
    /// so dispatch ownership is a bounded ordered collection rather than a
    /// singleton side channel.
    pub fn take_cpu_buffer_updates(&mut self) -> Vec<AuthorityCpuBufferUpdate> {
        core::mem::take(&mut self.last_cpu_buffer_updates)
    }

    /// Compatibility accessor for direct runtime tests and single-buffer
    /// callers. Production dispatch uses [`Self::take_cpu_buffer_updates`].
    pub fn take_cpu_buffer_update(&mut self) -> Option<AuthorityCpuBufferUpdate> {
        if self.last_cpu_buffer_updates.is_empty() {
            None
        } else {
            Some(self.last_cpu_buffer_updates.remove(0))
        }
    }

    pub fn apply(&mut self, request: XAuthorityRequestPacket) -> XAuthorityResponsePacket {
        match self.apply_checked(&request) {
            Ok(response) => response,
            Err(error) => {
                let mut response = XAuthorityResponsePacket::rejected(request.transaction, error);
                if let XAuthorityRequestKind::RequestSelection {
                    requestor,
                    selection,
                    target,
                    time,
                    transfer,
                    ..
                } = request.kind
                {
                    response
                        .selection_artifacts
                        .push(XAuthoritySelectionArtifact::Failure(
                            clipboard_selection_failure_notify(ClipboardSelectionFailureRequest {
                                transfer,
                                requestor,
                                selection,
                                target,
                                time,
                            }),
                        ));
                }
                response
            }
        }
    }

    fn apply_checked(
        &mut self,
        request: &XAuthorityRequestPacket,
    ) -> Result<XAuthorityResponsePacket, XAuthorityRuntimeError> {
        let mut response = XAuthorityResponsePacket::accepted(request.transaction);

        match &request.kind {
            XAuthorityRequestKind::CreateWindow {
                window,
                surface,
                geometry,
                constraints,
                generation,
            } => {
                self.resources.insert(
                    *window,
                    XResourceKind::Window,
                    request.namespace,
                    *generation,
                )?;
                if let Some(surface) = self.windows.apply(XWindowLifecycleEvent::Created {
                    id: *window,
                    surface: *surface,
                    namespace: request.namespace,
                    geometry: *geometry,
                    constraints: *constraints,
                    generation: *generation,
                })? {
                    response.surfaces.push(surface);
                }
            }
            XAuthorityRequestKind::MapWindow { window, generation } => {
                self.resources
                    .lookup(request.namespace, *window, XResourceKind::Window)?;
                let role = self
                    .windows
                    .get(*window)
                    .ok_or(XAuthorityRuntimeError::UnknownResource)?
                    .presentation_role();
                let event = if role == sophia_protocol::SurfacePresentationRole::ClientPositioned
                    || self.map_admission == crate::XMapAdmission::Immediate
                {
                    XWindowLifecycleEvent::Mapped {
                        id: *window,
                        generation: *generation,
                    }
                } else {
                    XWindowLifecycleEvent::PolicyPending {
                        id: *window,
                        generation: *generation,
                    }
                };
                if let Some(surface) = self.windows.apply(event)? {
                    response.surfaces.push(surface);
                    self.paint_mapped_subtree(request.namespace, *window);
                    self.publish_mapped_children(request.namespace, &mut response);
                }
            }
            XAuthorityRequestKind::PresentPixmap {
                window,
                pixmap,
                damage,
                previous_committed_generation,
                timeout_msec,
            } => {
                let mut transaction = surface_transaction_from_drawing_update(
                    &self.windows,
                    XDrawingUpdate::present_pixmap(
                        request.transaction,
                        request.namespace,
                        *window,
                        *pixmap,
                        damage.clone(),
                        *previous_committed_generation,
                        *timeout_msec,
                    ),
                )?;
                transaction.input_region =
                    match self.effective_shape(*window, crate::X_SHAPE_KIND_INPUT) {
                        (true, rects) => Some(Region { rects }),
                        (false, _) => None,
                    };
                self.windows
                    .advance_generation(*window, *previous_committed_generation)?;
                self.retire_window_frame(*window);
                let mut updates = core::mem::take(&mut self.last_cpu_buffer_updates);
                self.send_unheld_buffers_whole(*window, &transaction, &mut updates);
                self.last_cpu_buffer_updates = updates;
                response.transactions.push(transaction);
            }
            XAuthorityRequestKind::SetSelectionOwner {
                selection,
                owner,
                timestamp,
                selection_timestamp,
                kind,
            } => {
                if let Some(owner) = owner {
                    self.resources
                        .lookup(request.namespace, *owner, XResourceKind::Window)?;
                }
                // "If the specified time is earlier than the current
                // last-change time of the specified selection ... the request
                // has no effect on the selection."
                if let Some(previous) = self.selections.current_owner_for_selection(*selection)
                    && *timestamp < previous.timestamp
                {
                    return Ok(response);
                }
                let update = self.selections.apply_event_in_namespace(
                    XSelectionEvent {
                        selection: *selection,
                        owner: *owner,
                        timestamp: *timestamp,
                        selection_timestamp: *selection_timestamp,
                        kind: *kind,
                    },
                    &self.windows,
                    Some(request.namespace),
                );
                if let Some(previous_owner) = update.previous.and_then(|record| record.owner)
                    && Some(previous_owner) != *owner
                {
                    response
                        .selection_artifacts
                        .push(XAuthoritySelectionArtifact::Clear {
                            owner: previous_owner,
                            selection: *selection,
                            time: *timestamp,
                        });
                }
                self.external_clipboard_offers.remove(selection);
                self.clipboard_offers.retain(|(_, _, s), _| s != selection);
            }
            XAuthorityRequestKind::RequestSelection {
                requestor,
                selection,
                target,
                target_name,
                property,
                time,
                transfer,
            } => {
                self.resources
                    .lookup(request.namespace, *requestor, XResourceKind::Window)?;
                let selection_request = crate::XSelectionRequest {
                    requestor: *requestor,
                    selection: *selection,
                    target: *target,
                    target_name: target_name.clone(),
                    property: *property,
                    time: *time,
                };
                let external = self
                    .external_clipboard_offers
                    .get(selection)
                    .copied()
                    .filter(|_| {
                        self.selection_owner(request.namespace, *selection)
                            .is_none()
                    });
                let offer = self
                    .clipboard_offers
                    .get(&(request.namespace, *requestor, *selection));
                let dispatch = if let Some(offer) = external {
                    self.prepare_external_clipboard_request(
                        request.namespace,
                        selection_request,
                        *transfer,
                        offer,
                    )?
                } else {
                    crate::clipboard::prepare_clipboard_selection_request(
                        selection_request,
                        &self.selections,
                        &self.windows,
                        *transfer,
                        offer,
                    )?
                };
                match dispatch {
                    ClipboardSelectionDispatch::SameNamespace(request) => response
                        .selection_artifacts
                        .push(XAuthoritySelectionArtifact::Request(request)),
                    ClipboardSelectionDispatch::CrossNamespace {
                        portal_request,
                        command,
                    } => {
                        if self.pending_clipboard.len() >= 64 {
                            return Err(crate::ClipboardSelectionRequestError::Portal(
                                sophia_portal::PortalError::CapacityExceeded,
                            )
                            .into());
                        }
                        let offer = matches!(
                            portal_request.request.target,
                            sophia_portal::ClipboardTarget::Mime(_)
                        )
                        .then(|| offer.cloned())
                        .flatten();
                        self.pending_clipboard.insert(
                            *transfer,
                            PendingClipboardSelection {
                                namespace: request.namespace,
                                portal_request,
                                byte_order: XByteOrder::LittleEndian,
                                external_source: external.is_some(),
                                delivering: false,
                                client: None,
                                offer,
                                drag: None,
                            },
                        );
                        if let Some(command) = XAuthorityPortalCommand::from_portal_command(command)
                        {
                            response.portal_commands.push(command);
                        }
                    }
                }
            }
        }

        Ok(response)
    }
}
