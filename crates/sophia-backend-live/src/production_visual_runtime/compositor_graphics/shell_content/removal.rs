use super::*;

impl LiveProductionVisualRuntime {
    pub(super) fn remember_replaced_content(
        &mut self,
        key: ShellContentKey,
        previous: Option<AdmittedShellContent>,
    ) {
        self.covered_candidates.remove(&key);
        if key.1 == LiveShellContentLayer::Launcher {
            return;
        }
        let owned = self.shell_content.get_mut(&key).expect("just installed");
        let previous = previous.filter(|old| old.frame.grant == owned.frame.grant);
        owned.unpresented = Some(ReplacedShellContent(match previous {
            Some(AdmittedShellContent {
                unpresented: Some(older),
                ..
            }) => older.0,
            shown => shown.map(Box::new),
        }));
    }

    fn shows_session_lock(&self, output: OutputId) -> bool {
        self.tab_frames.get(&output).is_some_and(|list| {
            list.commands.iter().any(|command| {
                matches!(command, sophia_engine::CompositorDisplayCommand::Rect(rect)
                    if matches!(rect.node, CompositorNodeId::SessionLock { .. }))
            })
        })
    }

    /// Once an output shows the cover, no frame can show a candidate it
    /// overtook. Put back what that candidate replaced, for unlock to restore.
    /// Lock withdraws every popout, so none may return. Session finds the
    /// candidate gone and cancels it. A launcher closes through its own removal.
    pub(in crate::production_visual_runtime) fn drop_overtaken_content(
        &mut self,
        output: OutputId,
    ) {
        if self.session_lock.is_none() || !self.shows_session_lock(output) {
            return;
        }
        for layer in [
            LiveShellContentLayer::Shell,
            LiveShellContentLayer::Dock,
            LiveShellContentLayer::Edge,
        ] {
            let key = (output, layer);
            let Some(replaced) = self
                .shell_content
                .get_mut(&key)
                .and_then(|owned| owned.unpresented.take())
            else {
                continue;
            };
            let frame = self
                .shell_content
                .remove(&key)
                .expect("unpresented candidate")
                .frame;
            self.covered_candidates.insert(
                key,
                (
                    frame.grant,
                    frame.content_output,
                    frame.candidate_generation,
                ),
            );
            if let Some(mut shown) = replaced.0 {
                for popout in shown.frame.popouts.clone() {
                    remove_popout(&mut shown.frame, popout.allocation, popout.surface_index);
                }
                self.shell_content.insert(key, *shown);
            }
        }
    }

    /// Withdraw one allocation while preserving its parent and sibling pixels.
    /// Existing frames keep their resource leases through ordinary retirement.
    pub fn withdraw_shell_popout(
        &mut self,
        grant: sophia_protocol::ContentGrant,
        output: sophia_protocol::ContentOutputId,
        allocation: sophia_protocol::ContentAllocationId,
        scene: &LiveProductionCpuScene,
        native: Option<&mut LiveProductionNativeScanout>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        self.withdraw_shell_popout_on_target(grant, output, allocation, scene, native)
    }

    pub(in crate::production_visual_runtime) fn withdraw_shell_popout_on_target<
        T: NativeCompositionTarget,
    >(
        &mut self,
        grant: sophia_protocol::ContentGrant,
        output: sophia_protocol::ContentOutputId,
        allocation: sophia_protocol::ContentAllocationId,
        scene: &LiveProductionCpuScene,
        native: Option<&mut T>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let key = (OutputId::from_raw(output.id), LiveShellContentLayer::Shell);
        let Some(owned) = self
            .shell_content
            .get(&key)
            .filter(|owned| owned.frame.grant == grant && owned.frame.content_output == output)
        else {
            self.withdraw_held_popout(grant, output, allocation);
            return Ok(true);
        };
        let Some(popout) = owned
            .frame
            .popouts
            .iter()
            .find(|p| p.allocation == allocation)
        else {
            return Ok(true);
        };
        let surface = popout.surface_index;
        let candidate = owned.frame.candidate_generation;
        self.shell_content
            .get_mut(&key)
            .expect("checked owner")
            .interaction_revoked = true;
        for projection in &mut self.input_projections {
            for binding in &mut projection.content {
                if binding.grant == grant && binding.output == output {
                    binding.authority_current = false;
                }
            }
        }
        // Do not rewrite a candidate before its original presentation has
        // settled. Admission/queued custody is not a presentation witness.
        let epoch = self.shell_content_presentation_epoch(key.0, grant, candidate);
        // The cover shows no shell content, so nothing needs a repaint. Unlock
        // composes this frame again, and must find it without the popout.
        if self.session_lock.is_some() {
            let covered = self.shows_session_lock(key.0);
            let owned = self.shell_content.get_mut(&key).expect("checked owner");
            let presented = epoch.or(owned.retained_content_epoch);
            if presented.is_none() && !covered {
                return Ok(false);
            }
            remove_popout(&mut owned.frame, allocation, surface);
            owned.retained_content_epoch = presented;
            owned.interaction_revoked = false;
            return Ok(true);
        }
        let Some(epoch) = epoch else {
            return Ok(false);
        };
        if self.shell_retirement_claims(key).next().is_some() {
            return Ok(false);
        }
        let native = native.ok_or("popout withdrawal requires native presentation")?;
        if self.native_suspended || !native.frame_service_available() {
            return Ok(false);
        }
        let previous = self.shell_content[&key].clone();
        let frame = &mut self
            .shell_content
            .get_mut(&key)
            .expect("checked owner")
            .frame;
        remove_popout(frame, allocation, surface);
        self.shell_content
            .get_mut(&key)
            .expect("retained parent")
            .retained_content_epoch = Some(epoch);
        self.retained_projection_retirements.insert(key, grant);
        if let Err(error) = self.queue_retained_projection(scene, native) {
            self.retained_projection_retirements.remove(&key);
            self.shell_content
                .get_mut(&key)
                .expect("retained owner")
                .frame = previous.frame;
            self.shell_content
                .get_mut(&key)
                .expect("retained owner")
                .retained_content_epoch = previous.retained_content_epoch;
            return Err(error);
        }
        self.shell_content
            .get_mut(&key)
            .expect("retained parent")
            .interaction_revoked = false;
        Ok(true)
    }

