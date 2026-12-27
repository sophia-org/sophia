//! Unprivileged conformance peer. The fixture seed has no personal authority.
#[path = "../tests/support/operator_agent_io.rs"]
mod agent_io;
#[path = "operator_agent/bridge.rs"]
mod bridge;
#[path = "operator_agent/enrollment.rs"]
mod enrollment;
#[path = "operator_agent/watch.rs"]
mod watch;
use agent_io::{bounded, read, receive_stream};
use sophia_9p_client::client::{Client, ClientLimits};
use sophia_factotum::operator::Purpose;
use sophia_protocol::{ControlCatalog, ControlOutcome, ControlOwner, inspection::*};
use sophia_runtime::{AdminClient, OperatorProfile};
use sophia_session::operator::*;
use ssh_key::{
    HashAlg, LineEnding, PrivateKey, SshSig,
    private::{Ed25519Keypair, KeypairData},
};
use std::io::{Read, Write};
use std::num::NonZeroU64;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn policy(
    principal: u64,
    desktop: Option<DesktopAccess>,
    window_access: Option<WindowAccess>,
    key: [u8; 32],
    commands: ControlCatalog,
    inspection: u64,
) -> Policy {
    Policy {
        principal: Principal::ConfinedAgent(NonZeroU64::new(principal).unwrap()),
        key,
        expires_unix: std::env::var("TRIAL_EXPIRES").unwrap().parse().unwrap(),
        profile: if desktop.is_some() {
            OperatorProfile::Operator
        } else {
            OperatorProfile::Isolated
        },
        consent: AssistantConsent::AskEveryTime,
        commands,
        inspection: NonZeroU64::new(inspection),
        window_access,
        desktop_access: desktop,
    }
}

fn purposes(resumed: bool) -> &'static str {
    if resumed { "admit" } else { "enroll,admit" }
}

fn operator(wire: &mut UnixStream, scope: &[String]) -> (UnixStream, UnixStream, Child) {
    let resumed = std::env::var("RESUMED").unwrap().parse::<bool>().unwrap();
    let enroll = (!resumed).then(|| receive_stream(wire, b'E'));
    let admit = receive_stream(wire, b'A');
    let (commands, input) = UnixStream::pair().unwrap();
    let (view, output) = UnixStream::pair().unwrap();
    let mut cmd = Command::new("/ssh-operator");
    cmd.env_clear()
        .args([
            "operator",
            if resumed { "3" } else { "1" },
            purposes(resumed),
        ])
        .arg(std::env::var("TRIAL_EXPIRES").unwrap())
        .args(scope)
        .stdin(OwnedFd::from(input))
        .stdout(OwnedFd::from(output))
        .env("ADMIT_TRANSPORT", admit.as_raw_fd().to_string());
    if let Some(socket) = &enroll {
        cmd.env("ENROLL_TRANSPORT", socket.as_raw_fd().to_string());
    }
    if std::path::Path::new("/desktop-peer").is_file() {
        cmd.env("REMOTE_DESKTOP", "1");
        if std::env::var("EXPIRE_DRAG").as_deref() == Ok("true") {
            cmd.env("EXPIRE_DRAG", "1");
        }
    }
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut cmd, admit.into(), enroll.map(Into::into))
        .unwrap();
    let child = cmd.spawn().unwrap();
    drop(cmd);
    // A refused admission closes the wire before any streams are ready.
    let mut ready = [0];
    if wire.read_exact(&mut ready).is_err() || ready != [0] {
        refused_relay(child);
    }
    (commands, view, child)
}

fn refused_relay(mut child: Child) -> ! {
    let _ = child.kill();
    let _ = child.wait();
    std::process::exit(1);
}
// The monitor and the idle SDK command connection must both remain quiet.
fn console_connected(console: &UnixStream) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(console, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
}

// The installed window trial starts with fresh allocators, one confined X
// group and one driver. Never sign a target chosen from peer-supplied data.
fn expected_window() -> WindowInput {
    let native = std::env::var("NATIVE_APPLICATION")
        .unwrap()
        .parse::<bool>()
        .unwrap();
    // The guest has only its primary X group, followed by the driver.
    let seat_check = std::env::var("TRIAL_AGENT").as_deref() == Ok("seat-check");
    WindowInput {
        application_session: NonZeroU64::MIN,
        seat: sophia_protocol::SeatId::from_raw(1),
        window: sophia_9p_authority::driver::Window::parse(b"0000000000000001").unwrap(),
        namespace: sophia_protocol::NamespaceId::from_raw(if seat_check {
            1
        } else if native {
            4
        } else {
            2
        }),
        driver: sophia_protocol::ClientAdmissionId::from_raw(2),
        driver_namespace: sophia_protocol::NamespaceId::from_raw(if seat_check {
            2
        } else if native {
            3
        } else {
            4
        }),
        demo: None,
    }
}

