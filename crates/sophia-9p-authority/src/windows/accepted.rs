//! The accepted frames of one window whose Presented is owed, and which of them
//! Session asks Engine to give back. Engine decides, and until its answer
//! nothing changes here.
use std::collections::BTreeMap;

struct Frame {
    ring: u64,
    configure: u64,
    /// The first accepted answer to its Configure.
    first: bool,
    asked: bool,
}

#[derive(Default)]
pub(super) struct Accepted(BTreeMap<u64, Frame>);

/// A frame to ask Engine for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Unwanted {
    pub frame: u64,
    /// The first answer to an old Configure, after a newer one was answered.
    /// If not, a newer offer waits for its image.
    pub outdated: bool,
}

impl Accepted {
    /// `answered` is the Configure that the frame before it answered.
    pub fn insert(&mut self, frame: u64, ring: u64, configure: u64, answered: u64) {
        let first = configure != answered;
        self.0.insert(
            frame,
            Frame {
                ring,
                configure,
                first,
                asked: false,
            },
        );
    }

    /// The ring of a frame that is presented now. None if it was before.
    pub fn remove(&mut self, frame: u64) -> Option<u64> {
        self.0.remove(&frame).map(|frame| frame.ring)
    }

    pub fn rings(&self) -> impl Iterator<Item = u64> {
        self.0.values().map(|frame| frame.ring)
    }

    /// The next frame to ask for. Each is asked for once. `blocked` is the ring
    /// in which the oldest unread offer waits for an image.
    pub fn unwanted(&mut self, answered: u64, blocked: Option<u64>) -> Option<Unwanted> {
        let outdated = |frame: &Frame| frame.first && !frame.asked && frame.configure < answered;
        if let Some((&at, frame)) = self.0.iter_mut().find(|(_, frame)| outdated(frame)) {
            frame.asked = true;
            return Some(Unwanted {
                frame: at,
                outdated: true,
            });
        }
        // Engine uses the oldest first, so the newest that may go is the likeliest
        // to wait still. While it is asked for, no other one is.
        let may_go = |(_, frame): &(&u64, &mut Frame)| Some(frame.ring) == blocked && !frame.first;
        let (&at, frame) = self.0.iter_mut().rev().find(may_go)?;
        if frame.asked {
            return None;
        }
        frame.asked = true;
        Some(Unwanted {
            frame: at,
            outdated: false,
        })
    }
}
