use crate::{
    LayoutNodeCapabilities, OutputId, Rect, Size, SurfaceConstraints, SurfaceId, TransactionId,
    WmActionId, WmChromePolicy,
};

pub const POLICY_MAX_OUTPUTS: usize = 16;
pub const POLICY_MAX_SURFACES: usize = 1024;
pub const POLICY_MAX_BINDINGS: usize = 256;
pub const POLICY_ACTION_NAME_MAX_BYTES: usize = 128;
pub const POLICY_MAX_INDICATORS: usize = 256;
pub const POLICY_MAX_OUTPUT_STATUSES: usize = 16;
pub const POLICY_MAX_INDICATORS_PER_OUTPUT: usize = 32;
pub const POLICY_INDICATOR_STATE_ACTIVE: u16 = 1 << 0;
pub const POLICY_INDICATOR_STATE_URGENT: u16 = 1 << 1;
pub const POLICY_INDICATOR_STATE_OCCUPIED: u16 = 1 << 2;
pub const POLICY_INDICATOR_STATE_VISIBLE_ELSEWHERE: u16 = 1 << 3;
pub const POLICY_INDICATOR_STATE_MASK: u16 = (1 << 4) - 1;
pub const POLICY_OUTPUT_STATUS_HAS_FOCUSED_SURFACE: u16 = 1;
pub const POLICY_OUTPUT_STATUS_FOCUS_MASK: u16 = POLICY_OUTPUT_STATUS_HAS_FOCUSED_SURFACE;

/// A complete, metadata-free output record issued to spatial policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicyOutputSnapshot {
    pub output: OutputId,
    pub generation: u64,
    pub focus: Option<SurfaceId>,
    pub bounds: Rect,
    pub work_area: Rect,
    /// Operator-configured affinity, scoped to the committed output profile.
    pub policy_key: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u16)]
pub enum PolicySurfaceKind {
    Toplevel = 1,
    Dialog = 2,
    Utility = 3,
    Popup = 4,
    #[default]
    Unknown = 5,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PolicyPresentationState {
    pub fullscreen: bool,
    pub maximized: bool,
    pub minimized: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicySessionOperation {
    pub token: u64,
    /// A profile-local identifier shared by the session and policy client.
    /// Engine never assigns semantics to this value.
    pub slot: u16,
    pub permits_surface_target: bool,
}

/// A complete, metadata-free manageable-surface record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicySurfaceSnapshot {
    pub surface: SurfaceId,
    pub generation: u64,
    /// The committed output, or `None` while the surface is hidden.
    pub current_output: Option<OutputId>,
    pub kind: PolicySurfaceKind,
    pub capabilities: LayoutNodeCapabilities,
    pub constraints: SurfaceConstraints,
    pub exact_size: Option<Size>,
    pub requested_state: PolicyPresentationState,
    pub current_state: PolicyPresentationState,
    pub transient_owner: Option<SurfaceId>,
    pub geometry: Rect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicySceneSnapshot {
    pub generation: u64,
    pub active_output: OutputId,
    pub outputs: Vec<PolicyOutputSnapshot>,
    pub surfaces: Vec<PolicySurfaceSnapshot>,
    pub session_operations: Vec<PolicySessionOperation>,
}

/// One opaque, trusted placement classification attached to a surface created
/// by a registered session launch.
///
/// The session does not interpret the value and no identifying client metadata
/// crosses with it. Policy may consume it once while admitting the surface.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicySurfaceClassification {
    pub surface: SurfaceId,
    pub classification: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyConfiguration {
    pub connection_epoch: u64,
    pub generation: u64,
    pub actions: Vec<PolicyActionRegistration>,
    pub chrome: WmChromePolicy,
    /// Actions whose keyboard chords the WM asked to follow; empty unless
    /// `action_lifecycle` was negotiated.
    pub action_lifecycles: Vec<PolicyActionLifecycleInterest>,
}

/// One `ConfigurationActionLifecycle` row: Session reports the chord behind
/// this action's keyboard activations, with Held after `held_ms` (0: never).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicyActionLifecycleInterest {
    pub action: WmActionId,
    pub held_ms: u32,
}

/// The longest Held threshold a WM may declare, and the shortest nonzero one.
pub const POLICY_ACTION_LIFECYCLE_HELD_MS: core::ops::RangeInclusive<u32> = 50..=5000;

/// Where a declared chord is in its life. Held carries no reason; Ended says
/// why the chord is over, and nothing for that chord follows it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyChordPhase {
    Held,
    Ended(PolicyChordEnd),
}