fn authenticate(
    wire: &mut UnixStream,
    scope: &[String],
    window: Option<WindowAccess>,
    desktop: Option<DesktopAccess>,
    bridge: &str,
    role: &str,
) -> std::io::Result<()> {
    let drive = window.is_some();
    let frames = desktop.is_some();
    let application = matches!(role, "preview" | "chosen" | "after");
    // A persistent role receives only its public facts and a private signer channel.
    let (principal, key, mut credential, local) = match std::env::var("TRIAL_IDENTITY") {
        Ok(identity) if application && !bridge.is_empty() => {
            let (principal, key, credential): (NonZeroU64, [u8; 32], Option<NonZeroU64>) =
                serde_json::from_str(&identity)?;
            (
                principal.get(),
                key,
                credential.map_or(0, NonZeroU64::get),
                None,
            )
        }
        Err(std::env::VarError::NotPresent) => {
            let (principal, credential) = match role {
                "preview" => (43, 0),
                "chosen" => (42, 0),
                "after" => (44, 0),
                "writer" | "capture" => (43, 3),
                _ => (42, 1),
            };
            let mut seed = [principal as u8; 32];
            if !bridge.is_empty() {
                assert_eq!(
                    rustix::rand::getrandom(&mut seed, rustix::rand::GetRandomFlags::empty())?,
                    32
                );
            }
            let pair = Ed25519Keypair::from_seed(&seed);
            (
                principal,
                pair.public.0,
                credential,
                Some(PrivateKey::new(KeypairData::Ed25519(pair), "").unwrap()),
            )
        }
        _ => return Err(std::io::ErrorKind::InvalidData.into()),
    };
    wire.write_all(&key)?;
    let mut remote = local
        .is_none()
        .then(|| agent_io::try_receive_stream(wire, b'K'))
        .transpose()?;
    let commands: Vec<_> = scope
        .iter()
        .map(|name| sophia_protocol::ControlCommand {
            name: name.clone(),
            owner: ControlOwner::Policy,
        })
        .collect();
    // Reconstruct scope and operation from the protected launch, never from a digest.
    let resumed = std::env::var("RESUMED").unwrap().parse::<bool>().unwrap();
    let mut original = None;
    let interactive = matches!(bridge, "control" | "browse");
    let holding = std::env::var("TRIAL_HOLD").is_ok_and(|hold| !hold.is_empty());
    let grants = if interactive || application || holding {
        let limit = std::env::var("BRIDGE_GRANTS")
            .unwrap()
            .parse::<u64>()
            .unwrap();
        assert!((1..=5).contains(&limit));
        limit
    } else {
        1
    };
    let mut attempts = if resumed {
        let attempt = if role == "reader" { 5 } else { 3 };
        attempt..=attempt
    } else {
        credential..=credential + grants
    };
    // A capture can be skipped. Its enrollment attempt depends on the caller's choices.
    let mut last = 0;
    let mut admitted = 0;
    if application {
        wire.set_read_timeout(Some(Duration::from_secs(60)))?;
    }
    loop {
        let attempt = if application {
            let mut stage = [0];
            wire.read_exact(&mut stage)?;
            if stage == [0] {
                return Ok(());
            }
            let attempt = u64::from_le_bytes(read(wire));
            if attempt <= last
                || admitted >= grants
                || stage != [if credential == 0 { 1 } else { 2 }]
            {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            last = attempt;
            if credential == 0 {
                credential = attempt;
            }
            attempt
        } else if let Some(attempt) = attempts.next() {
            attempt
        } else {
            break;
        };
        let purpose = if attempt == credential {
            Purpose::Enroll
        } else {
            Purpose::Admit
        };
        let mut seat = [0; 32];
        wire.read_exact(&mut seat)?;
        let session = u64::from_le_bytes(read(wire));
        let launch = u64::from_le_bytes(read(wire));
        let generation = u64::from_le_bytes(read(wire));
        let inspection = u64::from_le_bytes(read(wire));
        assert_eq!(
            inspection == 0,
            drive || frames || matches!(bridge, "commands" | "invoke")
        );
        let facts = (seat, session, launch, generation, inspection);
        assert_eq!(*original.get_or_insert(facts), facts);
        let statement = Statement {
            window: (drive && purpose == Purpose::Admit).then(expected_window),
            purpose,
            seat,
            session,
            attempt,
            credential,
            lock_epoch: 0,
            desktop: Desktop::Disposable,
            policy: policy(
                principal,
                desktop,
                window,
                key,
                ControlCatalog {
                    generation,
                    commands: commands.clone(),
                },
                inspection,
            ),
            channel: Channel::Launch {
                principal,
                namespace: if role == "writer" {
                    4
                } else if role == "after" {
                    6
                } else if matches!(role, "preview" | "capture")
                    || desktop == Some(DesktopAccess::LaunchWitness)
                {
                    5
                } else if drive || frames {
                    expected_window().driver_namespace.raw()
                } else {
                    3
                },
                launch,
                audience: principal,
            },
            lease_ms: if purpose == Purpose::Enroll {
                0
            } else {
                10_000
            },
        };
        let nonce = read(wire);
        let proof = if let Some(signer) = &mut remote {
            enrollment::sign(
                signer,
                &enrollment::Facts {
                    purpose,
                    seat,
                    session,
                    launch,
                    attempt,
                    catalog: generation,
                    inspection,
                    nonce,
                },
            )?
        } else {
            let data = sophia_factotum::operator::message(purpose, statement.binding()?, nonce);
            SshSig::sign(
                local.as_ref().unwrap(),
                sophia_factotum::operator::namespace(purpose),
                HashAlg::Sha512,
                &data,
            )
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap()
            .into_bytes()
        };
        wire.write_all(&(proof.len() as u32).to_le_bytes())?;
        wire.write_all(&proof)?;
        if purpose == Purpose::Admit && !bridge.is_empty() {
            let grant = &statement.policy.commands;
            if holding {
                if !bridge::hold::run(wire, grant, attempt == credential + 1)? {
                    return Ok(());
                }
                continue;
            }
            if application {
                bridge::run(bridge, wire, grant, inspection)?;
                admitted += 1;
                wire.write_all(&[3])?;
                continue;
            }
            if !interactive {
                return bridge::run(bridge, wire, grant, inspection);
            }
            if !bridge::session(wire, grant, inspection, bridge == "control")? {
                return Ok(());
            }
        }
    }
    assert!(!interactive, "renewal exceeded grant limit");
    Ok(())
}

fn stop_barrier(wire: &mut UnixStream) -> std::io::Result<()> {
    wire.write_all(&[1])?;
    let mut reply = [0];
    wire.read_exact(&mut reply)?;
    if reply != [2] {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn require_closed(mut stream: &UnixStream) {
    // No second attach and no replay after the peer exits.
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    match stream.read(&mut [0]) {
        Ok(0) => (),
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
        result => panic!("connection after stop: {result:?}"),
    }
}

fn sdk_observation(wire: &mut UnixStream, commands: UnixStream, view: UnixStream, action: &str) {
    use std::process::{Command, Stdio};
    // The peer takes ownership of both protocols. Only its private result
    // pipe carries the two bounded snapshots back to this agent.
    let mut peer = Command::new("/observe-peer");
    peer.env_clear()
        .args(["-", action, "operator-observe"])
        .stdin(OwnedFd::from(commands.try_clone().unwrap()))
        .stderr(OwnedFd::from(view.try_clone().unwrap()))
        .stdout(Stdio::piped());
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut peer);
    let mut child = peer.spawn().unwrap();
    drop(peer);
    let mut pipe = child.stdout.take().unwrap();
    let mut snapshot = || {
        let mut size = [0; 4];
        pipe.read_exact(&mut size).unwrap();
        let size = u32::from_le_bytes(size) as usize;
        assert!((1..=4096).contains(&size));
        let mut data = vec![0; size];
        pipe.read_exact(&mut data).unwrap();
        decode_inspection_snapshot(&data).unwrap().snapshot
    };
    let before = snapshot();
    let mut after = snapshot();
    assert_eq!(pipe.read(&mut [0]).unwrap(), 0);
    assert!(child.wait().unwrap().success());
    assert!(switched_focus(&before, &after));
    // Check the oracle against unrelated changes to this same scene.
    assert!(!switched_focus(&before, &before));
    after.surfaces.reverse();
    assert!(switched_focus(&before, &after));
    after.surfaces[0].id.generation ^= 1;
    assert!(!switched_focus(&before, &after));
    assert!(console_connected(&commands) && console_connected(&view));
    eprintln!("operator_trial sdk_inspection=pass");
    stop_barrier(wire).unwrap();
    require_closed(&commands);
    require_closed(&view);
}

fn switched_focus(before: &InspectionSnapshot, after: &InspectionSnapshot) -> bool {
    let focused = |s: &InspectionSnapshot| {
        let [output] = s.outputs.as_slice() else {
            return None;
        };
        let [a, b] = s.surfaces.as_slice() else {
            return None;
        };
        let focus = output.focus?;
        (s.state == InspectionState::Ready && a.id != b.id && (a.id == focus || b.id == focus))
            .then_some((
                (output.id, output.generation, a.id.min(b.id), a.id.max(b.id)),
                focus,
            ))
    };
    let (Some((original, old)), Some((current, new))) = (focused(before), focused(after)) else {
        return false;
    };
    before.session_generation == after.session_generation
        && before.wm_epoch == after.wm_epoch
        && original == current
        && old != new
}

fn desktop_peer(
    wire: &mut UnixStream,
    peer: &str,
    mode: &str,
    view: UnixStream,
    input: Option<UnixStream>,
) -> std::io::Result<()> {
    let mut cmd = Command::new(format!("/{peer}-peer"));
    cmd.env_clear()
        .arg(mode)
        .stdin(OwnedFd::from(view.try_clone().unwrap()));
    if let Some(keys) = &input {
        cmd.stdout(OwnedFd::from(keys.try_clone().unwrap()))
            .stderr(std::process::Stdio::piped());
    } else {
        cmd.stdout(std::process::Stdio::piped());
    }
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut cmd);
    let mut child = cmd.spawn().unwrap();
    drop(cmd);
    let marker = format!("desktop_peer {mode} pass\n");
    let mut seen = Vec::new();
    let result: &mut dyn Read = if input.is_some() {
        child.stderr.as_mut().unwrap()
    } else {
        child.stdout.as_mut().unwrap()
    };
    result
        .take(marker.len() as u64 + 1)
        .read_to_end(&mut seen)
        .unwrap();
    assert!(child.wait().unwrap().success() && seen == marker.as_bytes());
    stop_barrier(wire)?;
    require_closed(&view);
    if let Some(keys) = input {
        require_closed(&keys);
    }
    // The relay can report its own exit on this descriptor at the same time.
    std::io::stderr().write_all(format!("operator_trial {peer}_peer=exited\n").as_bytes())
}

fn main() {
    assert!(std::env::var_os("DISPLAY").is_none());
    assert!(!std::path::Path::new("/tmp/.X11-unix").exists());
    let mut actions: Vec<String> =
        serde_json::from_str(&std::env::var("ACTIONS").unwrap()).unwrap();
    let role = std::env::var("TRIAL_AGENT").unwrap_or_default();
    if role == "reader" {
        actions.truncate(1);
    } else if role == "writer" {
        actions.reverse();
    }
    let mut scope = actions.clone();
    scope.sort();
    scope.dedup();
    assert!(!std::path::Path::new("/custody").exists());
    let mut wire = bounded(UnixStream::connect("/run/fixture/owner").unwrap());
    let refused = || {
        std::env::var("EXPECT_REFUSAL")
            .unwrap()
            .parse::<bool>()
            .unwrap()
    };
    if std::path::Path::new("/ssh-operator").is_file() {
        let (commands, inspection, mut client) = operator(&mut wire, &scope);
        if std::path::Path::new("/desktop-peer").is_file() {
            assert!(actions.is_empty());
            let mode = if refused() { "interrupt" } else { "act" };
            if desktop_peer(&mut wire, "desktop", mode, commands, Some(inspection)).is_err() {
                refused_relay(client);
            }
        } else {
            exercise(wire, actions, scope, commands, inspection);
        }
        assert!(client.wait().unwrap().success());
    } else {
        let mode = std::env::var("BRIDGE").unwrap_or_default();
        let right = std::env::var("TRIAL_WINDOW_RIGHT").unwrap_or_default();
        let window = match (
            matches!(mode.as_str(), "input" | "hold")
                || std::path::Path::new("/window-peer").is_file(),
            std::path::Path::new("/semantic-peer").is_file(),
            matches!(mode.as_str(), "paste" | "copy")
                || std::path::Path::new("/clipboard-peer").is_file(),
            right.as_str(),
        ) {
            (false, false, false, "") => None,
            (true, false, false, "") => Some(WindowAccess::Input),
            (false, false, true, "copy") => Some(WindowAccess::CopyFromWindow),
            (false, false, true, "paste") => Some(WindowAccess::PasteToWindow),
            (false, true, false, "read") => Some(WindowAccess::ReadToggle),
            (false, true, false, "activate") => Some(WindowAccess::ActivateToggle),
            _ => panic!("ambiguous window peer"),
        };
        let drive = window.is_some();
        let mut desktop = match mode.as_str() {
            "capture" => Some(DesktopAccess::Capture),
            "frames" => Some(DesktopAccess::Frames),
            "scroll" => Some(DesktopAccess::Input),
            "launch" => Some(DesktopAccess::LaunchWitness),
            _ => None,
        };
        for (peer, access) in [
            ("launch-peer", DesktopAccess::LaunchWitness),
            ("frame-peer", DesktopAccess::Frames),
            ("capture-peer", DesktopAccess::Capture),
            ("desktop-peer", DesktopAccess::InputAndFrames),
            ("input-peer", DesktopAccess::Input),
        ] {
            if std::path::Path::new("/").join(peer).is_file() && desktop.replace(access).is_some() {
                panic!("ambiguous peer");
            }
        }
        assert!(!(drive && desktop.is_some()));

        assert_eq!(
            drive || desktop.is_some() || mode == "inspect",
            scope.is_empty()
        );
        if role == "writer" && std::env::var("RESUMED").as_deref() == Ok("true") {
            for seed in [43, 44] {
                wire.write_all(&Ed25519Keypair::from_seed(&[seed; 32]).public.0)
                    .unwrap();
            }
            assert_eq!(read::<1>(&mut wire), [b'R']);
            return;
        }
        if authenticate(&mut wire, &scope, window, desktop, &mode, &role).is_err() {
            std::process::exit(1);
        }
        if !mode.is_empty() {
            return;
        }
        if let Some(access) = desktop {
            let (peer, mode, tag) = match access {
                DesktopAccess::LaunchWitness => ("launch", "launch", b'L'),
                DesktopAccess::Input => ("input", "keys", b'I'),
                DesktopAccess::Frames => ("frame", "observe", b'F'),
                DesktopAccess::Capture => ("capture", "capture", b'F'),
                DesktopAccess::InputAndFrames => {
                    ("desktop", if refused() { "interrupt" } else { "act" }, b'F')
                }
            };
            let view = receive_stream(&wire, tag);
            let input =
                (access == DesktopAccess::InputAndFrames).then(|| receive_stream(&wire, b'I'));
            desktop_peer(&mut wire, peer, mode, view, input).unwrap();
            return;
        }
        if !right.is_empty() {
            let (role, peer, marker, mode, tag) = match right.as_str() {
                "copy" => ("clipboard", "clipboard", "desktop", "receive", b'P'),
                "paste" => ("clipboard", "clipboard", "desktop", "send", b'P'),
                "read" => ("toggle", "semantic", "semantic", "observe", b'T'),
                "activate" => ("toggle", "semantic", "semantic", "recipient", b'T'),
                _ => unreachable!(),
            };
            let stream = receive_stream(&wire, tag);
            let mut cmd = Command::new(format!("/{peer}-peer"));
            cmd.env_clear()
                .arg(mode)
                .stdin(OwnedFd::from(stream.try_clone().unwrap()))
                .stdout(std::process::Stdio::piped());
            sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut cmd);
            let mut child = cmd.spawn().unwrap();
            drop(cmd);
            let expected = format!("{marker}_peer {mode} pass\n");
            let mut marker = vec![0; expected.len()];
            child
                .stdout
                .as_mut()
                .unwrap()
                .read_exact(&mut marker)
                .unwrap();
            assert!(marker == expected.as_bytes());
            // A sender's Rwrite alone cannot confirm that the application read.
            // The receiving witness closes after checking the complete value.
            if right == "paste" {
                assert!(child.wait().unwrap().success());
            }
            stop_barrier(&mut wire).unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success() && output.stdout.is_empty());
            require_closed(&stream);
            // Session and the supervised application share this diagnostic stream.
            std::io::stderr()
                .write_all(
                    format!("\noperator_trial {role}_peer=exited right={right}\n").as_bytes(),
                )
                .unwrap();
            return;
        }
        if drive {
            let input = receive_stream(&wire, b'I');
            let mut cmd = Command::new("/window-peer");
            if std::env::var("TRIAL_EDIT").as_deref() == Ok("1") {
                cmd.arg("--edit");
            }
            cmd.env_clear()
                .stdin(OwnedFd::from(input.try_clone().unwrap()));
            sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut cmd);
            assert_eq!(cmd.status().unwrap().code(), Some(i32::from(refused())));
            drop(cmd);
            stop_barrier(&mut wire).unwrap();
            require_closed(&input);
            std::io::stderr()
                .write_all(b"\noperator_trial window_peer=exited\n")
                .unwrap();
            return;
        }
        let commands = receive_stream(&wire, b'C');
        let inspection = receive_stream(&wire, b'V');
        exercise(wire, actions, scope, commands, inspection);
    }
}

