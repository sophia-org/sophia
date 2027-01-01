//! A bounded queue for cold allocation, locking, helper exec and leaf checks.
//! Linux sends the helper a signal when its spawning thread exits, so this
//! thread belongs to the shell owner, never to one request.
use super::Startup;
use crate::namespace_launch::{
    NativeLimits,
    pressure::{self, Role},
};
use sophia_linux_peer::launch_limit::LaunchLimit;
#[cfg(feature = "experimental-output-bindings")]
use sophia_runtime::private_transfer::OutputPullPanels;
use sophia_runtime::private_transfer::{Grant, PanelBudget, PullPanel};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::Instant,
};

/// The selected profile fixes all helper and destination reservations before exec.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PullProfile {
    Single,
    BarWithPopout,
    #[cfg(feature = "experimental-output-bindings")]
    EachOutput,
}

impl PullProfile {
    pub(crate) fn projection(self) -> u64 {
        match self {
            Self::Single => pressure::NEW_LANE,
            Self::BarWithPopout => pressure::NEW_BAR,
            #[cfg(feature = "experimental-output-bindings")]
            Self::EachOutput => 2 * pressure::NEW_BAR,
        }
    }
}

/// Move the entire prepared set through the queue, supervisor and protected
/// hello as one owner. A launch never falls back to the first helper alone.
pub(crate) enum NativePull {
    Single(Box<PullPanel>),
    #[cfg(feature = "experimental-output-bindings")]
    Outputs(Box<OutputPullPanels>),
}

impl NativePull {
    pub(crate) fn supports_popout(&self) -> bool {
        match self {
            Self::Single(panel) => panel.supports_popout(),
            #[cfg(feature = "experimental-output-bindings")]
            Self::Outputs(_) => true,
        }
    }

    #[cfg(feature = "experimental-output-bindings")]
    pub(crate) fn each_output(&self) -> bool {
        matches!(self, Self::Outputs(_))
    }
}

type Prepared = Result<(NativePull, LaunchLimit), String>;

pub(crate) struct Queue(SyncSender<Job>);

struct Job {
    grant: Grant,
    budget: PanelBudget,
    profile: PullProfile,
    reply: SyncSender<Prepared>,
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
    wake: sophia_wake::Notifier,
}

impl Job {
    fn live(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) || Instant::now() >= self.deadline {
            return Err("panel preparation expired".into());
        }
        pressure::check(Role::Shell, self.profile.projection()).map_err(|e| e.to_string())
    }

    fn prepare(&self, limits: &NativeLimits) -> Prepared {
        self.live()?;
        let limit = limits.reserve().map_err(|e| format!("shell limit: {e}"))?;
        self.live()?;
        let _projection =
            pressure::project(Role::Shell, self.profile.projection()).map_err(|e| e.to_string())?;
        let panel = match self.profile {
            PullProfile::Single => PullPanel::prepare(self.grant, &self.budget)
                .map(|(panel, _)| NativePull::Single(Box::new(panel))),
            PullProfile::BarWithPopout => PullPanel::prepare_with_popout(self.grant, &self.budget)
                .map(|(panel, _)| NativePull::Single(Box::new(panel))),
            #[cfg(feature = "experimental-output-bindings")]
            PullProfile::EachOutput => OutputPullPanels::prepare(self.grant, &self.budget)
                .map(|(panels, _)| NativePull::Outputs(Box::new(panels))),
        }
        .map_err(|e| format!("shell intake unavailable: {e:?}"))?;
        Ok((panel, limit))
    }
}

impl Queue {
    pub(crate) fn start(limits: NativeLimits) -> Result<Self, String> {
        let (send, requests) = mpsc::sync_channel::<Job>(sophia_config::MAX_SHELL_COMPONENTS);
        thread::Builder::new()
            .name("shell-intake".into())
            .spawn(move || {
                while let Ok(job) = requests.recv() {
                    let result = job.prepare(&limits);
                    // A cancelled or expired launch cannot inherit a late panel.
                    // Dropping its reply uses the ordinary helper reaper.
                    if job.reply.try_send(result).is_ok() {
                        job.wake.notify();
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self(send))
    }
}

pub(super) struct Preparation {
    plan: Option<(SyncSender<Job>, Grant, PanelBudget, PullProfile)>,
    answer: Option<Receiver<Prepared>>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Preparation {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

impl Startup {
    pub(crate) fn prepare_pull(
        &mut self,
        queue: &Queue,
        (grant, budget, profile): (Grant, PanelBudget, PullProfile),
    ) {
        self.preparing = Some(Preparation {
            plan: Some((queue.0.clone(), grant, budget, profile)),
            answer: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        });
    }

    pub(super) fn preparation_ready(
        &mut self,
        wake: &sophia_wake::Notifier,
    ) -> Result<bool, String> {
        let Some(task) = &mut self.preparing else {
            return Ok(true);
        };
        if let Some((send, grant, budget, profile)) = task.plan.take() {
            let (reply, answer) = mpsc::sync_channel(1);
            send.try_send(Job {
                grant,
                budget,
                profile,
                reply,
                deadline: self.deadline,
                cancelled: task.cancelled.clone(),
                wake: wake.clone(),
            })
            .map_err(|_| "shell preparation queue unavailable")?;
            task.answer = Some(answer);
        }
        match task
            .answer
            .as_ref()
            .ok_or("panel setup missing")?
            .try_recv()
        {
            Err(TryRecvError::Empty) => Ok(false),
            Err(TryRecvError::Disconnected) => Err("shell preparation worker exited".into()),
            Ok(result) => {
                self.preparing = None;
                let (panel, limit) = result?;
                self.with_pull(panel, limit)?;
                Ok(true)
            }
        }
    }
}
