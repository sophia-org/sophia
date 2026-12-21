//! Simulated coverage for the isolated trial and admission tests.
use crate::operator::OperatorDisplay;
use sophia_backend_live::session_content_fixture::SessionContentFixture;
use sophia_engine::HeadlessOutput;
use sophia_protocol::{OutputId, Size};
use std::io;

pub(in crate::live_session) struct TrialDisplay {
    pub(super) screen: SessionContentFixture,
    pub(super) delay: Option<OutputId>,
}

impl OperatorDisplay for TrialDisplay {
    fn set_notice(
        &mut self,
        notice: Option<sophia_backend_live::LiveSessionNotice>,
    ) -> io::Result<()> {
        let showing = notice.is_some();
        self.screen.queue_notice(notice);
        if showing {
            for out in Self::outputs() {
                self.screen.simulate_submit(out.id);
                if self.screen.presented_notice().is_some() {
                    return Err(io::Error::other("notice presented before completion"));
                }
                if Some(out.id) != self.delay {
                    self.screen.simulate_completion(out.id);
                }
            }
        }
        Ok(())
    }

    fn presented(&mut self) -> Option<sophia_backend_live::PresentedSessionNotice<'_>> {
        self.screen.presented_notice()
    }
}

impl TrialDisplay {
    pub(super) fn outputs() -> [HeadlessOutput; 2] {
        [1, 2].map(|id| HeadlessOutput {
            id: OutputId::from_raw(id),
            size: Size {
                width: 1024,
                height: 640,
            },
            scale: 1,
        })
    }

    pub(super) fn try_new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            screen: SessionContentFixture::new(&Self::outputs())?,
            delay: None,
        })
    }
}

impl Drop for TrialDisplay {
    fn drop(&mut self) {
        self.screen.teardown();
    }
}
