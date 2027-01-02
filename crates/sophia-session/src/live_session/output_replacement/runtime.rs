use super::*;
use sophia_backend_live::{LiveProductionNativeScanout, LiveSeatController};
use std::time::{Duration, Instant};

/// What one runtime rescan found. Nothing here touches the suspended owner,
/// its retained images or the hotplug quarantine: discovery holds only probe
/// descriptors until a resolved replacement is constructed, and a refusal at
/// runtime is unavailability, never a session failure, for a strict profile
/// as for an adaptive one.
pub(in crate::live_session) enum RuntimeOutputReplacement {
    Waiting,
    Refused(RuntimeOutputRefusal),
    Active(
        Box<LiveProductionNativeScanout>,
        Box<DesktopOutputReconciliation>,
        Box<crate::live_session::output_realization::OutputPolicyLayout>,
    ),
}

/// Keep the failed boundary and bounded error identity before Display erases
/// them. Free-form text is console-only; daily capture retains these fields.
pub(in crate::live_session) struct RuntimeOutputRefusal {
    pub stage: &'static str,
    pub code: &'static str,
    pub errno: u32,
    pub validation: &'static str,
    borrowed_screen: bool,
    message: String,
}

impl RuntimeOutputRefusal {
    pub fn validation(validation: &'static str, errno: i32) -> Self {
        let error = if errno > 0 {
            io::Error::from_raw_os_error(errno)
        } else {
            io::Error::other("replacement output activation was refused by hardware")
        };
        Self {
            validation,
            ..Self::new("validation", &error)
        }
    }

    /// A failed probe says nothing about whether a monitor has returned.
    pub fn observed_availability(&self) -> Option<bool> {
        (!matches!(self.stage, "probe" | "seat")).then_some(true)
    }

    pub fn new(stage: &'static str, error: &(dyn Error + 'static)) -> Self {
        let mut code = "unclassified";
        let mut errno = 0;
        let mut borrowed_screen = false;
        let mut source = Some(error);
        // Typed causes can sit below a contextual wrapper. Bound traversal
        // even for an erroneous Error::source cycle, and keep only fixed codes.
        for _ in 0..16 {
            let Some(cause) = source else { break };
            borrowed_screen |= is_borrowed_refusal(cause);
            if code == "unclassified" {
                code = crate::diagnostics::failure_code(cause);
            }
            if errno == 0 {
                errno = cause
                    .downcast_ref::<io::Error>()
                    .and_then(io::Error::raw_os_error)
                    .and_then(|errno| u32::try_from(errno).ok())
                    .unwrap_or(0);
            }
            source = cause.source();
        }
        Self {
            stage,
            code,
            errno,
            validation: "not_attempted",
            borrowed_screen,
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for RuntimeOutputRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.message.fmt(f)
    }
}

pub(in crate::live_session) fn resolve_runtime_output_replacement(
    controller: &LiveSeatController,
    profile: &DesktopOutputCandidate,
    previous: Option<&DesktopOutputReconciliation>,
    mapping: sophia_protocol::OutputHeadMapping,
    cursor: &sophia_engine::CursorAsset,
    recovery: OutputRecovery,
    silent: &SilentMonitors,
    panel: &mut LaptopPanel,
    outputs: &std::collections::BTreeMap<String, sophia_protocol::OutputId>,
) -> RuntimeOutputReplacement {
    if recovery == OutputRecovery::Exhausted {
        return RuntimeOutputReplacement::Waiting;
    }
    let resolved = without_refused_borrowing(
        renderer_borrowing(display_only_scanout_enabled(), recovery),
        profile,
        |borrowing| match attempt_runtime_output_replacement(
            controller, profile, previous, mapping, cursor, recovery, silent, panel, outputs,
            borrowing,
        ) {
            RuntimeOutputReplacement::Refused(refusal) => Err(refusal),
            replacement => Ok(replacement),
        },
        |refusal| refusal.borrowed_screen,
    );
    resolved.unwrap_or_else(RuntimeOutputReplacement::Refused)
}

