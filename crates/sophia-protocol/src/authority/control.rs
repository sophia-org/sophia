//! Commands the session sends an authority, and how each one ended.
use crate::{
    AuthorityClientId, AuthorityInputDeliveryId, ClientAdmissionId, Rect, SurfaceId, TransactionId,
};

/// How one routed input event ended.
///
/// `EpochRevoked` is deliberately apart from `RouteRejected`. A security epoch
/// advance is the session closing its own input boundary -- for a topology
/// change, a policy change, or a seat handover -- and every event it revokes
/// was revoked on purpose. `RouteRejected` means this event could not be
/// routed: no resolvable window, an unmappable button, a client whose queue is
/// full. The first is the session working; the second is a fault. Collapsing
/// them cost a live session, which ended because the pointer happened to move
/// while an output policy change closed the epoch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityInputDeliveryOutcome {
    Flushed,
    TargetGone,
    EpochRevoked,
    RouteRejected,
    WriteFailed,
    ClientDisconnected,
    TimedOut,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityClientInputDelivery {
    pub client: AuthorityClientId,
    pub delivery: AuthorityInputDeliveryId,
    pub outcome: AuthorityInputDeliveryOutcome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityControlCommand {
    PublishMetadataRule {
        transaction: TransactionId,
        surface: SurfaceId,
        rule: crate::MetadataDisclosureRule,
    },
    AdmitSurface {
        transaction: TransactionId,
        surface: SurfaceId,
        geometry: Rect,
    },
    ConfigureSurface {
        transaction: TransactionId,
        surface: SurfaceId,
        geometry: Rect,
    },
    SetPresentationState {
        transaction: TransactionId,
        surface: SurfaceId,
        state: crate::PolicyPresentationState,
    },
    RestorePresentationState {
        transaction: TransactionId,
        surface: SurfaceId,
        state: crate::PolicyPresentationState,
    },
    FocusSurface {
        transaction: TransactionId,
        surface: SurfaceId,
    },
    ClearFocus {
        transaction: TransactionId,
        surface: SurfaceId,
    },
    CloseSurface {
        transaction: TransactionId,
        surface: SurfaceId,
    },
    /// As `CloseSurface`, but a client that cannot be asked is left alone and
    /// the answer is `UnsupportedProtocol`.
    AskToClose {
        transaction: TransactionId,
        surface: SurfaceId,
    },
    WithdrawSurface {
        transaction: TransactionId,
        surface: SurfaceId,
    },
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AuthorityControlKind {
    PublishMetadataRule,
    AdmitSurface,
    ConfigureSurface,
    SetPresentationState,
    RestorePresentationState,
    FocusSurface,
    ClearFocus,
    CloseSurface,
    AskToClose,
    WithdrawSurface,
}

impl AuthorityControlCommand {
    pub const fn kind(self) -> AuthorityControlKind {
        match self {
            Self::PublishMetadataRule { .. } => AuthorityControlKind::PublishMetadataRule,
            Self::AdmitSurface { .. } => AuthorityControlKind::AdmitSurface,
            Self::ConfigureSurface { .. } => AuthorityControlKind::ConfigureSurface,
            Self::SetPresentationState { .. } => AuthorityControlKind::SetPresentationState,
            Self::RestorePresentationState { .. } => AuthorityControlKind::RestorePresentationState,
            Self::FocusSurface { .. } => AuthorityControlKind::FocusSurface,
            Self::ClearFocus { .. } => AuthorityControlKind::ClearFocus,
            Self::CloseSurface { .. } => AuthorityControlKind::CloseSurface,
            Self::AskToClose { .. } => AuthorityControlKind::AskToClose,
            Self::WithdrawSurface { .. } => AuthorityControlKind::WithdrawSurface,
        }
    }

    pub const fn transaction(self) -> TransactionId {
        match self {
            Self::PublishMetadataRule { transaction, .. }
            | Self::AdmitSurface { transaction, .. }
            | Self::ConfigureSurface { transaction, .. }
            | Self::SetPresentationState { transaction, .. }
            | Self::RestorePresentationState { transaction, .. }
            | Self::FocusSurface { transaction, .. }
            | Self::ClearFocus { transaction, .. }
            | Self::CloseSurface { transaction, .. }
            | Self::AskToClose { transaction, .. }
            | Self::WithdrawSurface { transaction, .. } => transaction,
        }
    }

    pub const fn surface(self) -> SurfaceId {
        match self {
            Self::PublishMetadataRule { surface, .. }
            | Self::AdmitSurface { surface, .. }
            | Self::ConfigureSurface { surface, .. }
            | Self::SetPresentationState { surface, .. }
            | Self::RestorePresentationState { surface, .. }
            | Self::FocusSurface { surface, .. }
            | Self::ClearFocus { surface, .. }
            | Self::CloseSurface { surface, .. }
            | Self::AskToClose { surface, .. }
            | Self::WithdrawSurface { surface, .. } => surface,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityClientControlCommand {
    pub client: AuthorityClientId,
    pub command: AuthorityControlCommand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityControlOutcome {
    Delivered,
    ClientGone,
    UnknownSurface,
    /// The exact focus target exists but is no longer viewable.
    TargetNotViewable,
    /// The window admission or issuing client's admission is no longer available.
    AdmissionWithdrawn,
    /// A newer focus claim already owns the authority.
    Superseded,
    InvalidSize,
    AuthorityRejected,
    UnsupportedProtocol,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityControlAck {
    pub kind: AuthorityControlKind,
    pub transaction: TransactionId,
    pub surface: SurfaceId,
    pub outcome: AuthorityControlOutcome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityClientControlAck {
    pub client: AuthorityClientId,
    pub acknowledgement: AuthorityControlAck,
}

/// A one-way instruction from the session to an authority's service loop.
///
/// The two acknowledged updates are not here: their payloads are
/// `OutputTopologySnapshot` and `AuthorityAllocationPreferences`, and the
/// transport that carries them pairs each with its reply channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityServiceCommand {
    StopAccepting,
    /// Close admission and client streams, but preserve ordered authority
    /// egress until accepted requests and resource teardown have drained.
    DrainAndDisconnect,
    /// Emergency cancellation after the owner's bounded drain has expired.
    StopAndDisconnect,
    RevokeAdmission {
        admission: ClientAdmissionId,
    },
}

/// One routed input delivery the frontend admitted and has not yet settled.
#[derive(Clone, Copy, Debug)]
pub struct AuthorityInputDeliveryTicket {
    pub delivery: AuthorityInputDeliveryId,
    pub surface: crate::SurfaceId,
    pub seat: crate::SeatId,
    pub control_epoch: u64,
    pub admitted_at: std::time::Instant,
    pub client: Option<AuthorityClientId>,
}