fn exercise(
    mut wire: UnixStream,
    actions: Vec<String>,
    scope: Vec<String>,
    commands: UnixStream,
    inspection: UnixStream,
) {
    if std::path::Path::new("/observe-peer").is_file() {
        assert_eq!(actions.len(), 1);
        sdk_observation(&mut wire, commands, inspection, &actions[0]);
        return;
    }
    let mut internal = if std::path::Path::new("/command-peer").is_file() {
        assert_eq!(actions.len(), 1);
        None
    } else {
        let mut client = AdminClient::over(commands.try_clone().unwrap()).unwrap();
        let permitted = client.commands().unwrap();
        assert!(permitted.commands.iter().map(|c| &c.name).eq(&scope));
        eprintln!("operator_trial commands={scope:?} inspection=granted");
        Some((client, permitted))
    };
    let mut view = Client::over(inspection, ClientLimits::default()).unwrap();
    let root = view.attach(b"", b"").unwrap();
    let mut observe = || {
        let mut file = view.walk(&root, &[b"snapshot"]).unwrap();
        view.open(&mut file, false).unwrap();
        let bytes = view
            .read_to_end(&file, INSPECTION_MAX_SNAPSHOT_BYTES)
            .unwrap();
        view.clunk(file).unwrap();
        let snapshot = decode_inspection_snapshot(&bytes).unwrap().snapshot;
        assert_eq!(snapshot.state, InspectionState::Ready);
        assert_eq!(snapshot.surfaces.len(), 2);
        snapshot.outputs[0].focus.unwrap()
    };
    let mut focus = observe();
    let repeat =
        (std::env::var("TRIAL_AGENT").as_deref() == Ok("writer")).then(|| actions[0].clone());
    for name in actions {
        if let Some((client, permitted)) = &mut internal {
            let command = permitted.commands.iter().find(|c| c.name == name).unwrap();
            let outcome = client.invoke(command.clone()).unwrap();
            eprintln!(
                "operator_trial action={name:?} outcome={:?} before={focus:?}",
                outcome.1
            );
            assert_eq!(outcome.1, ControlOutcome::Committed);
        } else {
            // Exactly one command client speaks 9P here. Its supervisor
            // retains a duplicate only to keep the combined lease open.
            let mut peer = std::process::Command::new("/command-peer");
            peer.env_clear()
                .args(["-", &name, "operator-desktop"])
                .stdin(std::process::Stdio::from(OwnedFd::from(
                    commands.try_clone().unwrap(),
                )));
            sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut peer);
            assert!(peer.status().unwrap().success());
            eprintln!("operator_trial command_peer=exited action={name:?} before={focus:?}");
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let after = observe();
            if after != focus {
                eprintln!("operator_trial observed={after:?}");
                focus = after;
                break;
            }
            assert!(Instant::now() < deadline, "focus unchanged");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    if let Some(name) = repeat {
        let (client, permitted) = internal.as_mut().unwrap();
        let command = permitted.commands.iter().find(|c| c.name == name).unwrap();
        let pending = client.invoke(command.clone());
        assert!(pending.is_err() || pending.unwrap().1 == ControlOutcome::Denied);
        assert!(client.commands().is_err());
        assert!(view.walk(&root, &[b"snapshot"]).is_err());
        eprintln!("operator_trial writer=closed");
    }
    if internal.is_none() {
        assert!(
            console_connected(&commands),
            "command stream ended before stop"
        );
    }
    stop_barrier(&mut wire).unwrap();
    if let Some((mut client, _)) = internal {
        assert!(client.commands().is_err());
    } else {
        require_closed(&commands);
    }
    assert!(view.walk(&root, &[b"snapshot"]).is_err());
}
