//! The prompt for a passphrase that a program outside of Session asks for, such
//! as gpg-agent. Session starts one application, fixed in the config at login,
//! whose recipe keeps its windows from an agent. It never reads what they say
//! to each other.
use super::*;
use sophia_config::namespace_policy::{NamespacePolicyConfig, NamespaceRecipeProfile};
use sophia_runtime::passphrase::{PassphraseAnswer, PassphraseRequest, PassphraseService};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct PassphrasePrompts {
    service: PassphraseService,
    /// As it was at login. A reload does not change it.
    application: SessionApplicationSpec,
    /// Until nothing is left of the last prompt.
    running: Arc<AtomicBool>,
    /// A question that came before that.
    next: Option<PassphraseRequest>,
    stopped: bool,
}

/// The program that asks, or in one word why there is none.
pub(super) fn chosen(
    entry: &Result<String, String>,
    applications: &BTreeMap<String, SessionApplicationSpec>,
    policy: &NamespacePolicyConfig,
) -> Result<SessionApplicationSpec, &'static str> {
    let name = entry.as_ref().map_err(|_| "wrong-entry")?;
    let application = applications.get(name).ok_or("not-registered")?;
    let recipe = policy.applications.get(&format!("registered:{name}"));
    let recipe = recipe.and_then(|name| policy.recipes.get(name));
    let recipe = recipe.ok_or("no-recipe")?;
    // The mark also keeps the other X groups out, and every way into this one shut.
    if !matches!(recipe.profile, NamespaceRecipeProfile::ConfinedX { .. })
        || !policy.agent_never.contains(&recipe.name)
    {
        return Err("recipe-not-kept");
    }
    Ok(application.clone())
}

impl PassphrasePrompts {
    fn new(service: PassphraseService, application: SessionApplicationSpec) -> Self {
        Self {
            service,
            application,
            running: Default::default(),
            next: None,
            stopped: false,
        }
    }

    /// Whether the config gives gpg-agent a prompt that is kept from agents.
    pub(super) fn configured(config: &PersistentXtermSessionConfig) -> bool {
        let entry = config.session_profile.candidate().passphrase.as_ref();
        let policy = &config.core_config_state.active().session.namespace_policy;
        entry.is_some_and(|entry| chosen(entry, &config.applications.applications, policy).is_ok())
    }

    pub(super) fn start(config: &PersistentXtermSessionConfig) -> Option<Self> {
        let entry = config.session_profile.candidate().passphrase.as_ref()?;
        let policy = &config.core_config_state.active().session.namespace_policy;
        let started =
            chosen(entry, &config.applications.applications, policy).and_then(|application| {
                let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or("no-runtime-directory")?;
                let service =
                    PassphraseService::bind(Path::new(&runtime)).map_err(|_| "no-socket")?;
                Ok(Self::new(service, application))
            });
        match started {
            Ok(started) => {
                crate::session_println!("sophia_passphrase schema=1 enabled");
                Some(started)
            }
            Err(reason) => {
                crate::session_eprintln!("sophia_passphrase schema=1 unavailable reason={reason}");
                None
            }
        }
    }

    pub(super) fn set_owner_wake(&self, wake: sophia_wake::Notifier) {
        self.service.set_owner_wake(wake);
    }

    /// Starts at most one prompt, and ends that of a connector which has left.
    /// Waits for nobody.
    pub(super) fn turn(
        &mut self,
        config: &PersistentXtermSessionConfig,
        applications: &mut ApplicationLaunchTurn<'_>,
        children: &mut Vec<ManagedSessionChild>,
        refused: bool,
    ) {
        children.retain_mut(|child| {
            let left = child.asker.as_ref().is_some_and(|asker| asker.gone());
            if left && let Err(error) = child.terminate(true) {
                crate::session_eprintln!("sophia_passphrase schema=1 close failed error={error}");
            }
            !left
        });
        if !self.stopped && !self.service.is_running() {
            self.stopped = true;
            crate::session_eprintln!("sophia_passphrase schema=1 failed");
        }
        self.next = self.next.take().or_else(|| self.service.try_request());
        // Whoever gave up waiting must not get a prompt afterwards.
        let Some(request) = self.next.take_if(|request| !request.asker.gone()) else {
            self.next = None;
            return;
        };
        let full = children.len() >= crate::session_actions::SESSION_ACTION_APPLICATION_CAPACITY;
        if refused || full {
            return request.asker.answer(PassphraseAnswer::Refused);
        }
        if self.running.load(Ordering::Acquire) {
            // Its end wakes the owner. It takes about 2 s at most, and the connector waits 5 s.
            self.next = Some(request);
            return;
        }
        let running = self.running.clone();
        match applications.spawn_prompt(config, &self.application, request.pipes, running) {
            Ok(child) => {
                let mut child = ManagedSessionChild::new(Some(self.application.id.clone()), child);
                request.asker.answer(PassphraseAnswer::Started);
                child.asker = Some(request.asker);
                children.push(child);
            }
            Err(error) => {
                request.asker.answer(PassphraseAnswer::Refused);
                crate::session_eprintln!("sophia_passphrase schema=1 launch failed error={error}");
            }
        }
    }
}

#[path = "../../tests/support/passphrase.rs"]
mod tests;
