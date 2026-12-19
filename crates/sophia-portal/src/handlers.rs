//! Kind-specific payload contracts, separate from grant and journal custody.
use sophia_9p::Errno;
use sophia_protocol::{PortalRequest, PortalTransferKind, portal_files::PortalFileRevision};
use std::sync::Arc;

pub struct OutputCapturePayloadHandler;
impl PortalPayloadHandler for OutputCapturePayloadHandler {
    fn supports(&self, kind: PortalTransferKind) -> bool {
        kind == PortalTransferKind::ScreenCapture
    }
    fn validate(&self, request: &PortalRequest, payload: &[u8]) -> Result<(), Errno> {
        use sophia_protocol::output_capture::{OUTPUT_CAPTURE_MIME, OutputCaptureFrameInfo};
        if !self.supports(request.transfer.kind)
            || request.transfer.mime_type.as_deref() != Some(OUTPUT_CAPTURE_MIME)
        {
            return Err(Errno::EOPNOTSUPP);
        }
        let info = OutputCaptureFrameInfo::decode(payload).ok_or(Errno::EINVAL)?;
        if info.output_generation != request.transfer.generation {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }
}

/// A bounded upload handler. Other execution representations require their
/// own admitted handoff; registering a kind does not invent such a handoff.
pub trait PortalPayloadHandler: Send + Sync {
    fn supports(&self, kind: PortalTransferKind) -> bool;
    /// Resolve only retained adapter metadata, without requesting any bytes.
    /// The owner snapshots it when reserving the grant's terminal credit.
    fn bind_offer(&self, _: &PortalRequest) -> Result<Option<Arc<[String]>>, Errno> {
        Ok(None)
    }
    fn bind_offer_for(
        &self,
        request: &PortalRequest,
        _: PortalFileRevision,
    ) -> Result<Option<Arc<[String]>>, Errno> {
        self.bind_offer(request)
    }
    fn validate(&self, request: &PortalRequest, payload: &[u8]) -> Result<(), Errno>;
}

/// Explicit registration for a typed clipboard or copy adapter. The adapter
/// matches the exact retained request, including selection and generation.
pub struct OfferedPayloadHandler<F> {
    pub kind: PortalTransferKind,
    pub lookup: F,
}

impl<F> PortalPayloadHandler for OfferedPayloadHandler<F>
where
    F: Fn(&PortalRequest) -> Option<Arc<[String]>> + Send + Sync,
{
    fn supports(&self, kind: PortalTransferKind) -> bool {
        kind == self.kind
            && matches!(
                kind,
                PortalTransferKind::Clipboard | PortalTransferKind::DragAndDrop
            )
    }

    fn bind_offer(&self, request: &PortalRequest) -> Result<Option<Arc<[String]>>, Errno> {
        self.bind_offer_for(request, PortalFileRevision::V1)
    }

    fn bind_offer_for(
        &self,
        request: &PortalRequest,
        revision: PortalFileRevision,
    ) -> Result<Option<Arc<[String]>>, Errno> {
        let t = &request.transfer;
        if !self.supports(t.kind)
            || (revision == PortalFileRevision::ClipboardV2
                && t.kind != PortalTransferKind::Clipboard)
            || t.byte_size > revision.payload_limit()
        {
            return Err(Errno::EOPNOTSUPP);
        }
        let selected = t.mime_type.as_deref().ok_or(Errno::EINVAL)?;
        let types = (self.lookup)(request).ok_or(Errno::ESTALE)?;
        if !valid_selection(&types, selected) {
            return Err(Errno::EINVAL);
        }
        Ok(Some(types))
    }

    fn validate(&self, request: &PortalRequest, payload: &[u8]) -> Result<(), Errno> {
        let t = &request.transfer;
        if !self.supports(t.kind) || t.byte_size != payload.len() as u64 {
            return Err(Errno::EINVAL);
        }
        validate_mime_bytes(t.mime_type.as_deref().ok_or(Errno::EINVAL)?, payload)
    }
}

/// Check content independently of whether the source knew its size at offer time.
pub fn validate_mime_bytes(selected: &str, payload: &[u8]) -> Result<(), Errno> {
    if selected
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("text/"))
    {
        std::str::from_utf8(payload).map_err(|_| Errno::EINVAL)?;
    }
    Ok(())
}

pub(crate) fn valid_selection(types: &[String], selected: &str) -> bool {
    types.len() <= crate::MAX_DRAG_AND_DROP_TYPES
        && types.iter().any(|ty| ty == selected)
        && types.iter().all(|ty| is_portal_mime_type(ty))
}

/// Protocol adapters may advertise only the concrete types the owner can bind.
pub fn is_portal_mime_type(ty: &str) -> bool {
    fn concrete(part: &str) -> bool {
        part.as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&b))
    }
    let (essence, parameter) = ty.split_once(';').unwrap_or((ty, ""));
    ty.len() <= sophia_protocol::SOPHIA_PORTAL_MAX_MIME_TYPE_LEN
        && essence.split_once('/').is_some_and(|(major, minor)| {
            concrete(major)
                && concrete(minor)
                && (ty == essence
                    || (major.eq_ignore_ascii_case("text")
                        && parameter.eq_ignore_ascii_case("charset=utf-8")))
        })
}

#[derive(Default)]
pub struct ClipboardPayloadHandler;
impl PortalPayloadHandler for ClipboardPayloadHandler {
    fn supports(&self, kind: PortalTransferKind) -> bool {
        kind == PortalTransferKind::Clipboard
    }
    fn validate(&self, request: &PortalRequest, payload: &[u8]) -> Result<(), Errno> {
        if !self.supports(request.transfer.kind) {
            return Err(Errno::EOPNOTSUPP);
        }
        match request.transfer.mime_type.as_deref() {
            Some("TARGETS") if payload.is_empty() => Ok(()),
            Some("UTF8_STRING" | "text/plain" | "text/plain;charset=utf-8") => {
                std::str::from_utf8(payload)
                    .map(|_| ())
                    .map_err(|_| Errno::EINVAL)
            }
            _ => Err(Errno::EOPNOTSUPP),
        }
    }
}
