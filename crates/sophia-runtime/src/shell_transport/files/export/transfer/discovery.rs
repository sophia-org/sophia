//! Revision 22 starts with an empty SP2D on the negotiated connection.
//! Publish a new record with the allocation result that made it true.
use super::EBUSY;
use crate::{ContentAllocationSnapshot, OutputBindingKey, OutputBindings};
use sophia_9p::Errno;
use sophia_protocol::{ContentAllocationId, ContentGrant};

const HEADER: usize = 40;
const ROW: usize = 64;
const BARS: usize = 2;
const POPOUT: usize = BARS;

#[derive(Clone, Copy, Eq, PartialEq)]
struct Row {
    binding: OutputBindingKey,
    allocation: ContentAllocationId,
    width: u32,
    height: u32,
    scale: [u32; 2],
}

/// One bar per funded source and a single popout on either bar. The fid
/// remains open across changes, including the loss of the last output.
#[derive(Clone)]
pub(in crate::shell_transport) struct OutputDiscovery {
    grant: ContentGrant,
    rows: [Option<Row>; BARS + 1],
    dismissed: Option<Row>,
    record: Vec<u8>,
    pub(super) opened: bool,
    #[cfg(all(feature = "test-support", target_os = "linux", target_arch = "x86_64"))]
    pub(super) first_read: Option<(u32, Vec<u8>)>,
}

impl OutputDiscovery {
    pub(in crate::shell_transport) fn new(grant: ContentGrant) -> Self {
        let mut discovery = Self {
            grant,
            rows: [None; BARS + 1],
            dismissed: None,
            record: Vec::with_capacity(HEADER + ROW * (BARS + 1)),
            opened: false,
            #[cfg(all(feature = "test-support", target_os = "linux", target_arch = "x86_64"))]
            first_read: None,
        };
        discovery.encode();
        discovery
    }

