use sophia_protocol::{
    BufferHandle, DmaBufDescriptor, FenceHandle, LayerSnapshot, Size, SurfaceId,
    SurfaceTransaction, SurfaceTransactionKey, TransactionId,
};
use std::os::fd::OwnedFd;
use std::sync::Arc;
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]

pub struct LiveProductionNativeFrameId(u64);

impl LiveProductionNativeFrameId {
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug)]
pub struct LiveProductionDmaBufRegistration {
    pub descriptor: DmaBufDescriptor,
    pub plane_fds: Vec<Arc<OwnedFd>>,
}

#[derive(Clone, Debug)]
pub struct LiveProductionFenceRegistration {
    pub handle: FenceHandle,
    pub initially_triggered: bool,
    pub fd: Arc<OwnedFd>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveProductionPresentDisposition {
    Immediate,
    StageLayout { epoch: TransactionId },
    RejectSuperseded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveProductionPresentSubmission {
    pub transaction: TransactionId,
    pub surface: SurfaceId,
    pub buffer: BufferHandle,
    pub x_offset: i32,
    pub y_offset: i32,
    pub acquire_fence: Option<FenceHandle>,
    pub idle_fence: Option<FenceHandle>,
    pub layout_disposition: LiveProductionPresentDisposition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveProductionSoftwarePresentSubmission {
    /// Admission withdrew this group before intake. Settle its fences and
    /// feedback without installing its CPU pixels or claiming a frame.
    pub superseded: bool,
    /// Set for a native window's image. It ends in a window image outcome and
    /// has no X Present feedback.
    pub window_image: Option<sophia_runtime::WindowImageId>,
    pub candidate: SurfaceTransactionKey,
    pub source_size: Size,
    pub transaction: TransactionId,
    pub surface: SurfaceId,
    pub acquire_fence: Option<FenceHandle>,
    pub idle_fence: Option<FenceHandle>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveProductionCpuUpdateIdentity {
    pub transaction: TransactionId,
    pub surface: SurfaceId,
    pub handle: u64,
    pub generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveProductionCpuBufferUpdate {
    pub identity: LiveProductionCpuUpdateIdentity,
    pub update: crate::LiveCpuBufferUpdate,
}

impl LiveProductionCpuBufferUpdate {
    pub fn new(
        transaction: TransactionId,
        surface: SurfaceId,
        update: crate::LiveCpuBufferUpdate,
    ) -> Self {
        let identity = LiveProductionCpuUpdateIdentity {
            transaction,
            surface,
            handle: update.handle(),
            generation: update.generation(),
        };
        Self { identity, update }
    }

    pub const fn handle(&self) -> u64 {
        self.identity.handle
    }

    pub const fn generation(&self) -> u64 {
        self.identity.generation
    }
}

/// Exact native frame queued for the newest accepted CPU update.
///
/// The frame identity is the retirement owner. A logical checksum alone cannot
/// distinguish two queued frames that draw the same pixels or keep an older
/// queued frame alive when a newer authority update arrives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveProductionCpuTarget {
    pub frame: LiveProductionNativeFrameId,
    pub logical_checksum: u64,
}

impl LiveProductionCpuTarget {
    pub const fn new(frame: LiveProductionNativeFrameId, logical_checksum: u64) -> Self {
        Self {
            frame,
            logical_checksum,
        }
    }
}

/// Bounded progress facts from the exact groups admitted by the content
/// stream in one production cycle.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LiveProductionCpuProgress {
    pub accepted_updates: usize,
    pub latest_update: Option<LiveProductionCpuUpdateIdentity>,
    pub removed_surfaces: Vec<SurfaceId>,
    /// Set only when the primary logical output actually queued a CPU or head
    /// composition frame with this exact native identity.
    pub primary_logical_target: Option<LiveProductionCpuTarget>,
}

impl LiveProductionCpuProgress {
    pub fn bind_primary_logical_target(&mut self, target: Option<LiveProductionCpuTarget>) {
        self.primary_logical_target = target;
    }
}

#[derive(Clone, Debug, Default)]
pub struct LiveProductionAuthorityBatch {
    /// Ordered atomic transaction groups carried by this bounded intake
    /// envelope. Resource registrations remain envelope-scoped because DRI3
    /// imports can precede the Present request that consumes them.
    pub groups: Vec<LiveProductionAuthorityGroup>,
    pub dma_buf_registrations: Vec<LiveProductionDmaBufRegistration>,
    pub fence_registrations: Vec<LiveProductionFenceRegistration>,
    pub released_dma_bufs: Vec<BufferHandle>,
    pub released_fences: Vec<FenceHandle>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveProductionAuthorityGroup {
    pub transaction: TransactionId,
    pub transactions: Vec<SurfaceTransaction>,
    /// Pixel mutations are ordered with the transaction that publishes them.
    pub cpu_buffer_updates: Vec<LiveProductionCpuBufferUpdate>,
    pub removed_surfaces: Vec<SurfaceId>,
    pub present_submissions: Vec<LiveProductionPresentSubmission>,
    pub software_present_submissions: Vec<LiveProductionSoftwarePresentSubmission>,
}

impl LiveProductionAuthorityGroup {
    pub(crate) fn superseded_software_present(&self) -> bool {
        self.software_present_submissions
            .first()
            .is_some_and(|s| s.superseded)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.transaction.is_valid() {
            return Err("production authority group has an invalid transaction");
        }
        if self
            .transactions
            .iter()
            .any(|transaction| transaction.transaction != self.transaction)
        {
            return Err("production authority group contains a mismatched surface transaction");
        }
        if self
            .present_submissions
            .iter()
            .any(|submission| submission.transaction != self.transaction)
        {
            return Err("production authority group contains a mismatched Present submission");
        }
        if self.software_present_submissions.iter().any(|submission| {
            submission.transaction != self.transaction
                || submission.superseded != self.superseded_software_present()
                || submission.candidate.transaction != submission.transaction
                || submission.candidate.surface != submission.surface
                || submission.source_size.width <= 0
                || submission.source_size.height <= 0
        }) {
            return Err(
                "production authority group contains a mismatched software Present submission",
            );
        }
        if !self.present_submissions.is_empty() && !self.software_present_submissions.is_empty() {
            return Err("production authority group mixes DMA-BUF and software Presents");
        }
        for update in &self.cpu_buffer_updates {
            if update.identity.transaction != self.transaction
                || update.handle() != update.update.handle()
                || update.generation() != update.update.generation()
            {
                return Err("production CPU update has a mismatched owner identity");
            }
            let matches = self
                .transactions
                .iter()
                .filter(|transaction| {
                    transaction.transaction == update.identity.transaction
                        && transaction.surface == update.identity.surface
                        && transaction.content.variants().iter().any(|variant| {
                            matches!(
                                variant.source,
                                sophia_protocol::BufferSource::CpuBuffer { handle }
                                    if handle == update.handle()
                            )
                        })
                })
                .count();
            if matches != 1 {
                return Err("production CPU update has no exact surface transaction");
            }
        }
        let present_keys = self
            .present_submissions
            .iter()
            .map(|submission| sophia_protocol::DmaBufPresentKey {
                transaction: submission.transaction,
                surface: submission.surface,
                buffer: submission.buffer,
            })
            .collect::<Vec<_>>();
        if !sophia_protocol::dma_buf_present_pairs_are_exact(&self.transactions, &present_keys) {
            return Err("production DMA-BUF transactions and Presents are not exact pairs");
        }
        for (index, submission) in self.software_present_submissions.iter().enumerate() {
            if self.software_present_submissions[..index]
                .iter()
                .any(|prior| prior.surface == submission.surface)
            {
                return Err("production authority group contains a duplicate software Present");
            }
            let matches = self
                .transactions
                .iter()
                .filter(|transaction| {
                    transaction.transaction == submission.transaction
                        && transaction.surface == submission.surface
                        && transaction.key() == submission.candidate
                        && matches!(
                            transaction.target_buffer(),
                            sophia_protocol::BufferSource::CpuBuffer { .. }
                        )
                })
                .count();
            if matches != 1 {
                return Err(
                    "production CPU transactions and software Presents are not exact pairs",
                );
            }
        }
        Ok(())
    }
}

impl LiveProductionAuthorityBatch {
    pub fn validate(&self) -> Result<(), &'static str> {
        for group in &self.groups {
            group.validate()?;
        }
        Ok(())
    }

    pub fn transaction_count(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.transactions.len())
            .sum()
    }

    /// Whether this batch needs the DMA-BUF Present composition path.
    ///
    /// Software Present remains a presentation semantically, but its
    /// materialized CPU snapshot must enter the CPU production cycle.
    pub fn has_dma_buf_present_submissions(&self) -> bool {
        self.groups
            .iter()
            .any(|group| !group.present_submissions.is_empty())
    }
}

#[derive(Clone, Debug)]
pub struct LiveProductionPreparedAuthorityBatch {
    pub authority_commits: Vec<sophia_protocol::TransactionCommit>,
    pub layer_templates: Vec<LayerSnapshot>,
}

#[derive(Clone, Debug)]
pub struct LiveProductionCpuSubmission {
    pub tick: crate::LiveBackendRuntimeTickReport,
    pub composition: crate::LiveCpuCompositionReport,
    pub composed: bool,
    pub compose_elapsed: std::time::Duration,
    /// Exact primary native target when this submission queued one.
    pub primary_logical_target: Option<LiveProductionCpuTarget>,
}
