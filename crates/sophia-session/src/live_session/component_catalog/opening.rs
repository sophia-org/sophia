//! Join WM requests with the exact borrowed native content service.
use super::*;
use crate::live_session::component_service::ComponentPresentation;
use crate::live_session::metadata_shell::NativeLauncherContentService;
use sophia_runtime::ShellTransportConnection;

#[path = "../../../tests/support/component_reconnect/picker_clock.rs"]
mod picker_clock;

/// How long after the key press a picker may still be asked to open.
const OPEN_DEADLINE: Duration = Duration::from_secs(5);

/// Bound presentation and each uninterrupted wait for usable focus.
const FOCUS_DEADLINE: Duration = Duration::from_secs(5);

/// No picker may appear later than this after the key press, a replacement
/// included: it takes the keyboard, and the user may be typing elsewhere by
/// then. One is lost within `OPEN_DEADLINE`, so its replacement has the rest.
const LAST_DEADLINE: Duration = Duration::from_secs(10);

/// One accepted request to open the picker. It is held until exactly one
/// outcome is recorded: presented, dropped or expired.
pub(super) struct OpenRequest {
    output: OutputId,
    since: Instant,
    /// The connected picker holding the request, and its opening there.
    opening: Option<(ContentGrant, u64)>,
    /// When the picker was told. Until then the opening is only reserved: a
    /// pending close or a full queue can hold it, so it can still be withdrawn.
    sent: Option<Instant>,
    /// Set by the one retry, and by any loss of the active desktop.
    retry_spent: bool,
}

pub(super) struct FocusWait {
    grant: ContentGrant,
    opening: u64,
    deadline: Instant,
}

impl OpenRequest {
    fn deadline(&self, sent: Instant) -> Instant {
        (sent + FOCUS_DEADLINE).min(self.since + LAST_DEADLINE)
    }

    fn expired_unsent(&self) -> bool {
        // Only a retry leaves a request unsent with its retry spent.
        let deadline = if self.retry_spent {
            LAST_DEADLINE
        } else {
            OPEN_DEADLINE
        };
        self.sent.is_none() && self.since.elapsed() >= deadline
    }

    fn expired_unseen(&self) -> bool {
        self.sent
            .is_some_and(|sent| Instant::now() >= self.deadline(sent))
    }

    /// Only the action is recorded, never a key, query or application.
    fn record(&self, status: &str) {
        crate::session_println!(
            "sophia_native_launcher schema=1 status={status} output={} opening={}",
            self.output.raw(),
            self.opening.map_or(0, |(_, opening)| opening),
        );
    }
}

impl ComponentCatalog {
    pub(in crate::live_session) fn opening_pending(&self) -> bool {
        self.open_request.is_some()
    }

    /// Only an opening that a selected component can answer may withhold keys.
    pub(in crate::live_session) fn request_open(
        &mut self,
        components: &metadata_shell::component_session::ShellComponentSession,
        output: OutputId,
    ) -> bool {
        if !components.has_launcher() {
            return Self::refuse_open(output, "unavailable");
        }
        self.queue_open(output)
    }

    pub(in crate::live_session) fn queue_open(&mut self, output: OutputId) -> bool {
        let refusal = if self.stopped {
            "stopped"
        } else if self.open_request.is_some() {
            "pending"
        } else if !output.is_valid() {
            "invalid"
        } else {
            let request = OpenRequest {
                output,
                since: Instant::now(),
                opening: None,
                sent: None,
                retry_spent: false,
            };
            request.record("open_requested");
            self.open_request = Some(request);
            return true;
        };
        Self::refuse_open(output, refusal)
    }

    fn refuse_open(output: OutputId, refusal: &'static str) -> bool {
        crate::session_println!(
            "sophia_native_launcher schema=1 status=open_refused output={} cause={refusal}",
            output.raw(),
        );
        false
    }

    pub(in crate::live_session) fn cancel_open_request(&mut self, cause: &'static str) {
        if let Some(request) = self.open_request.take() {
            crate::session_println!(
                "sophia_native_launcher schema=1 status=open_dropped output={} opening={} cause={cause}",
                request.output.raw(),
                request.opening.map_or(0, |(_, opening)| opening),
            );
        }
    }

