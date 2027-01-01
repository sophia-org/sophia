//! One source owns a bar and a popout destination pair. Its waiting or
//! issued offer never holds up the other source. Both use the same journal.
use super::*;
use crate::{
    OutputBindingLoan, OutputBindings, OutputPanelReservation, OutputPanelRole, OutputPanelTarget,
};
use discovery::OutputDiscovery;
use sophia_protocol::shell_r22::loans;
use std::sync::mpsc::SyncSender;

#[cfg(feature = "test-support")]
mod probe;
mod settlement;

struct Destination {
    scope: Scope,
    rx: PanelReceiver<Pull>,
    frame: u64,
    baseline: Option<OutputPanelTarget>,
}

struct Source {
    destinations: [Destination; 2],
    work: sophia_wake::Notifier,
    held: Option<Held>,
}

struct Held {
    target: OutputPanelTarget,
    deadline: Instant,
    pending: Pending,
    phase: Phase,
}

enum Phase {
    Waiting(OutputPanelReservation, JournalReservation),
    Copying(OutputBindingLoan),
}

pub(in crate::shell_transport) struct OutputTransfer {
    grant: ContentGrant,
    report: SyncSender<TransferFault>,
    sources: [Source; 2],
    #[cfg(feature = "test-support")]
    probe: crate::OutputPullProbe,
    #[cfg(feature = "test-support")]
    cancel_waiting: Option<usize>,
}

impl OutputTransfer {
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.sources
            .iter()
            .filter_map(|s| s.held.as_ref().map(|h| h.deadline))
            .min()
    }

    pub(super) fn abandon(mut self, journal: &mut Journal) {
        for source in &mut self.sources {
            if let Some(h) = source.held.take() {
                if let Phase::Waiting(_, place) = h.phase {
                    journal.release_reservation(place);
                }
                journal.release_reservation(h.pending.status);
                journal.release_reservation(h.pending.release);
            }
        }
        // Ending custody cannot prove a helper stopped reading. Do not
        // settle the binding or emit a reusable release for either source.
    }
}

fn bar_scope(grant: ContentGrant, index: u32) -> Scope {
    Scope {
        connection: grant.connection_epoch,
        grant: grant.content_grant_epoch,
        channel: grant.content_grant_epoch,
        target: Target::Component(SurfaceId::new(2 * index, 1)),
    }
}

impl Source {
    fn new(
        grant: ContentGrant,
        index: u32,
        panel: PullPanel,
        work: sophia_wake::Notifier,
        engine: EngineInstance,
    ) -> Result<Self, Errno> {
        let scope = bar_scope(grant, index);
        if panel.grant.scope != scope || panel.grant.capacity != 4 << 20 {
            return Err(Errno::EACCES);
        }
        let child = panel.popout.ok_or(Errno::EACCES)?;
        panel.wake.set(work.clone()).map_err(|_| Errno::EACCES)?;
        let destination = |receiver, scope| {
            let mut rx = PanelReceiver::new(receiver, scope, engine).map_err(|_| Errno::EACCES)?;
            rx.work = Some(work.clone());
            Ok::<_, Errno>(Destination {
                scope,
                rx,
                frame: 0,
                baseline: None,
            })
        };
        let child_scope = Scope {
            target: Target::Component(SurfaceId::new(2 * index + 1, 1)),
            ..scope
        };
        Ok(Self {
            destinations: [
                destination(panel.receiver, scope)?,
                destination(child, child_scope)?,
            ],
            work,
            held: None,
        })
    }
}

impl ShellFiles {
    pub(in crate::shell_transport) fn install_output_pull(
        &mut self,
        grant: ContentGrant,
        report: SyncSender<TransferFault>,
        [a, b]: [PullPanel; 2],
        [left, right]: [sophia_wake::Notifier; 2],
        #[cfg(feature = "test-support")] measured: [[u64; 2]; 2],
    ) -> Result<(), Errno> {
        let limits = self.content_limits.as_ref().ok_or(Errno::EACCES)?;
        if self.output_transfer.is_some()
            || self.output_visit_store.is_some()
            || !matches!(self.trial, Pilot::Eligible)
            || !crate::shell_transport::negotiation_panel::output_bar(self.capabilities)
            || !self.disclose_transfer()
            || self.discovery.is_none()
            || self.bindings.is_none()
            || limits.grant != grant
            || self.epoch != grant.connection_epoch
            || !self.negotiated
            || self.image.is_some()
            || self.image_revision != 0
        {
            return Err(Errno::EACCES);
        }
        let mut inactive = ContentResourceStore::new(limits.clone()).map_err(|_| Errno::EINVAL)?;
        inactive.revoke();
        let engine = EngineInstance::next().ok_or(Errno::ENOSPC)?;
        let sources = [
            Source::new(grant, 0, a, left, engine)?,
            Source::new(grant, 1, b, right, engine)?,
        ];
        self.output_visit_store = Some(Box::new(inactive));
        self.output_transfer = Some(Box::new(OutputTransfer {
            grant,
            report,
            sources,
            #[cfg(feature = "test-support")]
            cancel_waiting: None,
            #[cfg(feature = "test-support")]
            probe: crate::OutputPullProbe {
                grant,
                source_bytes: measured.map(|m| m[0]),
                destination_bytes: measured.map(|m| m[1]),
                first_discovery_count: None,
                first_discovery: None,
                issued: [None; 2],
                settled: [0; 2],
                cancelled: [0; 2],
                held: [false; 2],
            },
        }));
        Ok(())
    }

