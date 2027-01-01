//! Which lock allocation an output holds across monitor changes (t297).
//!
//! A provider names its work by allocation id and generation, and Session
//! takes that work while its current lock object grants the pair. An output
//! that did not change keeps its pair. A removed or resized one never gets the
//! old pair back. The tests compare pairs and expect no particular number.
//!
//! The topology owner, projection, authority owner and lock object are the
//! real ones. The owner loop, KMS and the lock transport do not run here.
use super::binding;
use crate::live_output_authority::{LiveOutputAuthorityAdmission, LiveOutputAuthorityOwner};
use crate::live_session::output_realization::PendingOutputPublication;
use crate::live_session::{LiveOutputTopologyOwner, LiveOutputTopologyRebuild};
use crate::session_lock::SessionLockPhase;
use crate::session_lock_object::session_lock_object;
use sophia_backend_live::{
    LibdrmNativeOutputCapability, LibdrmNativeOutputTiming, LibdrmNativeVrrPropertyDiscoveryStatus,
    project_live_output_authority_snapshot,
};
use sophia_engine::{HeadlessOutput, RenderHeadId, SessionLockEpoch};
use sophia_protocol::{
    OutputHeadTargetProposal, OutputId, OutputLogicalGroupProposal, OutputTopologyCandidate,
    OutputTopologyIntent, OutputTransform, OutputV1Proposal, OutputVrrPolicy, Size, TransactionId,
};

type Screen = (u64, i32, i32);
type Allocation = (u64, u64);

const LEFT: Screen = (1, 1920, 1080);
const RIGHT: Screen = (2, 1280, 720);

fn outputs(screens: &[Screen]) -> Vec<HeadlessOutput> {
    screens
        .iter()
        .map(|&(id, width, height)| HeadlessOutput {
            id: OutputId::from_raw(id),
            size: Size { width, height },
            scale: 1,
        })
        .collect()
}

fn capabilities(screens: &[Screen]) -> Vec<LibdrmNativeOutputCapability> {
    screens
        .iter()
        .map(|&(id, width, height)| {
            let mode = LibdrmNativeOutputTiming::new(width as u32, height as u32, 60_000);
            LibdrmNativeOutputCapability::new(
                OutputId::from_raw(id),
                id as u32,
                format!("DP-{id}"),
                [mode],
                Some(mode),
                mode,
                LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
            )
            .unwrap()
            .bind_head(RenderHeadId::from_raw(id))
            .unwrap()
        })
        .collect()
}

struct Screens {
    authority: LiveOutputAuthorityOwner,
    topology: LiveOutputTopologyOwner,
    notice: u64,
}

impl Screens {
    /// A login: the first projection, then the start-up output transaction
    /// from admission to its first picture.
    fn started(screens: &[Screen]) -> Self {
        let capabilities = capabilities(screens);
        let snapshot =
            project_live_output_authority_snapshot(&capabilities, &outputs(screens), 1).unwrap();
        let proposal = OutputV1Proposal {
            connection_epoch: 1,
            candidate: OutputTopologyCandidate {
                base_topology_epoch: 1,
                intent: OutputTopologyIntent::Apply,
                primary_group_index: 0,
                heads: snapshot
                    .heads
                    .iter()
                    .map(|head| OutputHeadTargetProposal {
                        head: head.head,
                        head_generation: head.generation,
                        mode: head.current_mode.unwrap(),
                        transform: OutputTransform::Normal,
                        vrr: OutputVrrPolicy::Disabled,
                    })
                    .collect(),
                groups: snapshot
                    .groups
                    .iter()
                    .map(|group| OutputLogicalGroupProposal {
                        output: group.output,
                        logical: group.logical,
                        members: group.members.clone(),
                    })
                    .collect(),
            },
        };
        let mut authority = LiveOutputAuthorityOwner::new(1, snapshot).unwrap();
        assert_eq!(
            authority
                .admit(TransactionId::from_raw(1), &proposal, &capabilities)
                .unwrap(),
            LiveOutputAuthorityAdmission::Prepared
        );
        let heads = screens
            .iter()
            .map(|screen| RenderHeadId::from_raw(screen.0))
            .collect::<Vec<_>>();
        let ids = screens
            .iter()
            .map(|screen| OutputId::from_raw(screen.0))
            .collect::<Vec<_>>();
        authority.mark_prepared_batch(&heads).unwrap();
        authority.begin_apply().unwrap();
        authority.mark_applied_batch(&heads).unwrap();
        authority.mark_first_presented_batch(&ids).unwrap();
        assert!(
            authority
                .settle_terminal()
                .unwrap()
                .published_snapshot
                .is_some()
        );

        let mut topology = LiveOutputTopologyOwner::new_at_generation(
            outputs(screens),
            ids.into_iter().map(|id| (id, 1)).collect(),
            1,
        )
        .unwrap();
        topology.topology_epoch = authority.published().topology_epoch;
        Self {
            authority,
            topology,
            notice: 0,
        }
    }

