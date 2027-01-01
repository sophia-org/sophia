//! `sophia_shell_fs_v1`: the file wire for one admitted component epoch.
//! The export owns file custody; this wire turns its 9P server on the
//! owner loop without blocking and moves queued events into the journal.
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sophia_9p::records::Limits;
use sophia_9p::unix::Server;
use sophia_protocol::shell_files::{
    SHELL_FILE_ACK_PROGRESS_TIMEOUT_MILLIS, SHELL_FILE_MAX_JOURNAL_RECORDS,
    SHELL_FILE_TERMINAL_RESERVE_RECORDS, ShellFileKind,
};

use super::ShellTransportError;
use crate::ContentStoreProfile;
use crate::authenticated_files::{AuthenticatedFiles, FileAuthenticationFactory};

#[cfg(all(
    feature = "panel-control-ring",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod control;
#[cfg(feature = "experimental-custody-dispatch")]
mod custody_dispatch;
#[cfg(feature = "experimental-panel-transfer")]
mod panel;
#[cfg(all(test, target_os = "linux", feature = "experimental-panel-transfer"))]
pub(in crate::shell_transport) use panel::listener::Listening;
#[cfg(feature = "experimental-panel-transfer")]
pub use panel::{PanelChannel, PanelFault, PanelOutput, PanelStop};
mod export;
mod image;
mod readiness;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub(super) mod sheet;
pub use readiness::{ShellPollRole, ShellReadinessObservation, ShellReadinessSubscription};
mod journal;
#[path = "../../tests/support/panel_trial.rs"]
mod panel_trial;

pub(super) use export::{CandidateFamily, Inbound, NativeCandidatePart, ShellFiles};
pub(super) use export::{ImageReadiness, ShellImageChannelConfig};
pub(super) use journal::JournalBounds;
#[cfg(any(test, feature = "test-support"))]
pub use journal::{JournalFacts, ReadReplyWitness, RecordIdentity, RetainedEntry, RetainedRecord};

/// Nonblocking turns spent flushing a revocation; bounded so a peer that
/// stops reading cannot hold the owner.
const REVOKE_TURNS: usize = 4;

const ACK_PROGRESS_TIMEOUT: Duration =
    Duration::from_millis(SHELL_FILE_ACK_PROGRESS_TIMEOUT_MILLIS as u64);

/// The whole record announcing one published snapshot object.
const OBJECT_PUBLISHED_RECORD_BYTES: usize =
    sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES + 24;

/// The largest Session-to-client record of each role in its whole file
/// framing: the 32-byte header plus the native body of an `AllocationResult`
/// (168 bytes, bar and dock) or a `NativeInput` (398 bytes, launcher).
pub(super) const ALLOCATION_RESULT_RECORD_BYTES: usize =
    sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES + 168;
pub(super) const NATIVE_INPUT_RECORD_BYTES: usize =
    sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES + 398;
/// LauncherRequest is the largest descriptor-family event, including its
/// domain transaction and file header. Combined base content is smaller.
pub(super) const DESCRIPTOR_RECORD_BYTES: usize = 352;

/// The journal byte bounds for a role whose largest record is `record`:
/// 256 of them rounded up to a power of two (at most 1 MiB), with 64 of them,
/// one per terminal-reserve record, kept for credited responses.
pub(super) const fn journal_bounds(record: usize) -> JournalBounds {
    let bytes = (record * SHELL_FILE_MAX_JOURNAL_RECORDS as usize).next_power_of_two();
    JournalBounds {
        bytes: if bytes > 1024 * 1024 {
            1024 * 1024
        } else {
            bytes
        },
        reserve_bytes: record * SHELL_FILE_TERMINAL_RESERVE_RECORDS as usize,
    }
}

/// The role name `api` reports and the journal byte bounds of its profile.
pub(super) fn role_bounds(profile: Option<ContentStoreProfile>) -> (&'static str, JournalBounds) {
    match profile {
        Some(ContentStoreProfile::NativeLauncher) => {
            ("launcher", journal_bounds(NATIVE_INPUT_RECORD_BYTES))
        }
        Some(ContentStoreProfile::PersistentCatalog) => {
            ("dock", journal_bounds(ALLOCATION_RESULT_RECORD_BYTES))
        }
        Some(ContentStoreProfile::Edge) => ("edge", journal_bounds(ALLOCATION_RESULT_RECORD_BYTES)),
        _ => ("bar", journal_bounds(ALLOCATION_RESULT_RECORD_BYTES)),
    }
}

