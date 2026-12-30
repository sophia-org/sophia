//! One supervised policy process, with no physical seat or X frontend.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sophia_config::{
    ConfigGeneration, DesktopAuthority, DesktopProfileActivationKey, DesktopShortcutTarget,
    desktop_profile_fragment, load_prepared_desktop_profile, stage_desktop_profile,
    validate_desktop_profile_fragments,
};
use sophia_headless_wm_test::interactive::Scene;
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath, SupervisedProcessKind,
};
use std::{
    fs,
    io::{self, BufRead, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[path = "launch.rs"]
mod launch;
use launch::{Launch, Owner};

struct Candidate(PathBuf);
impl Drop for Candidate {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[expect(
    dead_code,
    reason = "each private guest binary selects one resource mode"
)]
pub enum Resources {
    Paths,
    Policy,
    Recovery,
}

pub fn run(resources: Resources) {
    let over_9p = !matches!(resources, Resources::Paths);
    let recovery = matches!(resources, Resources::Recovery);
    let mut owner = Owner::new();
    let prepared =
        load_prepared_desktop_profile(Some("/desktop.kdl".as_ref()), ConfigGeneration::INITIAL)
            .unwrap();
    let program = &prepared
        .candidates
        .session
        .components
        .window_manager
        .as_ref()
        .unwrap()
        .executable;
    assert_eq!(program, Path::new("/wm"));
    let key = DesktopProfileActivationKey::from(&prepared.profile);
    let state = PathBuf::from(format!("/wm-state-{}", std::process::id()));
    let (_state_guard, staged);
    let (spec, policy) = if over_9p {
        let body = desktop_profile_fragment(&prepared.profile, DesktopAuthority::Policy).unwrap();
        let spec = ProcessLaunchSpec::new("/wm")
            .process_group()
            .protection_domain(ProtectionDomainSpec::procage_wm_probe());
        (spec, Some(std::sync::Arc::<[u8]>::from(body)))
    } else {
        let root = Path::new("/tmp")
            .canonicalize()
            .unwrap()
            .join(format!("demo-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let root = Directory(root);
        fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
        _state_guard = Directory(state.clone());
        let fragments = stage_desktop_profile(&prepared.profile, &root.0).unwrap();
        validate_desktop_profile_fragments(&fragments, key).unwrap();
        // The guest's realpath checks the metadata of each ancestor. Stage just
        // the validated policy at a fresh root name, without granting parent access.
        let file = PathBuf::from(format!("/wm-input-{}", std::process::id()));
        let mut staged_file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)
            .unwrap();
        staged = Candidate(file);
        staged_file
            .write_all(&fs::read(fragments.path(DesktopAuthority::Policy)).unwrap())
            .unwrap();
        drop(staged_file);
        let candidate = &staged.0;
        let domain = ProtectionDomainSpec::procage_wm()
            .path(ProtectionPath::read_only(candidate))
            .unwrap()
            .path(ProtectionPath::read_write(&state))
            .unwrap();
        let spec = ProcessLaunchSpec::new("/wm")
            .env("SOPHIA_WM_POLICY_CANDIDATE", candidate)
            .env("SOPHIA_WM_POLICY_CHECKPOINT", state.join("current"))
            .env("SOPHIA_WM_POLICY_PROFILE_ACTIVATION", "required")
            .process_group()
            .protection_domain(domain);
        (spec, None)
    };
    let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::WindowManager, spec);
    let mut scene = Scene::new();
    let input = io::stdin();
    let mut commands = input.lock().lines();
    let mut next = commands.next().unwrap().unwrap();
    assert_eq!(next, "reset");
    let timeout = Timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    let mut previous = None;
    for attempt in 1.. {
        // Recovery belongs to one principal. Every launch still gets a fresh
        // reservation, generation, authenticated stream and worker.
        let principal = if recovery { 1 } else { attempt };
        let role = ProtectionDomainRole::SpatialPolicy;
        let Launch {
            registration,
            reservation,
            stream,
            worker,
            custody,
        } = owner.start(&mut supervisor, principal, role, previous.as_ref());
        let auth = owner
            .coordinator
            .endpoint()
            .bind(worker.clone(), b"wm".to_vec(), b"spatial-policy".to_vec())
            .unwrap();
        let epoch = registration.launch_generation();
        let mut run = scene.start(
            stream,
            epoch,
            key.digest().bytes(),
            Box::new(auth),
            policy.clone(),
            recovery.then_some(principal),
        );
        owner.until("policy activation", |_| {
            assert!(worker.live().unwrap(), "WM exited before configuration");
            run.ready().then_some(())
        });
        let mut restoring = previous.is_some() && (!over_9p || recovery);
        let restart = loop {
            let action = if next.starts_with("Super+") {
                prepared
                    .candidates
                    .shortcut
                    .bindings
                    .iter()
                    .find(|b| {
                        b.chord.display().eq_ignore_ascii_case(&next)
                            && b.steps.is_empty()
                            && b.hold_ms.is_none()
                    })
                    .and_then(|binding| match &binding.target {
                        DesktopShortcutTarget::PolicyAction(action) => Some(action.as_str()),
                        _ => None,
                    })
                    // The bridge needs a frame even for an unbound chord.
                    // Request the current scene without dispatching an action.
                    .unwrap_or("reset")
            } else {
                &next
            };
            run.submit(action);
            owner.until("projection", |_| {
                assert!(worker.live().unwrap(), "WM exited before settlement");
                run.ready().then_some(())
            });
            if restoring {
                owner.until("checkpoint refresh", |_| run.refreshed().then_some(()));
                owner.until("refreshed projection", |_| run.ready().then_some(()));
                restoring = false;
                eprintln!("WM refreshed {epoch}");
            }
            let mut stdout = io::stdout().lock();
            stdout.write_all(&run.frame()).unwrap();
            stdout.flush().unwrap();
            drop(stdout);
            // The frame bridge issues one command and waits for its frame.
            // Keep servicing the launch owner even when the USB devices idle.
            let mut input_wait = [PollFd::new(&input, PollFlags::IN)];
            while poll(&mut input_wait, Some(&timeout)).unwrap() == 0 {
                owner.poll();
                assert!(worker.live().unwrap(), "WM exited while idle");
            }
            let Some(line) = commands.next() else {
                break false;
            };
            next = line.unwrap();
            if next == "reset" {
                break true;
            }
        };
        if restart && !over_9p {
            owner.until("checkpoint", |_| {
                state.join("current").is_file().then_some(())
            });
        }
        supervisor.request_termination().unwrap();
        assert!(!custody.is_live().unwrap() && !worker.live().unwrap());
        drop(run);
        owner.until("reap", |_| {
            supervisor.poll_termination().unwrap().then_some(())
        });
        owner.until("retirement", |c| {
            c.phase(registration).is_none().then_some(())
        });
        eprintln!("WM retired {epoch}");
        if !restart {
            break;
        }
        previous = Some(reservation);
    }
}
