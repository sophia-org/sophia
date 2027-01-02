use super::*;
use crate::live_session::{LiveControlState, OwnerWake};
use sophia_backend_live::{
    LiveDrmTopologyMonitor, LiveSeatController, LiveSeatDisableOutcome, LiveSeatEvent,
};
use std::time::{Duration, Instant};

pub(in crate::live_session) struct StartupOutput {
    pub native: sophia_backend_live::LiveProductionNativeScanout,
    pub realization: DesktopOutputReconciliation,
    pub activation: crate::live_session::output_startup_activation::StartupOutputActivation,
    pub recovery: OutputRecovery,
}

/// No WM or application has been launched yet. A missing monitor is a waiting
/// state, with logout and seat release still serviced. Probe retries are finite;
/// after the grace period, only a new topology/seat event starts another series.
pub(in crate::live_session) fn wait_for_startup_output(
    controller: &mut LiveSeatController,
    monitor: &mut LiveDrmTopologyMonitor,
    profile: &DesktopOutputCandidate,
    control: &mut LiveControlState,
    panel: &mut LaptopPanel,
    wake: &OwnerWake,
    mapping: sophia_protocol::OutputHeadMapping,
    cursor: &sophia_engine::CursorAsset,
) -> Result<Option<StartupOutput>, Box<dyn Error>> {
    let mut active = true;
    let mut release_pending = false;
    let mut retry_at = Some(Instant::now());
    let mut attempts = 0;
    let mut waiting_reported = false;
    let mut recovery = OutputRecovery::default();
    loop {
        wake.begin_pass()?;
        control.service_before_outputs();
        if control.take_session_requests().logout {
            return Ok(None);
        }
        while let Some(event) = controller.dispatch()? {
            match event {
                LiveSeatEvent::Enable => {
                    active = true;
                    release_pending = false;
                    attempts = 0;
                    recovery = OutputRecovery::default();
                    retry_at = Some(Instant::now());
                }
                LiveSeatEvent::Disable => {
                    active = false;
                    release_pending = true;
                }
            }
        }
        if release_pending {
            release_pending = !matches!(
                controller.acknowledge_disable()?,
                LiveSeatDisableOutcome::Acknowledged
            );
        }
        let panel_changed = panel.changed();
        if monitor.poll_notice()?.is_some() || panel_changed {
            attempts = 0;
            recovery = OutputRecovery::default();
            retry_at = Some(Instant::now());
        }
        if active
            && recovery != OutputRecovery::Exhausted
            && retry_at.is_some_and(|at| Instant::now() >= at)
        {
            let attempt = without_refused_borrowing(
                renderer_borrowing(display_only_scanout_enabled(), recovery),
                profile,
                |borrowing| {
                    attempt_startup_output(
                        controller, profile, panel, recovery, borrowing, mapping, cursor,
                    )
                },
                |refusal| refusal.construction && is_borrowed_refusal(refusal.error.as_ref()),
            );
            let mut hardware_refused = false;
            match attempt {
                Ok(StartupAttempt::Built {
                    native,
                    realization,
                    activation,
                }) => {
                    if !activation.refused {
                        crate::live_session::output_startup_activation::record_ready_heads(
                            &activation.capabilities,
                        )?;
                        return Ok(Some(StartupOutput {
                            native: *native,
                            realization: *realization,
                            activation: *activation,
                            recovery,
                        }));
                    }
                    if profile.availability == sophia_config::DesktopOutputAvailability::Strict {
                        return Err(
                            "strict startup output activation was refused by hardware".into()
                        );
                    }
                    hardware_refused = true;
                    tracing::warn!(target: "sophia_scanout_evidence", "sophia_live_output_resolution schema=1 phase=startup status=refused reason=hardware attempt={}", attempts + 1);
                }
                Err(StartupRefusal {
                    construction: true,
                    error,
                }) if profile.availability
                    == sophia_config::DesktopOutputAvailability::Adaptive =>
                {
                    tracing::warn!(target: "sophia_scanout_evidence", "sophia_live_output_resolution schema=1 phase=startup status=construction_refused reason=hardware attempt={}", attempts + 1);
                    tracing::warn!(%error, "startup output construction refused");
                    hardware_refused = true;
                }
                Ok(StartupAttempt::Waiting) => {}
                Err(StartupRefusal {
                    construction: false,
                    error,
                }) if profile.availability
                    == sophia_config::DesktopOutputAvailability::Adaptive
                    && error.downcast_ref::<io::Error>().is_some() =>
                {
                    tracing::warn!(target: "sophia_scanout_evidence", "sophia_live_output_resolution schema=1 phase=startup status=refused reason=hardware attempt={}", attempts + 1);
                    tracing::warn!(%error, "startup output probe refused");
                    hardware_refused = true;
                }
                Err(refusal) => return Err(refusal.error),
            }
            if !waiting_reported {
                crate::session_println!(
                    "sophia_live_output_resolution schema=1 phase=startup status=waiting generation={}",
                    profile.generation.raw()
                );
                waiting_reported = true;
            }
            retry_at = if hardware_refused {
                recovery.refused(profile).then(Instant::now)
            } else {
                startup_retry_delay(attempts).map(|delay| Instant::now() + delay)
            };
            recovery.record_exhausted("startup", profile);
            attempts += 1;
        }
        // The monitor owns its queue without a wake fd. This checks that queue
        // and serves control; it does not rescan or open devices every tick.
        wake.wait_for_service(Duration::from_millis(100), Vec::new(), None)?;
    }
}

