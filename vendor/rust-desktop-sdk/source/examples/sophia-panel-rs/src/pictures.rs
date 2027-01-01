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

/// What may end a pause early. The draft of revision 20 sets the rule for a
/// cancelled cleanup: a frame that only takes the popout away.
#[derive(Clone, Copy, PartialEq)]
enum Pause {
    /// This panel's own choice. Any click or allocation answer ends it.
    Own,
    /// A cancelled cleanup. One click on the bar ends it.
    Cleanup,
    /// The attempt after that click was cancelled too. Nothing ends it.
    Full,
}

pub struct Pictures {
    pub list: Vec<Picture>,
    pub bar_dirty: bool,
    /// Session cancels frames while locked and copies when memory is short.
    /// Try again now and then, not at once.
    pause: Option<(Instant, Pause)>,
    /// A click brought the current attempt forward.
    hurried: bool,
}

impl Pictures {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            bar_dirty: true,
            pause: None,
            hurried: false,
        }
    }

    pub fn find(&self, popout: bool, state: Use) -> Option<usize> {
        self.list
            .iter()
            .position(|p| p.popout == popout && p.state == state)
    }

    pub fn waiting(&self, now: Instant) -> bool {
        self.pause.is_some_and(|(at, _)| now < at)
    }

    /// How long the panel may sleep without missing the end of a pause.
    /// `checked` is a time before the panel last looked for something to do. A
    /// pause that ended since then may not have been noticed.
    pub fn sleep(&self, checked: Instant, now: Instant) -> Duration {
        match self.pause {
            Some((at, _)) if checked < at => RETRY.min(at.saturating_duration_since(now)),
            _ => RETRY,
        }
    }

    /// Session did not take a picture or a frame. A cleanup's wait stays.
    pub fn turned_down(&mut self, now: Instant) {
        if !self.waiting(now) || matches!(self.pause, Some((_, Pause::Own))) {
            self.pause = Some((now + RETRY, Pause::Own));
        }
    }

    pub fn cleanup_cancelled(&mut self, now: Instant) {
        let pause = if self.hurried {
            Pause::Full
        } else {
            Pause::Cleanup
        };
        self.hurried = false;
        self.pause = Some((now + RETRY, pause));
    }

    /// The frame was shown, refused or cancelled for another reason.
    pub fn attempt_ended(&mut self) {
        self.hurried = false;
    }

    /// A click on a live target, or an allocation answer.
    pub fn resume(&mut self, bar_click: bool, now: Instant) {
        match self.pause {
            Some((_, Pause::Own)) => self.pause = None,
            Some((at, Pause::Cleanup)) if bar_click && now < at => {
                self.pause = None;
                self.hurried = true;
            }
            _ => {}
        }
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