    /// One monitor change, from its notice to the settled publication.
    fn hotplug(&mut self, screens: &[Screen]) {
        self.notice += 1;
        self.topology.begin_rescan(self.notice).unwrap();
        let capabilities = capabilities(screens);
        let mut publication = PendingOutputPublication {
            binding: binding(self.notice, self.notice, self.notice + 1),
            snapshot: project_live_output_authority_snapshot(
                &capabilities,
                &outputs(screens),
                self.topology.topology_epoch,
            )
            .unwrap(),
            capabilities,
            already_published: false,
        };
        let before = self.object().topology_generation;
        let rebuild = self
            .topology
            .observe_publication_rebuild(
                outputs(screens),
                screens
                    .iter()
                    .map(|screen| (OutputId::from_raw(screen.0), 1))
                    .collect(),
                false,
                &mut publication,
                Some(self.authority.published()),
            )
            .unwrap();
        assert_eq!(rebuild, LiveOutputTopologyRebuild::TopologyChanged);
        self.authority
            .replace_published_snapshot(publication.snapshot)
            .unwrap();
        self.topology.mark_published(0, false).unwrap();
        assert!(self.topology.observe_presentation(1));
        assert!(
            self.object().topology_generation > before,
            "each change publishes a new lock object"
        );
    }

    fn object(&self) -> sophia_protocol::lock_files::LockObject {
        session_lock_object(
            SessionLockPhase::Locked {
                epoch: SessionLockEpoch::from_raw(1).unwrap(),
                attempt: None,
            },
            Some(self.authority.published()),
        )
    }

    fn allocation(&self, screen: Screen) -> Option<Allocation> {
        self.object()
            .allocations
            .iter()
            .find(|allocation| allocation.output_id == screen.0)
            .map(|allocation| (allocation.allocation_id, allocation.allocation_generation))
    }

    fn origin(&self, screen: Screen) -> i32 {
        self.authority
            .published()
            .groups
            .iter()
            .find(|group| group.output.raw() == screen.0)
            .unwrap()
            .logical
            .x
    }
}

#[test]
fn an_unchanged_output_keeps_its_allocation_when_its_neighbour_leaves() {
    let mut screens = Screens::started(&[LEFT, RIGHT]);
    let held = screens.allocation(LEFT).unwrap();
    screens.hotplug(&[LEFT]);
    assert_eq!(screens.allocation(RIGHT), None);
    assert_eq!(screens.allocation(LEFT), Some(held));
}

#[test]
fn an_unchanged_output_keeps_its_allocation_when_a_neighbour_arrives() {
    let mut screens = Screens::started(&[LEFT]);
    let held = screens.allocation(LEFT).unwrap();
    screens.hotplug(&[LEFT, RIGHT]);
    assert!(screens.allocation(RIGHT).is_some());
    assert_eq!(screens.allocation(LEFT), Some(held));
}

#[test]
fn an_output_that_only_moves_on_the_desktop_keeps_its_allocation() {
    let mut screens = Screens::started(&[LEFT, RIGHT]);
    let held = screens.allocation(RIGHT).unwrap();
    let origin = screens.origin(RIGHT);
    screens.hotplug(&[RIGHT]);
    assert_ne!(screens.origin(RIGHT), origin, "the survivor moved");
    assert_eq!(screens.allocation(RIGHT), Some(held));
}

#[test]
fn a_resized_output_never_gets_an_earlier_allocation_back() {
    let mut screens = Screens::started(&[LEFT, RIGHT]);
    let mut held = vec![screens.allocation(RIGHT).unwrap()];
    for size in [(2, 1600, 900), RIGHT, (2, 1600, 900)] {
        screens.hotplug(&[LEFT, size]);
        let allocation = screens.allocation(size).unwrap();
        assert!(!held.contains(&allocation), "{allocation:?} after {held:?}");
        held.push(allocation);
    }
}

#[test]
fn a_returned_output_never_gets_an_earlier_allocation_back() {
    let mut screens = Screens::started(&[LEFT, RIGHT]);
    let mut held = vec![screens.allocation(RIGHT).unwrap()];
    for _ in 0..3 {
        screens.hotplug(&[LEFT]);
        assert_eq!(screens.allocation(RIGHT), None);
        screens.hotplug(&[LEFT, RIGHT]);
        let allocation = screens.allocation(RIGHT).unwrap();
        assert!(!held.contains(&allocation), "{allocation:?} after {held:?}");
        held.push(allocation);
    }
}
