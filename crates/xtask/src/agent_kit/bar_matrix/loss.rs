//! A one-output bar that keeps still while its neighbour changes, ends with its
//! own output, and is launched again on the one that is left.
use super::{Output, THICKNESS, work_area};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Loss {
    told: Vec<String>,
    steps: [Step; 5],
    ended: Ended,
    next: Next,
}

#[derive(Deserialize)]
struct Step {
    step: String,
    outputs: Vec<Place>,
    bar: Shown,
    work_areas: Vec<[u32; 4]>,
    click: [u32; 2],
}

#[derive(Deserialize, Eq, PartialEq)]
struct Place {
    id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    scale: u32,
}

#[derive(Deserialize, Eq, PartialEq)]
struct Shown {
    output: u32,
    allocation: [u64; 2],
    width: u32,
    height: u32,
    picture: String,
    presented: String,
}

#[derive(Deserialize)]
struct Ended {
    revoked: bool,
    retry: bool,
    shown: bool,
    pictures: u32,
    work_areas: [[u32; 4]; 1],
}

#[derive(Deserialize)]
struct Next {
    launches: u32,
    processes: u32,
    welcome_kept: bool,
    told: Vec<String>,
    step: Step,
}

/// One row, once, in the launch's first facts generation.
fn told_once(told: &[String], epoch: u32) -> bool {
    told == [format!(
        "facts_generation=1 outputs=1 connection_epoch={epoch} content_grant_epoch={epoch}"
    )]
}

impl Step {
    /// The bar is on the first of these outputs, and only that one is reserved.
    fn matches(&self, name: &str, outputs: &[Place]) -> bool {
        let own = &outputs[0];
        let bar = &self.bar;
        self.step == name
            && self.outputs == outputs
            && (bar.output, bar.width, bar.height) == (own.id, own.width, THICKNESS)
            && bar.allocation.iter().all(|&n| n != 0)
            && bar.picture.len() == 64
            && bar.presented == bar.picture
            && self.click
                == [
                    own.x + own.width / 4 + own.width / 2 / 2,
                    own.y + THICKNESS / 2,
                ]
            && self.work_areas.len() == outputs.len()
            && self.work_areas.iter().zip(outputs).all(|(area, place)| {
                let top = if place.id == own.id { THICKNESS } else { 0 };
                *area == [place.x, place.y + top, place.width, place.height - top]
            })
    }
}

impl Loss {
    pub(super) fn ended_with_its_output(&self, outputs: &[Output; 2], layout: &str) -> bool {
        let place = |index: usize, over: u32| {
            let at = work_area(outputs, index, layout, 0);
            Place {
                id: outputs[index].id,
                x: at.x,
                y: at.y,
                width: at.width / over,
                height: at.height / over,
                scale: 1,
            }
        };
        let expected = [
            ("alone", None),
            ("added", Some(1)),
            ("resized", Some(2)),
            ("removed", None),
            ("returned", Some(1)),
        ];
        // Alone, output 2 begins at zero.
        let left = [Place {
            x: 0,
            y: 0,
            ..place(1, 1)
        }];
        let (ended, next) = (&self.ended, &self.next);
        told_once(&self.told, 1)
            && self.steps.iter().zip(expected).all(|(step, (name, over))| {
                let present: Vec<_> = [place(0, 1)]
                    .into_iter()
                    .chain(over.map(|over| place(1, over)))
                    .collect();
                step.matches(name, &present) && step.bar == self.steps[0].bar
            })
            && ended.revoked
            && ended.retry
            && ended.shown
            && ended.pictures == 0
            && ended.work_areas == [[0, 0, left[0].width, left[0].height]]
            && (next.launches, next.processes, next.welcome_kept) == (1, 1, true)
            && told_once(&next.told, 2)
            && next.step.matches("again", &left)
            && next.step.bar.picture != self.steps[0].bar.picture
    }
}
