//! Shared runtime conventions for Sophia processes.
//!
//! Libraries emit structured diagnostics through `tracing`; binaries decide
//! when and how to install a subscriber.

#[cfg(test)]
extern crate self as sophia_runtime;

pub mod broker_files;
#[cfg(target_os = "linux")]
mod control;
#[cfg(target_os = "linux")]
pub mod developer_launch;
mod error;
mod file_qids;
#[cfg(feature = "experimental-native-frame-transaction")]
pub mod frame_credits;
#[cfg(target_os = "linux")]
mod host_domain;
#[cfg(any(
    target_os = "linux",
    all(target_os = "macos", feature = "experimental-private-wm-test")
))]
pub mod image_channel;
#[cfg(target_os = "linux")]
pub mod inspection;
mod journal_reads;
#[cfg(all(
    any(feature = "panel-control-ring", feature = "observer-transport"),
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub mod local_transport;
pub mod lock_files;
pub mod namespace_publication;
pub mod namespace_recipe;
mod output_connection;
mod output_file_admission;
#[cfg(target_os = "linux")]
mod output_file_events;
mod output_file_export;
mod output_file_journal;
#[cfg(target_os = "linux")]
mod output_file_service;
#[cfg(target_os = "linux")]
mod output_file_transport;
#[cfg(any(
    target_os = "linux",
    all(target_os = "macos", feature = "experimental-private-wm-test")
))]
pub mod owned_ring_protocol;
mod panel_r20;
#[cfg(feature = "experimental-target-pointer")]
pub use panel_r20::ContentPointerPermissions;
pub use panel_r20::content_target_flags;
#[cfg(target_os = "linux")]
pub mod passphrase;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod policy_capabilities;
mod policy_profile_handoff;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod policy_profile_io;
#[cfg(target_os = "linux")]
mod policy_socket;
pub mod provision;
#[cfg(any(
    target_os = "linux",
    all(target_os = "macos", feature = "experimental-private-wm-test")
))]
mod role_endpoint;
mod service_actions;
pub mod service_files;
pub mod service_session;
pub mod service_state;
mod session;
mod shared_pixels;
pub use shared_pixels::{SharedPixels, SharedPixelsWatch};
pub mod image_budget;
#[cfg(any(
    test,
    feature = "test-support",
    feature = "experimental-panel-transfer"
))]
pub mod private_transfer;
#[cfg(test)]
#[path = "../tests/support/private_transfer.rs"]
mod private_transfer_tests;
#[cfg(test)]
#[path = "../tests/support/pull_wire.rs"]
mod pull_wire_tests;
#[path = "../tests/support/resident_slot.rs"]
mod resident_slot;
mod window_image;
mod window_image_copy;
pub use window_image::*;
pub use window_image_copy::*;
#[cfg(any(
    target_os = "linux",
    all(target_os = "macos", feature = "experimental-private-wm-test")
))]
mod shell_transport;
mod supervisor;
mod tracing;

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/support/shell_file_peer.rs"]
pub(crate) mod raw_file_test_peer;

#[cfg(all(test, feature = "experimental-target-pointer"))]
#[path = "../tests/support/r20_frame.rs"]
mod r20_test_frame;

mod prelude {
    pub(crate) use core::fmt;
    pub(crate) use std::ffi::OsString;
    pub(crate) use std::process::{Child, Command};
    pub(crate) use std::time::Duration;

    pub(crate) use sophia_protocol::{
        BrokerHealthState, BrokerKind, SOPHIA_BROKER_HEALTH_MAX_MESSAGE_LEN, TransactionOutcome,
    };
    pub(crate) use tracing_subscriber::EnvFilter;

    pub(crate) use crate::SupervisedProcessKind;
    pub(crate) use crate::{SophiaErrorExt, SophiaErrorKind};
}

#[cfg(target_os = "linux")]
pub use control::*;
pub use error::*;
#[cfg(target_os = "linux")]
pub use inspection::SOPHIA_WM_INSPECT_SOCKET_ENV;
pub use output_connection::*;
pub use output_file_admission::*;
#[cfg(target_os = "linux")]
pub use output_file_events::*;
pub use output_file_export::*;
pub use output_file_journal::*;
#[cfg(target_os = "linux")]
pub use output_file_service::*;
#[cfg(target_os = "linux")]
pub use output_file_transport::*;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use policy_capabilities::*;
pub use policy_profile_handoff::*;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use policy_profile_io::*;
#[cfg(target_os = "linux")]
pub use policy_socket::*;
#[cfg(any(
    target_os = "linux",
    all(target_os = "macos", feature = "experimental-private-wm-test")
))]
pub use role_endpoint::*;
pub use session::*;
#[cfg(any(
    target_os = "linux",
    all(target_os = "macos", feature = "experimental-private-wm-test")
))]
pub use shell_transport::*;
pub use sophia_file_authentication as authenticated_files;
pub use supervisor::*;
pub use tracing::*;

/// The image channel's socket, beside the 9P socket. Discovery names it.
pub const IMAGE_ENDPOINT_BASENAME: &str = "image.sock";

mod shell_content;
pub use shell_content::*;

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/support/content_isb.rs"]
mod test_content_isb;

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/support/owned_ring_races.rs"]
mod owned_ring_races;

mod cpu_pixel_version;
pub use cpu_pixel_version::next_cpu_pixel_version;

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/support/image_test_authority.rs"]
mod image_test_authority;
