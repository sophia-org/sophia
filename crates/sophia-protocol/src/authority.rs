//! Records an application authority exchanges with the session.
//!
//! The X authority is the first implementor. Nothing here names an X11
//! object: identities are opaque and each record stays passive data.
mod control;
pub mod cpu_buffer;
mod cursor;
mod injection;
mod observation;
mod present_clock;
mod surface_routes;

use std::time::Instant;

pub use control::*;
pub use cursor::*;
pub use injection::*;
pub use observation::*;
pub use present_clock::*;
pub use surface_routes::*;

pub use cpu_buffer::{
    AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS, AuthorityCpuBufferPatch, AuthorityCpuBufferPatchBatch,
    AuthorityCpuBufferPatchRegion, AuthorityCpuBufferSnapshot, AuthorityCpuBufferUpdate,
};

use crate::{
    ApplicationRouteLeaseIdentity, ClientAdmissionContext, RoutedInputRequest, SurfaceId,
    TransactionId,
};

/// Monotonically assigned identity for one live application connection.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AuthorityClientId(u64);

impl AuthorityClientId {
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Transport provenance assigned by the frontend owner, never by a client.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AuthorityListenerId(pub u32);

impl AuthorityListenerId {
    pub const PRIMARY: Self = Self(0);
}

/// Cached explicit import layouts measured on the provider's fixed device.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityDmaBufImportFormat {
    pub format: u32,
    pub modifiers: Vec<u64>,
}

/// Exact render-node identity after the backend has normalized card to render.
/// Equality is conservative evidence; a device number alone is not sufficient.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityRenderDeviceIdentity {
    pub device: u64,
    pub inode: u64,
    pub device_number: u64,
}

/// Where a routed event came from, kept beside it to the point of delivery.
///
/// A synthetic event lands exactly where a physical one would, on the focused
/// surface of the namespace it was raised in. What this decides is what may
/// NOT be done with the event: routing consults it only to keep a key in the
/// window that Session chose. The reserved emergency chord is refused to a synthetic source
/// on the shared path, as the private executor already refuses it on its own,
/// and evidence can say which events a hand produced and which a client did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityRoutedInputOrigin {
    /// A seat device, through the session's own input phase.
    Physical,
    /// A key of a seat device that no focus or grab of a client may take out
    /// of the routed surface.
    PhysicalKept,
    /// An admitted client, through its authority's injection path.
    Synthetic,
}

/// Protocol-neutral physical input after Engine hit-testing and focus policy.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthorityRoutedInput {
    pub request: RoutedInputRequest,
    pub route_lease: Option<ApplicationRouteLeaseIdentity>,
    pub delivery: Option<AuthorityInputDeliveryId>,
    pub mode: AuthorityRoutedInputMode,
    pub origin: AuthorityRoutedInputOrigin,
    /// The layout selected on the seat before this key. The authority saw only
    /// the keys routed to it, so a layout chosen in a launcher or by a consumed
    /// shortcut reaches it here. `None` leaves the authority's own.
    pub seat_layout: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityRouteLeaseUpdateKind {
    Confirmed,
    Rejected,
    Released,
}