/// One attempt of the function above, which adds only what it may borrow.
fn attempt_runtime_output_replacement(
    controller: &LiveSeatController,
    profile: &DesktopOutputCandidate,
    previous: Option<&DesktopOutputReconciliation>,
    mapping: sophia_protocol::OutputHeadMapping,
    cursor: &sophia_engine::CursorAsset,
    recovery: OutputRecovery,
    silent: &SilentMonitors,
    panel: &mut LaptopPanel,
    outputs: &std::collections::BTreeMap<String, sophia_protocol::OutputId>,
    borrowing: LiveRendererBorrowing,
) -> RuntimeOutputReplacement {
    let discovery = match probe_outputs_borrowing(controller, &silent.occupied, profile, borrowing)
    {
        Ok(discovery) => discovery,
        Err(error) => {
            return RuntimeOutputReplacement::Refused(RuntimeOutputRefusal::new("probe", &error));
        }
    };
    let resolution = resolve_runtime_probe_policy(discovery.connectors(), profile, previous)
        .and_then(|resolution| {
            silent.leave_out(resolution, discovery.connectors(), profile, previous)
        })
        .and_then(|resolution| {
            let resolution = panel.select(
                resolution,
                discovery.connectors(),
                profile,
                previous,
                recovery,
            );
            prepare_output_replacement(discovery, profile, recovery, resolution, borrowing)
        });
    match resolution {
        Ok(OutputReplacementDecision::Waiting) => RuntimeOutputReplacement::Waiting,
        Ok(OutputReplacementDecision::Active(prepared)) => {
            let PreparedOutputReplacement {
                native,
                realization,
            } = *prepared;
            // This constructor performs no modeset and starts no renderer
            // workers. Refused preflight owners have no scanout custody and
            // may be dropped here. Every owner passed to resume is instead
            // admitted to NativeRetirement before it can acquire payloads.
            match LiveProductionNativeScanout::from_resolved_replacement(
                native,
                mapping,
                cursor.clone(),
                outputs,
            ) {
                Ok(native) => match crate::live_session::output_startup_activation::prepare(
                    &native,
                    &realization,
                ) {
                    Ok(activation) if !activation.refused => {
                        match crate::live_session::output_realization::OutputPolicyLayout::prepare(
                            &realization,
                            &activation.capabilities,
                            &native.outputs(),
                            mapping,
                        ) {
                            Ok(layout) => RuntimeOutputReplacement::Active(
                                Box::new(native),
                                Box::new(realization),
                                Box::new(layout),
                            ),
                            Err(error) => RuntimeOutputReplacement::Refused(
                                RuntimeOutputRefusal::new("layout", error.as_ref()),
                            ),
                        }
                    }
                    Ok(activation) => {
                        RuntimeOutputReplacement::Refused(RuntimeOutputRefusal::validation(
                            activation.validation,
                            activation.validation_errno,
                        ))
                    }
                    Err(error) => RuntimeOutputReplacement::Refused(RuntimeOutputRefusal::new(
                        "activation",
                        error.as_ref(),
                    )),
                },
                Err(error) => RuntimeOutputReplacement::Refused(RuntimeOutputRefusal::new(
                    "construction",
                    error.as_ref(),
                )),
            }
        }
        Err(error) => RuntimeOutputReplacement::Refused(RuntimeOutputRefusal::new(
            "resolution",
            error.as_ref(),
        )),
    }
}

/// Runtime continuity also waits for strict profiles' required connectors.
/// Preserve every setting error; only physical absence (including an empty
/// admitted inventory) becomes Waiting. Startup and reload keep their existing
/// refusal policy, and no adaptive fallback is introduced for strict profiles.
fn resolve_runtime_probe_policy(
    probes: &[LiveNativeOutputProbe],
    profile: &DesktopOutputCandidate,
    previous: Option<&DesktopOutputReconciliation>,
) -> Result<DesktopOutputResolution, Box<dyn Error>> {
    use sophia_config::DesktopOutputReconcileError as ReconcileError;
    match resolve_probe_policy(probes, profile, previous) {
        Err(error) if profile.availability == sophia_config::DesktopOutputAvailability::Strict => {
            let unavailable = match error.downcast_ref::<ReconcileError>() {
                Some(
                    ReconcileError::UnknownConnector(_)
                    | ReconcileError::DisconnectedConnector(_)
                    | ReconcileError::NoEnabledOutput,
                ) => true,
                // Candidate validation precedes topology validation. An empty
                // projected inventory has no other topology fields to reject.
                Some(ReconcileError::InvalidTopology(_)) => {
                    project_profile_probes(probes, profile, previous)
                        .connectors
                        .is_empty()
                }
                _ => false,
            };
            if unavailable {
                Ok(DesktopOutputResolution::Waiting {
                    generation: profile.generation,
                    digest: profile.digest,
                    adjustments: Vec::new(),
                })
            } else {
                Err(error)
            }
        }
        resolution => resolution,
    }
}

