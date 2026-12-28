//! An agent's access to the applications that the desktop's config lists, or to
//! the whole desktop if it says so. The
//! person's key chord switches it on and off. Session draws nothing for it: the
//! `agent` and `agent-log` files tell what goes on.
//!
//! This is not an operator grant. `AuthenticatedSeat` and its rule that a grant
//! needs a visible notice have no part in it.
use super::demo_window::DemoDesktop;
use super::*;
use crate::agent_chord::{AgentChord, Pressed};
use crate::namespace_launch::native_windows::NativeWindows;
use sophia_9p_authority::driver::{
    Decision, DriverService, Grant, Kind, Launched, Outcome, Target, Transition, Window,
};
use sophia_config::namespace_policy::NamespaceRecipeProfile;
use sophia_protocol::{
    AuthorityClientSurfaceRoutes, AuthorityRoutedInputOrigin, ClientAdmissionContext,
    InputEventKind, InputEventPacket, RoutedInputRequest,
};
use sophia_runtime::{AgentArrival, AgentProcess, AgentRecord, ControlService, utc};
use std::time::SystemTime;

mod act;
pub(super) use act::{Act, Handed};
pub(super) mod picture;

const DEVICE: DeviceId = DeviceId::from_raw(SESSION_DEMO_DEVICE_RAW);
/// How long an event may wait, such as while the person holds a key.
const STEP_LIMIT: Duration = Duration::from_secs(2);
/// An application comes up only after the person has done nothing for this long.
/// It takes the focus, and their next keys would go to it.
const QUIET: Duration = Duration::from_secs(2);
/// Between two events, and what bounds the log together with the two below.
const PACE: Duration = Duration::from_millis(20);
/// From one agent's leaving to the next one's coming in.
const NEXT: Duration = Duration::from_millis(100);
/// Refusals get one line in this time, and the others are counted.
const TOLD: Duration = Duration::from_secs(1);
/// Applications of an agent that run at the same time.
const RUNNING: usize = 4;

/// What the config says, as it was at login.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct AgentSettings {
    modifiers: u8,
    keycode: u32,
    pub(super) lasts: Duration,
    /// Every native window, every registered application, and `act`.
    desktop: bool,
    /// With the whole desktop, the recipes that are kept from an agent.
    never: std::collections::BTreeSet<String>,
    /// And the X groups of such recipes.
    pub(super) never_groups: std::collections::BTreeSet<u32>,
    /// The recipe of each listed application, which starts nothing else. With
    /// the whole desktop, of each that has a native one.
    recipes: BTreeMap<String, String>,
    /// The program of each that an agent may start, as it was at login.
    programs: BTreeMap<String, SessionApplicationSpec>,
}

impl AgentSettings {
    /// None without the entry. A reason leaves access off for this login.
    pub(super) fn read(config: &PersistentXtermSessionConfig) -> Option<Result<Self, String>> {
        let entry = config.session_profile.candidate().agent_access.as_ref()?;
        let entry = entry.clone();
        let entry = entry.map_err(|error| format!("wrong-entry ({error})"));
        Some(entry.and_then(|entry| {
            if config.control_access != sophia_config::DesktopControlAccess::HostAdmin {
                return Err("no-host-control (needs control \"host-admin\")".into());
            }
            Self::resolve(
                &entry,
                &config.shortcut_profile_candidate,
                &config.applications.applications,
                &config.core_config_state.active().session.namespace_policy,
            )
        }))
    }

