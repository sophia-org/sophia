use super::*;

/// What the setter's checks decided before any write.
pub(in crate::production_visual_runtime) enum ShellContentPreflight {
    /// The same frame is already installed: the setter answers Ok(false).
    Unchanged,
    /// Admissible now, under this presented transform.
    Admit(sophia_engine::PresentedContentTransform),
}

impl LiveProductionVisualRuntime {
    /// Installs one complete shell content candidate and queues a retained
    /// repaint. The prior candidate remains installed if native queueing fails.
    pub fn set_shell_content(
        &mut self,
        frame: LiveShellContentFrame,
        scene: &LiveProductionCpuScene,
        native_scanout: Option<&mut LiveProductionNativeScanout>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        self.set_shell_content_on_target(frame, scene, native_scanout)
    }

    /// Installs content in a Session-assigned component layer. The layer is not
    /// supplied by the peer; exact grant ownership is validated by the intake.
    pub fn set_shell_component_content(
        &mut self,
        frame: LiveShellContentFrame,
        layer: LiveShellContentLayer,
        scene: &LiveProductionCpuScene,
        native_scanout: Option<&mut LiveProductionNativeScanout>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        self.set_shell_component_content_on_target(frame, layer, scene, native_scanout)
    }

    pub(in crate::production_visual_runtime) fn set_shell_content_on_target<
        T: NativeCompositionTarget,
    >(
        &mut self,
        frame: LiveShellContentFrame,
        scene: &LiveProductionCpuScene,
        native_scanout: Option<&mut T>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        self.set_shell_component_content_on_target(
            frame,
            LiveShellContentLayer::Shell,
            scene,
            native_scanout,
        )
    }

    pub(in crate::production_visual_runtime) fn set_shell_component_content_on_target<
        T: NativeCompositionTarget,
    >(
        &mut self,
        frame: LiveShellContentFrame,
        layer: LiveShellContentLayer,
        scene: &LiveProductionCpuScene,
        native_scanout: Option<&mut T>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let transform = match self.preflight_shell_component_content(
            &frame,
            layer,
            native_scanout
                .as_deref()
                .map(NativeCompositionTarget::frame_service_available),
        )? {
            ShellContentPreflight::Unchanged => return Ok(false),
            ShellContentPreflight::Admit(transform) => transform,
        };
        // The preflight admits only with native presentation; same refusal.
        let native_scanout = native_scanout
            .ok_or("shell content candidate cannot be accepted without native presentation")?;
        self.install_shell_component_content(frame, layer, transform, scene, native_scanout)
    }

    /// Every check the setter makes before it writes, in its order, with its
    /// messages, writing nothing (G3-3). Its answer is for the same owner
    /// turn only: it is not current authority once the turn moves on.
    /// `frame_service` is the native target's answer, `None` without native
    /// presentation (G3-4: the combined accept supplies its own target's).
    pub(in crate::production_visual_runtime) fn preflight_shell_component_content(
        &self,
        frame: &LiveShellContentFrame,
        layer: LiveShellContentLayer,
        frame_service: Option<bool>,
    ) -> Result<ShellContentPreflight, Box<dyn std::error::Error>> {
        let key = (frame.output, layer);
        if !frame.output.is_valid()
            || frame.candidate_generation == 0
            || frame.images.is_empty()
            || frame.images.iter().any(|image| {
                !matches!(
                    image.node,
                    CompositorNodeId::ShellContent {
                        grant,
                        output,
                        candidate,
                        ..
                    } if grant == frame.grant && output == frame.output && candidate == frame.candidate_generation
                        && image.resource.shell().is_some_and(|lease| lease.description().grant == grant)
                )
            })
        {
            return Err("shell content frame is malformed".into());
        }
        if self
            .shell_content
            .iter()
            .any(|((output, other_layer), owned)| {
                *output == frame.output && *other_layer != layer && owned.frame.grant == frame.grant
            })
        {
            return Err("one content grant cannot occupy multiple component layers".into());
        }
        if self
            .shell_content
            .get(&key)
            .is_some_and(|owned| owned.interaction_revoked && owned.frame.grant == frame.grant)
        {
            return Err(
                "closing component must be removed before another candidate is admitted".into(),
            );
        }
        if self.shell_content.get(&key).map(|owned| &owned.frame) == Some(frame) {
            return Ok(ShellContentPreflight::Unchanged);
        }
        let frame_service_available = frame_service
            .ok_or("shell content candidate cannot be accepted without native presentation")?;
        if self.native_suspended || !frame_service_available {
            return Err(
                "shell content candidate cannot be accepted while native presentation is quiesced"
                    .into(),
            );
        }
        let output = frame.output;
        let grant = frame.grant;
        if self
            .shell_retirement_claims(key)
            .any(|owner| owner != grant)
        {
            return Err(
                "shell content candidate found an unreconciled retirement from another grant"
                    .into(),
            );
        }
        Ok(ShellContentPreflight::Admit(
            sophia_engine::PresentedContentTransform {
                viewport: self
                    .outputs
                    .logical_viewport(output)
                    .ok_or("shell content output has no committed viewport")?,
                layout_generation: self.content_layout_generation,
            },
        ))
    }

