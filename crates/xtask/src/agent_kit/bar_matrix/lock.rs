//! Compare the retained bar to the visible pixels separately during lock.
use super::{Output, Step, THICKNESS, work_area};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub(super) struct Cover {
    full: [String; 2],
    bars: [String; 2],
}

impl Cover {
    pub(super) fn new(outputs: &[Output; 2]) -> Self {
        Self {
            full: std::array::from_fn(|i| black(outputs[i].width, outputs[i].height)),
            bars: std::array::from_fn(|i| black(outputs[i].width, THICKNESS)),
        }
    }
}

// The compositor witness hashes the three colour bytes of every pixel.
fn black(width: u32, height: u32) -> String {
    let row = vec![0; width as usize * 3];
    let mut hash = Sha256::new();
    for _ in 0..height {
        hash.update(&row);
    }
    format!("{:x}", hash.finalize())
}

#[derive(Deserialize)]
pub(super) struct Lock {
    steps: [Step; 4],
    allocations: Allocations,
    lock: Coverage,
}

#[derive(Deserialize)]
struct Allocations {
    before: [[u64; 2]; 2],
    after: [[u64; 2]; 2],
}

#[derive(Deserialize)]
struct Coverage {
    epoch: u64,
    heads: u32,
    outputs: u32,
    cover: [String; 2],
    clicks: [[u32; 2]; 2],
    dismissed: u32,
    replayed: Replayed,
}

#[derive(Deserialize)]
struct Replayed {
    covering: u32,
    covered: u32,
    returned: u32,
}

impl Lock {
    pub(super) fn restored(&self, outputs: &[Output; 2], layout: &str, cover: &Cover) -> bool {
        let held = &self.allocations.before;
        let lock = &self.lock;
        let replay = &lock.replayed;
        if held != &self.allocations.after
            || held[0][0] == held[1][0]
            || held.iter().flatten().any(|&n| n == 0)
            || (lock.epoch, lock.outputs, lock.heads) != (1, 2, 2)
            || lock.cover != cover.full
            || lock.dismissed != 0
            || (replay.covering, replay.covered, replay.returned) != (0, 0, 0)
        {
            return false;
        }
        let names = ["ready", "covered", "returned", "clicked"];
        if !self.steps.iter().zip(names).all(|(step, name)| {
            let visible = (name == "covered").then_some(&cover.bars);
            step.step == name
                && step.actions == [u32::from(name == "clicked"); 2]
                && step.allocation == held[0]
                && step.matches(outputs, layout, Some(2), visible)
        }) {
            return false;
        }
        let [ready, covered, returned, clicked] = &self.steps;
        outputs.iter().enumerate().all(|(i, output)| {
            let place = work_area(outputs, i, layout, 0);
            let original = &ready.bars[i].picture;
            lock.clicks[i] == [place.x + output.width / 4, place.y + THICKNESS / 2]
                && *original != cover.bars[i]
                && *original == covered.bars[i].picture
                && *original == returned.bars[i].picture
                && *original != clicked.bars[i].picture
        })
    }
}
