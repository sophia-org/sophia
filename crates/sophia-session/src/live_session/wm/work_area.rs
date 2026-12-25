impl LiveWmSession {
    fn has_current_relayout_request(&self, layout: &PersistentLiveLayout) -> bool {
        let _ = layout;
        self.public.as_ref().is_some_and(|public| {
            public.in_flight_source == Some(LiveWmProposalSource::Relayout)
                || public
                    .queue
                    .iter()
                    .any(|cause| cause.source == LiveWmProposalSource::Relayout)
        })
    }

    /// Adopts the shell's committed work-area claim.
    ///
    /// Returns whether the claim differs from the one already reduced, so the
    /// caller reprojects exactly when the work area actually moves. The claim
    /// arrives already admitted and already presented: this session does not
    /// re-validate it, because the coordinator that owns that decision has
    /// made it against the same realized topology.
    pub(super) fn set_shell_reservation_bands(
        &mut self,
        bands: &[sophia_engine::ShellReservationBand],
    ) -> bool {
        if self.shell_reservation_bands == bands {
            return false;
        }
        self.shell_reservation_bands.clear();
        self.shell_reservation_bands.extend_from_slice(bands);
        true
    }

    /// Retry against the owner's current bounds. After a refused rollback
    /// the WM may still have the old bounds, even with the same output IDs.
    fn refresh_shell_work_areas(
        &mut self,
        changed: bool,
        layout: &PersistentLiveLayout,
        outputs: &[sophia_engine::HeadlessOutput],
        bounds: &[(sophia_protocol::OutputId, Rect)],
        primary: sophia_engine::HeadlessOutput,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        if !changed && !self.work_area_refresh_refused {
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        self.update_output_work_areas_at(layout, outputs, bounds, primary)
    }

    /// How many bands the shell's claim currently contributes.
    pub(super) fn shell_reservation_band_count(&self) -> usize {
        self.shell_reservation_bands.len()
    }

    fn refresh_reserved_work_areas(
        &mut self,
        layout: &PersistentLiveLayout,
        outputs: &[sophia_engine::HeadlessOutput],
        primary: sophia_engine::HeadlessOutput,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        if self.work_area_refresh_refused {
            // The owed update reads these reservations when it is retried, with
            // the owner's bounds. The WM's own may still be the old outputs'.
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        let public = self.public.as_ref().ok_or("missing public WM topology")?;
        let bounds: Vec<_> = public
            .output_bounds
            .iter()
            .map(|(&id, &rect)| (id, rect))
            .collect();
        self.update_output_work_areas_at(layout, outputs, &bounds, primary)
    }

    fn update_output_work_areas_at(
        &mut self,
        layout: &PersistentLiveLayout,
        outputs: &[sophia_engine::HeadlessOutput],
        full_bounds: &[(sophia_protocol::OutputId, Rect)],
        primary: sophia_engine::HeadlessOutput,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        self.update_output_work_areas_and_policy(layout, outputs, full_bounds, primary, None)
    }

    fn update_output_work_areas_for_realization(
        &mut self,
        layout: &PersistentLiveLayout,
        outputs: &[sophia_engine::HeadlessOutput],
        policy: &output_realization::OutputPolicyLayout,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        let primary = outputs
            .iter()
            .find(|output| output.id == policy.primary)
            .copied()
            .ok_or("resolved output layout has no primary descriptor")?;
        self.update_output_work_areas_and_policy(
            layout,
            outputs,
            &policy.bounds,
            primary,
            Some(policy),
        )
    }

    fn update_output_work_areas_and_policy(
        &mut self,
        layout: &PersistentLiveLayout,
        outputs: &[sophia_engine::HeadlessOutput],
        full_bounds: &[(sophia_protocol::OutputId, Rect)],
        primary: sophia_engine::HeadlessOutput,
        policy: Option<&output_realization::OutputPolicyLayout>,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        let output_ids = outputs
            .iter()
            .map(|output| output.id)
            .collect::<BTreeSet<_>>();
        let bound_ids = full_bounds
            .iter()
            .map(|(output, _)| *output)
            .collect::<BTreeSet<_>>();
        if output_ids != bound_ids || bound_ids.len() != full_bounds.len() {
            return Err("live WM output bounds do not cover the logical outputs".into());
        }
        let owed = self.work_area_refused_policy.take();
        let policy = policy.or(owed.as_ref());
        let admission =
            self.update_public_work_areas_at(layout, outputs, full_bounds, primary, policy)?;
        self.work_area_refresh_refused = admission == LiveWmRequestAdmission::RejectedCapacity;
        if self.work_area_refresh_refused {
            self.work_area_refused_policy = policy.cloned();
        }
        Ok(admission)
    }
}
