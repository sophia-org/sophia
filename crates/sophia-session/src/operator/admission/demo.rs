//! One fixed sequence for one native demo window, the only window permission
//! that a personal desktop admits.
use super::*;
use sophia_protocol::ClientAdmissionId;

pub const MAX_DEMO_LEASE: Duration = Duration::from_secs(60);

/// What the owner approves besides the window itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DemoSteps {
    pub application: ClientAdmissionId,
    /// The window's size at approval. The click means nothing at another one.
    pub size: (i32, i32),
    /// Window-local, inside `size`.
    pub click: (i32, i32),
}

impl DemoSteps {
    pub(super) fn valid(self, lease_ms: u64) -> bool {
        self.application.is_valid()
            && (0..self.size.0).contains(&self.click.0)
            && (0..self.size.1).contains(&self.click.1)
            && Duration::from_millis(lease_ms) <= MAX_DEMO_LEASE
    }

    /// The whole input, in order, as the driver file takes it: Space, Backspace
    /// and the left button, each down and up.
    pub fn records(self) -> [[u8; 16]; 6] {
        const KEY: u8 = 1;
        const BUTTON: u8 = 2;
        [
            (KEY, 57, 1),
            (KEY, 57, 0),
            (KEY, 14, 1),
            (KEY, 14, 0),
            (BUTTON, 272, 1),
            (BUTTON, 272, 0),
        ]
        .map(|(kind, code, pressed): (u8, u32, u8)| {
            let (x, y) = if kind == BUTTON { self.click } else { (0, 0) };
            let mut record = [0; 16];
            record[..4].copy_from_slice(&[16, 0, kind, pressed]);
            record[4..8].copy_from_slice(&code.to_le_bytes());
            record[8..12].copy_from_slice(&x.to_le_bytes());
            record[12..].copy_from_slice(&y.to_le_bytes());
            record
        })
    }
}
