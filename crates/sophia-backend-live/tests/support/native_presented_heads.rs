#![cfg(test)]

use super::*;
use sophia_engine::HeadlessOutput;

const OUTPUT: OutputId = OutputId::from_raw(1);

/// A head of `output` whose size tells it apart.
fn head(id: u32, output: OutputId, width: i32) -> LiveProductionNativeHead {
    native_head_fixture::head_for(
        id,
        HeadlessOutput {
            id: output,
            size: sophia_protocol::Size { width, height: 480 },
            scale: 1,
        },
        crate::LibdrmNativePlaneFormatCapabilities::parse(id + 200, 0, &[]),
    )
}

fn retire(head: &mut LiveProductionNativeHead) {
    head.output_frames
        .queue(sophia_engine::OutputFrameDamageSnapshot {
            damage_history: Default::default(),
            output: head.output,
            surfaces: Vec::new(),
            compositor_display_list: sophia_engine::CompositorDamageList::empty(head.output.id),
            software_cursor: None,
        })
        .unwrap();
    head.output_frames.mark_initial_presented().unwrap();
}

/// The heads `every_presented_head` shows its caller, and its answer when the
/// caller accepts exactly the frames of the target's own size.
fn visit(heads: &[LiveProductionNativeHead], output: OutputId) -> (Vec<u64>, bool) {
    let mut seen = Vec::new();
    let answer = every_presented_head(heads, output, |target, frame| {
        seen.push(target.head.raw());
        frame.output.size == target.native_size
    });
    (seen, answer)
}

#[test]
fn each_target_comes_with_its_own_heads_frame_in_target_order() {
    // Table order is not head-number order, and another output is between.
    let mut heads = [
        head(7, OUTPUT, 800),
        head(3, OutputId::from_raw(2), 640),
        head(5, OUTPUT, 1600),
    ];
    heads.iter_mut().for_each(retire);
    let targets = head_render_targets(&heads, OUTPUT)
        .iter()
        .map(|target| target.head.raw())
        .collect::<Vec<_>>();
    assert_eq!(targets, [7, 5]);
    assert_eq!(visit(&heads, OUTPUT), (targets, true));

    heads[2].enabled = false;
    assert_eq!(visit(&heads, OUTPUT), (vec![7], true));
}

#[test]
fn a_missing_frame_or_no_head_is_not_presented() {
    for missing in [0, 1] {
        let mut heads = [head(7, OUTPUT, 800), head(5, OUTPUT, 1600)];
        retire(&mut heads[1 - missing]);
        assert!(!visit(&heads, OUTPUT).1, "head {missing} retired nothing");
        retire(&mut heads[missing]);
        assert!(visit(&heads, OUTPUT).1);
    }
    assert_eq!(visit(&[], OUTPUT), (vec![], false));
}