pub(super) struct ShellFileWire {
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet: sheet::Slot,
    #[cfg(feature = "experimental-panel-transfer")]
    panel: Option<panel::Owner>,
    #[cfg(all(
        feature = "experimental-output-bindings",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    output_lanes: Option<panel::output::OutputLanes>,
    #[cfg(all(feature = "experimental-panel-transfer", target_os = "linux"))]
    listener: Option<panel::listener::Pending>,
    image: Option<image::ImageService>,
    server: Server<AuthenticatedFiles<ShellFiles>>,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    control_charge: Option<crate::SourceCharge>,
    connection: sophia_9p::ConnectionId,
    authentication: Option<Box<dyn FileAuthenticationFactory>>,
    publication_pending: bool,
    turns: u64,
    readiness: Option<ShellReadinessObservation>,
    /// When a queued record or an owed object first found the journal full.
    pub(super) blocked_since: Option<Instant>,
    /// The object the journal refused and Session will publish again.
    owed: Option<ShellFileKind>,
    #[cfg(feature = "experimental-output-bindings")]
    owed_publications: usize,
}

impl ShellFileWire {
    /// Serves one already accepted and admitted stream. This reactor is not
    /// a listener: its single connection is the component's epoch.
    pub(super) fn adopt(
        stream: UnixStream,
        export: ShellFiles,
        authentication: Option<Box<dyn FileAuthenticationFactory>>,
        authentication_required: bool,
    ) -> Result<Self, ShellTransportError> {
        if authentication_required && authentication.is_none() {
            return Err(ShellTransportError::Io(
                "shell authentication factory unavailable".into(),
            ));
        }
        let limits = Limits::new(65536, 512, 16, 32, 131072, 1)
            .map_err(|error| ShellTransportError::Io(format!("9P limits: {error:?}")))?;
        let export = if authentication_required || authentication.is_some() {
            AuthenticatedFiles::pending(export)
        } else {
            AuthenticatedFiles::legacy(export)
        };
        let mut server = Server::new(export, limits).map_err(io_error)?;
        let connection = server
            .adopt(stream)
            .map_err(|refused| io_error(refused.error))?;
        server.export_mut().files_mut().bind_connection(connection);
        let mut wire = Self {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet: sheet::Slot::Idle,
            #[cfg(feature = "experimental-panel-transfer")]
            panel: None,
            #[cfg(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            output_lanes: None,
            #[cfg(all(feature = "experimental-panel-transfer", target_os = "linux"))]
            listener: None,
            image: None,
            server,
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            control_charge: None,
            connection,
            authentication,
            publication_pending: false,
            turns: 0,
            readiness: None,
            blocked_since: None,
            owed: None,
            #[cfg(feature = "experimental-output-bindings")]
            owed_publications: 0,
        };
        if let Some(factory) = &mut wire.authentication {
            let owner = factory
                .create(connection, Instant::now(), wire.server.wake())
                .map_err(|error| {
                    ShellTransportError::Io(format!("shell authentication: {error:?}"))
                })?;
            wire.server.export_mut().install(owner).map_err(|error| {
                ShellTransportError::Io(format!("shell authentication install: {error:?}"))
            })?;
        }
        Ok(wire)
    }

    pub(super) fn export(&self) -> &ShellFiles {
        self.server.export().files()
    }

    pub(super) fn export_mut(&mut self) -> &mut ShellFiles {
        self.server.export_mut().files_mut()
    }

    pub(super) fn authentication_wait(&self, now: Instant) -> Duration {
        // A passed deadline ends at the next owner visit; never spin until then.
        let stall = self.stall_deadline().map_or(Duration::MAX, |at| {
            at.saturating_duration_since(now)
                .max(Duration::from_millis(1))
        });
        let wait = self.server.export().wait(now).min(stall);
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let wait = wait.min(
            self.export()
                .upgrade
                .as_ref()
                .map_or(Duration::MAX, |u| u.wait(now)),
        );
        #[cfg(any(test, feature = "experimental-panel-transfer"))]
        let wait = self
            .export()
            .transfer_deadline()
            .map_or(wait, |until| wait.min(until.saturating_duration_since(now)));
        wait.min(
            self.image
                .as_ref()
                .map_or(Duration::MAX, |image| image.wait(now)),
        )
    }

