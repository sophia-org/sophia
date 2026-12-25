//! The Darwin build exposes the device-independent scene operations only.
mod cursor;
mod layout_epoch;
mod scene;
pub use cursor::*;
pub use layout_epoch::*;
pub use scene::*;

#[cfg(not(target_os = "macos"))]
mod prelude {
    pub(crate) use core::fmt;
    pub(crate) use std::collections::{BTreeMap, BTreeSet};
    pub(crate) use std::io;
    pub(crate) use std::sync::mpsc::{Receiver, TryRecvError};

    pub(crate) use sophia_portal::{
        MAX_NOTIFICATION_ACTION_LEN, MAX_NOTIFICATION_ACTIONS, MAX_NOTIFICATION_BODY_LEN,
        MAX_NOTIFICATION_SUMMARY_LEN, NotificationRequest, NotificationUrgency, PortalCommand,
    };
    pub(crate) use sophia_protocol::{
        AxisSpan, BrokerHealthPacket, BufferSource, ChromeActionKind, ChromeActionRequest,
        ChromeDescriptor, CommittedSurfaceState, DamageFrame, DeviceId, DisplayLabel,
        FrameSnapshot, InputEventKind, InputEventPacket, InputRoute, InputRouteOutcome,
        LayerSnapshot, LayoutNodeSnapshot, LayoutTransaction, MAX_CHROME_LABEL_LEN, OutputEdge,
        OutputHeadMapping, OutputId, OutputReservation, OutputTransform, Point, PortalTransferId,
        Rect, Region, RenderCommand, RenderCommandKind, ResizeSyncCapability, RoutedInputRequest,
        SanitizedChromeMetadata, SeatId, Size, SurfaceContentSet, SurfaceId,
        SurfaceOutputReservations, SurfacePresentationRole, SurfaceTransaction,
        SurfaceTransactionKey, SurfaceTransactionReadiness, TransactionCommit, TransactionId,
        TransactionOutcome, WmRequestKind, WmRequestPacket, WorkspaceId,
    };
    pub(crate) use sophia_runtime::{
        RuntimeScanoutState, SessionRuntimeCommand, SessionRuntimeLoop, SessionRuntimeObservation,
        SessionRuntimeObservationError, SessionRuntimeState, SophiaErrorExt, SophiaErrorKind,
    };
    pub(crate) use tracing::{debug, instrument, trace, warn};
}

#[cfg(not(target_os = "macos"))]
mod backend_assembly;
#[cfg(not(target_os = "macos"))]
mod chrome;
#[cfg(not(target_os = "macos"))]
mod composition_cohort;
#[cfg(not(target_os = "macos"))]
mod composition_plan;
#[cfg(not(target_os = "macos"))]
mod compositor_graphics;
#[cfg(not(target_os = "macos"))]
mod drm;
#[cfg(not(target_os = "macos"))]
mod engine;
#[cfg(not(target_os = "macos"))]
mod error;
#[cfg(not(target_os = "macos"))]
mod frame;
#[cfg(not(target_os = "macos"))]
mod head;
#[cfg(not(target_os = "macos"))]
mod input;
#[cfg(not(target_os = "macos"))]
mod live_backend;
#[cfg(not(target_os = "macos"))]
mod output;
#[cfg(not(target_os = "macos"))]
mod output_power;
#[cfg(not(target_os = "macos"))]
mod output_topology_transaction;
#[cfg(not(target_os = "macos"))]
mod policy_projection;
#[cfg(not(target_os = "macos"))]
mod presented_policy;
#[cfg(not(target_os = "macos"))]
mod raster_requirements;
#[cfg(not(target_os = "macos"))]
mod render;
#[cfg(not(target_os = "macos"))]
mod runtime_driver;
#[cfg(not(target_os = "macos"))]
mod session;
#[cfg(not(target_os = "macos"))]
mod session_lock;
#[cfg(not(target_os = "macos"))]
mod session_lock_keyboard;
#[cfg(not(target_os = "macos"))]
mod shell_work_area;
#[cfg(not(target_os = "macos"))]
mod shortcut;
#[cfg(not(target_os = "macos"))]
mod surface_admission;
#[cfg(not(target_os = "macos"))]
mod surface_content_stream;
#[cfg(not(target_os = "macos"))]
mod tab_chrome;
#[cfg(not(target_os = "macos"))]
mod tab_groups;
#[cfg(not(target_os = "macos"))]
mod transaction_presentation;
#[cfg(not(target_os = "macos"))]
mod translation;
#[cfg(not(target_os = "macos"))]
mod visual_state;

pub use sophia_protocol::ToplevelActionCapabilityRef;
#[cfg(not(target_os = "macos"))]
pub use sophia_runtime::{RuntimeScanoutState, SessionRuntimeObservation};
#[cfg(not(target_os = "macos"))]
pub use {
    backend_assembly::*, chrome::*, composition_cohort::*, composition_plan::*,
    compositor_graphics::*, drm::*, engine::*, error::*, frame::*, head::*, input::*,
    live_backend::*, output::*, output_power::*, output_topology_transaction::*,
    policy_projection::*, presented_policy::*, raster_requirements::*, render::*,
    runtime_driver::*, session::*, session_lock::*, session_lock_keyboard::*, shell_work_area::*,
    shortcut::*, surface_admission::*, surface_content_stream::*, tab_chrome::*, tab_groups::*,
    transaction_presentation::*, translation::*, visual_state::*,
};

#[cfg(target_os = "macos")]
mod prelude {
    pub(crate) use core::fmt;
    pub(crate) use sophia_protocol::*;
    pub(crate) use std::collections::{BTreeMap, BTreeSet};
}

#[cfg(target_os = "macos")]
#[path = "input/focus.rs"]
mod focus;
#[cfg(target_os = "macos")]
#[path = "input/hit_test.rs"]
mod hit_test;
#[cfg(target_os = "macos")]
#[path = "input/pointer.rs"]
mod pointer;
#[cfg(target_os = "macos")]
pub use {focus::*, hit_test::*, pointer::*};
