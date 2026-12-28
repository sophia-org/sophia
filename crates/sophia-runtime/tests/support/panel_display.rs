#![cfg(test)]
//! Stand in for the content store in the raw transport fixtures. Keep only
//! pictures the display owner reported as used. A journal ack is insufficient.
use super::*;
use crate::WindowImageRef;
use crate::private_transfer::Displayed;

#[derive(Default)]
pub(super) struct Display {
    used: [Option<WindowImageRef>; 2],
}
pub(super) type Retained = Box<[Option<Displayed>; 2]>;

impl Display {
    pub(super) fn finish(self, lanes: Vec<Lane>) -> Retained {
        let mut retained = Retained::default();
        for ((place, reader), lane) in retained.iter_mut().zip(self.used).zip(lanes) {
            if let Some(reader) = reader {
                *place = lane
                    .rx
                    .into_fixture_input()
                    .into_displayed(lane.scope, reader);
            }
        }
        retained
    }
}

pub(super) fn without_store(
    rx: &mut PanelReceiver<Stream>,
) -> Result<&mut Receiver<Stream>, Errno> {
    Ok(rx.fixture_input())
}

impl ShellFiles {
    pub(in crate::shell_transport) fn take_transfer_displayed(
        &mut self,
        index: usize,
    ) -> Option<Displayed> {
        let Pilot::Off(retained) = &mut self.trial else {
            return None;
        };
        retained.get_mut(index)?.take()
    }
    /// Called by the trusted display owner only, never by a journal ack.
    pub(in crate::shell_transport) fn transfer_used(
        &mut self,
        index: usize,
        image: &WindowImageRef,
    ) -> Result<(), Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        let lane = t.lanes.get(index).ok_or(Errno::ESTALE)?;
        let used = &mut t.display.used[index];
        if image.id().window != lane.site.target
            || used
                .as_ref()
                .is_some_and(|r| r.id().frame >= image.id().frame)
        {
            return Err(Errno::ESTALE);
        }
        *used = Some(image.clone());
        Ok(())
    }
    pub(in crate::shell_transport) fn transfer_picture(
        &mut self,
        index: usize,
        engine: EngineInstance,
    ) -> Option<WindowImageRef> {
        let Pilot::Active(t) = &mut self.trial else {
            return None;
        };
        let lane = t.lanes.get_mut(index)?;
        lane.rx.fixture_input().reference(lane.scope, engine)
    }
}