    /// The setter's write: installs a preflighted frame and queues its
    /// retained repaint, restoring the prior content if queueing fails.
    fn install_shell_component_content<T: NativeCompositionTarget>(
        &mut self,
        frame: LiveShellContentFrame,
        layer: LiveShellContentLayer,
        transform: sophia_engine::PresentedContentTransform,
        scene: &LiveProductionCpuScene,
        native_scanout: &mut T,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let key = (frame.output, layer);
        let grant = frame.grant;
        let previous = self.shell_content.insert(
            key,
            AdmittedShellContent {
                frame,
                retained_content_epoch: None,
                transform,
                interaction_revoked: false,
                unpresented: None,
            },
        );
        let previous_retirement = self.retained_projection_retirements.insert(key, grant);
        let panel = (layer == LiveShellContentLayer::Shell && previous.is_some()).then_some(key.0);
        if let Err(error) = self.queue_projection(scene, native_scanout, panel) {
            match previous_retirement {
                Some(previous) => {
                    self.retained_projection_retirements.insert(key, previous);
                }
                None => {
                    self.retained_projection_retirements.remove(&key);
                }
            }
            match previous {
                Some(previous) => {
                    self.shell_content.insert(key, previous);
                }
                None => {
                    self.shell_content.remove(&key);
                }
            }
            return Err(error);
        }
        self.remember_replaced_content(key, previous);
        Ok(true)
    }