    pub(in crate::shell_transport) fn output_interest(
        &self,
        index: usize,
    ) -> Option<BorrowedFd<'_>> {
        let owner = self.output_transfer.as_ref()?;
        let source = owner.sources.get(index)?;
        #[cfg(feature = "test-support")]
        if owner.probe.held[index] {
            return None;
        }
        let held = source.held.as_ref()?;
        if matches!(held.phase, Phase::Copying(_)) {
            Some(source.destinations[held.pending.index].rx.input.pull_fd())
        } else {
            None
        }
    }

    /// The synchronous 9P reply spends an offer number and a resource
    /// generation only after both the journal and the store admit the loan.
    pub(super) fn offer_output(&mut self, bytes: &[u8], now: Instant) -> Result<u32, Errno> {
        let d = self
            .discovery
            .as_ref()
            .filter(|d| d.opened)
            .ok_or(Errno::ESTALE)?;
        let owner = self.output_transfer.as_mut().ok_or(Errno::ESTALE)?;
        let grant = owner.grant;
        let bindings = self.bindings.as_mut().ok_or(Errno::ESTALE)?;
        let (offer, target, size, scale) = resolve_offer(bytes, grant, d, bindings)?;
        let source = &mut owner.sources[usize::from(target.binding.source - 1)];
        if source.held.is_some() {
            return Err(Errno::EAGAIN);
        }
        let index = usize::from(target.role == OutputPanelRole::Popout);
        let dest = &mut source.destinations[index];
        let frame = dest.frame.checked_add(1).ok_or(Errno::ESTALE)?;
        let layout = WindowImageLayout {
            frame,
            size,
            stride: size.width as u32 * 4,
            format: 1,
        };
        let extent = layout.bytes().ok_or(Errno::EINVAL)? as u64;
        let loans::Area {
            x,
            y,
            width,
            height,
        } = offer.damage;
        let damage = Rect {
            x,
            y,
            width,
            height,
        };
        if dest.baseline != Some(target)
            && damage
                != (Rect {
                    x: 0,
                    y: 0,
                    width: size.width,
                    height: size.height,
                })
        {
            return Err(Errno::EINVAL);
        }
        let limits = self.content_limits.as_ref().ok_or(Errno::ESTALE)?;
        let rows = limits
            .max_chunk_bytes
            .checked_div(layout.stride)
            .filter(|r| *r != 0)
            .ok_or(Errno::EINVAL)?;
        let loans::Offer {
            number, resource, ..
        } = offer;
        let deadline = now + LIMIT;
        let upload = PanelUpload {
            description: ContentResourceBegin {
                grant,
                resource,
                width_px: size.width as u32,
                height_px: size.height as u32,
                rendered_scale_numerator: scale[0],
                rendered_scale_denominator: scale[1],
                pixel_format: 1,
                chunk_count: (size.height as u32).div_ceil(rows),
                total_bytes: extent,
            },
            transaction: TransactionId::from_raw(number),
            transfer: number,
            offer: Offer {
                layout,
                damage,
                deadline,
            },
        };
        let store = self
            .output_visit_store
            .as_deref_mut()
            .filter(|s| s.funds_popout())
            .ok_or(Errno::ESTALE)?;
        let [place, status, release] = places(&mut self.journal)?;
        let ticket = match dest.rx.admit_output(store, bindings, target, upload, now) {
            Ok(ticket) => ticket,
            Err(error) => {
                for r in [place, status, release] {
                    self.journal.release_reservation(r);
                }
                return Err(match error {
                    Failure::Busy | Failure::Budget => Errno::EAGAIN,
                    Failure::Stale => Errno::ESTALE,
                    _ => Errno::EINVAL,
                });
            }
        };
        if dest.baseline != Some(target) {
            dest.rx.skip_panel_offer();
        }
        dest.frame = frame;
        source.held = Some(Held {
            target,
            deadline,
            pending: Pending {
                index,
                resource,
                number,
                extent,
                status,
                release,
            },
            phase: Phase::Waiting(ticket, place),
        });
        source.work.notify();
        Ok(META as u32)
    }
}

fn resolve_offer(
    bytes: &[u8],
    grant: ContentGrant,
    discovery: &OutputDiscovery,
    bindings: &OutputBindings,
) -> Result<(loans::Offer, OutputPanelTarget, Size, [u32; 2]), Errno> {
    let offer = loans::Offer::decode(bytes).map_err(|_| Errno::EINVAL)?;
    if offer.grant != grant || offer.channel != grant.content_grant_epoch {
        return Err(Errno::ESTALE);
    }
    let binding = bindings
        .resolve(offer.output, offer.binding_generation)
        .map_err(|e| match e {
            crate::ContentAllocationError::Malformed => Errno::EINVAL,
            _ => Errno::ESTALE,
        })?;
    let (target, size, scale) = discovery
        .lookup_offer(binding, offer.allocation)
        .ok_or(Errno::ESTALE)?;
    if (offer.width, offer.height) != (size.width, size.height) {
        return Err(Errno::EINVAL);
    }
    Ok((offer, target, size, scale))
}
