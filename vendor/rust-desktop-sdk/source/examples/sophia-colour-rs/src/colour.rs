//! Physical controls only. No text decoding or remembered button state.
use sophia_application_client::protocol::{Event, Input};

const BGRA: [[u8; 4]; 3] = [
    [0x21, 0x48, 0xa5, 255],
    [0xce, 0x85, 0x17, 255],
    [0x91, 0xbf, 0x38, 255],
];

#[derive(Clone, Copy, Default)]
pub struct Colour(u8);
impl Colour {
    pub fn index(self) -> u8 {
        self.0
    }

    pub fn paint(self, pixels: &mut [u8]) -> bool {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&BGRA[usize::from(self.0)]);
        }
        true
    }
}

#[derive(Default)]
pub struct Controls {
    keyboard: Option<u64>,
    pointer: Option<u64>,
    pub colour: Colour,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Action {
    None,
    Redraw,
    Close,
}

impl Controls {
    pub fn handle(&mut self, e: Event, lease: u64) -> Action {
        let key = lease != 0 && Some(lease) == self.keyboard;
        let pointer = lease != 0 && Some(lease) == self.pointer;
        let delta = match e {
            Event::Focus { .. } => {
                self.keyboard = Some(lease);
                0
            }
            Event::Unfocus { .. } | Event::Cancel { scope: 1, .. } if key => {
                self.keyboard = None;
                0
            }
            Event::Input(Input::Enter { .. }) => {
                self.pointer = Some(lease);
                0
            }
            Event::Input(Input::Leave) | Event::Cancel { scope: 2, .. } if pointer => {
                self.pointer = None;
                0
            }
            Event::Input(Input::Key {
                code,
                down: true,
                repeat: false,
                ..
            }) if key => match code {
                1 => return Action::Close,
                57 => 1,
                14 => 2,
                _ => 0,
            },
            Event::Input(Input::Button {
                code: 272,
                down: true,
                ..
            }) if pointer => 1,
            Event::CloseRequested => return Action::Close,
            _ => 0,
        };
        if delta == 0 {
            return Action::None;
        }
        self.colour.0 = (self.colour.0 + delta) % 3;
        Action::Redraw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u32, repeat: bool) -> Event {
        Event::Input(Input::Key {
            code,
            down: true,
            repeat,
            modifiers: 0,
        })
    }

    #[test]
    fn input_is_bound_to_current_visits_and_focus() {
        let mut controls = Controls::default();
        let enter = Event::Input(Input::Enter { x: 4, y: 7 });
        let click = Event::Input(Input::Button {
            code: 272,
            down: true,
            x: 4,
            y: 7,
            modifiers: 0,
        });
        let focus = Event::Focus {
            keymap: 1,
            group: 1,
            modifiers: 128,
        };
        assert_eq!(controls.handle(key(57, false), 7), Action::None);
        assert_eq!(controls.handle(click, 9), Action::None);
        assert_eq!(controls.handle(focus, 7), Action::None);
        assert_eq!(controls.handle(enter, 9), Action::None);
        assert_eq!(controls.handle(key(57, true), 7), Action::None);
        assert_eq!(controls.handle(key(57, false), 7), Action::Redraw);
        assert_eq!(
            controls.handle(Event::Cancel { scope: 1, cause: 1 }, 7),
            Action::None
        );
        assert_eq!(controls.handle(key(1, false), 7), Action::None);
        assert_eq!(controls.handle(click, 9), Action::Redraw);
        assert_eq!(controls.colour.index(), 2);
        controls.handle(Event::Cancel { scope: 2, cause: 1 }, 9);
        assert_eq!(controls.handle(click, 9), Action::None);
        controls.handle(enter, 11);
        assert_eq!(controls.handle(click, 9), Action::None);
        controls.handle(Event::Input(Input::Leave), 11);
        assert_eq!(controls.handle(click, 11), Action::None);
        controls.handle(focus, 13);
        assert_eq!(controls.handle(key(1, false), 7), Action::None);
        assert_eq!(controls.handle(key(1, false), 13), Action::Close);
        controls.handle(Event::Unfocus { cause: 1 }, 13);
        assert_eq!(controls.handle(key(1, false), 13), Action::None);
    }

    #[test]
    fn paint_fills_only_the_image() {
        for (index, expected) in [
            [0x21, 0x48, 0xa5, 255],
            [0xce, 0x85, 0x17, 255],
            [0x91, 0xbf, 0x38, 255],
        ]
        .iter()
        .enumerate()
        {
            let mut bytes = [0u8; 14];
            assert!(Colour(index as u8).paint(&mut bytes[1..13]));
            assert_eq!((bytes[0], bytes[13]), (0, 0));
            assert!(bytes[1..13].chunks_exact(4).all(|p| p == expected));
        }
    }
}