    pub(in crate::production_visual_runtime) fn shell_retirement_claims(
        &self,
        key: ShellContentKey,
    ) -> impl Iterator<Item = sophia_protocol::ContentGrant> + '_ {
        self.retained_projection_retirements
            .get(&key)
            .copied()
            .into_iter()
            .chain(
                self.queued_shell_retirements
                    .values()
                    .filter_map(move |claims| claims.get(&key).copied()),
            )
    }

    /// Retires the physical-presentation claims owned by a revoked shell
    /// connection. The caller must revoke that connection first: clearing a
    /// live claim without closing its protocol obligation would strand an
    /// accepted candidate without either Presented or Rejected.
    pub fn revoke_shell_content_retirement_claims(
        &mut self,
        grant: sophia_protocol::ContentGrant,
    ) -> usize {
        self.covered_candidates
            .retain(|_, (owner, _, _)| *owner != grant);
        // A replacement launcher starts closed. Stop recomposing its predecessor,
        // but keep displayed pixels occluding input until a new frame lands.
        self.stop_recomposing(|(_, layer), owner| {
            *layer == LiveShellContentLayer::Launcher && owner == grant
        });
        for owned in self.shell_content.values_mut() {
            if owned.frame.grant == grant {
                owned.unpresented = None;
            }
        }
        let before = self.retained_projection_retirements.len();
        self.retained_projection_retirements
            .retain(|_, owner| *owner != grant);
        let mut removed = before.saturating_sub(self.retained_projection_retirements.len());
        removed += self.revoke_output_bars(grant);
        self.queued_shell_retirements.retain(|_, claims| {
            let before = claims.len();
            claims.retain(|_, owner| *owner != grant);
            removed += before - claims.len();
            !claims.is_empty()
        });
        removed
    }

    /// A one-output bar starts on `output`. Its revoked predecessor may have
    /// shown elsewhere, where no successor would ever replace the picture.
    pub fn drop_shell_bars_beside(&mut self, output: OutputId) {
        self.stop_recomposing(|(shown, layer), _| {
            *layer == LiveShellContentLayer::Shell && *shown != output
        });
    }

    /// Session has cancelled the submitted picture for this retiring bar.
    /// Forget only its presentation obligations. Native readers still own
    /// their resource leases until their normal completion.
    pub fn retire_shell_bar(
        &mut self,
        grant: sophia_protocol::ContentGrant,
        output: sophia_protocol::ContentOutputId,
    ) {
        let key = (OutputId::from_raw(output.id), LiveShellContentLayer::Shell);
        if self
            .output_bars
            .get(&key.0)
            .is_some_and(|bar| bar.matches(grant, output))
        {
            self.output_bars.remove(&key.0);
        }
        if self
            .shell_content
            .get(&key)
            .is_some_and(|owned| owned.frame.grant != grant || owned.frame.content_output != output)
        {
            return;
        }
        self.stop_recomposing(|shown, owner| *shown == key && owner == grant);
        self.covered_candidates
            .retain(|shown, (owner, id, _)| *shown != key || *owner != grant || *id != output);
        self.retained_projection_retirements
            .retain(|shown, owner| *shown != key || *owner != grant);
        self.queued_shell_retirements.retain(|_, claims| {
            claims.retain(|shown, owner| *shown != key || *owner != grant);
            !claims.is_empty()
        });
    }

    /// The next composition leaves this content out. Pixels already on screen
    /// keep occluding input until then, but no longer act on it.
    fn stop_recomposing(
        &mut self,
        gone: impl Fn(&ShellContentKey, sophia_protocol::ContentGrant) -> bool,
    ) {
        let mut stopped = Vec::new();
        self.shell_content.retain(|key, owned| {
            let gone = gone(key, owned.frame.grant);
            if gone {
                stopped.push((key.0, owned.frame.grant));
            }
            !gone
        });
        self.retained_projection_pending |= !stopped.is_empty();
        for projection in &mut self.input_projections {
            for binding in &mut projection.content {
                if stopped.contains(&(projection.output, binding.grant)) {
                    binding.authority_current = false;
                }
            }
        }
    }

    /// Only a registered bar can retain an incompatible frame and claim
    /// outside composition. A claim bound to a native frame must drain first.
    pub(in crate::production_visual_runtime) fn retain_shell_content_outputs(
        &mut self,
        outputs: &[HeadlessOutput],
    ) -> Result<usize, Box<dyn std::error::Error>> {
        let compatible = |key: &ShellContentKey| {
            outputs
                .iter()
                .find(|output| output.id == key.0)
                .is_some_and(|output| {
                    self.shell_content.get(key).is_none_or(|owned| {
                        if key.1 == LiveShellContentLayer::Shell
                            && self
                                .output_bars
                                .get(&key.0)
                                .is_some_and(|bar| bar.incompatible(owned, *output))
                        {
                            return false;
                        }
                        owned
                            .frame
                            .images
                            .iter()
                            .all(|image| image.output_size_px == output.size)
                    })
                })
        };
        if self
            .retained_projection_retirements
            .iter()
            .any(|(key, grant)| !compatible(key) && !self.can_hold_output_bar(*key, *grant))
            || self
                .queued_shell_retirements
                .iter()
                .any(|((output, _), claims)| {
                    !outputs.iter().any(|candidate| candidate.id == *output)
                        || claims.keys().any(|key| !compatible(key))
                })
        {
            return Err(
                "native topology replacement would orphan a shell content retirement claim".into(),
            );
        }
        let retained: BTreeSet<_> = self
            .shell_content
            .iter()
            .filter_map(|(key, owned)| {
                (compatible(key) || self.can_hold_output_bar(*key, owned.frame.grant))
                    .then_some(*key)
            })
            .collect();
        let before = self.shell_content.len();
        self.shell_content.retain(|key, _| retained.contains(key));
        let dropped = before.saturating_sub(self.shell_content.len());
        self.hold_changed_output_bars(outputs);
        self.covered_candidates
            .retain(|key, _| outputs.iter().any(|output| output.id == key.0));
        Ok(dropped)
    }

    /// A completed cover, not absence of content, proves this candidate
    /// can never be shown. Retain the result across a full output queue.
    pub fn shell_candidate_covered(
        &self,
        output: sophia_protocol::ContentOutputId,
        grant: sophia_protocol::ContentGrant,
        candidate_generation: u64,
    ) -> bool {
        self.covered_candidates
            .values()
            .any(|receipt| *receipt == (grant, output, candidate_generation))
    }

    pub fn shell_content_presentation_epoch(
        &self,
        output: OutputId,
        grant: sophia_protocol::ContentGrant,
        candidate_generation: u64,
    ) -> Option<u64> {
        let frame = self
            .shell_content
            .iter()
            .find(|((id, _), owned)| *id == output && owned.frame.grant == grant)?
            .1;
        let frame = &frame.frame;
        if frame.grant != grant || frame.candidate_generation != candidate_generation {
            return None;
        }
        let projection = self
            .input_projections
            .iter()
            .find(|projection| projection.output == output)?;
        let presented = self.tab_frames.get(&output).is_some_and(|display_list| {
            crate::production_visual_runtime::projection::presented_content_list_matches(
                display_list,
                frame,
            )
        });
        presented
            .then(|| {
                projection
                    .content
                    .iter()
                    .find(|binding| {
                        binding.grant == grant
                            && binding.candidate_generation == candidate_generation
                    })
                    .map(|binding| binding.presentation_epoch)
            })
            .flatten()
    }
}

