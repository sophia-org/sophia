//! Supply native head and startup facts without opening a DRM device.
use super::*;

impl LiveProductionOutputRuntimeSet {
    pub(crate) fn set_native_heads_for_test(
        &mut self,
        output: OutputId,
        owner: crate::NativeFrameOwner,
        primary: RenderHeadId,
        members: impl Iterator<Item = RenderHeadId>,
    ) {
        self.outputs.get_mut(&output).unwrap().native_heads =
            NativeOutputHeads::capture(owner, primary, members);
    }

    pub(crate) fn require_native_initialization_for_test(&mut self, output: OutputId) {
        self.outputs.get_mut(&output).unwrap().native_initialized = false;
    }
}
