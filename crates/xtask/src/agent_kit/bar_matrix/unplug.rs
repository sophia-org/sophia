//! Output 2 joins output 1, goes with its popout on screen and a copy
//! outstanding, and returns before that copy ends. The late copy must settle once and show nothing.
use super::{Bar, LogicalOutput, Output, Step, THICKNESS, work_area};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Unplug {
    steps: [Step; 9],
    allocations: [[u64; 2]; 2],
    unplug: Removal,
}

#[derive(Deserialize)]
struct Removal {
    binding: u64,
    source: u16,
    popout: Popout,
    retiring: [bool; 2],
    /// Copies asked for and settled on the source, since the popout's own.
    counts: [[u32; 2]; 5],
    supplied_cancellations: [u32; 2],
    returned_pictures: Vec<String>,
    injected: Injected,
}

#[derive(Deserialize)]
struct Popout {
    output: u32,
    shown: u32,
    width: u32,
    height: u32,
    picture: String,
    presented: String,
    copy_held: bool,
}

/// Activations that the fixture gave to Session itself. None was a click.
#[derive(Deserialize)]
struct Injected {
    old_targets: u32,
    old: [u32; 3],
    current: u32,
}

impl Unplug {
    pub(super) fn returned(&self, outputs: &[Output; 2], layout: &str) -> bool {
        let steps = [
            ("alone", None, [0, 0]),
            ("added", Some(2), [0, 0]),
            ("removed", None, [0, 2]),
            ("used", None, [1, 0]),
            ("returned", None, [0, 0]),
            ("settled", Some(3), [0, 0]),
            ("activated", Some(3), [0, 1]),
            ("clicked", Some(3), [0, 1]),
            ("single", None, [1, 0]),
        ];
        let [first, second] = self.allocations;
        let all_as_expected = self.steps.iter().zip(steps).all(|(step, expected)| {
            let (name, binding, actions) = expected;
            // Output 2 is there without a bar while its old binding is retiring.
            let there = binding.is_some() || name == "returned";
            step.step == name
                && step.actions == actions
                && step.allocation == first
                && placed(step, outputs, layout, [there, binding.is_some()])
                && step.bars[0].binding == 1
                && step.bars.get(1).map(|bar| bar.binding) == binding
        });
        if !all_as_expected {
            return false;
        }
        let picture = |step: usize, bar: usize| self.steps[step].bars[bar].picture.as_str();
        let scale = self.steps[1].outputs[1].scale;
        let unplug = &self.unplug;
        let popout = &unplug.popout;
        let injected = &unplug.injected;
        first != second
            && first.iter().chain(&second).all(|n| *n != 0)
            && (unplug.binding, unplug.source) == (2, 2)
            && (popout.output, popout.shown) == (2, 1)
            && (popout.width, popout.height) == (200 * scale, 120 * scale)
            && Bar::is_digest(&popout.picture)
            && popout.picture == popout.presented
            && popout.copy_held
            && unplug.retiring == [true; 2]
            && unplug.counts == [[1, 0], [1, 0], [1, 0], [1, 1], [2, 2]]
            && unplug.supplied_cancellations == [0; 2]
            && (injected.old_targets, injected.old, injected.current) == (2, [0; 3], 1)
            // Bar 1 changed for each of its two clicks and at no other time.
            && (1..3).all(|step| picture(step, 0) == picture(0, 0))
            && picture(3, 0) != picture(0, 0)
            && (4..8).all(|step| picture(step, 0) == picture(3, 0))
            && picture(8, 0) != picture(3, 0)
            && picture(8, 0) != picture(0, 0)
            // The new bar 2 starts afresh, then changes for each action.
            && unplug.returned_pictures == [picture(1, 1)]
            && picture(5, 1) == picture(1, 1)
            && picture(6, 1) != picture(5, 1)
            && picture(7, 1) != picture(6, 1)
            && picture(7, 1) != picture(5, 1)
    }
}

/// Side by side both outputs are at scale 1. Stacked, output 2 is at scale 2 and
/// 40 to the right.
fn placed(step: &Step, outputs: &[Output; 2], layout: &str, [there, bar]: [bool; 2]) -> bool {
    let (offset, scale) = if layout == "vertical" {
        (40, 2)
    } else {
        (0, 1)
    };
    let places = [(0, 1), (offset, scale)].into_iter().enumerate();
    let places: Vec<_> = places
        .take(1 + usize::from(there))
        .map(|(n, (offset, scale))| {
            let corner = work_area(outputs, n, layout, 0);
            LogicalOutput {
                id: outputs[n].id,
                x: corner.x + offset,
                y: corner.y,
                width: outputs[n].width / scale,
                height: outputs[n].height / scale,
                scale,
            }
        })
        .collect();
    // An output without a bar keeps its whole space for windows.
    let areas = places.iter().enumerate().map(|(n, place)| {
        let top = if n == 0 || bar { THICKNESS } else { 0 };
        [place.x, place.y + top, place.width, place.height - top]
    });
    step.work_areas.iter().copied().eq(areas)
        && step.outputs == places
        && step.bars.len() == 1 + usize::from(bar)
        && step
            .bars
            .iter()
            .zip(&places)
            .zip(outputs)
            .all(|((bar, place), output)| {
                u32::from(bar.source) == output.id && bar.shown(output, place.scale)
            })
}
