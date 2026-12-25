const PRE_ADMISSION_SURFACE_GROUPS: sophia_protocol::CapacityResourceId =
    sophia_protocol::CapacityResourceId("cli.live_session.pre_admission_surface_groups");
const PRE_ADMISSION_GROUPS: sophia_protocol::CapacityResourceId =
    sophia_protocol::CapacityResourceId("cli.live_session.pre_admission_groups");

impl PersistentLiveLayout {
    /// Forget what was only held back until the last run's batches were all
    /// projected.
    fn begin_authority_run(&mut self) {
        self.folded_in_run.clear();
        self.pressure_victims_in_run.clear();
        self.pressure_limit_in_run = None;
    }

    /// Fold a waiting window's previous draw into its next one (t407).
    ///
    /// A client may draw any number of times before its window is shown. Each
    /// draw patches the one before, and admission only ever releases their
    /// sum, so the queue keeps that sum as one replacement: a window then
    /// costs its buffer, not an entry per draw. A group that carries a Present
    /// is never folded, because each one owes its client a completion.
    fn fold_backing_predecessor(&mut self, group: &mut LiveAdmissionAuthorityGroup) {
        let Some((surface, handle)) = group.backing_draw() else {
            return;
        };
        let Some(position) = self
            .pre_admission_groups
            .iter()
            .rposition(|queued| queued.contains_surface(surface))
        else {
            return;
        };
        let previous = &self.pre_admission_groups[position];
        if previous.backing_draw() != Some((surface, handle)) {
            return;
        }
        let [sophia_protocol::AuthorityCpuBufferUpdate::Replace(base)] =
            previous.cpu_buffer_updates.as_slice()
        else {
            return;
        };
        // One update onto a well-formed base either applies whole or leaves
        // the base untouched: `apply_to` checks a patch before it writes, and
        // only a base shorter than its own rows could fail part-way.
        let rows = usize::try_from(base.size.height).unwrap_or(usize::MAX);
        let row = usize::try_from(base.size.width)
            .unwrap_or(usize::MAX)
            .saturating_mul(4);
        let stride = usize::try_from(base.stride).unwrap_or(0);
        if group.cpu_buffer_updates.len() != 1
            || stride < row
            || base.bytes.len() != stride.saturating_mul(rows)
        {
            return;
        }
        let (old, new) = (&previous.transactions[0], &group.transactions[0]);
        // Only the draw may differ: a new size or placement is a new frame.
        if (SurfaceTransaction {
            transaction: new.transaction,
            damage: new.damage.clone(),
            previous_committed_generation: new.previous_committed_generation,
            ..old.clone()
        }) != *new
        {
            return;
        }
        let old_key = old.key();
        // A pending layout releases the group it staged by transaction, so
        // that group keeps its identity and the draw is folded onto a copy.
        let staged = self.pending.as_ref().is_some_and(|pending| {
            pending
                .staged_transactions
                .get(&surface)
                .is_some_and(|staged| staged.transaction == previous.transaction)
        });
        let mut absorbed = if staged {
            None
        } else {
            self.pre_admission_groups.remove(position)
        };
        let base = match absorbed.as_mut() {
            // Taken, not cloned, so the patch below writes in place.
            Some(previous) => std::mem::take(&mut previous.cpu_buffer_updates),
            None => self.pre_admission_groups[position]
                .cpu_buffer_updates
                .clone(),
        };
        let mut buffers = BTreeMap::new();
        for update in base {
            update
                .apply_to(&mut buffers)
                .expect("a replacement has no base to mismatch");
        }
        let applied = group
            .cpu_buffer_updates
            .iter()
            .try_for_each(|update| update.apply_to(&mut buffers));
        let merged = sophia_protocol::AuthorityCpuBufferUpdate::Replace(
            buffers
                .remove(&handle)
                .expect("the replacement base was just inserted"),
        );
        if applied.is_err() {
            // Nothing was written (see above): both stay queued as they
            // arrived, and the renderer reports the bad patch.
            if let Some(mut previous) = absorbed {
                previous.cpu_buffer_updates = vec![merged];
                self.pre_admission_groups.insert(position, previous);
            }
            return;
        }
        group.cpu_buffer_updates = vec![merged];
        let Some(previous) = absorbed else {
            return;
        };
        // Its batch may be projected later in this same run, when the group
        // that named it is gone; it must still be held back then.
        self.folded_in_run.push(previous.transaction);
        // One rectangle covering both draws, so the list cannot grow.
        let damage = &mut group.transactions[0].damage;
        damage.extend(&previous.transactions[0].damage);
        if let Some(bounds) = damage.rects.iter().copied().reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            let right = a.x.saturating_add(a.width).max(b.x.saturating_add(b.width));
            let bottom =
                a.y.saturating_add(a.height)
                    .max(b.y.saturating_add(b.height));
            Rect {
                x,
                y,
                width: right.saturating_sub(x),
                height: bottom.saturating_sub(y),
            }
        }) {
            *damage = Region::single(bounds);
        }
        // The absorbed draw may be the candidate admission selected; the
        // group that now holds its pixels takes its place.
        if let Some(selected) = self.layout_epochs.safe_observation(surface)
            && selected.candidate == Some(old_key)
        {
            self.layout_epochs.record_safe_observation(
                group.transactions[0].key(),
                selected.extent,
                selected.evidence,
            );
        }
    }

    /// Keep the quarantine inside its limits when `group` arrives, by giving
    /// up the admission of the window that filled it (t407). Returns the group
    /// if it may still be queued.
    ///
    /// The window holding the most entries pays, not whichever drew next, and
    /// never the session. A group is released whole or not at all, so every
    /// window that shares a queued group with the one given up goes with it;
    /// such groups come from one client transaction. Every Present taken out
    /// is handed on as superseded, so its client still gets its completion and
    /// its fences are settled by the path that already rejects stale frames.
    fn settle_admission_pressure(
        &mut self,
        mut group: LiveAdmissionAuthorityGroup,
        transaction: TransactionId,
    ) -> Option<LiveAdmissionAuthorityGroup> {
        // A window given up earlier in this run is still drawing: what it
        // sends is settled the same way, not queued and not passed on raw.
        let after_withdrawal = !self.pressure_victims_in_run.is_empty()
            && group.contains_any_surface(&self.pressure_victims_in_run);
        // Below the smaller limit neither can be reached: the ordinary draw
        // pays these two comparisons.
        if !after_withdrawal
            && self.pre_admission_groups.len() < PRE_ADMISSION_SURFACE_GROUP_CAPACITY
        {
            return Some(group);
        }
        let touched = group.surfaces();
        let held = |surface: SurfaceId| {
            self.pre_admission_groups
                .iter()
                .filter(|queued| queued.contains_surface(surface))
                .count()
        };
        let own = touched
            .iter()
            .copied()
            .find(|surface| held(*surface) >= PRE_ADMISSION_SURFACE_GROUP_CAPACITY);
        let victim = if after_withdrawal {
            touched.first().copied()
        } else if own.is_some() {
            own
        } else if self.pre_admission_groups.len() >= PRE_ADMISSION_GROUP_CAPACITY {
            let mut counts = BTreeMap::<SurfaceId, usize>::new();
            for queued in &self.pre_admission_groups {
                for surface in queued.surfaces() {
                    *counts.entry(surface).or_default() += 1;
                }
            }
            // Ties go to the lowest surface, so the choice repeats.
            counts
                .into_iter()
                .max_by_key(|(surface, count)| (*count, std::cmp::Reverse(*surface)))
                .map(|(surface, _)| surface)
        } else {
            None
        };
        // Inside both limits: the common case past the fast path.
        let Some(victim) = victim else {
            return Some(group);
        };
        // Which limit was met, and how deep it was, before anything leaves.
        // A window pulled in later in the run by a group it shares with one
        // already given up is counted against the limit that began it.
        let (resource, capacity, depth) = if after_withdrawal {
            self.pressure_limit_in_run.unwrap_or((
                PRE_ADMISSION_GROUPS,
                PRE_ADMISSION_GROUP_CAPACITY,
                0,
            ))
        } else if own.is_some() {
            (
                PRE_ADMISSION_SURFACE_GROUPS,
                PRE_ADMISSION_SURFACE_GROUP_CAPACITY,
                held(victim),
            )
        } else {
            (
                PRE_ADMISSION_GROUPS,
                PRE_ADMISSION_GROUP_CAPACITY,
                self.pre_admission_groups.len(),
            )
        };
        self.pressure_limit_in_run = Some((resource, capacity, depth));
        let mut victims = BTreeSet::from([victim]);
        let mut dropped = touched.contains(&victim);
        // Grow until no remaining group names a window that is leaving.
        loop {
            let before = victims.len();
            if dropped {
                victims.extend(touched.iter().copied());
            }
            for queued in &self.pre_admission_groups {
                if queued.contains_any_surface(&victims) {
                    victims.extend(queued.surfaces());
                }
            }
            dropped = touched.iter().any(|surface| victims.contains(surface));
            if victims.len() == before {
                break;
            }
        }
        let mut owed = Vec::new();
        self.pre_admission_groups.retain(|queued| {
            let leaving = queued.contains_any_surface(&victims);
            if leaving && queued.owes_present() {
                owed.push(queued.clone());
            }
            !leaving
        });
        if dropped && group.owes_present() {
            owed.push(group.clone());
        }
        victims.retain(|surface| !self.pressure_victims_in_run.contains(surface));
        for surface in &victims {
            crate::session_println!(
                "sophia_live_surface_admission schema=1 status=withdrawn transaction={} surface={} reason=quarantine_pressure",
                transaction.raw(),
                surface.index(),
            );
            self.forget_admission(*surface);
            self.pressure_withdrawals.push((*surface, transaction));
            self.pressure_victims_in_run.insert(*surface);
            // One count per admission given up, however it came to leave.
            // Coalesced: sustained pressure must not fill the log as well.
            let cause = sophia_protocol::CapacitySaturationCause::DepthExhausted;
            if let Some(withdrawn) = self.admission_pressure_reports.observe(resource, cause) {
                print_capacity_saturation(&sophia_protocol::CapacitySaturationReport {
                    resource,
                    cause,
                    disposition:
                        sophia_protocol::CapacitySaturationDisposition::EndpointEpochClosed,
                    depth,
                    capacity,
                    discarded: usize::try_from(withdrawn).unwrap_or(usize::MAX),
                    waited_msec: 0,
                });
            }
        }
        if let Some(pending) = self.pending.as_mut() {
            // The pending layout must neither wait on these windows nor
            // commit a layer whose pixels were just given up.
            pending
                .layers
                .retain(|layer| !victims.contains(&layer.surface));
            pending
                .requested_sizes
                .retain(|surface, _| !victims.contains(surface));
            pending
                .staged_transactions
                .retain(|surface, _| !victims.contains(surface));
            pending
                .admission_surfaces
                .retain(|surface| !victims.contains(surface));
            pending
                .presentation_settlements
                .retain(|surface| !victims.contains(surface));
            pending.focus = pending.focus.filter(|surface| !victims.contains(surface));
        }
        // After `forget_admission`, which clears a window's released groups.
        for mut group in owed {
            group.superseded = true;
            self.released_admission_groups.push_back(group);
        }
        group.superseded = false;
        (!dropped).then_some(group)
    }

    /// Ask each window given up under pressure to withdraw. A control queue
    /// with no room is tried again next cycle; a client that has gone needs
    /// no asking. Neither is an error: the admission is already forgotten.
    fn request_pressure_withdrawals(&mut self, session_controls: &mut SessionControlQueue) {
        let client_routes = &self.client_routes;
        self.pressure_withdrawals.retain(|(surface, transaction)| {
            let Some(client) = client_routes.client_for_surface(*surface) else {
                return false;
            };
            matches!(
                session_controls.enqueue(
                    AuthorityClientControlCommand {
                        client,
                        command: AuthorityControlCommand::WithdrawSurface {
                            transaction: *transaction,
                            surface: *surface,
                        },
                    },
                    Instant::now(),
                ),
                Err(crate::session_control::SessionControlFailure::Capacity)
            )
        });
    }
}