    /// The picker holding the request was lost before it was seen. Offer the
    /// request to one replacement, until `LAST_DEADLINE` after the press.
    /// Nothing typed exists yet: focus follows presentation.
    pub(in crate::live_session) fn retry_open_request(
        &mut self,
        lost: ContentGrant,
        cause: &'static str,
    ) {
        self.focus_wait.take_if(|focus| focus.grant == lost);
        let Some(request) = self
            .open_request
            .as_mut()
            .filter(|request| request.opening.is_some_and(|(grant, _)| grant == lost))
        else {
            return;
        };
        if request.retry_spent {
            self.cancel_open_request(cause);
        } else if request.since.elapsed() >= OPEN_DEADLINE {
            request.record("open_expired");
            self.open_request = None;
        } else {
            request.record("open_retried");
            request.opening = None;
            request.sent = None;
            request.retry_spent = true;
        }
    }

    /// Settle what happened since the last visit, before any service can fail:
    /// a picker already on screen, a request nothing collected in time, or a
    /// desktop that may no longer open one.
    pub(in crate::live_session) fn settle_open_request(
        &mut self,
        runtime: &LiveProductionVisualRuntime,
        presentation: ComponentPresentation,
    ) {
        let status = match &self.open_request {
            Some(OpenRequest {
                opening: Some((grant, _)),
                sent: Some(_),
                ..
            }) if runtime
                .input_projections()
                .iter()
                .any(|output| output.content.iter().any(|shown| shown.grant == *grant)) =>
            {
                "open_presented"
            }
            Some(request) if request.expired_unsent() => "open_expired",
            Some(request) if request.expired_unseen() => {
                self.withdrawn_opening = request.opening;
                "open_expired"
            }
            Some(_) => {
                self.limit_open_request(presentation);
                return;
            }
            None => return,
        };
        if let Some(request) = self.open_request.take() {
            request.record(status);
        }
    }

    /// A locked, draining or paused desktop withdraws permission to try again.
    fn limit_open_request(&mut self, presentation: ComponentPresentation) {
        let Some(request) = self.open_request.as_mut() else {
            return;
        };
        let withdrawn = match presentation {
            ComponentPresentation::Active => return,
            ComponentPresentation::Unavailable => true,
            ComponentPresentation::Covered => request.sent.is_none(),
            // Fresh requests wait out a hotplug, as they did before.
            ComponentPresentation::Draining => request.sent.is_none() && request.retry_spent,
        };
        request.retry_spent |= request.sent.is_some();
        if withdrawn {
            self.cancel_open_request("unavailable");
        }
    }

    /// A stalled focus or close must not hold the keyboard. Only the exact
    /// opening originally sent can consume this deadline.
    fn expire_focus_wait(
        &mut self,
        content: &mut NativeLauncherContentService,
        transport: &mut ShellTransportConnection<'_>,
        now: Instant,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let Some((opening, _)) = transport.native_launcher_state().filter(|(opening, _)| {
            content.holds_opening(opening.opening)
                && transport.native_launcher_admitted_opening().is_none()
                && transport.native_launcher_focus().is_none()
        }) else {
            self.focus_wait
                .take_if(|wait| wait.grant == content.grant());
            return Ok(false);
        };
        // The first wait starts at send. After a valid lease, a newer
        // picture can lose focus while credit or the right revision is
        // missing. Repaints within that gap do not restart its clock.
        let grant = opening.grant;
        let opening = opening.opening;
        self.focus_wait
            .take_if(|wait| wait.grant == grant && wait.opening != opening);
        let focus = self.focus_wait.get_or_insert_with(|| FocusWait {
            grant,
            opening,
            deadline: now + FOCUS_DEADLINE,
        });
        if focus.grant != grant {
            return Ok(false);
        }
        if now < focus.deadline {
            return Ok(false);
        }
        self.focus_wait = None;
        content.withdraw_unseen(transport, opening, self.mint_transaction()?)?;
        Ok(true)
    }

