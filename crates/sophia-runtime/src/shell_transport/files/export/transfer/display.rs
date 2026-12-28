//! The content store holds the displayed picture across disconnects.
//! No copy or extra reader belongs to the transport.
use super::*;

#[derive(Default)]
pub(super) struct Display;
#[derive(Default)]
pub(in crate::shell_transport::files::export) struct Retained;

impl Display {
    pub(super) fn finish(self, _lanes: Vec<Lane>) -> Retained {
        Retained
    }
}

pub(super) fn without_store(_: &mut PanelReceiver<Stream>) -> Result<&mut Receiver<Stream>, Errno> {
    Err(Errno::ESTALE)
}
