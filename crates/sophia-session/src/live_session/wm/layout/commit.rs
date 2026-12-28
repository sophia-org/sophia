impl PersistentLiveLayout {
    fn commit_proposal(&mut self, proposal: LiveWmProposal) -> LiveWmCommitResult {
        let pending = PendingLiveWmLayout {
            transaction: proposal.transaction,
            layers: proposal.layers,
            requested_sizes: proposal.requested_sizes,
            presentation_states: proposal.presentation_states,
            presentation_settlements: BTreeSet::new(),
            configure_deliveries: proposal.configure_deliveries,
            focus: proposal.focus,
            deadline: Instant::now(),
            update: proposal.update,
            moved_surfaces: proposal.moved_surfaces,
            staged_transactions: BTreeMap::new(),
            admission_surfaces: BTreeSet::new(),
            source: proposal.source,
            policy_settlement: proposal.policy_settlement,
        };
        self.commit_pending(pending)
    }

    fn commit_pending(&mut self, pending: PendingLiveWmLayout) -> LiveWmCommitResult {
        let matched_surfaces = pending.staged_transactions.len();
        for surface in &pending.admission_surfaces {
            let Some(transaction) = pending.staged_transactions.get(surface) else {
                continue;
            };
            if self.visual_candidate_requires_retirement(transaction) {
                // Present semantics do not depend on whether the authority
                // could export the pixmap as a DMA-BUF. A materialized CPU
                // Present remains fenced until its composed frame retires.
                if self
                    .admissions
                    .begin_retirement(*surface, transaction.key())
                {
                    crate::session_println!(
                        "sophia_live_visual_admission schema=1 status=armed transaction={} surface={}",
                        transaction.transaction.raw(),
                        surface.index(),
                    );
                }
            } else {
                match transaction.target_buffer() {
                    BufferSource::CpuBuffer { .. } => {
                        if self.admissions.mark_managed(*surface) {
                            self.planning_surfaces.remove(surface);
                            self.release_recovery_extent(
                                *surface,
                                "cpu_admission_committed",
                            );
                            crate::session_println!(
                                "sophia_live_visual_admission schema=1 status=committed transaction={} surface={} source=cpu_backing_snapshot",
                                transaction.transaction.raw(),
                                surface.index(),
                            );
                            if let (Some(source), Some(target)) = (
                                live_transaction_pixel_size(
                                    transaction.target_buffer(),
                                    &self.dma_buf_sizes,
                                    &self.cpu_buffer_sizes,
                                ),
                                pending
                                    .layers
                                    .iter()
                                    .find(|layer| layer.surface == *surface)
                                    .map(|layer| layer.geometry),
                            ) {
                                // Backing snapshots bypass Present retirement, so
                                // record the atomic pixel-and-geometry commit here.
                                crate::session_println!(
                                    "sophia_live_visual_admission_geometry schema=1 status=committed transaction={} surface={} source={}x{} target={}x{}_{}_{} unit_scale={}",
                                    transaction.transaction.raw(),
                                    surface.index(),
                                    source.width,
                                    source.height,
                                    target.width,
                                    target.height,
                                    target.x,
                                    target.y,
                                    source.width == target.width
                                        && source.height == target.height,
                                );
                            }
                        }
                    }
                    BufferSource::XPixmap { .. } | BufferSource::None => {
                        if self.admissions.mark_managed(*surface) {
                            self.planning_surfaces.remove(surface);
                            self.release_recovery_extent(*surface, "admission_committed");
                        }
                    }
                    BufferSource::DmaBuf { .. } => {}
                }
            }
        }
        if !pending.staged_transactions.is_empty() {
            for transaction in pending.staged_transactions.values() {
                if let Some(size) = live_transaction_pixel_size(
                    transaction.target_buffer(),
                    &self.dma_buf_sizes,
                    &self.cpu_buffer_sizes,
                ) {
                    let layout_size = live_transaction_observed_size(
                        transaction,
                        &self.dma_buf_sizes,
                        &self.cpu_buffer_sizes,
                    );
                    if self.visual_candidate_requires_retirement(transaction) {
                        let candidate = ResizeVisualCommit {
                            candidate: transaction.key(),
                            size,
                            layout_size,
                        };
                        if !self.awaiting_visual_commits.surface_layout_awaiting(
                            transaction.surface,
                            layout_size,
                        ) {
                            self.awaiting_visual_commits
                                .arm(candidate)
                                .expect("a staged layout owns one bounded visual candidate");
                            crate::session_println!(
                                "sophia_live_resize_epoch schema=3 status=visual_armed epoch={} transaction={} surface={} width={} height={}",
                                pending.transaction.raw(),
                                transaction.transaction.raw(),
                                transaction.surface.index(),
                                layout_size.width,
                                layout_size.height,
                            );
                        }
                    } else {
                        self.layout_epochs
                            .record_committed(transaction.surface, layout_size);
                    }
                }
            }
        }
        let committed_public_admission = (pending.update.commit.outcome
            == TransactionOutcome::Committed
            && pending.policy_settlement.is_some())
        .then_some(pending.source)
        .flatten()
        .and_then(|source| match source {
            LiveWmProposalSource::Manage(surface) => Some(surface),
            _ => None,
        })
        .filter(|surface| {
            pending
                .layers
                .iter()
                .any(|layer| layer.surface == *surface)
        });
        self.layers = pending
            .layers
            .into_iter()
            .map(|layer| (layer.surface, layer))
            .collect();
        for (surface, state) in pending.presentation_states {
            self.committed_policy_presentations.insert(surface, state);
        }
        let selected_admission_transactions = pending
            .admission_surfaces
            .iter()
            .filter_map(|surface| {
                pending
                    .staged_transactions
                    .get(surface)
                    .map(|transaction| (*surface, transaction.transaction))
            })
            .collect();
        self.release_admission_groups(&selected_admission_transactions);
        // A committed relayout can intentionally exclude admissions queued
        // behind it. Keep those surfaces eligible for their own ManageSurface
        // response while they remain in the planning table. The exact committed
        // Manage source plus retained placement is the ownership boundary. The
        // surface can remain visually fenced in AwaitingRetirement without being
        // planned again.
        self.unmanaged_surfaces.retain(|surface| {
            Some(*surface) != committed_public_admission
                && self.planning_surfaces.contains_key(surface)
        });
        self.admission_retries
            .retain(|surface, _| self.unmanaged_surfaces.contains(surface));
        // A committed policy answer settles the cause that raised it. Record the
        // facts it answered against, and retire every settlement recorded against
        // different facts: the scene generation advances exactly when the snapshot
        // changed, and the connection epoch when the window manager restarted, so
        // neither a timer nor an explicit sweep is needed. Without this the owner
        // re-asks a settled question every turn, which is how a monocle layout --
        // one that legitimately places a single window -- drove the session into a
        // page-flip hard stall.
        if let Some(settlement) = pending.policy_settlement {
            let facts = LiveManageSettlement {
                connection_epoch: settlement.connection_epoch,
                scene_generation: settlement.scene_generation,
            };
            self.manage_settlements.retain(|_, prior| *prior == facts);
            if pending.update.commit.outcome == TransactionOutcome::Committed
                && let Some(LiveWmProposalSource::Manage(surface)) = pending.source
                && committed_public_admission != Some(surface)
                && self.unmanaged_surfaces.contains(&surface)
            {
                self.manage_settlements.insert(surface, facts);
                crate::session_println!(
                    "sophia_live_wm schema=1 status=manage_settled surface={} connection_epoch={} scene_generation={}",
                    surface.index(),
                    facts.connection_epoch,
                    facts.scene_generation,
                );
            }
        }
        self.manage_settlements
            .retain(|surface, _| self.unmanaged_surfaces.contains(surface));
        for surface in self.layers.keys().copied() {
            if !self.unmanaged_surfaces.contains(&surface)
                && matches!(
                    self.admissions.state(surface),
                    sophia_engine::SurfacePresentationAdmissionState::Inactive
                        | sophia_engine::SurfacePresentationAdmissionState::Managed
                )
            {
                self.layout_epochs
                    .set_admission(surface, sophia_engine::SurfaceAdmissionState::Managed);
            }
        }
        // A presented admission can defer positive focus until retirement.
        // Newer committed policy replaces that intent even while the older
        // visual candidate remains independently entitled to retire.
        self.retirement_focus
            .retain(|surface, _| Some(*surface) == pending.focus);
        if let Some(surface) = pending.focus {
            self.lock_focus.committed(pending.source, surface);
            match self.admissions.state(surface) {
                sophia_engine::SurfacePresentationAdmissionState::AwaitingRetirement {
                    visual_candidate,
                    ..
                } => {
                    self.retirement_focus
                        .insert(surface, (visual_candidate, pending.transaction));
                }
                _ => self.queue_focus_handoff(pending.transaction, surface),
            }
        }
        crate::session_println!(
            "sophia_live_wm schema=1 status=layout_committed transaction={} surfaces={} moved_surfaces={} configure_deliveries={} outcome={:?}",
            pending.transaction.raw(),
            self.layers.len(),
            pending.moved_surfaces,
            pending.configure_deliveries,
            pending.update.commit.outcome
        );
        crate::session_println!(
            "sophia_live_resize_epoch schema=1 status=committed transaction={} matched_surfaces={}",
            pending.transaction.raw(),
            matched_surfaces,
        );
        LiveWmCommitResult {
            operator_committed: false,
            update: pending.update,
            source: pending.source,
            policy_settlement: pending.policy_settlement,
        }
    }

    fn visual_candidate_requires_retirement(&self, transaction: &SurfaceTransaction) -> bool {
        self.layout_epochs
            .safe_observation(transaction.surface)
            .is_some_and(|observation| {
                observation.candidate == Some(transaction.key())
                    && observation.evidence
                        == sophia_engine::SurfaceVisualEvidence::PresentedBuffer
            })
    }

    fn projected_batch(
        &mut self,
        batch: &AuthorityObservedTransactionBatch,
    ) -> (
        AuthorityObservedTransactionBatch,
        Vec<LiveAdmissionAuthorityGroup>,
    ) {
        // Layout projection preserves normal authority generation order.
        // Unmapped managed surfaces are the exception: their latest drawing
        // transaction remains in the bounded admission quarantine until it is
        // released once at generation zero and the accepted geometry.
        let quarantined_transactions = self
            .pre_admission_groups
            .iter()
            .chain(self.released_admission_groups.iter())
            .map(|group| group.transaction)
            .chain(self.folded_in_run.iter().copied())
            .collect::<BTreeSet<_>>();
        let mut projected = project_authority_batch_onto_layout(batch.clone(), &self.layers);
        let held_back = |transaction: TransactionId, surface: SurfaceId| {
            quarantined_transactions.contains(&transaction)
                || self.pressure_victims_in_run.contains(&surface)
        };
        projected
            .transactions
            .retain(|transaction| !held_back(transaction.transaction, transaction.surface));
        projected
            .present_submissions
            .retain(|submission| !held_back(submission.transaction, submission.surface));
        projected
            .software_present_submissions
            .retain(|submission| !held_back(submission.transaction, submission.surface));
        let projected_cpu_handles = projected
            .transactions
            .iter()
            .flat_map(|transaction| transaction.content.variants())
            .filter_map(|variant| match variant.source {
                BufferSource::CpuBuffer { handle } => Some(handle),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        projected
            .cpu_buffer_updates
            .retain(|update| projected_cpu_handles.contains(&update.handle()));
        let referenced_dma_bufs = self.admission_group_dma_bufs();
        let referenced_fences = self.admission_group_fences();
        projected
            .released_dma_bufs
            .retain(|handle| !referenced_dma_bufs.contains(handle));
        projected
            .released_fences
            .retain(|handle| !referenced_fences.contains(handle));
        let releasable_dma_bufs = self
            .deferred_dma_buf_releases
            .iter()
            .filter(|handle| !referenced_dma_bufs.contains(handle))
            .copied()
            .collect::<Vec<_>>();
        for handle in releasable_dma_bufs {
            self.deferred_dma_buf_releases.remove(&handle);
            self.dma_buf_sizes.remove(&handle);
            if !projected.released_dma_bufs.contains(&handle) {
                projected.released_dma_bufs.push(handle);
            }
        }
        let releasable_fences = self
            .deferred_fence_releases
            .iter()
            .filter(|handle| !referenced_fences.contains(handle))
            .copied()
            .collect::<Vec<_>>();
        for handle in releasable_fences {
            self.deferred_fence_releases.remove(&handle);
            if !projected.released_fences.contains(&handle) {
                projected.released_fences.push(handle);
            }
        }
        let mut released = Vec::new();
        let mut retained = VecDeque::new();
        while let Some(group) = self.released_admission_groups.pop_front() {
            if group.contains_any_surface(&self.unmanaged_surfaces) {
                retained.push_back(group);
            } else {
                released.push(group);
            }
        }
        self.released_admission_groups = retained;
        (projected, released)
    }
}
