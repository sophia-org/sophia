//! A mirror whose primary is not the first head in the table.
//!
//! A runtime topology change can make any member the primary and leaves the
//! head table in its old order. `head_targets` answers in table order,
//! `presented_head_frames` primary first, and two proofs pair the answers by
//! position. These tests record that present, wrong refusal; a fix flips the
//! assertions marked WRONG.
use super::*;

const SIZE: Size = Size {
    width: 800,
    height: 480,
};
const LARGER: Size = Size {
    width: 1600,
    height: 960,
};

struct Mirror {
    output: HeadlessOutput,
    runtime: LiveProductionVisualRuntime,
    scene: LiveProductionCpuScene,
    target: MirroredTarget,
}

impl Mirror {
    /// Two heads on one output; the second differs as `second` says.
    fn new(primary: usize, second: fn(&mut HeadRenderTarget)) -> Self {
        let output = HeadlessOutput {
            id: OutputId::from_raw(1),
            size: SIZE,
            scale: 1,
        };
        let mut target = MirroredTarget::new(&[output]);
        let head = &mut target.heads[1];
        second(&mut head.target);
        head.frames = OutputFramePresentationState::new(HeadlessOutput {
            size: head.target.native_size,
            ..output
        })
        .unwrap();
        let mut mirror = Self {
            output,
            runtime: LiveProductionVisualRuntime::new(&[output], None).unwrap(),
            scene: LiveProductionCpuScene::new(SIZE),
            target,
        };
        mirror.designate(primary);
        mirror
    }

    /// What installing a topology does for the primary: the lifecycle names
    /// it, and the head table is not reordered.
    fn designate(&mut self, primary: usize) {
        let heads = [primary, 1 - primary].map(|index| self.target.heads[index].target.head);
        let mut group =
            crate::LiveProductionMirrorGroupLifecycle::new(self.output.id, heads).unwrap();
        for head in heads {
            group.mark_initialized(head);
        }
        self.target.groups.insert(self.output.id, group);
    }

    fn present(&mut self) {
        self.target.install(self.output.id).unwrap();
        self.target.prepare(self.output.id);
        self.target.flip(self.output.id, 0);
        self.target.flip(self.output.id, 1);
        self.runtime.publish_presented_input_layers(&self.target);
    }
}

/// How the second head differs, and whether a wrong pairing shows. Neither
/// proof reads a target generation from a frame, so that alone cannot.
const HEADS: [(&str, fn(&mut HeadRenderTarget), bool); 3] = [
    ("equal heads", |_| {}, false),
    ("generation", |head| head.target_generation = 7, false),
    ("geometry", |head| head.native_size = LARGER, true),
];

#[test]
fn a_notice_on_every_head_is_refused_when_the_primary_is_not_first() {
    for (why, second, geometry) in HEADS {
        for primary in [0, 1] {
            let mut m = Mirror::new(primary, second);
            let notice = LiveSessionNotice::new(vec!["Control requested".into()]).unwrap();
            m.runtime
                .set_session_notice_on(Some(notice.clone()), &m.scene, &mut m.target)
                .unwrap();
            m.present();

            let wrong = geometry && primary == 1;
            let covered = m.runtime.presented_session_notice_on(&m.target).is_some();
            assert_eq!(covered, !wrong, "WRONG {why}, primary {primary}");

            // The same retired frames are proof once the orders agree.
            m.designate(0);
            assert!(
                m.runtime
                    .presented_session_notice_on(&m.target)
                    .unwrap()
                    .confirms(&notice),
                "{why}, primary {primary}"
            );
            m.target.teardown();
        }
    }
}

#[test]
fn a_tab_bar_on_every_head_is_not_clickable_when_the_primary_is_not_first() {
    for (why, second, geometry) in HEADS {
        for primary in [0, 1] {
            let mut m = Mirror::new(primary, second);
            let bars = tab_bars(&mut m.runtime, m.output.id);
            m.runtime
                .queue_retained_projection(&m.scene, &mut m.target)
                .unwrap();
            m.present();

            let wrong = geometry && primary == 1;
            let clickable =
                |m: &Mirror| m.runtime.input_projections[0].descriptor_targets == bars[0].targets;
            assert_eq!(
                m.runtime.tab_bars_presented(&bars),
                !wrong,
                "WRONG {why}, primary {primary}"
            );
            assert_eq!(clickable(&m), !wrong, "WRONG {why}, primary {primary}");

            m.designate(0);
            m.runtime.publish_presented_input_layers(&m.target);
            assert!(
                m.runtime.tab_bars_presented(&bars) && clickable(&m),
                "{why}, primary {primary}"
            );
            m.target.teardown();
        }
    }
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