    /// The server's readiness, borrowed for the owner's wait. The next
    /// [`Self::turn`] consumes it.
    pub(super) fn visit_poll_roles<'a>(
        &'a self,
        mut visit: impl FnMut(ShellPollRole, rustix::event::PollFd<'a>),
    ) {
        // The server visits its wake reader first (sophia-9p contract).
        let mut role = ShellPollRole::WireWake;
        self.server.visit_poll_fds(|fd| {
            visit(role, fd);
            role = ShellPollRole::Wire;
        });
        if let Some(image) = &self.image {
            image.visit_poll_roles(&mut visit);
        }
        #[cfg(any(test, feature = "experimental-panel-transfer"))]
        if let Some((fd, _)) = self.export().transfer_interest() {
            visit(
                ShellPollRole::ImageSocket,
                rustix::event::PollFd::from_borrowed_fd(fd, rustix::event::PollFlags::IN),
            );
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if let Some(owner) = &self.panel {
            visit(
                ShellPollRole::WireWake,
                rustix::event::PollFd::new(&owner.work, rustix::event::PollFlags::IN),
            );
        }
        #[cfg(all(
            feature = "experimental-output-bindings",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if let Some(lanes) = &self.output_lanes {
            lanes.visit_poll_roles(self.export(), &mut visit);
        }
        // Append after wire/image descriptors; their subscription positions stay fixed.
        self.server
            .export()
            .visit_authentication_fds(|fd| visit(ShellPollRole::Authentication, fd));
    }

    pub(super) fn subscription(&self) -> Option<ShellReadinessSubscription> {
        Some(ShellReadinessSubscription {
            wire: self.server.subscription()?,
            listener: self
                .image
                .as_ref()
                .and_then(image::ImageService::listener_subscription),
        })
    }

    pub(super) fn set_readiness(&mut self, readiness: Option<ShellReadinessObservation>) {
        self.readiness = readiness;
    }

    pub(super) fn turn(&mut self) -> Result<(), ShellTransportError> {
        self.service(false, Some(image::Visit::Full))
    }

    pub(super) fn flush(&mut self, serve_input: bool) -> Result<(), ShellTransportError> {
        let visit = if serve_input {
            image::Visit::Full
        } else {
            image::Visit::Publication
        };
        self.service(true, Some(visit))
    }

    #[cfg(feature = "experimental-shell-capture")]
    pub(super) fn flush_publications(&mut self) -> Result<(), ShellTransportError> {
        self.service(true, None)
    }

    fn service(
        &mut self,
        flush_only: bool,
        images: Option<image::Visit>,
    ) -> Result<(), ShellTransportError> {
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            self.service_upgrade()?;
            if self
                .export()
                .upgrade
                .as_ref()
                .is_some_and(control::Upgrade::committing)
            {
                return Ok(());
            }
        }
        let readiness = self.readiness.take();
        let listener_idle = readiness
            .as_ref()
            .filter(|observation| {
                !flush_only && self.server.observation_is_current(&observation.wire)
            })
            .and_then(|observation| observation.listener_idle);
        #[cfg(feature = "experimental-custody-dispatch")]
        let live = custody_dispatch::turn(self, flush_only, readiness)?;
        #[cfg(not(feature = "experimental-custody-dispatch"))]
        let live = self.service_turn(flush_only, readiness)?;
        if !live || self.server.connection_count() == 0 {
            self.export_mut().revoke();
            return Err(ShellTransportError::NotConnected);
        }
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self
            .export()
            .upgrade
            .as_ref()
            .is_some_and(control::Upgrade::committing)
        {
            self.service_upgrade()?;
        }
        // The experimental request/retry scope has ended. This final custody
        // check and image service retain caller-fresh liveness.
        self.server
            .export_mut()
            .poll(Instant::now())
            .map_err(|_| ShellTransportError::NotConnected)?;
        self.export_mut().expire();
        if let Some(visit) = images {
            self.service_image_channel(Instant::now(), listener_idle, visit);
        }
        Ok(())
    }

    fn service_turn(
        &mut self,
        flush_only: bool,
        readiness: Option<ShellReadinessObservation>,
    ) -> Result<bool, ShellTransportError> {
        self.server
            .export_mut()
            .poll(Instant::now())
            .map_err(|_| ShellTransportError::NotConnected)?;
        self.turns = self.turns.saturating_add(1);
        self.publication_pending = false;
        if flush_only {
            self.server.flush()
        } else if let Some(readiness) = readiness {
            self.server.turn_observed(readiness.wire)
        } else {
            self.server.turn(Some(Duration::ZERO))
        }
        .map_err(io_error)
    }

