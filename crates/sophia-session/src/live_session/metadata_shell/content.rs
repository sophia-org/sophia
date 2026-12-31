use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::output::content_frame::{ContentFrame, Phase};
use sophia_backend_live::LiveShellContentFrame;
use sophia_engine::{CompositorContentImage, CompositorNodeId, HeadlessOutput};
use sophia_protocol::{ContentOutputId, OutputId, Rect, Size};
use sophia_runtime::{ContentAllocationSnapshot, ContentRenderBundle};
use sophia_runtime::{ShellTransportConnection, ShellTransportError};

#[path = "content/actions.rs"]
pub(in crate::live_session) mod actions;
use actions::ContentActionLedger;
pub use actions::NativeLauncherActionService;

#[path = "content/native_service.rs"]
mod native_service;
mod placement;
mod projection;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod sheet;
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session"
))]
pub(crate) use projection::project_frame_commit;
use projection::project_render_bundle;
#[path = "content/submission.rs"]
mod submission;
// G3-5c: the combined arm of `submit_bundle`.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session"
))]
#[path = "content/combined_arm.rs"]
mod combined_arm;
pub use native_service::NativeLauncherContentService;
use placement::{panel_pixel_thickness, panel_rect, popout_rect, quantize};

const DRM_FORMAT_ARGB8888: u32 = u32::from_le_bytes(*b"AR24");

#[cfg(test)]
#[path = "../../../tests/support/component_reconnect/content.rs"]
pub(in crate::live_session) mod reconnect_fixture;

/// The native a content service drives, and under CS the combined row a
/// submission joins (G3-5c C2). The bar branch lends a row when native
/// scanout is present (gate 4 C3); every other caller passes `ordinary`.
pub(crate) struct ContentNative<'a, N: sophia_backend_live::ShellContentNative> {
    pub(crate) native: Option<&'a mut N>,
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) combined:
        Option<crate::shell_component_connections::combined_row::CombinedConsume<'a>>,
}

impl<'a, N: sophia_backend_live::ShellContentNative> ContentNative<'a, N> {
    pub(crate) fn ordinary(native: Option<&'a mut N>) -> Self {
        Self {
            native,
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session"
            ))]
            combined: None,
        }
    }
}

#[derive(Clone, Copy)]
enum ContentServiceStage {
    Idle,
    Resources,
    Outputs,
    Allocations,
    Demands,
    Candidates,
    Submission,
    Projection,
    Runtime,
    Prepared,
    Presentation,
}

impl ContentServiceStage {
    const fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Resources => "resources",
            Self::Outputs => "outputs",
            Self::Allocations => "allocations",
            Self::Demands => "demands",
            Self::Candidates => "candidates",
            Self::Submission => "submission",
            Self::Projection => "projection",
            Self::Runtime => "runtime",
            Self::Prepared => "prepared",
            Self::Presentation => "presentation",
        }
    }
}

#[derive(Clone)]
struct WorkAreaClaim {
    reservation: sophia_protocol::ShellV1WorkAreaReservation,
    band: Option<sophia_protocol::OutputReservation>,
}

#[derive(Clone)]
struct PendingPresentation {
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet: Option<sophia_runtime::ContentResourceLease>,
    catalog: Option<sophia_runtime::PersistentCatalogCandidateBinding>,
    grant: sophia_protocol::ContentGrant,
    output: ContentOutputId,
    candidate_generation: u64,
    bands: Vec<WorkAreaClaim>,
    allocations: Vec<sophia_protocol::ContentAllocationId>,
}

#[derive(Clone, Debug, Default)]
struct PresentedOutputContent {
    catalog: Option<sophia_runtime::PersistentCatalogCandidateBinding>,
    grant: sophia_protocol::ContentGrant,
    candidate_generation: u64,
    presentation_epoch: u64,
    allocations: Vec<(sophia_protocol::ContentAllocationId, u64)>,
}

