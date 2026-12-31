//! Revision 20 pointer events out, and their acknowledgements in. The kinds of
//! these records are not in `ShellFileKind`.
use super::*;
use sophia_protocol::shell_r20::TARGET_POINTER;
use sophia_protocol::shell_r20::pointer::{PointerAck, PointerEvent};

const ACK_KIND: u16 = 283;

pub(super) fn is_ack(bytes: &[u8]) -> bool {
    bytes.get(6..8) == Some(&ACK_KIND.to_le_bytes())
}

impl ShellFiles {
    fn serves_pointer(&self) -> bool {
        self.negotiated && self.shell_r20 && self.capabilities & TARGET_POINTER != 0
    }

    pub(in crate::shell_transport) fn append_pointer(
        &mut self,
        event: PointerEvent,
    ) -> Result<u64, Errno> {
        if !self.serves_pointer() {
            return Err(Errno::EACCES);
        }
        self.journal.append_pointer(event)
    }

    /// Takes the staged acknowledgement into custody with its receipt. Its
    /// grant and sequence are the owner's to judge.
    pub(super) fn submit_pointer_ack(&mut self, submit: ShellFileSubmit) -> Result<(), Errno> {
        if !self.serves_pointer() {
            return Err(Errno::EACCES);
        }
        let staging = self.staging.as_ref().ok_or(Errno::ESTALE)?;
        let ack = PointerAck::decode(&staging.bytes).map_err(|_| Errno::EINVAL)?;
        if ack.grant.connection_epoch != self.epoch {
            return Err(Errno::ESTALE);
        }
        if ack.submission_id != submit.submission_id {
            return Err(Errno::EINVAL);
        }
        // The body of `Submitted`, whose codec refuses this candidate kind.
        let mut body = [0; 16];
        body[..8].copy_from_slice(&submit.submission_id.to_le_bytes());
        body[8..10].copy_from_slice(&ACK_KIND.to_le_bytes());
        let sequence = self
            .journal
            .append(ShellFileKind::Submitted, &body, false)?;
        self.take_custody(submit, sequence);
        self.inbound.push_back(Inbound::PointerAck(ack));
        Ok(())
    }

    pub(in crate::shell_transport) fn take_pointer_ack(&mut self) -> Option<PointerAck> {
        let at = self
            .inbound
            .iter()
            .position(|item| matches!(item, Inbound::PointerAck(_)))?;
        match self.inbound.remove(at) {
            Some(Inbound::PointerAck(ack)) => Some(ack),
            _ => unreachable!("selected acknowledgement"),
        }
    }
}