    pub(super) const fn publication_pending(&self) -> bool {
        self.publication_pending
    }

    pub(super) fn image_publication_pending(&mut self) {
        self.publication_pending = true;
        self.server.wake().wake();
    }

    pub(super) fn wake_if_journal_advanced(&mut self, previous_size: u64) {
        // Successful lean source records can extend the hidden tail. The
        // terminal that exposes them wakes the reader. Keep earlier wakes.
        if self.export().journal().size() > previous_size {
            self.image_publication_pending();
        }
    }

    pub(super) const fn turn_count(&self) -> u64 {
        self.turns
    }

    /// Appends one queued event if the journal has room for its class, and
    /// wakes waiting reads. `Ok(false)` leaves the event queued.
    pub(super) fn append(
        &mut self,
        kind: ShellFileKind,
        body: &[u8],
        credited: bool,
    ) -> Result<bool, ShellTransportError> {
        let appended = self.export_mut().append_event(kind, body, credited);
        self.appended(appended)
    }

    /// As [`Self::append`], for a revision 20 pointer record.
    #[cfg(feature = "experimental-target-pointer")]
    pub(super) fn append_pointer(
        &mut self,
        event: sophia_protocol::shell_r20::pointer::PointerEvent,
    ) -> Result<bool, ShellTransportError> {
        let appended = self.export_mut().append_pointer(event);
        self.appended(appended)
    }

    fn appended(
        &mut self,
        result: Result<u64, sophia_9p::Errno>,
    ) -> Result<bool, ShellTransportError> {
        match result {
            Ok(_) => {
                self.publication_pending = true;
                self.server.wake().wake();
                Ok(true)
            }
            Err(sophia_9p::Errno::EAGAIN) => Ok(false),
            Err(error) => Err(ShellTransportError::Io(format!("shell journal: {error:?}"))),
        }
    }

    /// Only the store-event drain may identify a transfer settlement. Replies
    /// to rejected controls cannot consume a transfer's terminal hold.
    pub(super) fn append_resource_settlement(
        &mut self,
        transaction: sophia_protocol::TransactionId,
        status: &sophia_protocol::ContentResourceStatus,
        body: &[u8],
        credited: bool,
    ) -> Result<bool, ShellTransportError> {
        if !(2..=4).contains(&status.status) {
            return Err(ShellTransportError::WrongContentRecord);
        }
        let previous_size = self.export().journal().size();
        match self
            .export_mut()
            .append_resource_settlement(transaction, status, body)
        {
            Ok(Some(_)) => {
                self.wake_if_journal_advanced(previous_size);
                Ok(true)
            }
            Ok(None) => self.append(ShellFileKind::ResourceStatus, body, credited),
            Err(sophia_9p::Errno::EAGAIN) => Ok(false),
            Err(error) => Err(ShellTransportError::Io(format!(
                "resource settlement: {error:?}"
            ))),
        }
    }

    /// Publishes one snapshot object with its journaled announcement, and
    /// wakes waiting reads. `Ok(false)` leaves it queued.
    pub(super) fn publish(
        &mut self,
        kind: ShellFileKind,
        body: &[u8],
        credited: bool,
    ) -> Result<bool, ShellTransportError> {
        let published = self
            .export_mut()
            .publish_object(kind, body, credited)
            .map_err(|error| ShellTransportError::Io(format!("shell object: {error:?}")))?;
        if published {
            self.publication_pending = true;
            self.server.wake().wake();
        }
        Ok(published)
    }

    /// Records that Session will publish `kind` again. The clock starts here,
    /// so that the owner's next wait already ends at the deadline.
    pub(super) fn owe(&mut self, kind: ShellFileKind) {
        // Session publishes indicators only to a bar and a catalog only to a
        // dock or launcher, so one connection never owes both.
        debug_assert!(self.owed.is_none_or(|owed| owed == kind));
        self.owed = Some(kind);
        self.blocked_since.get_or_insert_with(Instant::now);
    }

    /// `kind` was published, or Session no longer owes it.
    pub(super) fn settle(&mut self, kind: ShellFileKind) {
        self.owed.take_if(|owed| *owed == kind);
    }

    #[cfg(feature = "experimental-output-bindings")]
    pub(super) fn owe_publications(&mut self, count: usize) {
        self.owed_publications = count;
        if count != 0 {
            self.blocked_since.get_or_insert_with(Instant::now);
        }
    }