    pub(super) fn resolve(
        entry: &sophia_config::AgentAccessConfig,
        shortcuts: &sophia_config::DesktopShortcutCandidate,
        applications: &BTreeMap<String, SessionApplicationSpec>,
        policy: &sophia_config::namespace_policy::NamespacePolicyConfig,
    ) -> Result<Self, String> {
        let keycode = sophia_config::desktop_shortcut_evdev_keycode;
        let same = |chord: &sophia_config::DesktopShortcutChord| {
            chord.kind == entry.chord.kind
                && chord.modifiers == entry.chord.modifiers
                && keycode(&chord.trigger) == keycode(&entry.chord.trigger)
        };
        let mut bound = shortcuts.bindings.iter().flat_map(|bind| bind.path());
        let mut leaders = shortcuts.leaders.iter().flat_map(|leader| leader.path());
        // Its key is taken before the shortcuts see it, so that they would take
        // the modifier for a lone tap.
        let tapped = shortcuts
            .bindings
            .iter()
            .filter_map(|bind| bind.modifier_tap())
            .any(|tap| tap.bits() & entry.chord.modifiers.bits() != 0);
        if tapped {
            return Err("modifier-bound (a modifier of the chord is bound alone)".into());
        }
        if bound.any(same) || leaders.any(same) {
            return Err(format!(
                "chord-bound ({} is bound already)",
                entry.chord.display()
            ));
        }
        let mut recipes = BTreeMap::new();
        let mut programs = BTreeMap::new();
        for name in &entry.applications {
            let Some(program) = applications.get(name) else {
                return Err(format!(
                    "not-registered (application {name:?} is not registered)"
                ));
            };
            programs.insert(name.clone(), program.clone());
            let recipe = policy
                .applications
                .get(&format!("registered:{name}"))
                .and_then(|recipe| Some((recipe, policy.recipes.get(recipe)?)))
                .filter(|(_, recipe)| recipe.profile == NamespaceRecipeProfile::Native);
            let Some((recipe, of)) = recipe else {
                return Err(format!(
                    "no-native-recipe (application {name:?} has no native recipe)"
                ));
            };
            if policy.agent_never.contains(recipe) {
                return Err(format!(
                    "recipe-never (recipe {recipe:?} is kept from an agent)"
                ));
            }
            // Windows are known by the recipe of their launch. It has to name
            // the listed applications and nothing beside them.
            let mut sharing = policy.applications.iter().filter(|(_, r)| *r == recipe);
            let listed = |identity: &str| {
                let name = identity.strip_prefix("registered:");
                name.is_some_and(|name| entry.applications.iter().any(|listed| listed == name))
            };
            if of.developer_launch || sharing.any(|(identity, _)| !listed(identity)) {
                return Err(format!(
                    "recipe-not-listed (recipe {recipe:?} also starts what is not listed)"
                ));
            }
            recipes.insert(name.clone(), recipe.clone());
        }
        let (never, never_groups) = if entry.desktop {
            for (name, program) in applications {
                let recipe = policy.applications.get(&format!("registered:{name}"));
                // The capture of such a recipe does not look for a window that is
                // kept from the agent.
                let captures = |recipe| {
                    let recipe = policy.recipes.get(recipe);
                    recipe.is_some_and(|of| !of.capture_outputs.is_empty())
                };
                if recipe.is_some_and(|name| policy.agent_never.contains(name) || captures(name)) {
                    continue;
                }
                programs.insert(name.clone(), program.clone());
                let native = |recipe: &&String| {
                    let recipe = policy.recipes.get(*recipe);
                    recipe.is_some_and(|of| of.profile == NamespaceRecipeProfile::Native)
                };
                if let Some(recipe) = recipe.filter(native) {
                    recipes.insert(name.clone(), recipe.clone());
                }
            }
            (policy.agent_never.clone(), policy.kept_groups().collect())
        } else {
            Default::default()
        };
        Ok(Self {
            desktop: entry.desktop,
            never,
            never_groups,
            modifiers: entry.chord.modifiers.bits(),
            keycode: keycode(&entry.chord.trigger).ok_or("unknown-key")?,
            lasts: Duration::from_secs(u64::from(entry.minutes) * 60),
            recipes,
            programs,
        })
    }

    /// The applications that no longer start what they did at login.
    pub(super) fn changed(
        &self,
        applications: &BTreeMap<String, SessionApplicationSpec>,
    ) -> impl Iterator<Item = &str> {
        let changed = self.programs.iter().filter(|(name, program)| {
            applications.get(*name).is_none_or(|now| {
                (&now.executable, &now.arguments) != (&program.executable, &program.arguments)
            })
        });
        changed.map(|(name, _)| name.as_str())
    }
}

struct Agent {
    grant: Grant,
    pid: u32,
    process: AgentProcess,
    program: String,
}

