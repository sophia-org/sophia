//! Confined focus agent. Use with one owner-selected focus command and
//! separate inspection approval. Never forward the grant or log the scene.
use sophia_9p_client::client::{Client, ClientLimits};
use sophia_protocol::{ControlOutcome, inspection::*};
use sophia_runtime::AdminClient;
use sophia_session::operator::{Statement, assistant_exit, run_assistant_client};
use std::io;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

fn accepts(s: &Statement) -> bool {
    s.policy.commands.commands.len() == 1 && s.policy.inspection.is_some()
}

fn switched(before: &InspectionSnapshotRecord, after: &InspectionSnapshotRecord) -> bool {
    let a = &before.snapshot;
    let b = &after.snapshot;
    before.generation == after.generation
        && before.sequence < after.sequence
        && before.loss_generation == after.loss_generation
        && a.session_generation == b.session_generation
        && a.wm_epoch == b.wm_epoch
        && a.outputs.len() == b.outputs.len()
        && a.outputs
            .iter()
            .zip(&b.outputs)
            .all(|(x, y)| (x.id, x.generation) == (y.id, y.generation))
        && b.outputs.iter().filter_map(|o| o.focus).any(|focus| {
            a.outputs.iter().all(|o| o.focus != Some(focus))
                && a.surfaces.iter().any(|s| s.id == focus)
        })
}

pub(super) fn focus(s: &Statement, client: &mut AdminClient, view: UnixStream) -> Result<bool, u8> {
    use assistant_exit::{COMMAND, FOCUS, INSPECTION};
    let generation = s.policy.inspection.ok_or(INSPECTION)?.get();
    let mut view = Client::over(view, ClientLimits::default()).map_err(|_| INSPECTION)?;
    let root = view.attach(b"", b"").map_err(|_| INSPECTION)?;
    let mut observe = || {
        let mut file = view.walk(&root, &[b"snapshot"]).ok()?;
        view.open(&mut file, false).ok()?;
        let bytes = view
            .read_to_end(&file, INSPECTION_MAX_SNAPSHOT_BYTES)
            .ok()?;
        view.clunk(file).ok()?;
        let record = decode_inspection_snapshot(&bytes).ok()?;
        (record.generation == generation && record.snapshot.state == InspectionState::Ready)
            .then_some(record)
    };
    let before = observe().ok_or(INSPECTION)?;
    if before.snapshot.surfaces.len() < 2
        || !before.snapshot.outputs.iter().any(|o| o.focus.is_some())
    {
        return Ok(false);
    }
    let (_, outcome, _) = client
        .invoke(s.policy.commands.commands[0].clone())
        .map_err(|_| COMMAND)?;
    if outcome != ControlOutcome::Committed {
        return Err(COMMAND);
    }
    // A commit can precede publication. Only retry the read.
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        if switched(&before, &observe().ok_or(INSPECTION)?) {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(FOCUS)
}

pub(super) fn start(
    granted: fn(&Statement, &mut AdminClient, UnixStream) -> Result<(), u8>,
) -> ExitCode {
    let mut failure = ExitCode::FAILURE;
    let run = |s: &Statement, commands: Option<&mut AdminClient>, view: Option<UnixStream>| {
        let (client, view) = commands.zip(view).ok_or(io::ErrorKind::InvalidData)?;
        granted(s, client, view).map_err(|code| {
            failure = ExitCode::from(code);
            io::ErrorKind::InvalidData.into()
        })
    };
    if std::env::args_os().len() == 1 && run_assistant_client(accepts, run).is_ok() {
        ExitCode::SUCCESS
    } else {
        failure
    }
}