/// Completed, aborted and timed out end only sequence leaders, which keys do
/// not hold; leaders never end released.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum PolicyChordEnd {
    Released = 1,
    Cancelled = 2,
    Completed = 3,
    Aborted = 4,
    TimedOut = 5,
}

impl PolicyChordPhase {
    /// The wire's phase and reason codes.
    pub const fn codes(self) -> (u16, u16) {
        match self {
            Self::Held => (1, 0),
            Self::Ended(end) => (2, end as u16),
        }
    }

    /// Only Held with reason 0, or Ended with a known reason, is valid.
    pub const fn from_codes(phase: u16, reason: u16) -> Option<Self> {
        Some(match (phase, reason) {
            (1, 0) => Self::Held,
            (2, 1) => Self::Ended(PolicyChordEnd::Released),
            (2, 2) => Self::Ended(PolicyChordEnd::Cancelled),
            (2, 3) => Self::Ended(PolicyChordEnd::Completed),
            (2, 4) => Self::Ended(PolicyChordEnd::Aborted),
            (2, 5) => Self::Ended(PolicyChordEnd::TimedOut),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyActionRegistration {
    pub action: WmActionId,
    /// Opaque, profile-facing semantic name owned by the policy process.
    pub name: String,
    /// Profile-local session-operation slot, or `None` for a pure policy action.
    pub session_operation_slot: Option<u16>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyDirtyRequest {
    pub connection_epoch: u64,
    pub policy_generation: u64,
    pub affected_outputs: Vec<OutputId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicySessionOperationRequest {
    pub connection_epoch: u64,
    pub request_id: u64,
    pub operation: u64,
    pub target: Option<SurfaceId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicySessionOperationOutcome {
    pub connection_epoch: u64,
    pub request_id: u64,
    pub outcome: PolicyProjectionOutcome,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u16)]
pub enum PolicyInteractionPhase {
    #[default]
    Begin = 1,
    Update = 2,
    End = 3,
    Cancel = 4,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u16)]
pub enum PolicyInteractionKind {
    #[default]
    Move = 1,
    Resize = 2,
    Drag = 3,
    Scroll = 4,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u16)]
pub enum PolicyInteractionAxis {
    #[default]
    None = 0,
    Horizontal = 1,
    Vertical = 2,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PolicyRequestCause {
    #[default]
    SceneChanged,
    Action {
        activation_serial: u64,
        action: WmActionId,
    },
    /// An explicitly targeted action; coverage order carries no authority.
    OutputAction {
        activation_serial: u64,
        action: WmActionId,
        output: OutputId,
        output_generation: u64,
    },
    PresentationAction {
        activation_serial: u64,
        action: WmActionId,
        identity: crate::PolicyPresentationIdentity,
    },
    /// A keyboard activation of a followed chord, sent instead of `Action`
    /// when `chord_actions` is selected. `activation_serial` names this
    /// activation and `chord_serial` the chord's first one, the serial its
    /// Held and Ended name; the opener carries equal serials.
    ChordAction {
        activation_serial: u64,
        chord_serial: u64,
        action: WmActionId,
    },
    /// The chord behind a declared action's keyboard activations.
    /// `activation_serial` names the chord's first admitted Action and `count`
    /// its admitted Actions, saturating.
    ActionLifecycle {
        activation_serial: u64,
        action: WmActionId,
        phase: PolicyChordPhase,
        count: u32,
    },
    Focus {
        target: SurfaceId,
    },
    /// Presented hover observation; the policy decides whether to follow it.
    PointerFocus {
        output: OutputId,
        target: Option<SurfaceId>,
    },
    Interaction {
        phase: PolicyInteractionPhase,
        kind: PolicyInteractionKind,
        axis: PolicyInteractionAxis,
        target: SurfaceId,
        geometry: Rect,
    },
}

/// Validates the fixed revision-3 interaction payload without interpreting it.
///
/// Move, resize, and drag carry geometry. Scroll reuses X/Y as a signed delta
/// pair, leaves width/height zero, and names the source axis in the wire slot
/// formerly reserved beside the interaction discriminants.
pub const fn valid_policy_interaction_payload(
    phase: PolicyInteractionPhase,
    kind: PolicyInteractionKind,
    axis: PolicyInteractionAxis,
    payload: Rect,
) -> bool {
    match kind {
        PolicyInteractionKind::Move
        | PolicyInteractionKind::Resize
        | PolicyInteractionKind::Drag => {
            matches!(axis, PolicyInteractionAxis::None) && payload.width > 0 && payload.height > 0
        }
        PolicyInteractionKind::Scroll => {
            matches!(
                axis,
                PolicyInteractionAxis::Horizontal | PolicyInteractionAxis::Vertical
            ) && payload.width == 0
                && payload.height == 0
                && (matches!(phase, PolicyInteractionPhase::Cancel)
                    || payload.x != 0
                    || payload.y != 0)
        }
    }
}

/// Identity of one server-issued projection request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyProjectionRequest {
    pub connection_epoch: u64,
    pub request_id: u64,
    pub scene_generation: u64,
    /// Latest policy-private generation admitted through `PolicyDirty`.
    pub policy_generation: u64,
    pub affected_outputs: Vec<OutputId>,
    pub cause: PolicyRequestCause,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolicySurfacePlacement {
    pub surface: SurfaceId,
    pub surface_generation: u64,
    pub geometry: Rect,
    pub requested_size: Option<Size>,
    pub crop: Option<Rect>,
    pub transform: PolicyTransform,
    pub presentation: PolicyPresentationState,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u16)]
pub enum PolicyTransform {
    #[default]
    Identity = 1,
}

/// Complete replacement for one affected output. Vector order is back to front.
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyOutputProjection {
    pub output: OutputId,
    pub placements: Vec<PolicySurfacePlacement>,
    pub focus: Option<SurfaceId>,
}

/// Policy-authored presentation state committed with an output projection.
/// Engine validates the record's shape but never assigns workspace semantics.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyProjectionIndicator {
    pub output: OutputId,
    pub slot: u32,
    pub indicator: u64,
    pub action: Option<WmActionId>,
    pub state_bits: u16,
    pub label: String,
}

/// The actions one wheel step over an indicator of this Projection runs. None
/// means no step that way; at least one is set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicyProjectionIndicatorStep {
    pub output: OutputId,
    pub indicator: u64,
    pub previous: Option<WmActionId>,
    pub next: Option<WmActionId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyProjectionOutputStatus {
    pub output: OutputId,
    pub focus_bits: u16,
    pub layout: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolicyProjectionProposal {
    pub presentation: Option<crate::PolicyPresentation>,
    pub output_launch_contexts: Vec<PolicyOutputLaunchContext>,
    pub launch_contexts: Vec<PolicyLaunchContext>,
    pub translation_groups: Vec<crate::PolicyTranslationGroup>,
    pub tab_groups: Vec<crate::PolicyTabGroup>,
    pub transaction: TransactionId,
    pub connection_epoch: u64,
    pub request_id: u64,
    pub base_generation: u64,
    pub active_output: OutputId,
    pub outputs: Vec<PolicyOutputProjection>,
    pub indicators: Vec<PolicyProjectionIndicator>,
    pub indicator_steps: Vec<PolicyProjectionIndicatorStep>,
    pub output_statuses: Vec<PolicyProjectionOutputStatus>,
}

/// An opaque policy placement bookmark. Session may retain and echo this value,
/// but only its issuing WM knows which logical output and tags it names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicyLaunchContext {
    pub surface: SurfaceId,
    pub epoch: u64,
    pub token: u64,
}

/// A committed WM bookmark for an output's current workspace. Session never
/// interprets the token or substitutes global focus for the named output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PolicyOutputLaunchContext {
    pub output: OutputId,
    pub output_generation: u64,
    pub epoch: u64,
    pub token: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyProjectionOutcome {
    Committed,
    RejectedStale,
    RejectedInvalid,
    TimedOut,
    Disconnected,
}