#[path = "shell_content/removal.rs"]
mod removal;

#[path = "../../../tests/support/shell_output_retirement.rs"]
mod output_retirement;

/// Why a combined accept did not happen. Nothing changed in any case: the
/// frame comes back, and the facade still holds its result for disposal.
#[cfg(feature = "experimental-combined-frame-job")]
// First production caller is G3-5's owner row; until then the accept controls.
#[cfg_attr(not(test), allow(dead_code))]
pub enum CombinedAcceptError {
    /// The setter's own preflight refused the frame, with its message.
    Runtime(Box<dyn std::error::Error>),
    /// The frame is already installed: there is nothing to accept.
    Unchanged,
    /// The frame is for another output than the admitted plan.
    Output,
    /// A retirement claim for this key is still unbound, or the native
    /// frame already carries claims.
    RetirementClaim,
    Native(crate::CombinedAcceptRefusal),
}

#[cfg(feature = "experimental-combined-frame-job")]
// First production caller is G3-5's owner row; until then the accept controls.
#[cfg_attr(not(test), allow(dead_code))]
pub struct CombinedAcceptFailed {
    pub error: CombinedAcceptError,
    pub frame: LiveShellContentFrame,
}

#[cfg(feature = "experimental-combined-frame-job")]
impl LiveProductionVisualRuntime {
    /// Every read-only check of the accept before its native preflight's
    /// presentation, in the accept's order (G3-5c C1): the setter's
    /// preflight, the output, the key's retirement claims, then the native
    /// guards. Answers the transform the setter admits. Writes nothing; the
    /// answer is for this owner turn only.
    pub(crate) fn check_combined_consumption<N: crate::CombinedAcceptNative>(
        &self,
        frame: &LiveShellContentFrame,
        layer: LiveShellContentLayer,
        native: &N,
        head: &N::Head,
        accept: &crate::CombinedAccept,
    ) -> Result<sophia_engine::PresentedContentTransform, CombinedAcceptError> {
        let transform = match self.preflight_shell_component_content(
            frame,
            layer,
            Some(native.frame_service_available()),
        ) {
            Ok(ShellContentPreflight::Admit(transform)) => transform,
            Ok(ShellContentPreflight::Unchanged) => return Err(CombinedAcceptError::Unchanged),
            Err(error) => return Err(CombinedAcceptError::Runtime(error)),
        };
        if frame.output != accept.snapshot.output.id {
            return Err(CombinedAcceptError::Output);
        }
        let key = (frame.output, layer);
        if self.retained_projection_retirements.contains_key(&key)
            || self
                .queued_shell_retirements
                .contains_key(&(frame.output, accept.frame))
        {
            return Err(CombinedAcceptError::RetirementClaim);
        }
        native
            .check_combined_accept(head, accept)
            .map_err(CombinedAcceptError::Native)?;
        Ok(transform)
    }

