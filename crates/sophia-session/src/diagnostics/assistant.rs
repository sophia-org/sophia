//! Private progress for a single attended login. No event payloads, identities,
//! clocks or arbitrary strings cross from the seat to the writer.
use super::storage::Directory;
use rustix::fs::OFlags;
use std::{
    io::{self, Write},
    path::Path,
    sync::mpsc,
    thread,
};

#[derive(Debug)]
pub(crate) enum Stage {
    Ready,
    HoldTooShort,
    HoldTooLong,
    HoldStale,
    HoldExpired,
    AuthorityUnavailable,
    SeatChanged,
    SessionStopping,
    RequestRejected,
    Requested,
    InspectionUnavailable,
    WindowUnavailable,
    WaitingForOwner,
    BeginRefused,
    ProofStarted,
    ReviewQueued,
    ReviewPresented(usize),
    Enrolled,
    Approved,
    IndicatorQueued,
    IndicatorPresented(usize),
    Granted,
    CommandReceived,
    GrantEnded,
    Withdrawn,
    Refused,
    Expired,
    Cancelled,
    InputInterrupted,
    DisplayUnavailable,
    ClientCommandUnconfirmed,
    ClientInspectionFailed,
    ClientFocusUnconfirmed,
    ClientExited,
    Unavailable,
}

impl Stage {
    pub(crate) fn client_exit(status: Option<std::process::ExitStatus>) -> Self {
        use crate::operator::assistant_exit;
        match status
            .and_then(|s| s.code())
            .and_then(|n| u8::try_from(n).ok())
        {
            Some(assistant_exit::COMMAND) => Self::ClientCommandUnconfirmed,
            Some(assistant_exit::INSPECTION) => Self::ClientInspectionFailed,
            Some(assistant_exit::FOCUS) => Self::ClientFocusUnconfirmed,
            _ => Self::ClientExited,
        }
    }
}

const LIMIT: usize = 128;

pub(crate) struct Recorder(mpsc::SyncSender<Stage>);

impl Recorder {
    pub(crate) fn record(&self, stage: Stage) {
        // A full queue means the entire file budget has already been sent.
        // Never wait for the reader or change an admission decision.
        let _ = self.0.try_send(stage);
    }
}

/// Only the private login entry opts in. Finish the writer after Session exits.
pub(crate) fn record_login<T>(root: &Path, run: impl FnOnce(Recorder) -> T) -> io::Result<T> {
    let name = format!("sophia-assistant-{}.status", std::process::id());
    let mut file = Directory::open_existing_run(root)?
        .file(&name, OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY)?;
    let (sender, receiver) = mpsc::sync_channel(LIMIT);
    thread::scope(|scope| {
        thread::Builder::new()
            .name("assistant-status".into())
            .spawn_scoped(scope, move || -> io::Result<()> {
                for _ in 0..LIMIT {
                    let Ok(stage) = receiver.recv() else {
                        return file.write_all(b"End\n");
                    };
                    let line = match stage {
                        Stage::ReviewPresented(n) => format!("ReviewPresented heads={n}\n"),
                        Stage::IndicatorPresented(n) => format!("IndicatorPresented heads={n}\n"),
                        other => format!("{other:?}\n"),
                    };
                    file.write_all(line.as_bytes())?;
                }
                file.write_all(b"Limit\n")
            })?;
        Ok(run(Recorder(sender)))
    })
}