struct Shared {
    window: Window,
    name: String,
    size: Option<(i32, i32)>,
    /// Shown only with the whole desktop, where an agent can move the focus.
    focused: bool,
}

/// From one chord to the end of access.
struct On {
    service: DriverService,
    since: SystemTime,
    ends: SystemTime,
    until: Instant,
    agent: Option<Agent>,
    windows: BTreeMap<SurfaceId, (Target, Shared)>,
    /// How much of the service's journal is in the log.
    logged: u64,
    paced: Option<Instant>,
    /// The window in which the agent has something down.
    holding: Option<SurfaceId>,
    /// The window with the focus, as of the last turn that knew it.
    focused: Option<SurfaceId>,
    /// When the last agent left.
    left: Option<Instant>,
    acting: Option<act::Acting>,
    picture: Option<picture::Picturing>,
    /// A window that is kept from agents has the focus.
    kept: bool,
}

/// What the log has room for only as a number.
#[derive(Default)]
struct Untold {
    told: Option<Instant>,
    refused: u64,
    /// Gone from the service's journal before anyone read them.
    lost: u64,
}

pub(super) struct AgentAccess {
    settings: AgentSettings,
    driver: ClientAdmissionContext,
    record: AgentRecord,
    chord: AgentChord,
    started: Instant,
    /// The person's last input.
    touched: Option<Instant>,
    on: Option<On>,
    last: String,
    /// When access last ended, and why.
    ended: Option<String>,
    /// The seat or the outputs changed, so that no scene is what it was.
    interrupted: bool,
    /// The namespaces of the X groups that are kept from agents.
    kept_groups: std::collections::BTreeSet<sophia_protocol::NamespaceId>,
    /// Every window of this login that is kept from agents, also closed ones.
    marked: std::collections::BTreeSet<SurfaceId>,
    /// How many pictures were ready.
    pictures: u64,
    /// A listed application that a reload changed. No access until the next login.
    barred: Option<String>,
    untold: Untold,
    status: String,
}

impl AgentAccess {
    /// `driver` stands for whichever program comes. Its namespace is its own: no
    /// application and no X group is in it, so XTEST has another switch.
    pub(super) fn new(
        settings: AgentSettings,
        kept_groups: std::collections::BTreeSet<sophia_protocol::NamespaceId>,
        driver: ClientAdmissionContext,
        record: AgentRecord,
    ) -> Self {
        let mut this = Self {
            chord: AgentChord::new(settings.modifiers, settings.keycode),
            settings,
            kept_groups,
            driver,
            record,
            started: Instant::now(),
            touched: None,
            on: None,
            last: "none".into(),
            ended: None,
            interrupted: false,
            marked: Default::default(),
            pictures: 0,
            barred: None,
            untold: Untold::default(),
            status: String::new(),
        };
        this.tell();
        this
    }

    /// The open windows that are kept from agents. This alone decides it, by what
    /// started a native window and by the group that an X window came through.
    fn kept(
        &self,
        windows: &NativeWindows,
        routes: &AuthorityClientSurfaceRoutes,
    ) -> impl Iterator<Item = SurfaceId> {
        let native = windows
            .targets()
            .filter(|(recipe, _)| self.settings.never.contains(*recipe))
            .map(|(_, target)| target.surface);
        let grouped = routes
            .admissions()
            .filter(|(_, admission)| match admission {
                Some(admission) => self.kept_groups.contains(&admission.namespace.id),
                // Not known to be of another group.
                None => !self.kept_groups.is_empty(),
            });
        native.chain(grouped.map(|(surface, _)| surface))
    }

    pub(super) fn is_on(&self) -> bool {
        self.on.is_some()
    }

    fn log(&mut self, what: &str) {
        let now = utc(SystemTime::now());
        crate::session_println!(
            "{} schema=1 {what}",
            crate::diagnostics::agent_access::stored_as(what)
        );
        self.record.log(format!("{now} {what}"));
        self.last = format!("{now} {what}");
    }

