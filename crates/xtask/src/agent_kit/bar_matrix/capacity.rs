//! Two outputs with a bar, one whose scale is refused while a source is still
//! free, and one that could have a bar when none is left.
use super::{Bar, Output, THICKNESS};
use serde::Deserialize;

/// The golden row has one source and one eligible output more.
#[derive(Deserialize)]
pub(super) struct Difference {
    m10: Numbers,
}

#[derive(Deserialize)]
struct Numbers {
    eligible: u32,
    sources: u32,
}

impl Difference {
    pub(super) fn stated(&self) -> bool {
        (self.m10.eligible, self.m10.sources) == (4, 3)
    }
}

#[derive(Deserialize)]
pub(super) struct Capacity {
    outputs: [Place; 4],
    ready: State,
    clicks: [Click; 4],
    clicked: State,
}

#[derive(Deserialize, Eq, PartialEq)]
struct Place {
    id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    scale: u32,
    pixels: [u32; 2],
}

#[derive(Deserialize)]
struct State {
    rows: [Row; 4],
    /// Output, allocation and generation.
    allocations: [[u64; 3]; 2],
    reserved: [u32; 2],
    bars: [Shown; 2],
    work_areas: [[u32; 4]; 4],
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
enum Row {
    Bound {
        output: u32,
        binding: u64,
        source: u16,
    },
    Unbound {
        output: u32,
        reason: u16,
    },
}

#[derive(Deserialize)]
struct Shown {
    output: u32,
    width: u32,
    height: u32,
    picture: String,
    presented: String,
}

#[derive(Deserialize)]
struct Click {
    output: u32,
    at: [u32; 2],
    actions: [u32; 4],
}

fn places([first, second]: &[Output; 2], layout: &str) -> [Place; 4] {
    let (mut x, mut y) = (0, 0);
    [
        (1, first.width, first.height, 1),
        (2, second.width | 1, second.height, 2),
        (3, second.width, second.height, 1),
        (4, first.width, first.height, 1),
    ]
    .map(|(id, wide, high, scale)| {
        let place = Place {
            id,
            x,
            y,
            width: wide / scale,
            height: high / scale,
            scale,
            pixels: [wide, high],
        };
        if layout == "horizontal" {
            x += place.width;
        } else {
            y += place.height;
        }
        place
    })
}

/// Only these have a bar.
fn bound(id: u32) -> bool {
    matches!(id, 1 | 3)
}

impl State {
    fn holds(&self, places: &[Place; 4]) -> bool {
        let rows = [
            Row::Bound {
                output: 1,
                binding: 1,
                source: 1,
            },
            Row::Unbound {
                output: 2,
                reason: 1,
            },
            Row::Bound {
                output: 3,
                binding: 2,
                source: 2,
            },
            Row::Unbound {
                output: 4,
                reason: 2,
            },
        ];
        let [a, b] = &self.allocations;
        self.rows == rows
            && (a[0], b[0]) == (1, 3)
            && a[1] != b[1]
            && a.iter().chain(b).all(|&n| n != 0)
            && self.reserved == [1, 3]
            && self.bars.iter().zip([0, 2]).all(|(bar, at)| {
                let place = &places[at];
                (bar.output, bar.width, bar.height) == (place.id, place.width, THICKNESS)
                    && Bar::is_digest(&bar.picture)
                    && bar.picture == bar.presented
            })
            && self.work_areas.iter().zip(places).all(|(area, place)| {
                let top = if bound(place.id) { THICKNESS } else { 0 };
                *area == [place.x, place.y + top, place.width, place.height - top]
            })
    }
}

impl Capacity {
    pub(super) fn served(&self, outputs: &[Output; 2], layout: &str) -> bool {
        let places = places(outputs, layout);
        self.outputs == places
            && self.ready.holds(&places)
            && self.clicked.holds(&places)
            && self.ready.allocations == self.clicked.allocations
            // Each bar repainted for its own click.
            && self
                .ready
                .bars
                .iter()
                .zip(&self.clicked.bars)
                .all(|(before, after)| before.picture != after.picture)
            && self.clicks.iter().zip(&places).all(|(click, place)| {
                let wanted = [1, 2, 3, 4].map(|id| u32::from(id == place.id && bound(id)));
                click.output == place.id
                    && click.at == [place.x + place.width / 4, place.y + THICKNESS / 2]
                    && click.actions == wanted
            })
    }
}