/// Kernel and processed udev notices can describe one cable transition. Hold
/// input immediately, but wait for the burst before destroying a live owner.
pub(in crate::live_session) fn runtime_output_notice_deadline(
    now: Instant,
    pending: Option<Instant>,
) -> Instant {
    let deadline = now + Duration::from_millis(250);
    // Do not let a continuing stream postpone recovery forever. A new notice
    // can shorten an old retry delay but cannot extend this coalescing window.
    pending.map_or(deadline, |pending| pending.min(deadline))
}

/// A runtime refusal can be transient while the display link settles. Keep
/// the finite rescan series, including conservative retries, rather than
/// spending the entire hardware allowance in two adjacent owner-loop turns.
pub(in crate::live_session) fn runtime_output_retry_after_failure(
    recovery: &mut OutputRecovery,
    profile: &DesktopOutputCandidate,
    attempts: &mut usize,
) -> Option<Duration> {
    if *recovery == OutputRecovery::Exhausted {
        return None;
    }
    let delay = runtime_output_retry_delay(*attempts);
    *attempts = attempts.saturating_add(1);
    if delay.is_none() {
        *recovery = OutputRecovery::Exhausted;
    } else if profile.availability == sophia_config::DesktopOutputAvailability::Adaptive {
        *recovery = OutputRecovery::Conservative;
    }
    delay
}

/// The delay before retry `attempt` of one rescan series, the same series
/// startup uses, then none: only a new topology notice or seat enable starts
/// another.
pub(in crate::live_session) fn runtime_output_retry_delay(attempt: usize) -> Option<Duration> {
    [250, 1_000, 4_000]
        .get(attempt)
        .map(|millis| Duration::from_millis(*millis))
}

/// No available output is a waiting state, not a failed activation. Some GPUs
/// suspend after the last CRTC is disabled and detect a return only when a DRM
/// probe resumes the device. Keep one slow, admitted probe after the short
/// settling series; hardware refusals still exhaust their separate allowance.
pub(in crate::live_session) fn runtime_output_waiting_delay(attempt: usize) -> Option<Duration> {
    runtime_output_retry_delay(attempt).or(Some(Duration::from_secs(5)))
}

/// Failed discovery is unknown availability, not a failed activation. It must
/// retain the same slow wake opportunity as an absent monitor, since a sleeping
/// device cannot be relied on to send a new notice after a transient open error.
pub(in crate::live_session) fn runtime_output_retry_after_observation(
    available: Option<bool>,
    recovery: &mut OutputRecovery,
    profile: &DesktopOutputCandidate,
    failures: &mut usize,
    waiting_attempts: &mut usize,
) -> (usize, Option<Duration>, bool) {
    if available == Some(true) {
        *waiting_attempts = 0;
        let attempt = *failures;
        (
            attempt,
            runtime_output_retry_after_failure(recovery, profile, failures),
            true,
        )
    } else {
        let attempt = *waiting_attempts;
        *waiting_attempts = attempt.saturating_add(1);
        (
            attempt,
            runtime_output_waiting_delay(attempt),
            runtime_output_report_waiting(attempt),
        )
    }
}

/// Waiting observations do not spend the activation retry allowance. A return
/// starts that allowance once, while repeated Active preflights followed by a
/// failed resume retain their count and still exhaust it.
pub(in crate::live_session) fn runtime_output_observe_availability(
    available: Option<bool>,
    waiting: &mut bool,
    attempts: &mut usize,
) {
    let Some(available) = available else { return };
    let is_waiting = !available;
    if *waiting != is_waiting {
        *waiting = is_waiting;
        *attempts = 0;
    }
}

/// Record the settling probes and entry to slow Waiting once. A new notice or
/// a refusal starts a fresh observation series; an unplugged night is silent.
pub(in crate::live_session) fn runtime_output_report_waiting(attempt: usize) -> bool {
    attempt <= 3
}

#[path = "../../../tests/support/output_replacement_runtime.rs"]
mod tests;
