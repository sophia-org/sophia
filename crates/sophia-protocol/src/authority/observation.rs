//! What an authority reports to the session after serving its clients.
use std::os::fd::OwnedFd;
use std::sync::Arc;

use crate::{
    AuthorityClientId, AuthorityCpuBufferUpdate, AuthorityLocalId,
    AuthoritySurfaceRouteObservation, LayoutNodeKind, Rect, SurfaceConstraints, SurfaceId,
    SurfaceOutputReservations, SurfacePlacementPreference, SurfacePresentationIntent,
    SurfacePresentationRole, SurfaceTransaction, TransactionId,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityProtocolErrorObservation {
    pub code: u8,
    pub sequence: u16,
    pub minor_code: u16,
    pub major_code: u8,
}

/// Privacy-preserving metadata change evidence. Protocol object IDs and value
/// bytes remain inside the X frontend; the session sees only the established
/// property name and bounded byte length.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityMetadataObservation {
    pub property_name: String,
    pub byte_len: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthoritySurfacePresentationObservation {
    pub surface: SurfaceId,
    pub role: SurfacePresentationRole,
    pub kind: LayoutNodeKind,
    pub placement_preference: SurfacePlacementPreference,
    pub owner: Option<SurfaceId>,
    pub stack_rank: u32,
    pub mapped: bool,
    pub geometry: Rect,
    pub constraints: SurfaceConstraints,
    pub generation: u64,
}

/// Where one surface answers the pointer from now on, `None` for all of it.
///
/// Said on its own when a client changes only this: the surface keeps its
/// pixels and its generation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthoritySurfaceInputRegion {
    pub surface: SurfaceId,
    pub region: Option<crate::Region>,
}

#[derive(Clone, Debug)]
pub struct AuthorityDmaBufRegistration {
    pub pixmap: AuthorityLocalId,
    pub descriptor: crate::DmaBufDescriptor,
    pub plane_fds: Vec<Arc<OwnedFd>>,
}

impl PartialEq for AuthorityDmaBufRegistration {
    fn eq(&self, other: &Self) -> bool {
        self.pixmap == other.pixmap
            && self.descriptor == other.descriptor
            && self.plane_fds.len() == other.plane_fds.len()
    }
}

impl Eq for AuthorityDmaBufRegistration {}

#[derive(Clone, Debug)]
pub struct AuthorityFenceRegistration {
    pub fence: AuthorityLocalId,
    pub handle: crate::FenceHandle,
    pub initially_triggered: bool,
    pub fd: Arc<OwnedFd>,
}

impl PartialEq for AuthorityFenceRegistration {
    fn eq(&self, other: &Self) -> bool {
        self.fence == other.fence
            && self.handle == other.handle
            && self.initially_triggered == other.initially_triggered
    }
}

impl Eq for AuthorityFenceRegistration {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityObservedTransactionBatch {
    /// The frontend connection that caused this batch, when the source is an
    /// X11 socket dispatch. Direct authority dispatches have no connection and
    /// therefore retain `None`.
    pub client: Option<AuthorityClientId>,
    /// Session-issued admission facts for the causing frontend connection.
    /// Engine may compare these opaque identities but receives no X resource ID.
    pub admission: Option<crate::ClientAdmissionContext>,
    /// Frontend-owned routes for live surfaces named by this observation.
    /// These remain stable when another classic-shared client causes the
    /// transaction.
    pub surface_routes: Vec<AuthoritySurfaceRouteObservation>,
    pub transaction: TransactionId,
    pub transactions: Vec<SurfaceTransaction>,
    /// Protocol-neutral presentation facts reduced from authority-private
    /// window attributes. Raw X11 object IDs remain inside the frontend.
    pub surface_presentations: Vec<AuthoritySurfacePresentationObservation>,
    /// Lifecycle edges for policy admission. These are distinct from the
    /// current-state snapshots above so duplicate observations cannot be
    /// mistaken for new presentation requests.
    pub presentation_intents: Vec<SurfacePresentationIntent>,
    /// Frontend-confirmed surface lifetimes that ended in this batch.
    pub removed_surfaces: Vec<SurfaceId>,
    /// Complete output-reservation snapshots for surfaces changed by this
    /// batch. Empty reservations explicitly clear a previous snapshot.
    pub surface_output_reservations: Vec<SurfaceOutputReservations>,
    pub cpu_buffer_updates: Vec<AuthorityCpuBufferUpdate>,
    /// Exact identities for authority-generated raster responses in this
    /// batch. Ordinary client request batches leave this empty.
    pub raster_responses: Vec<crate::SurfaceRasterResponseIdentity>,
    /// Input regions that changed without a transaction to carry them.
    pub input_regions: Vec<AuthoritySurfaceInputRegion>,
    pub dma_buf_registrations: Vec<AuthorityDmaBufRegistration>,
    pub fence_registrations: Vec<AuthorityFenceRegistration>,
    pub present_submissions: Vec<crate::AuthorityPresentSubmission>,
    pub software_present_submissions: Vec<crate::AuthoritySoftwarePresentSubmission>,
    pub released_dma_bufs: Vec<crate::BufferHandle>,
    pub released_fences: Vec<crate::FenceHandle>,
    /// Reduced protocol errors. Resource IDs and request payloads deliberately
    /// remain inside the X frontend boundary.
    pub protocol_errors: Vec<AuthorityProtocolErrorObservation>,
    pub expected_protocol_errors: Vec<AuthorityProtocolErrorObservation>,
    pub metadata: Vec<AuthorityMetadataObservation>,
    /// Privacy-preserving core selection operation witnesses.
    pub selection_owner_change: bool,
    pub selection_conversion: bool,
    /// What the pointer should show over one surface, when that changed or
    /// was asked again. Selected by the surface it names: `client` above is
    /// who caused a batch and proves nothing about who owns the pointer.
    pub pointer_cursor: Option<crate::AuthorityPointerCursor>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityPresentSubmission {
    pub transaction: TransactionId,
    pub surface: SurfaceId,
    pub buffer: crate::BufferHandle,
    pub x_offset: i32,
    pub y_offset: i32,
    pub acquire_fence: Option<crate::FenceHandle>,
    pub idle_fence: Option<crate::FenceHandle>,
}

/// A complete software Present whose immutable pixels travel as a CPU buffer.
///
/// The renderer does not need an X pixmap or DMA-BUF identity, but the
/// presentation lifecycle still owns acquire/idle fences and page-flip-paced
/// Complete/Idle feedback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthoritySoftwarePresentSubmission {
    pub transaction: TransactionId,
    pub surface: SurfaceId,
    pub acquire_fence: Option<crate::FenceHandle>,
    pub idle_fence: Option<crate::FenceHandle>,
}
