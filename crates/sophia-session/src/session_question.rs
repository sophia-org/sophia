//! The question that Session asks before a bar's request ends the session
//! (t110). Session draws it, and only a person at this computer answers it:
//! only a hardware device may choose, and any device may cancel. The rules are those of
//! `docs/sophia-service-files.md#session-asks-first`.
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use sophia_backend_live::LiveSessionNotice;
use sophia_protocol::{DeviceId, Point, Rect};

/// How long a person has to answer.
pub const ANSWER: Duration = Duration::from_secs(30);

const LINES: usize = 4;
const CANCEL: usize = 1;
const ACTION: usize = 2;

const ESCAPE: u32 = 1;
const TAB: u32 = 15;
const ENTER: [u32; 2] = [28, 96];
const SPACE: u32 = 57;
/// Up, left, right and down.
const ARROWS: [u32; 4] = [103, 105, 106, 108];
const LEFT_BUTTON: u32 = 0x110;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Cancel,
    Act,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Input {
    Key(u32),
    Button(Choice),
}

/// One open question. It answers on a release whose press it also saw, so
/// nothing held when it opened counts, and nothing it took reaches the desktop.
#[derive(Debug)]
pub struct SessionQuestion {
    /// The action that waits for the answer.
    pub action: u64,
    opened: Instant,
    /// The devices that no program made.
    hardware: BTreeSet<DeviceId>,
    chosen: Choice,
    /// Every screen has shown the question at least once.
    shown: bool,
    down: Option<(DeviceId, Input)>,
    answer: Option<Choice>,
}

impl SessionQuestion {
    pub fn log_out(action: u64, now: Instant, hardware: BTreeSet<DeviceId>) -> Self {
        Self {
            action,
            opened: now,
            hardware,
            chosen: Choice::Cancel,
            shown: false,
            down: None,
            answer: None,
        }
    }

    pub fn chosen(&self) -> Choice {
        self.chosen
    }

    pub fn notice(&self) -> Option<LiveSessionNotice> {
        let row = |choice, text: &str| {
            let mark = if self.chosen == choice { ">" } else { " " };
            format!("{mark} {text}")
        };
        let lines: [String; LINES] = [
            "Log out? Programs that are still open will be closed.".into(),
            row(Choice::Cancel, "Cancel"),
            row(Choice::Act, "Log out"),
            "Arrow keys choose, Enter confirms, Escape cancels.".into(),
        ];
        LiveSessionNotice::new(lines.into())
    }

    /// Every screen shows the question as it now stands.
    pub fn presented(&mut self) {
        self.shown = true;
    }

    /// The answer, if any. `current` says that every screen shows the question
    /// as it now stands: nobody can agree to what they cannot see.
    pub fn answer(&self, current: bool, now: Instant) -> Option<Choice> {
        if now.saturating_duration_since(self.opened) >= ANSWER {
            return Some(Choice::Cancel);
        }
        self.answer
            .filter(|answer| *answer == Choice::Cancel || current)
    }

    pub fn key(&mut self, device: DeviceId, keycode: u32, pressed: bool) {
        if pressed {
            if keycode == ESCAPE || self.shown && self.hardware.contains(&device) {
                self.press(device, Input::Key(keycode));
            }
            return;
        }
        if !self.release(device, Input::Key(keycode)) {
            return;
        }
        match keycode {
            ESCAPE => self.settle(Choice::Cancel),
            TAB => self.choose_other(),
            SPACE => self.settle(self.chosen),
            key if ENTER.contains(&key) => self.settle(self.chosen),
            key if ARROWS.contains(&key) => self.choose_other(),
            _ => {}
        }
    }

    pub fn button(
        &mut self,
        device: DeviceId,
        button: u32,
        pressed: bool,
        at: Option<Point>,
        screens: &[Rect],
    ) {
        let target = at.filter(|_| button == LEFT_BUTTON).and_then(|at| {
            let line = screens
                .iter()
                .find_map(|screen| LiveSessionNotice::line_at(*screen, LINES, at.x, at.y))?;
            match line {
                CANCEL => Some(Choice::Cancel),
                ACTION => Some(Choice::Act),
                _ => None,
            }
        });
        match target.map(Input::Button) {
            Some(input) if pressed && self.shown && self.hardware.contains(&device) => {
                self.press(device, input)
            }
            Some(input) if !pressed && self.release(device, input) => {
                if let Some(choice) = target {
                    self.settle(choice);
                }
            }
            // Pressed or released elsewhere.
            _ => self.down = None,
        }
    }

    pub fn add_hardware(&mut self, device: DeviceId) {
        self.hardware.insert(device);
    }

    pub fn remove_device(&mut self, device: DeviceId) {
        self.hardware.remove(&device);
        self.down = self.down.filter(|down| down.0 != device);
    }

    fn press(&mut self, device: DeviceId, input: Input) {
        self.down = Some((device, input));
    }

    fn release(&mut self, device: DeviceId, input: Input) -> bool {
        let matches = self.down == Some((device, input));
        if matches {
            self.down = None;
        }
        matches
    }

    fn choose_other(&mut self) {
        if self.answer.is_none() {
            self.chosen = match self.chosen {
                Choice::Cancel => Choice::Act,
                Choice::Act => Choice::Cancel,
            };
        }
    }

    /// The first answer stands, except that Cancel always wins.
    fn settle(&mut self, choice: Choice) {
        if self.answer.is_none() || choice == Choice::Cancel {
            self.answer = Some(choice);
        }
    }
}
