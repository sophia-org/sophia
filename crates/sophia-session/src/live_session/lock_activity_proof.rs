//! Exercise the notice watch on retired heads during the injected lock.
//! No remote peer, grant or stream participates.
use super::NativeOperatorDisplay;
use crate::operator::OperatorDisplay;
use sophia_backend_live::{LiveSessionLockCoverage, LiveSessionNotice};
use sophia_engine::HeadlessOutput;
use std::{
    io::{self, Read},
    os::unix::net::UnixStream,
};

pub(super) struct Proof {
    owner: u64,
    cover: LiveSessionLockCoverage,
    stage: Stage,
    pub(super) interrupted: bool,
}

enum Stage {
    Queued(LiveSessionNotice),
    Visible(UnixStream),
    Clearing,
}

impl Proof {
    pub(super) fn start(
        display: &mut NativeOperatorDisplay<'_>,
        cover: LiveSessionLockCoverage,
    ) -> Option<Box<Self>> {
        let notice = LiveSessionNotice::lock_activity(
            cover.epoch,
            "Lock display check  |  Local input only".into(),
        )?;
        display.set_notice(Some(notice.clone())).ok()?;
        Some(Box::new(Self {
            owner: display.native.retirement_owner_identity(),
            cover,
            stage: Stage::Queued(notice),
            interrupted: false,
        }))
    }

    pub(super) fn turn(
        &mut self,
        display: &mut NativeOperatorDisplay<'_>,
        cover: Option<LiveSessionLockCoverage>,
        outputs: &[HeadlessOutput],
    ) -> io::Result<bool> {
        if cover != Some(self.cover) || display.native.retirement_owner_identity() != self.owner {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match &mut self.stage {
            Stage::Queued(notice) => {
                if self.interrupted {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let Some(shown) = display.presented() else {
                    return Ok(false);
                };
                if !shown.confirms(notice) || !shown.locked_on(self.owner, self.cover) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let watch = shown.watch()?;
                watch.set_nonblocking(true)?;
                self.stage = Stage::Visible(watch);
                crate::session_println!(
                    "sophia_lock_activity_proof schema=1 status=presented epoch={} outputs={} heads={}",
                    self.cover.epoch.raw(),
                    self.cover.outputs,
                    self.cover.heads
                );
                return Ok(false);
            }
            Stage::Visible(watch) => {
                if display.presented().is_none()
                    || !matches!(watch.read(&mut [0]), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
                {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                if !self.interrupted {
                    return Ok(false);
                }
                display.set_notice(None)?;
                if watch.read(&mut [0])? != 0 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                self.stage = Stage::Clearing;
                crate::session_println!("sophia_lock_activity_proof schema=1 status=revoked");
            }
            Stage::Clearing => {}
        }
        // EOF proves revocation. Only a later flip proves the line is gone.
        let mut heads = 0;
        for output in outputs {
            for frame in display.native.presented_output_head_frames(output.id) {
                if frame.is_none_or(|f| f.compositor_display_list.commands.len() != 1) {
                    return Ok(false);
                }
                heads += 1;
            }
        }
        if heads != self.cover.heads || outputs.len() != self.cover.outputs {
            return Err(io::ErrorKind::InvalidData.into());
        }
        crate::session_println!(
            "sophia_lock_activity_proof schema=1 status=cleared epoch={} outputs={} heads={}",
            self.cover.epoch.raw(),
            self.cover.outputs,
            heads
        );
        Ok(true)
    }
}
