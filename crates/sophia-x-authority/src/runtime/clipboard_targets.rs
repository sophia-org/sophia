// Only normalized names cross portal/files. X atom numbers stay in the frontend.
const MAX_CLIPBOARD_OFFERS: usize = 64;

pub(crate) fn clipboard_targets(bytes: &[u8]) -> Option<Vec<&str>> {
    let mut names = std::str::from_utf8(bytes).ok()?.split('\n');
    if names.next()? != "TARGETS" {
        return None;
    }
    let mut targets = vec!["TARGETS"];
    let mut count = 0;
    for name in names {
        if name != "UTF8_STRING" {
            count += 1;
            if count > sophia_portal::MAX_DRAG_AND_DROP_TYPES
                || !sophia_portal::handlers::is_portal_mime_type(name)
            {
                return None;
            }
        }
        if targets.contains(&name) {
            return None;
        }
        targets.push(name);
    }
    Some(targets)
}

fn source_targets(
    atoms: &XAtomTable,
    order: XByteOrder,
    bytes: &[u8],
) -> Result<Vec<u8>, ClipboardSelectionExecutionError> {
    use ClipboardSelectionExecutionError::Property;
    let mut names = vec!["TARGETS"];
    for word in bytes.chunks(4) {
        let word = word.try_into().map_err(|_| Property)?;
        let atom = match order {
            XByteOrder::LittleEndian => u32::from_le_bytes(word),
            XByteOrder::BigEndian => u32::from_be_bytes(word),
        };
        let name = atoms.name(atom).ok_or(Property)?;
        if (name == "UTF8_STRING" || sophia_portal::handlers::is_portal_mime_type(name))
            && !names.contains(&name)
        {
            names.push(name);
            if names.len() > sophia_portal::MAX_DRAG_AND_DROP_TYPES + 2 {
                return Err(ClipboardSelectionExecutionError::PayloadTooLarge);
            }
        }
    }
    let body = names.join("\n").into_bytes();
    clipboard_targets(&body).ok_or(Property)?;
    Ok(body)
}

impl XAuthorityRuntime {
    pub(crate) fn clipboard_offer(
        &self,
        request: &sophia_protocol::PortalRequest,
        revision: u64,
    ) -> Result<Option<Arc<[String]>>, sophia_9p::Errno> {
        let pending = self
            .pending_clipboard
            .get(&request.transfer.transfer)
            .ok_or(sophia_9p::Errno::ESTALE)?;
        let Some(offer) = &pending.offer else {
            return Ok(None);
        };
        if offer.revision != revision
            || pending.client != Some(offer.client)
            || offer.generation != request.transfer.generation
            || self.clipboard_source_generation(request) != Some(offer.generation)
        {
            return Err(sophia_9p::Errno::ESTALE);
        }
        Ok(Some(offer.types.clone()))
    }
}
