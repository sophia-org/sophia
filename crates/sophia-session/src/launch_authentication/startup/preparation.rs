//! A bounded queue for cold allocation, locking, helper exec and leaf checks.
//! Linux sends the helper a signal when its spawning thread exits, so this
//! thread belongs to the shell owner, never to one request.
use super::Startup;
use crate::namespace_launch::{
    NativeLimits,
    pressure::{self, Role},
};
use sophia_linux_peer::launch_limit::LaunchLimit;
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

type Prepared = Result<(PullPanel, LaunchLimit), String>;

pub(crate) struct Queue(SyncSender<Job>);

struct Job {
    grant: Grant,
    budget: PanelBudget,
    paired: bool,
    reply: SyncSender<Prepared>,
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
    wake: sophia_wake::Notifier,
}

impl Job {
    fn projection(&self) -> u64 {
        if self.paired {
            pressure::NEW_BAR
        } else {
            pressure::NEW_LANE
        }
    }

    fn live(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) || Instant::now() >= self.deadline {
            return Err("panel preparation expired".into());
        }
        pressure::check(Role::Shell, self.projection()).map_err(|e| e.to_string())
    }

    fn prepare(&self, limits: &NativeLimits) -> Prepared {
        self.live()?;
        let limit = limits.reserve().map_err(|e| format!("shell limit: {e}"))?;
        self.live()?;
        let _projection =
            pressure::project(Role::Shell, self.projection()).map_err(|e| e.to_string())?;
        let (panel, _) = if self.paired {
            PullPanel::prepare_with_popout(self.grant, &self.budget)
        } else {
            PullPanel::prepare(self.grant, &self.budget)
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
    plan: Option<(SyncSender<Job>, Grant, PanelBudget, bool)>,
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
        (grant, budget, paired): (Grant, PanelBudget, bool),
    ) {
        self.preparing = Some(Preparation {
            plan: Some((queue.0.clone(), grant, budget, paired)),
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
        if let Some((send, grant, budget, paired)) = task.plan.take() {
            let (reply, answer) = mpsc::sync_channel(1);
            send.try_send(Job {
                grant,
                budget,
                paired,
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
