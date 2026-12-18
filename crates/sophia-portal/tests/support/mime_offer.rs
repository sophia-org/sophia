use sophia_portal::handlers::OfferedPayloadHandler;
use sophia_protocol::{PortalRequest, PortalTransferKind};
use std::sync::Arc;

pub const BINARY: &str = "application/octet-stream";
pub const TYPES: [&str; 3] = ["text/plain", BINARY, "image/png"];

pub fn handler() -> OfferedPayloadHandler<impl Fn(&PortalRequest) -> Option<Arc<[String]>>> {
    OfferedPayloadHandler {
        kind: PortalTransferKind::Clipboard,
        lookup: |request: &PortalRequest| {
            let t = &request.transfer;
            (t.transfer.raw() == 1 && t.generation == 9).then(|| TYPES.map(String::from).into())
        },
    }
}

pub fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i ^ (i >> 8)) as u8).collect()
}
