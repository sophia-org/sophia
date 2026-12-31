//! Every picture of the bar and its popout, and when to draw the next.
use sophia_shell_protocol::{ContentResourceId, ContentResourceStatus};
use std::time::{Duration, Instant};

pub const RETRY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Use {
    Free,
    /// Lent to Session, which has not returned it.
    Lent,
    /// Accepted by Session and not on screen.
    Ready,
    Shown,
    Retiring,
}

/// Two for each surface: one on screen and one for the next frame.
#[derive(Clone, Copy, Debug)]
pub struct Picture {
    pub id: ContentResourceId,
    pub popout: bool,
    pub state: Use,
}

pub struct Pictures {
    pub list: Vec<Picture>,
    pub bar_dirty: bool,
    /// Session cancels frames while locked and copies when memory is short.
    /// Try again now and then, not at once.
    pub retry_at: Option<Instant>,
}

impl Pictures {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            bar_dirty: true,
            retry_at: None,
        }
    }

    pub fn find(&self, popout: bool, state: Use) -> Option<usize> {
        self.list
            .iter()
            .position(|p| p.popout == popout && p.state == state)
    }

    pub fn waiting(&self, now: Instant) -> bool {
        self.retry_at.is_some_and(|at| now < at)
    }

    /// Session did not take a picture or a frame.
    pub fn turned_down(&mut self, now: Instant) {
        self.retry_at = Some(now + RETRY);
    }

    fn named(&mut self, id: ContentResourceId) -> Result<&mut Picture, String> {
        self.list
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| "Session named an unknown picture".into())
    }

    /// The answer to a loan. True means that Session accepted the picture.
    pub fn status(&mut self, status: &ContentResourceStatus, now: Instant) -> Result<bool, String> {
        let picture = self.named(status.resource)?;
        match (picture.state, status.status, status.reason) {
            (Use::Lent, 2, 0) => {
                picture.state = Use::Ready;
                Ok(true)
            }
            // The number is spent, but the picture was not kept. Draw it again.
            (Use::Lent, 4, _) => {
                picture.state = Use::Free;
                self.bar_dirty |= !picture.popout;
                self.turned_down(now);
                Ok(false)
            }
            _ => Err(format!("picture status {status:?}")),
        }
    }

    pub fn released(&mut self, id: ContentResourceId) -> Result<(), String> {
        let picture = self.named(id)?;
        if picture.state != Use::Retiring {
            return Err("Session released a picture still in use".into());
        }
        picture.state = Use::Free;
        Ok(())
    }
}