enum StartupAttempt {
    Waiting,
    Built {
        native: Box<sophia_backend_live::LiveProductionNativeScanout>,
        realization: Box<DesktopOutputReconciliation>,
        activation: Box<crate::live_session::output_startup_activation::StartupOutputActivation>,
    },
}

/// Construction is refused by hardware, resolution by policy or a probe.
struct StartupRefusal {
    construction: bool,
    error: Box<dyn Error>,
}

impl std::fmt::Display for StartupRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(formatter)
    }
}

/// Construction starts neither workers nor scanout. A refused TEST/layout may
/// drop this unstarted owner here; once rendering starts, NativeRetirement
/// owns disposal.
fn attempt_startup_output(
    controller: &LiveSeatController,
    profile: &DesktopOutputCandidate,
    panel: &mut LaptopPanel,
    recovery: OutputRecovery,
    borrowing: LiveRendererBorrowing,
    mapping: sophia_protocol::OutputHeadMapping,
    cursor: &sophia_engine::CursorAsset,
) -> Result<StartupAttempt, StartupRefusal> {
    let refused = |construction| {
        move |error| StartupRefusal {
            construction,
            error,
        }
    };
    let decision = probe_outputs_borrowing(controller, &[], profile, borrowing)
        .map_err(|error| Box::new(error) as Box<dyn Error>)
        .and_then(|discovery| {
            resolve_output_replacement(discovery, profile, None, panel, recovery, borrowing)
        })
        .map_err(refused(false))?;
    let OutputReplacementDecision::Active(prepared) = decision else {
        return Ok(StartupAttempt::Waiting);
    };
    let PreparedOutputReplacement {
        native,
        realization,
    } = *prepared;
    let native = sophia_backend_live::LiveProductionNativeScanout::from_resolved_replacement(
        native,
        mapping,
        cursor.clone(),
        &Default::default(),
    )
    .map_err(refused(true))?;
    let activation = crate::live_session::output_startup_activation::prepare(&native, &realization)
        .map_err(refused(true))?;
    crate::live_session::output_realization::OutputPolicyLayout::prepare(
        &realization,
        &activation.capabilities,
        &native.outputs(),
        mapping,
    )
    .map_err(refused(true))?;
    Ok(StartupAttempt::Built {
        native: Box::new(native),
        realization: Box::new(realization),
        activation: Box::new(activation),
    })
}

fn startup_retry_delay(attempt: usize) -> Option<Duration> {
    [250, 1_000, 4_000]
        .get(attempt)
        .map(|millis| Duration::from_millis(*millis))
}