pub(super) struct LiveContentSession {
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet: Option<Box<sheet::Sheet>>,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet_retirement: Option<Box<sheet::Retirement>>,
    requested: bool,
    input_requested: bool,
    launcher_open: bool,
    panel_limit: Option<u16>,
    pub(super) component_reservation: Option<sophia_config::ShellComponentReservation>,
    facts_generation: u64,
    published_facts: Vec<sophia_protocol::ContentOutputFactsEntry>,
    next_allocation_id: u64,
    next_permit_id: u64,
    pending: Vec<PendingPresentation>,
    presented: BTreeMap<ContentOutputId, PresentedOutputContent>,
    // Displayed geometry survives reconnect. Attachment generations are grant-local.
    work_area: BTreeMap<OutputId, Vec<WorkAreaClaim>>,
    actions: ContentActionLedger,
    stage: ContentServiceStage,
}

fn persistent_layer(
    transport: &ShellTransportConnection<'_>,
) -> sophia_backend_live::LiveShellContentLayer {
    use sophia_backend_live::LiveShellContentLayer;
    if transport.is_edge_provider() {
        LiveShellContentLayer::Edge
    } else if transport.supports_persistent_catalog() {
        LiveShellContentLayer::Dock
    } else {
        LiveShellContentLayer::Shell
    }
}

impl LiveContentSession {
    pub(super) fn new(requested: bool, input_requested: bool, panel_limit: Option<u16>) -> Self {
        Self {
            requested,
            input_requested,
            launcher_open: false,
            panel_limit,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet: None,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet_retirement: None,
            component_reservation: None,
            facts_generation: 0,
            published_facts: Vec::new(),
            next_allocation_id: 1,
            next_permit_id: 1,
            pending: Vec::new(),
            presented: BTreeMap::new(),
            work_area: BTreeMap::new(),
            actions: ContentActionLedger::default(),
            stage: ContentServiceStage::Idle,
        }
    }

    pub(super) fn admission_policy(&self) -> sophia_runtime::ShellContentAdmissionPolicy {
        match self.requested {
            false => sophia_runtime::ShellContentAdmissionPolicy::Denied,
            true => sophia_runtime::ShellContentAdmissionPolicy::Granted {
                discrete_input: self.input_requested,
            },
        }
    }

    pub(super) fn reset_connection(&mut self) {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        self.archive_sheet();
        self.facts_generation = 0;
        self.published_facts.clear();
        self.pending.clear();
        self.actions.reset();
    }

    fn now_msec(&self) -> u64 {
        crate::shell_component_connections::content_now_msec()
    }