    /// Programs can cause any number of these, even while access is off.
    fn refused(&mut self, what: &str) {
        if self.untold.told.is_some_and(|at| at.elapsed() < TOLD) {
            self.untold.refused += 1;
            return;
        }
        self.tell_untold();
        self.log(what);
        self.untold.told = Some(Instant::now());
    }

    fn tell_untold(&mut self) {
        let Untold { refused, lost, .. } = std::mem::take(&mut self.untold);
        if refused + lost > 0 {
            self.log(&format!("refused more={refused} unrecorded={lost}"));
            self.untold.told = Some(Instant::now());
        }
    }

    /// The `agent` file, whenever it changes.
    fn tell(&mut self) {
        let names: Vec<_> = self.settings.programs.keys().map(String::as_str).collect();
        let reach = if self.settings.desktop {
            " reach desktop"
        } else {
            ""
        };
        let mut text = match &self.on {
            None => match &self.ended {
                None => "state off\n".to_owned(),
                Some(ended) => format!("state off\nended {ended}\n"),
            },
            Some(on) => format!(
                "state on{reach}\nsince {}\nuntil {}\n",
                utc(on.since),
                utc(on.ends)
            ),
        };
        if let Some(name) = &self.barred {
            text += &format!("barred until the next login, {name} has changed\n");
        }
        text += &format!("apps {}\n", names.join(" "));
        text += &match self.on.as_ref().and_then(|on| on.agent.as_ref()) {
            None => "client none\n".into(),
            Some(agent) => format!("client {} {}\n", agent.pid, agent.program),
        };
        text += &format!("last {}\n", self.last);
        if text != self.status {
            self.status.clone_from(&text);
            self.record.set_status(text);
        }
    }

    fn begin(&mut self) {
        if let Some(name) = &self.barred {
            return self.log(&format!("off reason=changed app={name}"));
        }
        let seat = SeatId::from_raw(SESSION_SEAT_RAW);
        let session = self.driver.auth_provenance.session_generation;
        let service = DriverService::new(seat, DEVICE, session, 1, STEP_LIMIT).and_then(|mut s| {
            s.set_active(true);
            s.allow(self.driver.namespace.id, true)
                .map_err(|_| std::io::Error::other("no injector"))?;
            Ok(s)
        });
        let service = match service {
            Ok(service) => service,
            Err(error) => return self.log(&format!("off reason=failed error={error}")),
        };
        let now = SystemTime::now();
        self.on = Some(On {
            service,
            since: now,
            ends: now + self.settings.lasts,
            until: Instant::now() + self.settings.lasts,
            agent: None,
            windows: BTreeMap::new(),
            logged: 0,
            paced: None,
            holding: None,
            focused: None,
            left: None,
            acting: None,
            picture: None,
            kept: false,
        });
        self.log(&format!(
            "on minutes={}",
            self.settings.lasts.as_secs() / 60
        ));
        self.record.set_open(true);
        self.tell();
    }

    /// Final for this agent. What it holds comes up in its window first.
    pub(super) fn end(&mut self, reason: &str, input: &impl RoutedInputIngress) {
        self.record.set_open(false);
        self.record.set_picture_for(None);
        let Some(mut on) = self.on.take() else {
            return;
        };
        on.dismiss();
        on.release(self.started, input);
        self.journal(&mut on);
        drop(on);
        self.tell_untold();
        self.log(&format!("off reason={reason}"));
        self.ended = Some(format!("{} {reason}", utc(SystemTime::now())));
        self.tell();
    }

    /// Ends access at the next turn, before anything is delivered.
    pub(super) fn interrupt(&mut self) {
        self.interrupted = self.is_on();
    }

    pub(super) fn input_reopened(&mut self) {
        self.chord.forget_devices();
    }

