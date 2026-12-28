/// The newest input region of each surface that the visual runtime was not
/// told yet, `None` for a surface that answers everywhere (t404).
///
/// Taken when a batch arrives and not when its pixels are committed. A draw
/// can be held back while its client shapes the window again, and it must not
/// bring the older shape back when it is let go.
#[derive(Default)]
struct PendingInputRegions(BTreeMap<SurfaceId, Option<sophia_protocol::Region>>);

impl PendingInputRegions {
    /// All batches of one cycle first, so that the runtime hears one region
    /// for each surface however many its client went through.
    fn take_in(
        &mut self,
        batches: &[AuthorityObservedTransactionBatch],
        layout: &PersistentLiveLayout,
        runtime: Option<&mut LiveProductionVisualRuntime>,
    ) {
        for batch in batches {
            self.observe(batch, layout);
        }
        if let Some(runtime) = runtime {
            self.give(runtime);
        }
    }

    /// Only a surface the layout knows has a region: what is said of one that
    /// has gone is dropped.
    fn observe(&mut self, batch: &AuthorityObservedTransactionBatch, layout: &PersistentLiveLayout) {
        let known = |surface: SurfaceId| {
            !batch.removed_surfaces.contains(&surface)
                && (layout.presentation_roles.contains_key(&surface)
                    || batch.surface_presentations.iter().any(|seen| seen.surface == surface))
        };
        for surface in &batch.removed_surfaces {
            self.0.remove(surface);
        }
        let drawn = batch
            .transactions
            .iter()
            .map(|transaction| (transaction.surface, &transaction.input_region));
        let alone = batch
            .input_regions
            .iter()
            .map(|input| (input.surface, &input.region));
        for (surface, region) in drawn.chain(alone).filter(|(surface, _)| known(*surface)) {
            self.0.insert(surface, region.clone());
        }
    }

    fn give(&mut self, runtime: &mut LiveProductionVisualRuntime) {
        runtime.observe_input_regions(std::mem::take(&mut self.0));
    }
}