    #[cfg(feature = "experimental-panel-transfer")]
    pub(super) fn shown_pictures(
        &self,
        grant: sophia_protocol::ContentGrant,
    ) -> impl Iterator<Item = (ContentOutputId, u64, u64)> + '_ {
        self.presented.iter().filter_map(move |(&output, picture)| {
            (picture.grant == grant && !picture.allocations.is_empty()).then_some((
                output,
                picture.candidate_generation,
                picture.presentation_epoch,
            ))
        })
    }

    pub(super) fn has_presented_content(&self) -> bool {
        !self.presented.is_empty()
    }

    pub(super) fn inherit_work_area(&mut self, previous: &mut Self) {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            previous.archive_sheet();
            if self.sheet_retirement.is_none() {
                self.sheet_retirement = previous.sheet_retirement.take();
            }
        }
        self.work_area = std::mem::take(&mut previous.work_area);
    }

    /// Give up what a predecessor reserved on outputs this panel never serves.
    pub(super) fn keep_work_area_on(&mut self, output: OutputId) {
        self.work_area.retain(|&claimed, _| claimed == output);
    }

    pub(super) fn reproject_work_area(&mut self, bounds: &[(OutputId, Rect)], root: Rect) {
        self.work_area.retain(|output, claims| {
            let Some((_, rect)) = bounds.iter().find(|(id, _)| id == output) else {
                return false;
            };
            for claim in claims {
                claim.band = sophia_engine::shell_reservation_band(claim.reservation, root, *rect);
            }
            true
        });
    }

    pub(super) fn work_area_bands(&self) -> Vec<sophia_engine::ShellReservationBand> {
        let mut bands = Vec::new();
        self.append_work_area_bands(&mut bands);
        bands
    }

    pub(super) fn append_work_area_bands(
        &self,
        bands: &mut Vec<sophia_engine::ShellReservationBand>,
    ) {
        for (&output, claims) in &self.work_area {
            bands.extend(claims.iter().filter_map(|claim| {
                Some(sophia_engine::ShellReservationBand {
                    output,
                    band: claim.band?,
                })
            }));
        }
    }

    pub(super) const fn owns_work_area(&self) -> bool {
        self.requested
    }

    pub(super) const fn service_stage(&self) -> &'static str {
        self.stage.name()
    }

    pub(super) fn record_stale_candidate(
        &self,
        key: crate::shell_component_connections::ComponentConnectionKey,
        source: &'static str,
    ) {
        let grant = key.grant;
        crate::session_eprintln!(
            "sophia_shell_component schema=1 status=candidate_stale slot={} connection_epoch={} content_grant_epoch={} source={source} stage={}",
            key.slot,
            grant.connection_epoch,
            grant.content_grant_epoch,
            self.service_stage(),
        );
        // Use the failed grant's published attachments, even if topology has moved on.
        for facts in &self.published_facts {
            let output = facts.output;
            let pending = self
                .pending
                .iter()
                .find(|p| p.grant == grant && p.output == output)
                .map_or(0, |p| p.candidate_generation);
            let presented = self
                .presented
                .get(&output)
                .filter(|p| p.grant == grant)
                .map_or(0, |p| p.candidate_generation);
            crate::session_eprintln!(
                "sophia_shell_component schema=1 status=panel_feedback slot={} connection_epoch={} content_grant_epoch={} output={} output_generation={} pending_generation={pending} presented_generation={presented}",
                key.slot,
                grant.connection_epoch,
                grant.content_grant_epoch,
                output.id,
                output.generation,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn service(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut sophia_backend_live::LiveProductionVisualRuntime,
        scene: &sophia_backend_live::LiveProductionCpuScene,
        native_scanout: Option<&mut sophia_backend_live::LiveProductionNativeScanout>,
        outputs: &[HeadlessOutput],
        output_bounds: &[(OutputId, Rect)],
        root: Rect,
        transaction: &mut dyn FnMut() -> Result<
            sophia_protocol::TransactionId,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.service_on(
            transport,
            runtime,
            scene,
            ContentNative::ordinary(native_scanout),
            outputs,
            output_bounds,
            root,
            transaction,
        )
    }

    /// `service`'s body over any `ShellContentNative` (G3-5c C2).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn service_on<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut sophia_backend_live::LiveProductionVisualRuntime,
        scene: &sophia_backend_live::LiveProductionCpuScene,
        native: ContentNative<'_, N>,
        outputs: &[HeadlessOutput],
        output_bounds: &[(OutputId, Rect)],
        root: Rect,
        transaction: &mut dyn FnMut() -> Result<
            sophia_protocol::TransactionId,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.service_with_catalog(
            transport,
            runtime,
            scene,
            native,
            outputs,
            output_bounds,
            root,
            transaction,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn service_with_catalog<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut sophia_backend_live::LiveProductionVisualRuntime,
        scene: &sophia_backend_live::LiveProductionCpuScene,
        native: ContentNative<'_, N>,
        outputs: &[HeadlessOutput],
        output_bounds: &[(OutputId, Rect)],
        root: Rect,
        transaction: &mut dyn FnMut() -> Result<
            sophia_protocol::TransactionId,
            Box<dyn std::error::Error>,
        >,
        catalog: Option<&sophia_protocol::ShellApplicationCatalog>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if catalog.is_some() != transport.supports_persistent_catalog() {
            return Err(ShellTransportError::MissingCapability.into());
        }
        if transport.content_grant().is_none() {
            return Ok(());
        }
        let mut native = native;
        while self.observe_presentation(transport, runtime)? {}
        let now = self.now_msec();
        let presented_allocations = self
            .presented
            .values()
            .flat_map(|presented| presented.allocations.iter().copied())
            .collect::<Vec<_>>();
        self.stage = ContentServiceStage::Resources;
        transport.service_content_resources(now)?;
        self.stage = ContentServiceStage::Outputs;
        self.publish_outputs(transport, outputs, transaction)?;
        self.stage = ContentServiceStage::Allocations;
        transport.service_content_allocation_requests(&presented_allocations, now)?;
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let handled = if self.sheet.is_some() {
            self.service_sheet(transport, runtime, outputs)?;
            true
        } else {
            false
        };
        #[cfg(not(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        )))]
        let handled = false;
        let popouts_closed = self.launcher_open || runtime.session_lock().is_some();
        while !handled && let Some((_, request)) = transport.next_content_allocation_request() {
            if request.operation == 3 {
                transport.release_content_allocation(request.allocation_request_id)?;
                continue;
            }
            if request.role == 2 && popouts_closed
                || self.actions.dismissal_expired(request.prior, now)
            {
                transport.reject_content_allocation(
                    request.allocation_request_id,
                    sophia_runtime::ContentAllocationError::AllocationLost,
                )?;
                continue;
            }
            let active_allocations = transport.content_allocation_snapshots();
            match self.resolve_allocation(&request, outputs, &active_allocations) {
                Ok(snapshot) => transport.grant_content_allocation(
                    request.allocation_request_id,
                    snapshot,
                    &presented_allocations,
                )?,
                Err(error) => {
                    transport.reject_content_allocation(request.allocation_request_id, error)?
                }
            }
        }
        // Unlock restores the retained scene, so no popout may stay in it. An
        // open launcher ends one too, and it does not return afterwards.
        if popouts_closed && let Some(grant) = transport.content_grant() {
            self.actions
                .dismiss_covered(grant, &transport.content_allocation_snapshots(), now);
        }
        self.service_dismissals(
            transport,
            runtime,
            scene,
            native.native.as_deref_mut(),
            now,
            transaction,
        )?;
        let allocations = transport.content_allocation_snapshots();
        let content_outputs = self
            .published_facts
            .iter()
            .map(|facts| facts.output)
            .collect::<Vec<_>>();
        self.stage = ContentServiceStage::Demands;
        transport.service_content_demands(&content_outputs, &allocations)?;
        while let Some((demand_transaction, demand)) = transport.next_content_demand() {
            let permit = self.next_permit_id;
            self.next_permit_id = permit
                .checked_add(1)
                .ok_or("shell content permit identity exhausted")?;
            // Output publication and allocation work can span a full permit
            // lifetime. Date each grant when we take that demand.
            transport.grant_content_demand(
                demand_transaction,
                demand.output,
                permit,
                self.now_msec(),
            )?;
        }
        let contexts = content_outputs
            .iter()
            .map(|output| sophia_runtime::ContentCandidateContext {
                output: *output,
                facts_generation: self.facts_generation,
                interaction_generation: 1,
                allocations: &allocations,
            })
            .collect::<Vec<_>>();
        self.stage = ContentServiceStage::Candidates;
        // Expire and submit against one snapshot, at least as recent as every grant.
        let now = self.now_msec();
        if let Some(catalog) = catalog {
            transport.service_catalog_candidates(&contexts, catalog, now)?;
        } else {
            transport.service_content_candidates(&contexts, now)?;
        }
        // Covered heads cannot present desktop content. Return the reserved
        // terminal before submission, even behind an earlier in-flight frame.
        if runtime.session_lock().is_some() {
            transport.cancel_pending_content(now)?;
            self.stage = ContentServiceStage::Idle;
            return Ok(());
        }
        while let Some((output, generation)) = transport.next_content_submission_for(|output| {
            !self.pending.iter().any(|pending| pending.output == output)
        }) {
            self.stage = ContentServiceStage::Submission;
            let bundle = if let Some(catalog) = catalog {
                let context = contexts
                    .iter()
                    .find(|context| context.output == output)
                    .copied()
                    .ok_or("catalog submission output disappeared")?;
                transport.begin_catalog_submission(generation, context, catalog, now)?
            } else {
                transport.begin_content_submission(output, generation, now)?
            };
            if let Some(reason) = self
                .actions
                .lost_surface(&bundle.surfaces, &allocations, now)
            {
                if reason == sophia_protocol::ContentReason::Cancelled {
                    transport.content_submission_cancelled_at(
                        bundle.grant,
                        output,
                        generation,
                        now,
                    )?;
                } else {
                    transport.content_renderer_failed_at(bundle.grant, output, generation, now)?;
                }
                continue;
            }
            self.submit_bundle(
                transport,
                runtime,
                scene,
                &mut native,
                outputs,
                output_bounds,
                root,
                bundle,
                persistent_layer(transport),
                now,
            )?;
        }
        self.stage = ContentServiceStage::Idle;
        Ok(())
    }

    pub(super) fn observe_presentation(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &sophia_backend_live::LiveProductionVisualRuntime,
    ) -> Result<bool, ShellTransportError> {
        // Cover revokes the sheet even when the native flip is still pending.
        // Settle its protocol obligation once. Physical readers keep their own fences.
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(owner) = &self.sheet
            && let Some(index) = self
                .pending
                .iter()
                .position(|p| runtime.session_lock().is_some() || !owner.current(p.sheet.as_ref()))
        {
            let pending = &self.pending[index];
            match transport.content_renderer_failed_at(
                pending.grant,
                pending.output,
                pending.candidate_generation,
                self.now_msec(),
            ) {
                Ok(()) => {
                    self.pending.remove(index);
                    return Ok(true);
                }
                Err(ShellTransportError::ContentQueueSaturated) => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        // The runtime dropped a candidate the lock cover overtook. It can never
        // present, and the client waits only so long for its outcome.
        if let Some(index) = self.pending.iter().position(|pending| {
            runtime.shell_candidate_covered(
                pending.output,
                pending.grant,
                pending.candidate_generation,
            )
        }) {
            let pending = &self.pending[index];
            return match transport.content_submission_cancelled_at(
                pending.grant,
                pending.output,
                pending.candidate_generation,
                self.now_msec(),
            ) {
                Ok(()) => {
                    self.pending.remove(index);
                    Ok(true)
                }
                Err(ShellTransportError::ContentQueueSaturated) => Ok(false),
                Err(error) => Err(error),
            };
        }
        let Some((index, epoch)) = self
            .pending
            .iter()
            .enumerate()
            .find_map(|(index, pending)| {
                runtime
                    .shell_content_presentation_epoch(
                        OutputId::from_raw(pending.output.id),
                        pending.grant,
                        pending.candidate_generation,
                    )
                    .map(|epoch| (index, epoch))
            })
        else {
            return Ok(false);
        };
        let pending = &self.pending[index];
        let publication = transport.content_presented_at(
            pending.grant,
            pending.output,
            pending.candidate_generation,
            epoch,
            1,
            1,
            self.now_msec(),
        );
        if publication == Err(ShellTransportError::ContentQueueSaturated) {
            return Ok(false);
        }
        if let Err(error) = publication {
            self.stage = ContentServiceStage::Presentation;
            return Err(error);
        }
        let pending = self.pending.remove(index);
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if runtime.session_lock().is_none() {
            self.sheet_presentation(&pending, epoch);
        }
        crate::output::content_frame::emit(|| ContentFrame {
            output: pending.output.id,
            generation: pending.candidate_generation,
            usage: transport.content_usage().unwrap_or_default(),
            phase: Phase::Presented {
                epoch,
                grant: pending.grant,
            },
        });
        let output = OutputId::from_raw(pending.output.id);
        if pending.bands.is_empty() {
            self.work_area.remove(&output);
        } else {
            self.work_area.insert(output, pending.bands);
        }
        self.presented.insert(
            pending.output,
            PresentedOutputContent {
                catalog: pending.catalog,
                grant: pending.grant,
                candidate_generation: pending.candidate_generation,
                presentation_epoch: epoch,
                allocations: pending
                    .allocations
                    .into_iter()
                    .map(|allocation| (allocation, epoch))
                    .collect(),
            },
        );
        Ok(true)
    }

    fn publish_outputs(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        outputs: &[HeadlessOutput],
        transaction: &mut dyn FnMut() -> Result<
            sophia_protocol::TransactionId,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let facts = outputs
            .iter()
            .copied()
            .map(|output| self.output_facts_entry(output))
            .collect::<Result<Vec<_>, _>>()?;
        if facts == self.published_facts {
            return Ok(());
        }
        let generation = self
            .facts_generation
            .checked_add(1)
            .ok_or("shell content facts generation exhausted")?;
        let grant = transport
            .content_grant()
            .ok_or(ShellTransportError::WrongContentGrant)?;
        // A peer can release the allocation while Session still owns its frame.
        for old in &self.published_facts {
            if !facts.contains(old)
                && (self.pending.iter().any(|p| p.output == old.output)
                    || self
                        .presented
                        .get(&old.output)
                        .is_some_and(|p| p.grant == grant))
            {
                return Err(ShellTransportError::ContentAllocation(
                    sophia_runtime::ContentAllocationError::AllocationLost,
                )
                .into());
            }
        }
        // Retire idle panels before changing their output facts. Unchanged
        // outputs can still have submissions awaiting presentation.
        for allocation in transport.content_allocation_snapshots() {
            if allocation.role != 1 {
                continue;
            }
            let reason = match facts.iter().find(|f| f.output == allocation.output) {
                Some(row) if self.published_facts.contains(row) => continue,
                Some(_) => sophia_protocol::ContentReason::AllocationLost,
                None => sophia_protocol::ContentReason::OutputLost,
            };
            transport.invalidate_content_allocation(
                transaction()?,
                allocation.allocation,
                reason,
            )?;
        }
        transport.publish_content_output_facts(transaction()?, generation, facts.clone())?;
        self.facts_generation = generation;
        crate::session_println!(
            "sophia_live_shell_content schema=1 status=outputs facts_generation={} outputs={} connection_epoch={} content_grant_epoch={}",
            self.facts_generation,
            facts.len(),
            grant.connection_epoch,
            grant.content_grant_epoch,
        );
        self.published_facts = facts;
        Ok(())
    }

    fn resolve_allocation(
        &mut self,
        request: &sophia_protocol::ContentAllocationRequest,
        outputs: &[HeadlessOutput],
        active: &[ContentAllocationSnapshot],
    ) -> Result<ContentAllocationSnapshot, sophia_runtime::ContentAllocationError> {
        let output = outputs
            .iter()
            .find(|output| output.id.raw() == request.output.id)
            .copied()
            .ok_or(sophia_runtime::ContentAllocationError::OutputLost)?;
        if !matches!(request.role, 1 | 2) {
            return Err(sophia_runtime::ContentAllocationError::Malformed);
        }
        let facts = self
            .output_facts_entry(output)
            .map_err(|_| sophia_runtime::ContentAllocationError::Malformed)?;
        let logical_output = Size {
            width: i32::try_from(facts.local_width)
                .map_err(|_| sophia_runtime::ContentAllocationError::Malformed)?,
            height: i32::try_from(facts.local_height)
                .map_err(|_| sophia_runtime::ContentAllocationError::Malformed)?,
        };
        let width = i32::try_from(request.desired_width)
            .map_err(|_| sophia_runtime::ContentAllocationError::Malformed)?;
        let height = i32::try_from(request.desired_height)
            .map_err(|_| sophia_runtime::ContentAllocationError::Malformed)?;
        let mut scale = (
            facts.scale_generation,
            facts.scale_numerator,
            facts.scale_denominator,
        );
        let (logical, pixel) = if request.role == 1 {
            let logical = panel_rect(request, logical_output, width, height)?;
            let pixel = quantize(logical, output.scale)
                .ok_or(sophia_runtime::ContentAllocationError::Malformed)?;
            (logical, pixel)
        } else {
            let parent = active
                .iter()
                .find(|allocation| allocation.allocation == request.parent)
                .filter(|allocation| allocation.output == request.output && allocation.role == 1)
                .ok_or(sophia_runtime::ContentAllocationError::AllocationLost)?;
            scale = (
                parent.scale_generation,
                parent.scale_numerator,
                parent.scale_denominator,
            );
            popout_rect(request, output, parent)?
        };
        let allowed_reservation_extent = if request.role == 1 {
            let limit = if let Some(policy) = self.component_reservation {
                if request.edge != policy.edge.wire() {
                    return Err(sophia_runtime::ContentAllocationError::Malformed);
                }
                u32::from(policy.max_thickness).checked_mul(output.scale)
            } else {
                self.panel_limit.map(u32::from)
            };
            let thickness = panel_pixel_thickness(pixel, request.edge);
            if limit.is_none_or(|limit| thickness > limit) {
                return Err(sophia_runtime::ContentAllocationError::Budget);
            }
            thickness.min(limit.unwrap_or(0))
        } else {
            0
        };
        let allocation = if request.operation == 1 {
            let id = self.next_allocation_id;
            self.next_allocation_id = id
                .checked_add(1)
                .ok_or(sophia_runtime::ContentAllocationError::Budget)?;
            sophia_protocol::ContentAllocationId { id, generation: 1 }
        } else {
            sophia_protocol::ContentAllocationId {
                id: request.prior.id,
                generation: request.prior.generation.saturating_add(1),
            }
        };
        Ok(ContentAllocationSnapshot {
            native_opening: None,
            output: request.output,
            allocation,
            scale_generation: scale.0,
            scale_numerator: scale.1,
            scale_denominator: scale.2,
            role: request.role,
            edge: request.edge,
            margins: request.margins,
            logical,
            pixel,
            parent: request.parent,
            anchor_parent_rect: request.anchor_parent_rect,
            allowed_reservation_extent,
        })
    }

    fn output_facts_entry(
        &self,
        output: HeadlessOutput,
    ) -> Result<sophia_protocol::ContentOutputFactsEntry, &'static str> {
        let scale = i32::try_from(output.scale).map_err(|_| "content output scale is too large")?;
        if scale == 0
            || output.size.width <= 0
            || output.size.height <= 0
            || output.size.width % scale != 0
            || output.size.height % scale != 0
        {
            return Err("content output has no exact integer logical extent");
        }
        let previous = self
            .published_facts
            .iter()
            .find(|entry| entry.output.id == output.id.raw());
        // Output and scale each keep the generation of the facts that introduced them.
        let scale_generation = match previous {
            Some(entry) if entry.scale_numerator == output.scale => entry.scale_generation,
            _ => self
                .facts_generation
                .checked_add(1)
                .ok_or("shell content facts generation exhausted")?,
        };
        Ok(sophia_protocol::ContentOutputFactsEntry {
            output: ContentOutputId {
                id: output.id.raw(),
                generation: previous.map_or(scale_generation, |entry| entry.output.generation),
            },
            local_width: u32::try_from(output.size.width / scale)
                .map_err(|_| "content output width is not representable")?,
            local_height: u32::try_from(output.size.height / scale)
                .map_err(|_| "content output height is not representable")?,
            scale_numerator: output.scale,
            scale_denominator: 1,
            scale_generation,
        })
    }
}

fn candidate_bands(
    bundle: &ContentRenderBundle,
    allocations: &[ContentAllocationSnapshot],
    output_bounds: &[(OutputId, Rect)],
    root: Rect,
) -> Result<Vec<WorkAreaClaim>, &'static str> {
    let mut bands = Vec::new();
    for surface in &bundle.surfaces {
        if surface.reservation_extent == 0 {
            continue;
        }
        let allocation = allocations
            .iter()
            .find(|allocation| allocation.allocation == surface.allocation)
            .ok_or("content reservation lost its allocation")?;
        let bounds = output_bounds
            .iter()
            .find_map(|(output, bounds)| {
                (*output == OutputId::from_raw(allocation.output.id)).then_some(*bounds)
            })
            .ok_or("content reservation lost its output")?;
        let edge = match surface.edge {
            1 => sophia_protocol::ShellV1ReservationEdge::Top,
            2 => sophia_protocol::ShellV1ReservationEdge::Right,
            3 => sophia_protocol::ShellV1ReservationEdge::Bottom,
            4 => sophia_protocol::ShellV1ReservationEdge::Left,
            _ => return Err("content reservation has an invalid edge"),
        };
        // The wire extent is physical. WM bounds are logical, so round outwards
        // using the allocation's acknowledged scale, even after a topology change.
        if allocation.scale_numerator == 0 || allocation.scale_denominator == 0 {
            return Err("content reservation has an invalid scale");
        }
        let logical = (u64::from(surface.reservation_extent)
            * u64::from(allocation.scale_denominator))
        .div_ceil(u64::from(allocation.scale_numerator));
        let thickness_px =
            u16::try_from(logical).map_err(|_| "content reservation exceeds protocol range")?;
        let reservation = sophia_protocol::ShellV1WorkAreaReservation { edge, thickness_px };
        let band = sophia_engine::shell_reservation_band(reservation, root, bounds)
            .ok_or("content reservation cannot fit its output")?;
        bands.push(WorkAreaClaim {
            reservation,
            band: Some(band),
        });
    }
    Ok(bands)
}

#[path = "../../../tests/support/metadata_shell_content.rs"]
mod tests;
