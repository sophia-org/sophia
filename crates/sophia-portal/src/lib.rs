//! Cross-namespace portal policy reducers.
//!
//! Portal code is intentionally off the compositor hot path. It turns
//! namespaced transfer requests into bounded commands that the runtime or
//! X Authority adapter can execute without granting policy code raw X authority.

mod broker;
pub mod capture_frame;
pub mod capture_requests;
pub mod client_files;
mod clipboard;
pub mod coordinator;
mod drag_and_drop;
pub mod execution_fence;
pub mod file_client;
mod file_handoff;
pub mod file_service;
pub mod files;
pub mod handlers;
pub mod handoff;
mod lifecycle;
pub mod notices;
mod notification;
pub mod output_capture_source;
pub mod paste;
mod pending;
pub mod recipient_object;
mod screen_capture;
mod types;
mod uri_open;

mod prelude {

    pub(crate) use sophia_protocol::{
        NamespaceId, PortalDecision, PortalTransfer, PortalTransferId, PortalTransferKind,
    };
}

pub use broker::*;
pub use clipboard::*;
pub use drag_and_drop::*;
pub use file_handoff::*;
pub use lifecycle::*;
pub use notification::*;
pub use screen_capture::*;
pub use types::*;
pub use uri_open::*;