    pub(super) fn open(&mut self) -> Result<(), Errno> {
        if self.opened {
            return Err(EBUSY);
        }
        self.opened = true;
        Ok(())
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.record
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn lookup(
        &self,
        binding: OutputBindingKey,
        allocation: ContentAllocationId,
    ) -> Option<(crate::OutputPanelTarget, sophia_protocol::Size, [u32; 2])> {
        let index = self
            .rows
            .iter()
            .position(|r| r.is_some_and(|r| r.binding == binding && r.allocation == allocation))?;
        Self::target(index, self.rows[index]?)
    }

    /// Only offer admission may use a dismissed row. Both copy issuance
    /// and completion recheck the live rows with lookup.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub(super) fn lookup_offer(
        &self,
        binding: OutputBindingKey,
        allocation: ContentAllocationId,
    ) -> Option<(crate::OutputPanelTarget, sophia_protocol::Size, [u32; 2])> {
        self.lookup(binding, allocation).or_else(|| {
            let row = self
                .dismissed
                .filter(|r| r.binding == binding && r.allocation == allocation)?;
            Self::target(POPOUT, row)
        })
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn target(
        index: usize,
        row: Row,
    ) -> Option<(crate::OutputPanelTarget, sophia_protocol::Size, [u32; 2])> {
        use crate::{OutputPanelRole, OutputPanelTarget};
        let role = if index == POPOUT {
            OutputPanelRole::Popout
        } else {
            OutputPanelRole::Bar
        };
        let size = sophia_protocol::Size {
            width: row.width.try_into().ok()?,
            height: row.height.try_into().ok()?,
        };
        Some((
            OutputPanelTarget {
                binding: row.binding,
                allocation: row.allocation,
                role,
            },
            size,
            row.scale,
        ))
    }

    /// The allocation owner checks geometry and grants the identity.
    /// Bind the granted pixels to the current route, never to a position.
    pub(in crate::shell_transport) fn upsert(
        &mut self,
        bindings: &OutputBindings,
        binding: OutputBindingKey,
        allocation: &ContentAllocationSnapshot,
    ) -> Result<(), Errno> {
        if self.grant != binding.grant
            || binding.output != allocation.output
            || !bindings.current(binding)
        {
            return Err(Errno::ESTALE);
        }
        let row = Row {
            binding,
            allocation: allocation.allocation,
            width: allocation.pixel.width,
            height: allocation.pixel.height,
            scale: [allocation.scale_numerator, allocation.scale_denominator],
        };
        if allocation.native_opening.is_some()
            || row.allocation.id == 0
            || row.allocation.generation == 0
            || row.width == 0
            || row.height == 0
            || row.scale.contains(&0)
            || !(1..=BARS).contains(&usize::from(binding.source))
        {
            return Err(Errno::EINVAL);
        }
        let bar = usize::from(binding.source) - 1;
        let index = match allocation.role {
            1 if allocation.parent == ContentAllocationId::default() => {
                if self.rows[..BARS].iter().flatten().any(|r| {
                    r.binding != binding
                        && (r.binding.output.id == binding.output.id
                            || r.binding.binding_generation == binding.binding_generation)
                }) {
                    return Err(Errno::ESTALE);
                }
                bar
            }
            2 => {
                if !self.rows[bar]
                    .is_some_and(|r| r.binding == binding && r.allocation == allocation.parent)
                {
                    return Err(Errno::ESTALE);
                }
                POPOUT
            }
            _ => return Err(Errno::EINVAL),
        };
        if let Some(prior) = self.rows[index] {
            if prior == row {
                return Ok(());
            }
            if prior.binding != binding
                || prior.allocation.id != row.allocation.id
                || prior.allocation.generation.checked_add(1) != Some(row.allocation.generation)
            {
                return Err(Errno::ESTALE);
            }
            self.check_child(index, binding)?;
        } else if self
            .rows
            .iter()
            .flatten()
            .any(|r| r.allocation.id == row.allocation.id)
        {
            return Err(Errno::EINVAL);
        }
        if index == POPOUT || self.dismissed.is_some_and(|r| r.binding == binding) {
            self.dismissed = None;
        }
        self.rows[index] = Some(row);
        self.encode();
        Ok(())
    }

    /// Retain one site for offers crossing forced dismissal. A new child
    /// grant or the loss of this child's parent ends that crossing.
    pub(in crate::shell_transport) fn dismiss(
        &mut self,
        binding: OutputBindingKey,
        allocation: ContentAllocationId,
    ) -> Result<(), Errno> {
        let child = self.rows[POPOUT]
            .filter(|r| r.binding == binding && r.allocation == allocation)
            .ok_or(Errno::ESTALE)?;
        self.remove(binding, allocation)?;
        self.dismissed = Some(child);
        Ok(())
    }

    /// Removal can follow retirement, so the exact old identities suffice.
    pub(in crate::shell_transport) fn remove(
        &mut self,
        binding: OutputBindingKey,
        allocation: ContentAllocationId,
    ) -> Result<(), Errno> {
        let index = self
            .rows
            .iter()
            .position(|r| r.is_some_and(|r| r.binding == binding && r.allocation == allocation))
            .ok_or(Errno::ESTALE)?;
        self.check_child(index, binding)?;
        if self.dismissed.is_some_and(|r| r.binding == binding) {
            self.dismissed = None;
        }
        self.rows[index] = None;
        self.encode();
        Ok(())
    }

    fn check_child(&self, index: usize, binding: OutputBindingKey) -> Result<(), Errno> {
        if index != POPOUT && self.rows[POPOUT].is_some_and(|r| r.binding == binding) {
            return Err(EBUSY);
        }
        Ok(())
    }

    fn encode(&mut self) {
        let count = self.rows.iter().flatten().count();
        let length = HEADER + ROW * count;
        let out = &mut self.record;
        out.clear();
        out.extend_from_slice(b"SP2D");
        out.extend_from_slice(&(length as u32).to_le_bytes());
        out.extend_from_slice(&self.grant.connection_epoch.to_le_bytes());
        out.extend_from_slice(&self.grant.content_grant_epoch.to_le_bytes());
        // The content grant epoch also names the channel on this profile.
        out.extend_from_slice(&self.grant.content_grant_epoch.to_le_bytes());
        out.extend_from_slice(&(count as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for (index, row) in self.rows.iter().enumerate() {
            let Some(row) = row else { continue };
            for word in [
                row.allocation.id,
                row.allocation.generation,
                row.binding.output.id,
                row.binding.output.generation,
                u64::from(row.width),
                u64::from(row.height),
                row.binding.binding_generation,
            ] {
                out.extend_from_slice(&word.to_le_bytes());
            }
            out.extend_from_slice(&u32::from(row.binding.source).to_le_bytes());
            let role: u32 = if index == POPOUT { 2 } else { 1 };
            out.extend_from_slice(&role.to_le_bytes());
        }
        debug_assert_eq!(out.len(), length);
    }
}

#[path = "../../../../../tests/support/output_discovery.rs"]
mod tests;
