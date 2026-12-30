//! Bind the authenticated allocation to exactly one negotiated input.
//! Pull targets have already paid for source, helper and both images.
//! Stream conformance trials pay for their own distinct channel here.
use super::*;

impl ShellFiles {
    /// A test owner has already selected the content profile. No revision
    /// or image capability in a real hello discloses this file.
    pub(in crate::shell_transport) fn supply_transfer(
        &mut self,
        s: Supplied,
    ) -> Result<(), SupplyError> {
        let limits = self.content_limits.as_ref().ok_or(Errno::EACCES)?;
        let count = s.sites.len();
        if !matches!(self.trial, Pilot::Eligible)
            || self.revoked
            || !self.attached
            || !self.negotiated
            || !supports_transfer(self.capabilities)
            || self.image.is_some()
            || self.image_revision != 0
            || !self.content
            || limits.grant != s.grant
            || self.epoch != s.grant.connection_epoch
            || s.channel == 0
            || s.topology == 0
            || !matches!(count, 1 | 2)
            || (limits.max_outputs as usize) < count
            || (limits.max_allocations_total as usize) < count
            || limits.pixel_format_mask & 1 == 0
        {
            return Err(Errno::EACCES.into());
        }
        if let [a, b] = s.sites.as_slice()
            && (a.output[0] == b.output[0]
                || a.allocation[0] == b.allocation[0]
                || a.target == b.target)
        {
            return Err(Errno::EINVAL.into());
        }
        let pull = !matches!(s.socket, Feed::Socket(_));
        #[cfg(feature = "experimental-panel-transfer")]
        if pull != crate::shell_transport::negotiation_panel::pull_profile(self.capabilities) {
            return Err(Errno::EACCES.into());
        }
        let stream_bytes = match &s.socket {
            Feed::Socket(stream) => {
                stream.set_nonblocking(true).map_err(|_| Errno::EIO)?;
                #[cfg(feature = "experimental-resident-transfer")]
                let bytes =
                    crate::private_transfer::PanelPlan::queue(stream).map_err(|_| Errno::EIO)?;
                #[cfg(not(feature = "experimental-resident-transfer"))]
                let bytes = SUPPLIED_QUEUE;
                bytes
            }
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            Feed::Pull(p) => p.grant.queue_bytes,
        };
        #[cfg(not(test))]
        if s.store_engine.is_none() {
            return Err(Errno::EACCES.into());
        }
        let mut lanes = Vec::with_capacity(count);
        let discovery = wire::discovery(
            pull,
            [self.epoch, s.grant.content_grant_epoch, s.channel],
            s.topology,
            s.sites
                .iter()
                .map(|site| (site.allocation, site.output, site.size)),
        );
        let engine = s
            .store_engine
            .or_else(EngineInstance::next)
            .ok_or(Errno::ENOSPC)?;
        let grants = s
            .sites
            .iter()
            .map(|site| {
                let Size { width, height } = site.size;
                if width <= 0
                    || height <= 0
                    || width as u32 > limits.max_width_px
                    || height as u32 > limits.max_height_px
                    || site.scale.contains(&0)
                    || site.output.contains(&0)
                    || site.allocation.contains(&0)
                    || !site.target.is_valid()
                {
                    return Err(Errno::EINVAL);
                }
                let capacity = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|n| n.checked_mul(4))
                    .ok_or(Errno::EINVAL)?;
                if capacity as u64 > limits.max_resource_bytes {
                    return Err(Errno::EINVAL);
                }
                let scope = Scope {
                    connection: self.epoch,
                    grant: s.grant.content_grant_epoch,
                    channel: s.channel,
                    target: Target::Component(site.target),
                };
                Ok(Grant {
                    scope,
                    capacity,
                    max_width: width,
                    max_height: height,
                    queue_bytes: stream_bytes,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let prepared = match s.socket {
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            Feed::Pull(p) => {
                // A fixed launch source may exceed the actual allocation.
                // The records and the content store still use the exact
                // extent of that allocation. Never expand a grant here.
                if !matches!(grants.as_slice(), [site] if site.scope == p.grant.scope
                    && site.max_width <= p.grant.max_width && site.max_height <= p.grant.max_height
                    && site.capacity <= p.grant.capacity && site.queue_bytes == p.grant.queue_bytes)
                    || s.prepaid.is_some()
                    || s.store_engine.is_none()
                    || s.sites.len() != 1
                {
                    return Err(Errno::EACCES.into());
                }
                p.wake
                    .set(s.work.clone().ok_or(Errno::EINVAL)?)
                    .map_err(|_| Errno::EACCES)?;
                let mut receivers =
                    vec![(s.sites[0], p.grant.scope, p.receiver.wrap(Stream::Pull))];
                if let Some(child) = p.popout {
                    if self.capabilities != crate::shell_transport::negotiation_panel::PAIRED_BAR {
                        return Err(Errno::EACCES.into());
                    }
                    let target = SurfaceId::new(1, 1);
                    // Zero has no wire authority. Install an actual allocation
                    // only after its parent and budget have been checked.
                    let dormant = Site {
                        allocation: [0, 0],
                        target,
                        ..s.sites[0]
                    };
                    let scope = Scope {
                        target: Target::Component(target),
                        ..p.grant.scope
                    };
                    receivers.push((dormant, scope, child.wrap(Stream::Pull)));
                } else if self.capabilities == crate::shell_transport::negotiation_panel::PAIRED_BAR
                {
                    return Err(Errno::EACCES.into());
                }
                receivers
            }
            Feed::Socket(stream) => {
                // Check the whole channel before reserving storage or return places.
                // Split only after both budgets agree. An unfinished attempt rolls back.
                let mut sources = s
                    .budget
                    .sources
                    .reserve(count as u64)
                    .map_err(|_| Errno::ENOSPC)?;
                let failure = |cause| match cause {
                    Failure::Unbacked => Errno::EIO,
                    Failure::Invalid => Errno::EINVAL,
                    _ => Errno::ENOSPC,
                };
                #[cfg(feature = "experimental-resident-transfer")]
                let funds = match grants.as_slice() {
                    [a] => Vec::from(
                        Funding::resident([*a], &s.budget.bytes, s.prepaid.as_ref())
                            .map_err(failure)?,
                    ),
                    [a, b] => Vec::from(
                        Funding::resident([*a, *b], &s.budget.bytes, s.prepaid.as_ref())
                            .map_err(failure)?,
                    ),
                    _ => return Err(Errno::EINVAL.into()),
                };
                #[cfg(not(feature = "experimental-resident-transfer"))]
                let funds = match grants.as_slice() {
                    [a] => Vec::from(
                        Funding::supplied([*a], &s.budget.bytes, s.prepaid.as_ref())
                            .map_err(failure)?,
                    ),
                    [a, b] => Vec::from(
                        Funding::supplied([*a, *b], &s.budget.bytes, s.prepaid.as_ref())
                            .map_err(failure)?,
                    ),
                    _ => return Err(Errno::EINVAL.into()),
                };
                let stream = Arc::new(ChargedSocket {
                    socket: stream,
                    _queue: funds[0].queue.clone(),
                });
                let mut prepared = Vec::with_capacity(count);
                for (site, mut lane) in s.sites.into_iter().zip(funds) {
                    lane.source = Some(sources.split(1).ok_or(Errno::EINVAL)?);
                    let scope = lane.grant.scope;
                    let wake = s.wake.clone();
                    let work = s.work.clone();
                    let notify = move || match &work {
                        Some(n) => n.notify(),
                        None => wake.wake(),
                    };
                    // The resident experiment either gets both allocations or fails
                    // setup. A supplied receipt is a different test build.
                    #[cfg(feature = "experimental-resident-transfer")]
                    let result = Receiver::resident_on(Stream::Bytes(stream.clone()), lane, notify);
                    #[cfg(not(feature = "experimental-resident-transfer"))]
                    let result = Receiver::from_supplied(
                        Stream::Bytes(stream.clone()),
                        lane,
                        |buf| {
                            buf.fill(0);
                            buf.len()
                        },
                        notify,
                    );
                    prepared.push((site, scope, result.map_err(failure)?));
                }
                #[cfg(feature = "experimental-resident-transfer")]
                Receiver::pin_panel(prepared.iter_mut().map(|(_, _, rx)| rx))
                    .map_err(SupplyError::Registration)?;
                prepared
            }
        };
        for (site, scope, rx) in prepared {
            let rx = PanelReceiver::new(rx, scope, engine).map_err(|_| Errno::EINVAL)?;
            #[cfg(feature = "experimental-panel-transfer")]
            let rx = {
                let mut rx = rx;
                rx.work = s.work.clone();
                rx
            };
            lanes.push(Lane {
                site,
                scope,
                rx,
                frame: 0,
                waiting: None,
                needs_full: false,
            });
        }
        self.trial = Pilot::Active(Box::new(Transfer {
            report: s.report,
            grant: s.grant,
            channel: s.channel,
            topology: s.topology,
            lanes,
            display: Default::default(),
            discovery,
            discovery_due: false,
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            parked: false,
            opened: false,
            last: 0,
            generations: Default::default(),
            popout: None,
            id_limit: limits.max_resource_ids as usize,
            uses_store: s.store_engine.is_some(),
            work: s.work,
            chunk_limit: limits.max_chunk_bytes,
            sent: None,
            pull,
            deadline: None,
        }));
        Ok(())
    }
}