    /// The person's own input, before any of it is routed. An event of the
    /// chord or a stopping Pause goes no further.
    pub(super) fn physical(
        &mut self,
        events: &mut Vec<InputEventPacket>,
        refused: bool,
        input: &impl RoutedInputIngress,
    ) {
        let theirs = events.iter().any(|event| {
            !matches!(
                event.kind,
                InputEventKind::DeviceAdded { .. } | InputEventKind::DeviceRemoved
            )
        });
        if theirs {
            self.touched = Some(Instant::now());
            if let Some(on) = &mut self.on {
                if let Some(acting) = &on.acting {
                    acting.cancel();
                }
                on.let_go();
                on.release(self.started, input);
            }
        }
        let mut pressed = Vec::new();
        let mut on = self.is_on();
        self.chord.take(events, on, refused, |what| {
            pressed.push(what);
            on = what == Pressed::Chord && !on;
            on
        });
        for what in pressed {
            match (what, self.is_on()) {
                (Pressed::Chord, false) => self.begin(),
                (Pressed::Chord, true) => self.end("chord", input),
                (Pressed::Pause, _) => self.end("pause", input),
            }
        }
    }

    /// The time is over by either clock. One of them stands still while the
    /// machine sleeps, and the other can be set.
    fn over(&self) -> bool {
        let over = |on: &On| Instant::now() >= on.until || SystemTime::now() >= on.ends;
        self.on.as_ref().is_some_and(over)
    }

    /// Everything but the person's input and launches. `ends` is why the
    /// session cannot have an agent now. Without a desktop nothing is delivered.
    pub(super) fn turn(
        &mut self,
        control: Option<&ControlService>,
        ends: Option<&str>,
        applications: &BTreeMap<String, SessionApplicationSpec>,
        windows: &NativeWindows,
        desktop: Option<&DemoDesktop<'_>>,
        input: &impl RoutedInputIngress,
    ) {
        let changed = self.settings.changed(applications).next();
        let changed = changed.map(str::to_owned);
        // Before any window is shared: the changed program has the same recipe,
        // whoever starts it. This holds even if another reload takes it back.
        // The whole desktop has no list to keep to, and only does not start it.
        if self.barred.is_none()
            && !self.settings.desktop
            && let Some(name) = changed
        {
            self.log(&format!("barred until=next-login app={name}"));
            self.barred = Some(name);
            self.end("changed", input);
        }
        let late = self.over();
        let seat = std::mem::take(&mut self.interrupted);
        let reason = ends.or(seat.then_some("seat")).or(late.then_some("time"));
        if let Some(reason) = reason {
            self.end(reason, input);
        }
        if self.untold.told.is_none_or(|at| at.elapsed() >= TOLD) {
            self.tell_untold();
        }
        while !self.on.as_ref().is_some_and(On::rests)
            && let Some(arrival) = control.and_then(ControlService::try_agent)
        {
            self.arrived(arrival);
        }
        if let Some(mut on) = self.on.take() {
            let served = on.service.turn();
            self.share(&mut on, windows, desktop);
            on.follow(desktop);
            on.deliver(self.started, desktop, input);
            on.release(self.started, input);
            // A release that came to nothing would leave a key down.
            if self.journal(&mut on) {
                on.let_go();
                on.release(self.started, input);
            }
            // The only grant has gone, with its connection or on a fault.
            if on.agent.is_some() && (served.is_err() || !on.service.admitted()) {
                on.dismiss();
                on.release(self.started, input);
                on.agent = None;
                self.record.set_picture_for(None);
                on.left = Some(Instant::now());
                self.log("disconnected");
                self.record.set_open(true);
            }
            self.on = Some(on);
        }
        self.tell();
    }

    fn arrived(&mut self, arrival: AgentArrival) {
        let (stream, pid, process, program) = match arrival {
            AgentArrival::Refused { pid, reason } => {
                let pid = pid.map_or("unknown".into(), |pid| pid.to_string());
                return self.refused(&format!("refused client={pid} reason={reason}"));
            }
            AgentArrival::Admitted {
                stream,
                pid,
                process,
                program,
            } => (stream, pid, process, program),
        };
        // Access may have ended since, and even begun again.
        let on = self.on.as_mut().filter(|on| on.agent.is_none());
        let grant = on.map(|on| {
            stream.set_nonblocking(true)?;
            let grant = on.service.admit_host(self.driver, on.until, stream)?;
            if self.settings.desktop {
                let given = on.service.allow_acts(grant);
                given.map_err(|_| std::io::Error::other("no acts"))?;
            }
            for (_, shared) in on.windows.values() {
                let _ = on.service.share(grant, shared.window);
            }
            on.agent = Some(Agent {
                grant,
                pid,
                process,
                program: program.clone(),
            });
            Ok::<_, std::io::Error>(())
        });
        self.record.set_open(false);
        match grant {
            Some(Ok(())) => self.log(&format!("connected client={pid} program={program}")),
            Some(Err(error)) => {
                self.record.set_open(true);
                self.refused(&format!("refused client={pid} reason=failed error={error}"));
            }
            None => self.refused(&format!("refused client={pid} reason=off-or-taken")),
        }
    }

