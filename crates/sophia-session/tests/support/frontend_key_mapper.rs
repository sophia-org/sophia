#![cfg(test)]

use super::FrontendKeyMapper;

impl FrontendKeyMapper {
    pub(in crate::live_session) fn new() -> Self {
        Self::default()
    }

    pub(in crate::live_session) fn modifier_mask(self) -> u16 {
        self.0.modifier_mask()
    }
}