    /// The two-phase accept of a held combined result (AUTHORITY-STEP3 F2).
    /// The consumption checks, then the native preflight, both reading only;
    /// then the commit: this runtime installs the content and binds its
    /// retirement claim to the plan's native frame without queueing a
    /// render (step 1), and the native target writes steps 2 to 4. After the
    /// commit returns, the binding record (gate 4 binding repair).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn accept_combined_shell_content<N: crate::CombinedAcceptNative>(
        &mut self,
        frame: LiveShellContentFrame,
        layer: LiveShellContentLayer,
        native: &mut N,
        head: &N::Head,
        accept: crate::CombinedAccept,
    ) -> Result<(), Box<CombinedAcceptFailed>> {
        let refuse = |error, frame| Err(Box::new(CombinedAcceptFailed { error, frame }));
        let transform = match self.check_combined_consumption(&frame, layer, native, head, &accept)
        {
            Ok(transform) => transform,
            Err(error) => return refuse(error, frame),
        };
        let key = (frame.output, layer);
        let native_frame = accept.frame;
        let plan = match native.preflight_combined_accept(head, accept) {
            Ok(plan) => plan,
            Err(refusal) => return refuse(CombinedAcceptError::Native(refusal), frame),
        };
        // Step 1: content and its retirement claim, bound to the plan's
        // native frame as `bind_shell_retirement_claims` binds a queued one.
        let grant = frame.grant;
        let candidate_generation = frame.candidate_generation;
        let previous = self.shell_content.insert(
            key,
            AdmittedShellContent {
                frame,
                retained_content_epoch: None,
                transform,
                interaction_revoked: false,
                unpresented: None,
            },
        );
        self.remember_replaced_content(key, previous);
        self.queued_shell_retirements
            .entry((key.0, native_frame))
            .or_default()
            .insert(key, grant);
        native.commit_combined_accept(head, plan);
        if !crate::NativePanelEvidence::enabled() {
            return Ok(());
        }
        // The record the timing runner joins a native completion to. The
        // ordinary emitter (projection/retirement.rs) writes it when it
        // queues a retained projection, which an accepted combined frame
        // never passes through; so the same record, in the same form, for
        // the committed frame here. Reads and a log line: no domain-state
        // mutation, ownership decision or fallible step follows the commit.
        let targets = native.head_targets(key.0);
        for target in &targets {
            let identity = native.frame_owner().frame(
                key.0,
                target.head,
                target.target_generation,
                native_frame.raw(),
            );
            let record = crate::NativePanelEvidence::Binding {
                connection_epoch: grant.connection_epoch,
                content_grant_epoch: grant.content_grant_epoch,
                output: key.0.raw(),
                candidate_generation,
                native_owner: identity.owner(),
                native_frame: identity.frame(),
                head: target.head.raw(),
                target_generation: target.target_generation,
                heads: targets.len(),
                mode_refresh_millihz: target.refresh_millihz,
            };
            if !record.captured() {
                tracing::info!(target: "sophia_scanout_evidence", "{record}");
            }
        }
        Ok(())
    }
}