    /// Windows that opened or closed, and where the open ones are.
    fn share(&mut self, on: &mut On, windows: &NativeWindows, desktop: Option<&DemoDesktop<'_>>) {
        let AgentSettings {
            recipes,
            never,
            desktop: whole,
            ..
        } = &self.settings;
        let open: BTreeMap<_, _> = windows
            .targets()
            .filter_map(|(recipe, target)| {
                if never.contains(recipe) {
                    return None;
                }
                let mut names = recipes.iter().filter(|(_, listed)| *listed == recipe);
                let first = names.next().map(|(name, _)| name.clone());
                // Such as one of a developer launch, which has no name but this.
                let mut name = first.or_else(|| whole.then(|| recipe.to_owned()))?;
                for (other, _) in names {
                    name = format!("{name},{other}");
                }
                Some((target.surface, (target, name)))
            })
            .collect();
        let mut lines = Vec::new();
        on.windows.retain(|surface, (target, shared)| {
            let same = open.get(surface).is_some_and(|(now, _)| now == target);
            if !same {
                on.service.retire(shared.window);
                on.holding.take_if(|held| held == surface);
                lines.push(format!(
                    "closed window={} app={}",
                    shared.window.name(),
                    shared.name
                ));
            }
            same
        });
        for (surface, (target, name)) in open {
            if on.windows.contains_key(&surface) {
                continue;
            }
            let Ok(window) = on.service.register_native(target) else {
                continue;
            };
            if let Some(agent) = &on.agent {
                let _ = on.service.share(agent.grant, window);
            }
            lines.push(format!("opened window={} app={name}", window.name()));
            let shared = Shared {
                window,
                name,
                size: None,
                focused: false,
            };
            let _ = on.service.describe(window, shared.about());
            on.windows.insert(surface, (target, shared));
        }
        for (surface, (target, shared)) in &mut on.windows {
            let place = desktop
                .and_then(|desktop| desktop.driver(on.service.seat(), *surface))
                .and_then(|scene| scene.place(*target));
            let size = place.map(|place| (place.width, place.height));
            let focused = match desktop.filter(|_| *whole) {
                Some(desktop) => {
                    desktop.focused.focused_surface(on.service.seat()) == Some(*surface)
                }
                None => shared.focused,
            };
            if (size, focused) != (shared.size, shared.focused) {
                (shared.size, shared.focused) = (size, focused);
                let _ = on.service.describe(shared.window, shared.about());
            }
        }
        for line in lines {
            self.log(&line);
        }
    }

    /// Kinds and outcomes only. The journal has no key and no position. True if
    /// something that had been taken was not applied.
    fn journal(&mut self, on: &mut On) -> bool {
        let (overwritten, entries) = on.service.journal();
        let mut count = overwritten;
        self.untold.lost += overwritten.saturating_sub(on.logged);
        let mut failed = false;
        let mut lines = Vec::new();
        for entry in entries {
            count += 1;
            if count <= on.logged {
                continue;
            }
            let kind = match entry.kind {
                Some(Kind::Key) => "key",
                Some(Kind::Button) => "button",
                Some(Kind::Motion) => "motion",
                None => "unknown",
            };
            let (applied, result) = match entry.decision {
                Decision::Refused(errno) => (false, format!("refused errno={}", errno.0)),
                Decision::Finished { outcome, .. } => {
                    let applied = outcome == Outcome::Applied;
                    failed |= !applied;
                    (applied, format!("{outcome:?}").to_ascii_lowercase())
                }
            };
            let window = entry.window.name();
            lines.push((
                applied,
                format!("input window={window} kind={kind} {result}"),
            ));
        }
        on.logged = count;
        for (applied, line) in lines {
            if applied {
                self.log(&line);
            } else {
                self.refused(&line);
            }
        }
        failed
    }

