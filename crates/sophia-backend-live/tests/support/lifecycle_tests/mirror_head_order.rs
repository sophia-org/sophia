//! A mirror whose primary is not the first head in the table (t395).
//!
//! A runtime topology change can make any member the primary and leaves the
//! head table in its old order. `head_targets` answers in table order and
//! `presented_head_frames` primary first, so proofs about every head must
//! not pair the two answers by position.
use super::*;

const SIZE: Size = Size {
    width: 800,
    height: 480,
};
const LARGER: Size = Size {
    width: 1600,
    height: 960,
};

/// How the second head differs: its target generation and native size.
const SECOND_HEADS: [(u64, Size); 3] = [(1, SIZE), (7, SIZE), (1, LARGER)];

struct Mirror {
    output: HeadlessOutput,
    runtime: LiveProductionVisualRuntime,
    scene: LiveProductionCpuScene,
    target: MirroredTarget,
}

impl Mirror {
    fn new(primary: usize, (generation, size): (u64, Size)) -> Self {
        let output = HeadlessOutput {
            id: OutputId::from_raw(1),
            size: SIZE,
            scale: 1,
        };
        let mut target = MirroredTarget::new(&[output]);
        let second = &mut target.heads[1];
        second.target.target_generation = generation;
        second.target.native_size = size;
        second.frames =
            OutputFramePresentationState::new(HeadlessOutput { size, ..output }).unwrap();

        // What installing a topology does for the primary: the lifecycle
        // names it, and the head table is not reordered.
        let heads = [primary, 1 - primary].map(|index| target.heads[index].target.head);
        let mut group = crate::LiveProductionMirrorGroupLifecycle::new(output.id, heads).unwrap();
        for head in heads {
            group.mark_initialized(head);
        }
        assert_eq!(group.primary_head(), heads[0]);
        target.groups.insert(output.id, group);
        Self {
            output,
            runtime: LiveProductionVisualRuntime::new(&[output], None).unwrap(),
            scene: LiveProductionCpuScene::new(SIZE),
            target,
        }
    }

    fn submit(&mut self) {
        self.target.install(self.output.id).unwrap();
        self.target.prepare(self.output.id);
    }

    fn flip(&mut self, head: usize) {
        self.target.flip(self.output.id, head);
        self.runtime.publish_presented_input_layers(&self.target);
    }

    /// The two orders this file is about, once both heads have retired.
    fn assert_orders(&self, primary: usize) {
        let targets = self.target.head_targets(self.output.id);
        let table = [0, 1].map(|index| self.target.heads[index].target);
        assert_eq!(targets, table, "targets follow the table");
        let frames = self.target.presented_head_frames(self.output.id);
        assert_eq!(
            frames[0].unwrap().output.size,
            table[primary].native_size,
            "frames start with the primary"
        );
    }
}

/// Every second head, either primary, either flip order.
fn each_mirror(mut check: impl FnMut(Mirror, usize, usize, &str)) {
    for second in SECOND_HEADS {
        for primary in [0, 1] {
            for first in [0, 1] {
                let why = format!("{second:?}, primary {primary}, head {first} flips first");
                check(Mirror::new(primary, second), primary, first, &why);
            }
        }
    }
}

#[test]
fn a_notice_is_proven_once_every_head_shows_it_whichever_is_primary() {
    each_mirror(|mut m, primary, first, why| {
        let notice = LiveSessionNotice::new(vec!["Control requested".into()]).unwrap();
        m.runtime
            .set_session_notice_on(Some(notice.clone()), &m.scene, &mut m.target)
            .unwrap();
        m.submit();
        m.flip(first);
        assert!(
            m.runtime.presented_session_notice_on(&m.target).is_none(),
            "a head has no frame: {why}"
        );
        m.flip(1 - first);
        m.assert_orders(primary);
        assert!(
            m.runtime
                .presented_session_notice_on(&m.target)
                .is_some_and(|shown| shown.confirms(&notice)),
            "{why}"
        );
        m.target.teardown();
    });
}

#[test]
fn a_tab_bar_is_clickable_once_every_head_shows_it_whichever_is_primary() {
    each_mirror(|mut m, primary, first, why| {
        let bars = tab_bars(&mut m.runtime, m.output.id);
        m.runtime
            .queue_retained_projection(&m.scene, &mut m.target)
            .unwrap();
        m.submit();
        m.flip(first);
        assert!(!m.runtime.tab_bars_presented(&bars), "{why}");
        assert!(
            m.runtime.input_projections[0].descriptor_targets.is_empty(),
            "a head has no frame: {why}"
        );
        m.flip(1 - first);
        m.assert_orders(primary);
        assert!(m.runtime.tab_bars_presented(&bars), "{why}");
        assert_eq!(
            m.runtime.input_projections[0].descriptor_targets, bars[0].targets,
            "{why}"
        );
        m.target.teardown();
    });
}

fn tab_bars(
    runtime: &mut LiveProductionVisualRuntime,
    output: OutputId,
) -> Vec<sophia_engine::TabBarProjection> {
    use sophia_protocol::{
        PolicyTabGroup, ShellTabGroup, ShellV1Descriptor, ToplevelActionCapabilityRef,
    };
    let member = SurfaceId::new(1, 1);
    let group = PolicyTabGroup {
        output,
        group: 1,
        geometry: Rect {
            height: 24,
            ..runtime.outputs.logical_viewport(output).unwrap()
        },
        focused: true,
        selected: Some(member),
        members: vec![member],
    };
    let entries = ShellTabGroup {
        slot: 1,
        output,
        focused: true,
        selected_slot: Some(1),
        entries: vec![ShellV1Descriptor {
            slot: 1,
            generation: 8,
            label: None,
            trust_level: sophia_protocol::TrustLevel::Trusted,
            attention: sophia_protocol::AttentionState::None,
            action: ToplevelActionCapabilityRef {
                token: 1,
                issuer_epoch: 3,
                issuer_revocation_epoch: 4,
                recipient_epoch: 5,
                target_slot: 1,
                target_generation: 8,
            },
        }],
    };
    let bars = vec![sophia_engine::tab_bar_projection(
        &group,
        (1 << 63) | 7,
        Some(&entries),
    )];
    assert!(!bars[0].targets.is_empty());
    runtime.indicator_publication = Some(sophia_engine::PolicyIndicatorPublication {
        tab_groups: vec![group],
        generation: 1,
        connection_epoch: Some(1),
        indicators: Vec::new(),
        output_statuses: Vec::new(),
    });
    runtime.tab_bars = bars.clone();
    bars
}
