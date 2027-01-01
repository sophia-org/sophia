//! Moving an output changes the desktop placement but leaves bar identities
//! and the two client-visible publications alone.
use super::{Bar, LogicalOutput, Output, THICKNESS, work_area};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Difference {
    pub(super) m16: String,
}

#[derive(Deserialize)]
pub(super) struct Move {
    steps: [Step; 4],
}

#[derive(Deserialize, Eq, PartialEq)]
struct Publication {
    facts: u64,
    revision: u64,
    rows: [u32; 2],
}

#[derive(Deserialize)]
struct Step {
    step: String,
    outputs: [LogicalOutput; 2],
    published: Publication,
    bars: [Bar; 2],
    work_areas: [[u32; 4]; 2],
    allocations: [[u64; 2]; 2],
    clicks: Vec<Click>,
}

#[derive(Deserialize)]
struct Click {
    at: [u32; 2],
    actions: [u32; 2],
}

impl Move {
    pub(super) fn moved(&self, outputs: &[Output; 2], layout: &str) -> bool {
        let first = &self.steps[0];
        let published = &first.published;
        let [left, right] = &first.bars;
        if published.facts == 0
            || published.revision == 0
            || published.rows != [1, 2]
            || first.allocations[0][0] == first.allocations[1][0]
            || first.allocations.iter().flatten().any(|&v| v == 0)
            || !matches!((left.source, right.source), (1, 2) | (2, 1))
            || !matches!((left.binding, right.binding), (1, 2) | (2, 1))
        {
            return false;
        }
        self.steps
            .iter()
            .zip(["start", "moved", "reversed", "back"])
            .all(|(step, name)| {
                let clicks = match step.clicks.as_slice() {
                    [old, rest @ ..] if name == "back" => {
                        if self.steps[2]
                            .clicks
                            .get(1)
                            .is_none_or(|prev| old.at != prev.at)
                            || old.actions != [0, 0]
                        {
                            return false;
                        }
                        rest
                    }
                    clicks => clicks,
                };
                let [a, b] = clicks else { return false };
                let reversed = matches!(name, "reversed" | "back");
                let offset = if matches!(name, "moved" | "reversed") {
                    40
                } else {
                    0
                };
                step.step == name
                    && step.allocations == first.allocations
                    && step.published == *published
                    && [a, b].into_iter().enumerate().all(|(i, click)| {
                        let output = &outputs[i];
                        let row = &step.outputs[if reversed { 1 - i } else { i }];
                        let bar = &step.bars[i];
                        let place = work_area(outputs, i, layout, 0);
                        let delta = if i == 1 { offset } else { 0 };
                        let (x, y) = (place.x + delta, place.y + delta);
                        let (w, h) = (output.width, output.height);
                        row.id == output.id
                            && row.scale == 1
                            && (row.x, row.y, row.width, row.height) == (x, y, w, h)
                            && step.work_areas[i] == [x, y + THICKNESS, w, h - THICKNESS]
                            && bar.binding == first.bars[i].binding
                            && bar.source == first.bars[i].source
                            && bar.shown(output, 1)
                            && (x..x + w / 2).contains(&click.at[0])
                            && (y..y + THICKNESS).contains(&click.at[1])
                            && click.actions == if i == 0 { [1, 0] } else { [0, 1] }
                    })
            })
    }
}