    fn stall_deadline(&self) -> Option<Instant> {
        let since = self
            .blocked_since?
            .max(self.export().journal().last_progress());
        Some(since + ACK_PROGRESS_TIMEOUT)
    }

    /// A reader that leaves queued events or an owed object blocked without
    /// acknowledging for the deadline is closed; the owner revokes only this
    /// component. Only a visit that served input may `judge`.
    pub(super) fn check_ack_progress(
        &mut self,
        queue_blocked: bool,
        judge: bool,
        now: Instant,
    ) -> Result<(), ShellTransportError> {
        // Room that Session has not used yet is not the reader's delay.
        let owed_blocked = self.owed.is_some()
            && !self
                .export()
                .journal()
                .fits(OBJECT_PUBLISHED_RECORD_BYTES, false);
        #[cfg(feature = "experimental-output-bindings")]
        let owed_blocked = owed_blocked
            || !self
                .export()
                .journal()
                .publications_fit(self.owed_publications);
        if !queue_blocked && !owed_blocked {
            self.blocked_since = None;
            return Ok(());
        }
        self.blocked_since.get_or_insert(now);
        if judge && self.stall_deadline().is_some_and(|at| now >= at) {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        Ok(())
    }

    /// A closed peer has no deadline left to wait for.
    pub(super) fn stop_stall_clock(&mut self) {
        self.blocked_since = None;
    }

    /// Ends the epoch. Before the socket closes, a few nonblocking turns
    /// answer every waiting read `ESTALE` and flush replies already owed,
    /// such as the acknowledgement of a terminal event, so the peer observes
    /// the revocation rather than a bare EOF.
    pub(super) fn revoke(&mut self) {
        self.export_mut().revoke();
        self.server.wake().wake();
        for _ in 0..REVOKE_TURNS {
            match self.server.turn(Some(Duration::ZERO)) {
                Ok(true) if self.server.connection_count() > 0 => {}
                _ => break,
            }
        }
    }
}

impl Drop for ShellFileWire {
    fn drop(&mut self) {
        if let Some(owner) = self.server.export_mut().retire(Instant::now())
            && let Some(factory) = &mut self.authentication
        {
            // Session retains quota until the remote cancellation settles.
            // A refused handoff drops closed custody, never reopens admission.
            let _ = factory.retire(owner);
        }
    }
}

/// The immutable `limits` object of a negotiated content grant.
pub(super) fn encode_limits_object(
    epoch: u64,
    limits: &sophia_protocol::ContentLimits,
) -> Result<Vec<u8>, ShellTransportError> {
    use sophia_protocol::shell_files::{ShellFileHeader, encode_shell_file_limits};
    encode_shell_file_limits(
        ShellFileHeader {
            kind: ShellFileKind::Limits,
            connection_epoch: epoch,
            submission_id: 0,
            sequence: 0,
        },
        limits.clone(),
    )
    .map_err(|_| ShellTransportError::WrongContentRecord)
}

pub(super) fn encode_negotiated(
    welcome: sophia_protocol::ShellV1ServerWelcome,
    limits_published: bool,
) -> Result<Vec<u8>, ShellTransportError> {
    use sophia_protocol::shell_files::{ShellFileNegotiated, encode_shell_file_negotiated_body};
    encode_shell_file_negotiated_body(ShellFileNegotiated {
        welcome,
        limits_published,
    })
    .map_err(|_| ShellTransportError::UnsupportedRevision)
}

pub(super) fn encode_refused(
    refusal: &sophia_protocol::ContentAdmissionRefused,
) -> Result<Vec<u8>, ShellTransportError> {
    sophia_protocol::shell_files::encode_shell_file_refused_body(refusal)
        .map_err(|_| ShellTransportError::ContentAdmissionRefused(refusal.clone()))
}

fn io_error(error: std::io::Error) -> ShellTransportError {
    ShellTransportError::Io(error.to_string())
}

#[path = "../../tests/support/shell_file_authentication_reactor.rs"]
mod authentication_tests;

#[cfg(all(test, feature = "experimental-custody-dispatch"))]
#[path = "../../tests/support/shell_file_custody_dispatch.rs"]
mod custody_dispatch_tests;

#[cfg(all(target_os = "macos", feature = "experimental-private-wm-test"))]
#[path = "../../tests/support/private_launcher.rs"]
mod private_launcher;
