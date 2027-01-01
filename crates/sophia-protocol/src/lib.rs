//! Passive data shared between Sophia processes.
//!
//! This crate deliberately has no compositor, X11, or IPC dependencies. It is
//! the executable form of the data model in `docs/dod.md`.

pub mod admin_files;
pub mod application_files;
pub mod authority;
pub mod broker_files;
mod byte_cursor;
pub mod capacity;
mod codec_error;
pub mod control_records;
pub mod cursor;
pub mod developer_launch;
pub mod geometry;
pub mod ids;
pub mod inspection;
pub mod ipc;
pub mod lock_files;
pub mod namespace_view;
pub mod output_capture;
pub mod output_capture_request;
pub mod output_files;
pub mod output_role;
pub mod packets;
pub mod policy_behavior;
pub mod policy_profile;
pub mod policy_scalars;
pub mod portal_files;
pub mod presentation;
pub mod provision;
pub mod service_files;
pub mod table;
pub mod wm_files;
pub mod wm_records;
pub mod wm_rows;

pub use authority::*;
pub use capacity::*;
pub use codec_error::BinaryCodecError;
pub use control_records::*;
pub use cursor::*;
pub use geometry::*;
pub use ids::*;
pub use ipc::*;
pub use output_role::{
    OutputV1ClientHello, OutputV1Outcome, OutputV1OutcomeKind, OutputV1Proposal,
    OutputV1ServerWelcome, OutputV1Snapshot, SOPHIA_OUTPUT_CAPABILITY_CONFIGURE,
    SOPHIA_OUTPUT_CAPABILITY_OBSERVE, SOPHIA_OUTPUT_INTERFACE_MAJOR,
    SOPHIA_OUTPUT_INTERFACE_REVISION, SOPHIA_OUTPUT_OUTCOME_REASON_APPLY,
    SOPHIA_OUTPUT_OUTCOME_REASON_FIRST_PRESENTATION, SOPHIA_OUTPUT_OUTCOME_REASON_HEAD_LOST,
    SOPHIA_OUTPUT_OUTCOME_REASON_INVARIANT, SOPHIA_OUTPUT_OUTCOME_REASON_NONE,
    SOPHIA_OUTPUT_OUTCOME_REASON_PREPARATION, SOPHIA_OUTPUT_OUTCOME_REASON_ROLLBACK,
    SOPHIA_OUTPUT_OUTCOME_REASON_STALE,
};
pub use packets::*;
pub use policy_behavior::*;
pub use policy_profile::*;
pub use policy_scalars::*;
pub use presentation::*;
pub use shell::*;
// The shell record model and its file contract are the Rust desktop SDK's
// `sophia-shell-protocol`, which clients build against without Sophia.
pub use sophia_shell_protocol::{pixel_ring, shell, shell_files};

#[cfg(feature = "experimental-target-pointer")]
pub use sophia_shell_protocol::shell_r20;

#[cfg(feature = "experimental-output-bindings")]
pub use sophia_shell_protocol::shell_r22;

pub use table::*;
pub use wm_records::*;
pub use wm_rows::*;