    /// Starts what the agent asked for, as the person's own shortcut would.
    pub(super) fn launch(&mut self, start: impl FnOnce(&str) -> Result<(), String>) {
        // Launches come before the turn that ends access for these.
        if self.interrupted || self.over() {
            return;
        }
        let Some((grant, name)) = self.on.as_mut().and_then(|on| on.service.take_launch()) else {
            return;
        };
        // What starts takes the focus, also from a window that is kept from agents.
        let kept = self.on.as_ref().is_some_and(|on| on.kept);
        let quiet = !kept && self.touched.is_none_or(|at| at.elapsed() >= QUIET);
        let (result, line) = if !self.settings.programs.contains_key(&name) {
            // The name is the agent's own text. It stays out of the log.
            (
                Launched::NotListed,
                "launch refused reason=not-listed".into(),
            )
        } else if !quiet {
            (
                Launched::Busy,
                format!("launch refused reason=busy app={name}"),
            )
        } else if !self
            .on
            .as_ref()
            .is_some_and(|on| on.service.may_launch(grant))
        {
            (
                Launched::Failed,
                format!("launch refused reason=ended app={name}"),
            )
        } else {
            match start(&name) {
                Ok(()) => (Launched::Started, format!("launch started app={name}")),
                Err(error) => (
                    Launched::Failed,
                    format!("launch failed app={name} error={error}"),
                ),
            }
        };
        if let Some(on) = &mut self.on {
            on.service.launched(grant, result);
        }
        if result == Launched::Started {
            self.log(&line);
        } else {
            self.refused(&line);
        }
        self.tell();
    }

    pub(super) fn launch_turn(
        &mut self,
        config: &PersistentXtermSessionConfig,
        xauthority: &std::path::Path,
        applications: &mut ApplicationLaunchTurn<'_>,
        children: &mut Vec<ManagedSessionChild>,
    ) {
        let changed = self.settings.changed(&config.applications.applications);
        let changed: Vec<_> = changed.map(str::to_owned).collect();
        // The next turn ends access for it.
        if !self.settings.desktop && !changed.is_empty() {
            return;
        }
        self.launch(|name| {
            if changed.iter().any(|changed| changed == name) {
                return Err("it has changed since the login".into());
            }
            if children.iter().filter(|child| child.by_agent).count() >= RUNNING {
                return Err(format!("{RUNNING} of an agent's run already"));
            }
            if children.len() >= crate::session_actions::SESSION_ACTION_APPLICATION_CAPACITY {
                return Err("too many applications".into());
            }
            let app = config.applications.applications.get(name);
            let context = crate::diagnostics::application::LaunchContext {
                source: crate::diagnostics::application::LaunchSource::Agent,
                transaction: None,
            };
            let child = applications
                .spawn_registered(config, xauthority, app.ok_or("not registered")?, context)
                .map_err(|error| error.to_string())?;
            let mut child = ManagedSessionChild::new(Some(name.into()), child);
            child.by_agent = true;
            children.push(child);
            Ok(())
        });
    }

    pub(super) fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(rustix::event::PollFd<'a>)) {
        if let Some(on) = &self.on {
            on.service.visit_poll_fds(visit);
        }
    }

    /// Until something has to happen without anyone's writing.
    pub(super) fn wait(&self, now: Instant) -> Option<Duration> {
        let on = self.on.as_ref()?;
        let next = if on.service.pending()
            || on.acting.is_some()
            || on.picture.is_some()
            || on.service.act_asked()
        {
            on.paced.map_or(now, |at| at + PACE).max(now + PACE / 4)
        } else if let Some(left) = on.left.filter(|_| on.rests()) {
            left + NEXT
        } else {
            on.until
        };
        Some(next.saturating_duration_since(now))
    }
}

impl Shared {
    fn about(&self) -> String {
        let mut about = match self.size {
            Some((width, height)) => format!("{} {width} {height}", self.name),
            None => self.name.clone(),
        };
        if self.focused {
            about += " focused";
        }
        about
    }
}

