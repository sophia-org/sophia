fn live_transaction_pixel_size(
    source: sophia_protocol::BufferSource,
    dma_buf_sizes: &BTreeMap<sophia_protocol::BufferHandle, Size>,
    cpu_buffer_sizes: &BTreeMap<u64, Size>,
) -> Option<Size> {
    match source {
        sophia_protocol::BufferSource::DmaBuf { handle } => dma_buf_sizes
            .get(&sophia_protocol::BufferHandle::from_raw(handle))
            .copied(),
        sophia_protocol::BufferSource::CpuBuffer { handle } => {
            cpu_buffer_sizes.get(&handle).copied()
        }
        sophia_protocol::BufferSource::None
        | sophia_protocol::BufferSource::XPixmap { .. } => None,
    }
}

/// How big this transaction's raster actually is.
///
/// Deliberately not `live_transaction_observed_size`, which answers a different
/// question: that one reports the *logical* extent whenever a client filled
/// what it was asked to fill, because resize and admission gates ask whether a
/// surface has reached its configured size. A raster size is what the buffer
/// registry measured, and a client that has answered no configure yet holds a
/// buffer of its own size at a geometry of somebody else's choosing. Only a
/// source with no registered buffer falls back to the declared extent.
fn live_transaction_raster_size(
    transaction: &SurfaceTransaction,
    dma_buf_sizes: &BTreeMap<sophia_protocol::BufferHandle, Size>,
    cpu_buffer_sizes: &BTreeMap<u64, Size>,
) -> Size {
    live_transaction_pixel_size(
        transaction.target_buffer(),
        dma_buf_sizes,
        cpu_buffer_sizes,
    )
    .unwrap_or_else(|| transaction.raster_extent())
}

fn live_transaction_observed_size(
    transaction: &SurfaceTransaction,
    dma_buf_sizes: &BTreeMap<sophia_protocol::BufferHandle, Size>,
    cpu_buffer_sizes: &BTreeMap<u64, Size>,
) -> Size {
    let logical = Size {
        width: transaction.target_geometry.width,
        height: transaction.target_geometry.height,
    };
    let Some(source) = live_transaction_pixel_size(
        transaction.target_buffer(),
        dma_buf_sizes,
        cpu_buffer_sizes,
    ) else {
        return logical;
    };
    if source == transaction.presentation_extent {
        logical
    } else {
        // An old or partial buffer does not fill what it was asked to fill.
        // Keep reporting its physical size so exact resize and admission gates
        // remain closed until the client produces matching content.
        //
        // The yardstick is the extent the authority presented into, not the
        // extent the content declares. Those were one field until a stale
        // Present declared a raster it did not have; comparing a measurement
        // against a measurement is what makes this test mean something.
        source
    }
}

fn live_transaction_visual_evidence(
    transaction: &SurfaceTransaction,
    batch: &sophia_protocol::AuthorityObservedTransactionBatch,
) -> sophia_engine::SurfaceVisualEvidence {
    let presented = match transaction.target_buffer() {
        sophia_protocol::BufferSource::DmaBuf { handle } => batch
            .present_submissions
            .iter()
            .filter(|submission| {
                submission.transaction == transaction.transaction
                    && submission.surface == transaction.surface
                    && submission.buffer.raw() == handle
            })
            .count()
            == 1,
        sophia_protocol::BufferSource::CpuBuffer { .. } => {
            batch
                .software_present_submissions
                .iter()
                .filter(|submission| {
                    submission.transaction == transaction.transaction
                        && submission.surface == transaction.surface
                })
                .count()
                == 1
                && batch
                    .transactions
                    .iter()
                    .filter(|candidate| {
                        candidate.transaction == transaction.transaction
                            && candidate.surface == transaction.surface
                            && matches!(
                                candidate.target_buffer(),
                                sophia_protocol::BufferSource::CpuBuffer { .. }
                            )
                    })
                    .count()
                    == 1
        }
        sophia_protocol::BufferSource::XPixmap { .. }
        | sophia_protocol::BufferSource::None => false,
    };
    if presented {
        sophia_engine::SurfaceVisualEvidence::PresentedBuffer
    } else {
        sophia_engine::SurfaceVisualEvidence::BackingSnapshot
    }
}

impl PersistentLiveLayout {
    fn arm_standing_recovery_candidate(
        &mut self,
        transaction: &SurfaceTransaction,
        layout_size: Size,
        evidence: sophia_engine::SurfaceVisualEvidence,
        candidate_selected: bool,
    ) -> bool {
        // A surface still awaiting admission has no fallback to keep a successor
        // beside: its first presented frame is the frame that admits it. A
        // standing target left by a deferred launch would otherwise divert that
        // frame into a resize commit, which settles layout and never completes
        // admission -- the surface then holds pixels nothing ever composites.
        // The target is not lost; it drives the surface once it is admitted.
        if !candidate_selected
            || self.surface_requires_admission(transaction.surface)
            || evidence != sophia_engine::SurfaceVisualEvidence::PresentedBuffer
            || self.pending.is_some()
            || self.layout_epochs.pending_target(transaction.surface) != Some(layout_size)
            || self
                .awaiting_visual_commits
                .surface_layout_awaiting(transaction.surface, layout_size)
        {
            return false;
        }
        let Some(source_size) = live_transaction_pixel_size(
            transaction.target_buffer(),
            &self.dma_buf_sizes,
            &self.cpu_buffer_sizes,
        ) else {
            return false;
        };

        // A client can answer the standing target before or after its fallback
        // retires. Keep one exact successor beside the fallback; normal layout
        // still controls geometry, and only native retirement commits pixels.
        self.awaiting_visual_commits
            .arm(ResizeVisualCommit {
                candidate: transaction.key(),
                size: source_size,
                layout_size,
            })
            .expect("one standing recovery target owns one visual candidate");
        crate::session_println!(
            "sophia_live_resize_epoch schema=3 status=visual_armed epoch={} transaction={} surface={} width={} height={} source=standing_target_recovery",
            transaction.transaction.raw(),
            transaction.transaction.raw(),
            transaction.surface.index(),
            layout_size.width,
            layout_size.height,
        );
        true
    }

    fn selected_pre_admission_transaction(
        &self,
        surface: SurfaceId,
        extent: Size,
    ) -> Option<&SurfaceTransaction> {
        let selected = self.layout_epochs.safe_observation(surface)?;
        if selected.extent != extent {
            return None;
        }
        self.pre_admission_groups
            .iter()
            .flat_map(|group| group.transactions.iter())
            .find(|transaction| {
                selected.candidate == Some(transaction.key())
                    && live_transaction_observed_size(
                        transaction,
                        &self.dma_buf_sizes,
                        &self.cpu_buffer_sizes,
                    ) == extent
            })
    }
}
