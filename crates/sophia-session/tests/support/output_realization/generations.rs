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
use sophia_engine::{HeadlessOutput, RenderHeadAllocator, SessionLockEpoch};
use sophia_protocol::{
    OutputHeadTargetProposal, OutputId, OutputLogicalGroupProposal, OutputTopologyCandidate,
    OutputTopologyIntent, OutputTransform, OutputV1Proposal, OutputVrrPolicy, Size, TransactionId,
};

#[derive(Clone, Copy)]
struct Screen {
    output: u64,
    width: i32,
    height: i32,
    connector: u32,
    gpu: &'static str,
}

type Allocation = (u64, u64);

const LEFT: Screen = Screen {
    output: 1,
    width: 1920,
    height: 1080,
    connector: 41,
    gpu: "pci-0000:03:00.0",
};
const RIGHT: Screen = Screen {
    output: 2,
    width: 1280,
    height: 720,
    connector: 42,
    ..LEFT
};

fn outputs(screens: &[Screen]) -> Vec<HeadlessOutput> {
    screens
        .iter()
        .map(|screen| HeadlessOutput {
            id: OutputId::from_raw(screen.output),
            size: Size {
                width: screen.width,
                height: screen.height,
            },
            scale: 1,
        })
        .collect()
}

fn capabilities(screens: &[Screen]) -> Vec<LibdrmNativeOutputCapability> {
    // Each replacement owner mints heads in selection order, independently
    // of the logical output numbers retained across owners.
    let mut heads = RenderHeadAllocator::new();
    screens
        .iter()
        .map(|screen| {
            let mode =
                LibdrmNativeOutputTiming::new(screen.width as u32, screen.height as u32, 60_000);
            LibdrmNativeOutputCapability::new(
                OutputId::from_raw(screen.output),
                screen.connector,
                format!("DP-{}", screen.connector),
                [mode],
                Some(mode),
                mode,
                LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
            )
            .unwrap()
            .with_gpu_identity(Some(screen.gpu))
            .unwrap()
            .bind_head(heads.mint())
            .unwrap()
        })
        .collect()
}

struct Screens {
    authority: LiveOutputAuthorityOwner,
    topology: LiveOutputTopologyOwner,
    published_caps: Vec<LibdrmNativeOutputCapability>,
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
        let heads = capabilities
            .iter()
            .map(|cap| cap.head().unwrap())
            .collect::<Vec<_>>();
        let ids = screens
            .iter()
            .map(|screen| OutputId::from_raw(screen.output))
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
            published_caps: capabilities,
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
        let connectors_changed = self
            .published_caps
            .iter()
            .map(|cap| cap.connector_key())
            .ne(publication
                .capabilities
                .iter()
                .map(|cap| cap.connector_key()));
        let rebuild = self
            .topology
            .observe_publication_rebuild(
                outputs(screens),
                screens
                    .iter()
                    .map(|screen| (OutputId::from_raw(screen.output), 1))
                    .collect(),
                connectors_changed,
                &mut publication,
                Some((self.authority.published(), &self.published_caps)),
            )
            .unwrap();
        assert_eq!(rebuild, LiveOutputTopologyRebuild::TopologyChanged);
        self.authority
            .replace_published_snapshot(publication.snapshot)
            .unwrap();
        self.topology.mark_published(0, false).unwrap();
        assert!(self.topology.observe_presentation(1));
        self.published_caps = publication.capabilities;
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
            .find(|allocation| allocation.output_id == screen.output)
            .map(|allocation| (allocation.allocation_id, allocation.allocation_generation))
    }

    fn origin(&self, screen: Screen) -> i32 {
        self.authority
            .published()
            .groups
            .iter()
            .find(|group| group.output.raw() == screen.output)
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
    let old = screens.published_caps[1].clone();
    screens.hotplug(&[RIGHT]);
    let survivor = &screens.published_caps[0];
    assert_eq!(old.output(), survivor.output());
    assert_eq!(old.connector_key(), survivor.connector_key());
    assert_eq!(old.head().unwrap().raw(), 2);
    assert_eq!(survivor.head().unwrap().raw(), 1);
    assert_ne!(screens.origin(RIGHT), origin, "the survivor moved");
    assert_eq!(screens.allocation(RIGHT), Some(held));
}

#[test]
fn a_resized_output_never_gets_an_earlier_allocation_back() {
    let mut screens = Screens::started(&[LEFT, RIGHT]);
    let mut held = vec![screens.allocation(RIGHT).unwrap()];
    let resized = Screen {
        width: 1600,
        height: 900,
        ..RIGHT
    };
    for size in [resized, RIGHT, resized] {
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

fn check_substitution(replacement: Screen) {
    let mut screens = Screens::started(&[LEFT]);
    let old = screens.published_caps[0].clone();
    let held = screens.allocation(LEFT).unwrap();
    screens.hotplug(&[replacement]);
    let new = &screens.published_caps[0];
    assert_eq!(old.output(), new.output());
    assert_eq!(old.head(), new.head());
    assert_eq!(old.selected_mode(), new.selected_mode());
    assert_ne!(old.connector_key(), new.connector_key());
    let returned = screens.allocation(replacement).unwrap();
    assert_eq!(held.0, returned.0);
    assert_ne!(held.1, returned.1);
}

#[test]
fn a_different_connector_cannot_inherit_an_equal_sized_allocation() {
    check_substitution(Screen {
        connector: 42,
        ..LEFT
    });
}

#[test]
fn the_same_connector_name_and_number_on_another_card_cannot_inherit_the_allocation() {
    check_substitution(Screen {
        gpu: "pci-0000:16:00.0",
        ..LEFT
    });
}