/// Sanitized frontend observation for one Engine-issued application lease.
/// Authority-local object IDs and connection IDs never cross this boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityRouteLeaseUpdate {
    pub identity: ApplicationRouteLeaseIdentity,
    pub target_surface: SurfaceId,
    pub admission: ClientAdmissionContext,
    pub kind: AuthorityRouteLeaseUpdateKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityRouteLeaseRelease {
    pub identity: ApplicationRouteLeaseIdentity,
    /// The `frontend_sequence` of the oldest lease that ends with this one.
    pub run_start: u64,
    pub admission: ClientAdmissionContext,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityRoutedInputMode {
    Deliver,
    Repeat,
    StateOnly,
    /// A pointer position for cursor resolution alone, in the cursor
    /// context of this generation. State only: the authority delivers no
    /// motion or crossing, moves no focus and takes no lease for it.
    PointerCursorContext {
        generation: u64,
    },
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AuthorityInputDeliveryId(u64);

impl AuthorityInputDeliveryId {
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// The frontend-owned route for one live Engine surface.
///
/// `AuthorityObservedTransactionBatch::client` names the connection that
/// caused a request. That actor may legally operate on another client's
/// surface in a classic shared namespace, so consumers must use this record
/// for input, control, and metadata ownership instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthoritySurfaceRouteObservation {
    pub surface: SurfaceId,
    pub client: AuthorityClientId,
    pub admission: Option<ClientAdmissionContext>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityClientMetadataCandidate {
    /// The frontend client that owns the candidate's surface route.
    pub client: AuthorityClientId,
    pub candidate: crate::ReducedMetadataCandidate,
}

/// An advisory DRM device number. It grants no device access or import rights.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityDrmDeviceHint {
    pub major: u32,
    pub minor: u32,
}

/// Opaque native allocation context observed for one output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityAllocationContext {
    pub generation: u64,
    pub output: crate::OutputId,
}

/// Renderer-qualified allocation preferences for one exact surface incarnation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityAllocationPreference {
    pub surface: SurfaceId,
    pub device: AuthorityDrmDeviceHint,
    pub identity: Option<crate::AuthorityRenderDeviceIdentity>,
    pub context: Option<AuthorityAllocationContext>,
    pub formats: Vec<crate::AuthorityDmaBufImportFormat>,
}

/// Complete replacement, ordered independently from the immutable screen contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityAllocationPreferences {
    pub generation: u64,
    pub topology_generation: u64,
    pub windows: Vec<AuthorityAllocationPreference>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityAllocationUpdate {
    Applied,
    Stale,
    Invalid,
}

/// Retired layout facts compared with the current frontend allocation state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityLayoutComparison {
    pub surface: SurfaceId,
    pub buffer: crate::BufferHandle,
    pub format: u32,
    pub original_modifier: u64,
    pub alternative_modifier: u64,
    pub preference_generation: u64,
    pub topology_generation: u64,
    pub native_context: AuthorityAllocationContext,
    pub device_identity: crate::AuthorityRenderDeviceIdentity,
    pub geometry: crate::Rect,
}

/// Informational comparison result; it grants no permission or protocol mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityLayoutComparisonResult {
    Matched,
    Rejected,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AuthorityExplicitPointerGrabRequestId(u64);

impl AuthorityExplicitPointerGrabRequestId {
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityExplicitPointerGrabAnchor {
    Surface(SurfaceId),
    AdmissionDefault,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityExplicitPointerGrabRequestKind {
    Prepare {
        anchor: AuthorityExplicitPointerGrabAnchor,
        replaces: Option<ApplicationRouteLeaseIdentity>,
        after_observation: Option<TransactionId>,
        control_epoch: u64,
    },
    Activate {
        identity: ApplicationRouteLeaseIdentity,
    },
    BeginRelease {
        identity: ApplicationRouteLeaseIdentity,
    },
    FinishRelease {
        identity: ApplicationRouteLeaseIdentity,
    },
    Abort {
        identity: ApplicationRouteLeaseIdentity,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityExplicitPointerGrabRequest {
    pub id: AuthorityExplicitPointerGrabRequestId,
    pub admission: ClientAdmissionContext,
    pub kind: AuthorityExplicitPointerGrabRequestKind,
    pub deadline: Instant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityExplicitPointerGrabRejection {
    AlreadyOwned,
    NotViewable,
    Stale,
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityExplicitPointerGrabResponse {
    Prepared(ApplicationRouteLeaseIdentity),
    Activated,
    ReleaseReady,
    Released,
    Aborted,
    Rejected(AuthorityExplicitPointerGrabRejection),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityOutputUpdateOutcome {
    Applied {
        generation: u64,
        /// Change records queued to subscribed live clients by the routed
        /// service. Direct frontend updates retain zero.
        notifications: usize,
    },
    RejectedStale {
        generation: u64,
    },
    RejectedInvalid {
        generation: u64,
        error: crate::OutputTopologyError,
    },
}