    /// Hand the request to this picker once, and notice one it closed unseen.
    /// An opening the picker still holds for a request that has since ended
    /// is withdrawn here, before anything on this visit can publish it.
    fn offer_open(
        &mut self,
        content: &mut NativeLauncherContentService,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let held = self.open_request.as_ref().and_then(|r| r.opening);
        content.withdraw_unsent_except(held);
        let Some(request) = self.open_request.as_mut() else {
            return Ok(());
        };
        if let Some((grant, opening)) = request.opening {
            if grant == content.grant() && !content.holds_opening(opening) {
                self.cancel_open_request("closed");
            }
            return Ok(());
        }
        self.next_opening = self
            .next_opening
            .checked_add(1)
            .ok_or("native opening exhausted")?;
        request.opening = Some((content.grant(), self.next_opening));
        if !content.request_open(request.output, self.next_opening) {
            self.cancel_open_request("already_open");
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::live_session) fn service_open_content(
        &mut self,
        content: &mut NativeLauncherContentService,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        mut native: Option<&mut LiveProductionNativeScanout>,
        outputs: &[sophia_engine::HeadlessOutput],
        bounds: &[(OutputId, Rect)],
        root: Rect,
        stage: &mut &'static str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        *stage = "open_request";
        if self
            .publication(content.grant())
            .is_none_or(|publication| publication.published().is_none())
        {
            return Ok(());
        }
        // Before a new request is offered, which an opening in place would drop.
        if let Some((_, opening)) = self
            .withdrawn_opening
            .take_if(|(grant, _)| *grant == content.grant())
        {
            *stage = "close";
            content.withdraw_unseen(transport, opening, self.mint_transaction()?)?;
            *stage = "open_request";
        }
        self.expire_focus_wait(content, transport, Instant::now())?;
        self.offer_open(content)?;
        let publication = self
            .publications
            .iter()
            .flatten()
            .find(|p| p.grant() == content.grant())
            .ok_or("catalog publication absent")?;
        let next = &mut self.next_transaction;
        let mut transaction = || {
            *next = next.checked_add(1).ok_or("native transaction exhausted")?;
            Ok(TransactionId::from_raw(*next))
        };
        *stage = "close";
        if content.service_close_if_requested(
            transport,
            runtime,
            scene,
            native.as_deref_mut(),
            &mut transaction,
        )? == Some(false)
        {
            return Ok(());
        }
        *stage = "outputs";
        if let Err(error) = content.publish_outputs(transport, outputs, &mut transaction) {
            if matches!(
                error.downcast_ref::<sophia_runtime::ShellTransportError>(),
                Some(sophia_runtime::ShellTransportError::ContentQueueSaturated)
            ) {
                return Ok(());
            }
            return Err(error);
        }
        *stage = "open_request";
        // Earlier steps of this visit take time. Look again before publishing.
        if self
            .open_request
            .as_ref()
            .is_some_and(OpenRequest::expired_unsent)
            && let Some(request) = self.open_request.take()
        {
            request.record("open_expired");
            content.withdraw_unsent_except(None);
        }
        if content.service_open_request(transport, publication, outputs, &mut transaction)?
            && let Some(request) = self.open_request.as_mut()
        {
            let sent = Instant::now();
            request.sent = Some(sent);
            let (grant, opening) = request.opening.ok_or("sent launcher opening missing")?;
            self.focus_wait = Some(FocusWait {
                grant,
                opening,
                deadline: request.deadline(sent),
            });
            request.record("open_sent");
        }
        if transport.native_launcher_state().is_none() {
            return Ok(());
        }
        *stage = "input";
        let clock = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
        let now_usec = u64::try_from(clock.tv_sec)?
            .checked_mul(1_000_000)
            .and_then(|seconds| seconds.checked_add(u64::try_from(clock.tv_nsec).ok()? / 1_000))
            .ok_or("native input monotonic clock overflow")?;
        content.service_inputs(transport, now_usec)?;
        if content.service_input_deadlines(transport, transaction()?, now_usec)? {
            return Ok(());
        }
        *stage = "content";
        content.service_open(
            transport,
            publication
                .published()
                .ok_or("catalog FIFO incomplete")?
                .wire(),
            runtime,
            scene,
            native,
            outputs,
            bounds,
            root,
            &mut transaction,
        )?;
        *stage = "presentation";
        content.observe_presentation(transport, runtime)?;
        *stage = "focus";
        // A service visit can itself cross the deadline.
        if !self.expire_focus_wait(content, transport, Instant::now())?
            && content.service_focus(transport, self.mint_transaction()?)?
        {
            self.focus_wait = None;
        }
        Ok(())
    }
}
