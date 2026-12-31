//! The programs a logout waits for.
use super::*;
use crate::launch_origin::LaunchOriginRegistry;
use crate::session_control::{SESSION_CONTROL_CAPACITY, SessionControlQueue};
use crate::session_shutdown::{LogoutWait, Program};
use sophia_protocol::{
    AuthorityClientControlCommand, AuthorityClientSurfaceRoutes, AuthorityControlCommand,
    TransactionId,
};
use std::time::Instant;

/// No window is asked twice, so one number does for all.
const TRANSACTION: TransactionId = TransactionId::from_raw(1);

impl LiveApplicationLaunches {
    /// The owner loop has ended and the process guard has cancelled every
    /// child. Workers retain their slots through wait, dispatch shutdown and
    /// any required leaf check. Give all of them one shared deadline before
    /// reporting cleanup. A timeout never frees a slot.
    pub(in crate::live_session) fn finish_retirement(&self, failures: &mut Vec<String>) {
        let Some(prepared) = &self.prepared else {
            return;
        };
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let remaining = prepared.service.occupied();
            if remaining == 0 {
                return;
            }
            if Instant::now() >= deadline {
                failures.push(format!("unresolved application retirements: {remaining}"));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// One turn of a session that is to end. True once nothing is waited for.
    ///
    /// `again` is a request by key, which ends a wait that has begun. The desktop
    /// runs on meanwhile, so that a program can ask about unsaved work.
    pub(in crate::live_session) fn wait_for_programs(
        &mut self,
        again: bool,
        routes: &AuthorityClientSurfaceRoutes,
        controls: &mut SessionControlQueue,
        children: &[&ManagedSessionChild],
        origins: &Mutex<LaunchOriginRegistry>,
    ) -> bool {
        let now = Instant::now();
        let again = again && self.logout.is_some();
        let wait = self.logout.get_or_insert_with(|| {
            let origins = origins.lock().ok();
            let process = |admission| {
                let origins = origins.as_ref()?;
                let mut processes = children.iter().filter_map(|child| identity(child));
                processes.find(|process| origins.belongs_to_process(admission, *process))
            };
            let windows = routes.admissions().filter_map(|(surface, admission)| {
                let client = routes.client_for_surface(surface)?;
                let program = Program {
                    client,
                    admission,
                    process: admission.and_then(process),
                };
                Some((program, surface))
            });
            LogoutWait::new(now, windows)
        });
        if wait.over().is_some() {
            return true;
        }
        // Half of the queue stays free for what the desktop itself asks.
        while controls.pending_len() < SESSION_CONTROL_CAPACITY / 2
            && let Some((client, surface)) = wait.ask()
        {
            let command = AuthorityControlCommand::AskToClose {
                transaction: TRANSACTION,
                surface,
            };
            let command = AuthorityClientControlCommand { client, command };
            if controls.enqueue(command, now).is_err() {
                wait.cannot_ask(surface);
            }
        }
        let native = &self.windows.windows;
        // A registry that cannot be read holds no logout up.
        let registry = self
            .registry
            .as_ref()
            .and_then(|registry| registry.lock().ok());
        let over = wait.step(now, again.then_some("again"), |program| {
            if NativeWindows::is_native(program.client) {
                // One that has left may still be saving.
                return !native.connected(program.client)
                    && !children.iter().any(|child| child.child.disconnected());
            }
            let live = registry.as_ref().zip(program.admission);
            let runs = |process| {
                children
                    .iter()
                    .any(|child| identity(child) == Some(process))
            };
            !live.is_some_and(|(registry, admission)| registry.is_current_admission(admission))
                && !program.process.is_some_and(runs)
        });
        if over {
            log_end(wait, now);
        }
        over
    }

    /// The person has left this virtual terminal, so nobody can answer.
    pub(in crate::live_session) fn cut_logout_wait(&mut self) {
        let now = Instant::now();
        if let Some(wait) = self.logout.as_mut().filter(|wait| wait.over().is_none()) {
            wait.step(now, Some("seat"), |_| false);
            log_end(wait, now);
        }
    }

    pub(in crate::live_session) fn cannot_ask(&mut self, surface: SurfaceId) {
        if let Some(wait) = &mut self.logout {
            wait.cannot_ask(surface);
        }
    }
}

fn identity(child: &ManagedSessionChild) -> Option<crate::launch_origin::ProcessIdentity> {
    child.process_identity.or(child.child.launch_identity())
}

fn log_end(wait: &LogoutWait, now: Instant) {
    crate::session_println!(
        "sophia_live_session_logout schema=1 status=waited reason={} count={} elapsed_msec={}",
        wait.over().unwrap_or("none"),
        wait.left(),
        wait.elapsed(now).as_millis(),
    );
}
