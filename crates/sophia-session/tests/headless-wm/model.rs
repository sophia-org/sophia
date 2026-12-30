//! The private fixtures retain one synthetic scene across WM replacements.
use super::*;
pub struct Desktop {
    pub(super) qids: PolicyFilesystemQids,
    pub(super) reducer: PolicyProjectionReducer,
}

impl Desktop {
    pub fn new(scene: PolicySceneSnapshot) -> Self {
        Self {
            qids: PolicyFilesystemQids::new(),
            reducer: PolicyProjectionReducer::new(scene).unwrap(),
        }
    }
}
#[derive(PartialEq, Debug)]
pub(super) enum Phase {
    Admission,
    Configuration,
    Ready,
    Proposal,
    Outcome,
    Saving,
    Done,
}

pub const CAPS: u64 = SOPHIA_WM_CAPABILITY_CONFIGURATION
    | SOPHIA_WM_CAPABILITY_CHROME
    | SOPHIA_WM_CAPABILITY_PROFILE_ACTIVATION;