    /// Disarm this exact candidate immediately. Once it has presented, enqueue
    /// a fresh composition without it. None means the candidate still owes its
    /// first presentation; the caller must retain and retry the close request.
    /// Errors retain the source owner but do not restore interaction authority.
    #[allow(clippy::too_many_arguments)]
    pub fn remove_shell_component_content(
        &mut self,
        output: OutputId,
        layer: LiveShellContentLayer,
        grant: sophia_protocol::ContentGrant,
        candidate: u64,
        scene: &LiveProductionCpuScene,
        native: Option<&mut LiveProductionNativeScanout>,
    ) -> Result<Option<LiveShellContentRemoval>, Box<dyn std::error::Error>> {
        self.remove_shell_component_content_on_target(
            output, layer, grant, candidate, scene, native,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::production_visual_runtime) fn remove_shell_component_content_on_target<
        T: NativeCompositionTarget,
    >(
        &mut self,
        output: OutputId,
        layer: LiveShellContentLayer,
        grant: sophia_protocol::ContentGrant,
        candidate: u64,
        scene: &LiveProductionCpuScene,
        native: Option<&mut T>,
    ) -> Result<Option<LiveShellContentRemoval>, Box<dyn std::error::Error>> {
        let key = (output, layer);
        let owned = self
            .shell_content
            .get_mut(&key)
            .ok_or("component removal has no admitted owner")?;
        if owned.frame.grant != grant || owned.frame.candidate_generation != candidate {
            return Err("component removal does not name the admitted candidate".into());
        }
        owned.interaction_revoked = true;
        for projection in &mut self.input_projections {
            if projection.output == output {
                for binding in &mut projection.content {
                    if binding.grant == grant {
                        binding.authority_current = false;
                    }
                }
            }
        }
        let Some(epoch) = self.shell_content_presentation_epoch(output, grant, candidate) else {
            return Ok(None);
        };
        if self.shell_retirement_claims(key).next().is_some() {
            return Ok(None);
        }
        let native = native.ok_or("component removal requires native presentation")?;
        if self.native_suspended || !native.frame_service_available() {
            return Err("component removal cannot queue while presentation is unavailable".into());
        }
        let owned = self
            .shell_content
            .remove(&key)
            .expect("validated exact owner");
        self.retained_projection_retirements.insert(key, grant);
        if let Err(error) = self.queue_retained_projection(scene, native) {
            self.retained_projection_retirements.remove(&key);
            self.shell_content.insert(key, owned);
            return Err(error);
        }
        Ok(Some(LiveShellContentRemoval {
            output,
            grant,
            candidate,
            prior_presentation_epoch: epoch,
        }))
    }

    /// Requires an observed newer display without this grant, not merely its
    /// absence from admission. This does not imply that pixel consumers retired.
    pub fn shell_component_removal_presented(&self, removal: LiveShellContentRemoval) -> bool {
        if self.shell_content.iter().any(|((output, _), owned)| {
            *output == removal.output && owned.frame.grant == removal.grant
        }) || self
            .retained_projection_retirements
            .iter()
            .any(|((output, _), grant)| *output == removal.output && *grant == removal.grant)
            || self.queued_shell_retirements.values().any(|claims| {
                claims.iter().any(|((output, _), grant)| {
                    *output == removal.output && *grant == removal.grant
                })
            })
        {
            return false;
        }
        let Some(projection) = self
            .input_projections
            .iter()
            .find(|p| p.output == removal.output)
        else {
            return false;
        };
        if projection.epoch <= removal.prior_presentation_epoch
            || projection.content.iter().any(|b| b.grant == removal.grant)
        {
            return false;
        }
        self.tab_frames.get(&removal.output).is_some_and(|list| {
            !list.content_images().any(|image| {
                matches!(image.node,
                CompositorNodeId::ShellContent { grant, output, .. }
                if grant == removal.grant && output == removal.output)
            })
        })
    }
}

impl AdmittedShellContent {
    pub(in crate::production_visual_runtime) fn remove_held_popouts(
        &mut self,
        allocation: Option<ContentAllocationId>,
    ) {
        for popout in self.frame.popouts.clone() {
            if allocation.is_none_or(|id| id == popout.allocation) {
                remove_popout(&mut self.frame, popout.allocation, popout.surface_index);
            }
        }
        if let Some(ReplacedShellContent(Some(shown))) = &mut self.unpresented {
            shown.remove_held_popouts(allocation);
        }
    }
}

fn remove_popout(
    frame: &mut LiveShellContentFrame,
    allocation: sophia_protocol::ContentAllocationId,
    surface: u16,
) {
    frame.images.retain(|image| {
        !matches!(image.node,
        CompositorNodeId::ShellContent { surface: s, .. } if s == surface)
    });
    frame
        .targets
        .retain(|target| target.allocation != allocation);
    frame.allocations.retain(|row| row.0 != allocation);
    frame.popouts.retain(|p| p.allocation != allocation);
}
