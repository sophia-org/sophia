//! Common owned-bundle transfer for panel and native launcher candidates.
use super::*;

impl LiveContentSession {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn submit_bundle<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut sophia_backend_live::LiveProductionVisualRuntime,
        scene: &sophia_backend_live::LiveProductionCpuScene,
        native: &mut ContentNative<'_, N>,
        outputs: &[HeadlessOutput],
        output_bounds: &[(OutputId, Rect)],
        root: Rect,
        bundle: ContentRenderBundle,
        layer: sophia_backend_live::LiveShellContentLayer,
        now: u64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let output = bundle.output;
        #[cfg(feature = "experimental-output-bindings")]
        let binding_generation = self
            .stream_generation(transport, output)
            .ok_or(ShellTransportError::WrongCandidate)?;
        let generation = bundle.candidate_generation;
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let sheet = if let Some(owner) = &self.sheet {
            let Some(lease) = owner.candidate(&bundle) else {
                transport.content_renderer_failed_at(bundle.grant, output, generation, now)?;
                return Ok(());
            };
            Some(lease)
        } else {
            None
        };
        let allocations = transport.content_allocation_snapshots();
        let descriptor = outputs
            .iter()
            .find(|descriptor| descriptor.id.raw() == output.id)
            .copied()
            .ok_or("content candidate targets a removed output")?;
        self.stage = ContentServiceStage::Projection;
        let frame = project_render_bundle(&bundle, descriptor, output, &allocations)?;
        let bands = candidate_bands(&bundle, &allocations, output_bounds, root)?;
        self.stage = ContentServiceStage::Runtime;
        // G3-5c: a lent row joins the bundle first. `None` is a committed
        // combined accept, which installs nothing more; a finished candidate
        // took its terminal and gets no Prepared.
        #[cfg(all(
            feature = "experimental-combined-frame-job",
            feature = "experimental-native-frame-transaction",
            feature = "native-session"
        ))]
        let frame = match native.combined.as_mut() {
            None => {
                crate::combined_witness!(
                    crate::shell_component_connections::combined_row::witness::ordinary_entry(None);
                );
                Some(frame)
            }
            Some(consume) => match self.consume_combined(
                transport,
                runtime,
                scene,
                native.native.as_deref_mut(),
                consume,
                &bundle,
                frame,
                layer,
                now,
            )? {
                combined_arm::CombinedEntry::Ordinary(frame, _witness) => {
                    crate::combined_witness!(
                        crate::shell_component_connections::combined_row::witness::ordinary_entry(
                            Some(*_witness),
                        );
                    );
                    Some(frame)
                }
                combined_arm::CombinedEntry::Accepted => None,
                combined_arm::CombinedEntry::Finished => return Ok(()),
            },
        };
        #[cfg(not(all(
            feature = "experimental-combined-frame-job",
            feature = "experimental-native-frame-transaction",
            feature = "native-session"
        )))]
        let frame = Some(frame);
        if let Some(frame) = frame {
            match native.native.as_deref_mut() {
                Some(native) => native.install_shell_content(runtime, frame, layer, scene)?,
                None => runtime.set_shell_component_content(frame, layer, scene, None)?,
            };
        }
        let grant = transport.content_grant().ok_or("content grant vanished")?;
        self.stage = ContentServiceStage::Prepared;
        transport.content_prepared(grant, output, generation, 1, 1, now)?;
        crate::output::content_frame::emit(|| ContentFrame {
            output: output.id,
            generation,
            usage: transport.content_usage().unwrap_or_default(),
            phase: Phase::Prepared,
        });
        let candidate_allocations = bundle
            .surfaces
            .iter()
            .map(|surface| surface.allocation)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.pending.push(PendingPresentation {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet,
            catalog: bundle.persistent_catalog,
            grant,
            output,
            #[cfg(feature = "experimental-output-bindings")]
            binding_generation,
            candidate_generation: generation,
            bands,
            allocations: candidate_allocations,
        });
        Ok(())
    }
}