impl On {
    fn dismiss(&mut self) {
        self.holding = None;
        self.picture = None;
        if let Some(acting) = self.acting.take() {
            acting.cancel();
        }
        if let Some(agent) = &self.agent {
            let _ = self.service.close_grant(agent.grant);
        }
    }

    /// The last agent has only just left. The next one waits at the door.
    fn rests(&self) -> bool {
        self.agent.is_none() && self.left.is_some_and(|left| left.elapsed() < NEXT)
    }

    /// A window that loses the focus forgets what is down in it.
    fn follow(&mut self, desktop: Option<&DemoDesktop<'_>>) {
        let Some(desktop) = desktop else { return };
        let now = desktop.focused.focused_surface(self.service.seat());
        let before = std::mem::replace(&mut self.focused, now);
        if before != now
            && let Some((_, old)) = before.and_then(|old| self.windows.get(&old))
        {
            self.service.focus_lost(old.window);
            self.holding = None;
        }
    }

    /// What the agent holds in any window, and what it still waits to do.
    fn let_go(&mut self) {
        self.holding = None;
        for (_, shared) in self.windows.values() {
            self.service.focus_lost(shared.window);
        }
    }

    fn send(
        seat: SeatId,
        target: Target,
        started: Instant,
        input: &impl RoutedInputIngress,
        event: Transition,
    ) {
        // Taken by the native window, which was there a moment ago.
        let _ = input.try_send(AuthorityRoutedInput {
            request: RoutedInputRequest {
                // Those of the seat's own events start at 1.
                serial: 0,
                seat,
                device: DEVICE,
                time_msec: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                target_surface: target.surface,
                global_position: Point::default(),
                local_position: Point {
                    x: event.x.into(),
                    y: event.y.into(),
                },
                kind: event.kind,
            },
            route_lease: None,
            delivery: None,
            mode: AuthorityRoutedInputMode::Deliver,
            origin: AuthorityRoutedInputOrigin::Synthetic,
            seat_layout: None,
        });
    }

    fn release(&mut self, started: Instant, input: &impl RoutedInputIngress) {
        let seat = self.service.seat();
        for (target, shared) in self.windows.values() {
            while let Some(owed) = self.service.next_event(shared.window) {
                Self::send(seat, *target, started, input, owed);
            }
        }
    }

    /// At most one event in a turn.
    fn deliver(
        &mut self,
        started: Instant,
        desktop: Option<&DemoDesktop<'_>>,
        input: &impl RoutedInputIngress,
    ) {
        let seat = self.service.seat();
        let paced = self.paced.is_none_or(|at| at.elapsed() >= PACE);
        let waiting = self.service.pending_window().filter(|_| paced);
        let mut windows = self.windows.values();
        let Some((target, window)) = waiting.and_then(|window| {
            let (target, _) = windows.find(|(_, shared)| shared.window == window)?;
            Some((*target, window))
        }) else {
            return;
        };
        // Without a scene the event waits, and expires.
        let Some(scene) = desktop.and_then(|desktop| desktop.driver(seat, target.surface)) else {
            return;
        };
        // Even a motion would end a drag of the person's in another window. While
        // the agent holds something they do not, since their input ends that.
        let accepts = self.holding.is_some() || input.accepts(target.surface);
        let mut held = self.holding;
        let decided = self.service.commit_native(&scene, window, target, |event| {
            let button_or_key = match event.kind {
                InputEventKind::Key { pressed, .. }
                | InputEventKind::PointerButton { pressed, .. } => Some(pressed),
                _ => None,
            };
            // A second press waits as well. A release never does.
            let second = held.is_some() && button_or_key == Some(true);
            if button_or_key != Some(false) && (!accepts || second) {
                return Err(std::io::ErrorKind::WouldBlock.into());
            }
            if let Some(pressed) = button_or_key {
                held = pressed.then_some(target.surface);
            }
            Self::send(seat, target, started, input, event);
            Ok(())
        });
        self.holding = held;
        if decided.is_some() {
            self.paced = Some(Instant::now());
        }
    }
}
