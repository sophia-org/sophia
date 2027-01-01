//! The result of `agent-kit --bar-matrix`. The guest's checker judges each
//! measurement. This holds the result to what the caller asked for.
use super::guest::{Output, WorkArea, work_area};
use serde::Deserialize;

mod capacity;
mod lock;
mod loss;
mod mirror;
mod movement;
mod pressure;
mod unplug;

const THICKNESS: u32 = 24;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Profile {
    /// Revision 20 on one output, with the output bindings compiled in.
    Legacy,
    /// The same without them.
    LegacyOff,
    /// The first with the two-output host compiled in as well.
    LegacyHost,
    Base,
    Pointer,
}

impl Profile {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "legacy" => Self::Legacy,
            "legacy-off" => Self::LegacyOff,
            "legacy-host" => Self::LegacyHost,
            "base" => Self::Base,
            "pointer" => Self::Pointer,
            _ => return None,
        })
    }

    fn welcome(self) -> (u32, &'static str) {
        match self {
            Self::Legacy | Self::LegacyOff | Self::LegacyHost => (20, "0x70040783"),
            Self::Base => (22, "0x430040783"),
            Self::Pointer => (22, "0x470040783"),
        }
    }

    fn bars(self) -> usize {
        match self {
            Self::Legacy | Self::LegacyOff | Self::LegacyHost => 1,
            Self::Base | Self::Pointer => 2,
        }
    }
}

pub(super) fn validate_request(
    scenario: &str,
    profile: Profile,
    outputs: &[Output; 2],
) -> Result<(), String> {
    let [first, second] = outputs;
    match scenario {
        "fixed" => return Ok(()),
        "lock" | "mirror" | "pressure" | "capacity" if profile.bars() == 2 => return Ok(()),
        "move" if profile.bars() == 2 => {
            if (first.width, first.height) == (second.width, second.height) {
                return Err("move needs outputs of different sizes".into());
            }
            return Ok(());
        }
        "layout" | "change" | "unplug" if profile.bars() == 2 => {}
        "loss" if profile.bars() == 1 => {
            if !second.width.is_multiple_of(2) || !second.height.is_multiple_of(2) {
                return Err("output 2 needs even dimensions to be halved".into());
            }
            return Ok(());
        }
        _ => return Err(super::USAGE.into()),
    }
    if !second.width.is_multiple_of(2) || !second.height.is_multiple_of(2) {
        return Err("output 2 needs even dimensions at scale 2".into());
    }
    if matches!(scenario, "layout" | "unplug") && (second.width < 400 || second.height < 288) {
        return Err("output 2 needs 400x288 for the bar and popout at scale 2".into());
    }
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Matrix {
    profile: Profile,
    layout: String,
    outputs: [ReportedOutput; 2],
    cases: Vec<String>,
    not_run: Vec<String>,
    held_request: bool,
    #[serde(flatten)]
    run: Run,
}

#[derive(Deserialize)]
struct ReportedOutput {
    #[serde(flatten)]
    output: Output,
    scale: Option<u32>,
}

#[derive(Deserialize)]
#[serde(tag = "scenario", rename_all = "lowercase")]
enum Run {
    Fixed {
        clients: Box<[Client<Fixed>; 2]>,
    },
    Layout {
        clients: Box<[Client<Layout>; 2]>,
        thickness: u32,
        golden_differs: Golden,
    },
    Change {
        clients: Box<[Client<Change>; 2]>,
    },
    Lock {
        clients: Box<[Client<lock::Lock>; 2]>,
    },
    Loss {
        clients: Box<[Client<loss::Loss>; 2]>,
    },
    Mirror {
        clients: Box<[Client<mirror::Mirror>; 2]>,
    },
    Move {
        clients: Box<[Client<movement::Move>; 2]>,
        golden_differs: movement::Difference,
    },
    Pressure {
        clients: Box<[Client<pressure::Pressure>; 2]>,
    },
    Capacity {
        clients: Box<[Client<capacity::Capacity>; 2]>,
        golden_differs: capacity::Difference,
    },
    Unplug {
        clients: Box<[Client<unplug::Unplug>; 2]>,
    },
}

#[derive(Deserialize)]
struct Client<T> {
    client: String,
    launches: u32,
    processes: u32,
    revision: u32,
    capabilities: String,
    #[serde(flatten)]
    result: T,
}

#[derive(Deserialize)]
struct Fixed {
    bars: Vec<Bar>,
    /// x, y, width and height of each output's space for windows.
    work_areas: [[u32; 4]; 2],
    held: Option<Held>,
}

#[derive(Deserialize)]
struct Bar {
    output: u32,
    binding: u64,
    source: u16,
    width: u32,
    height: u32,
    picture: String,
    presented: String,
}

#[derive(Deserialize)]
struct Held {
    shown: u32,
    other_shown: u32,
    settled: u32,
}

fn both<T>(
    clients: &[Client<T>; 2],
    profile: Profile,
    verify: impl Fn(&T) -> bool,
) -> Result<(), String> {
    for (client, name) in clients.iter().zip(["c", "rust"]) {
        if client.client != name
            || client.launches != 1
            || client.processes != 1
            || (client.revision, client.capabilities.as_str()) != profile.welcome()
            || !verify(&client.result)
        {
            return Err(format!("{name} client did not hold the bars it must"));
        }
    }
    Ok(())
}

impl Matrix {
    pub fn check(
        &self,
        scenario: &str,
        profile: Profile,
        outputs: &[Output; 2],
        layout: &str,
    ) -> Result<(), String> {
        let scales = if scenario == "layout" {
            [Some(1), Some(2)]
        } else {
            [None; 2]
        };
        let sizes_match = self
            .outputs
            .iter()
            .zip(outputs)
            .zip(scales)
            .all(|((row, expected), scale)| row.output == *expected && row.scale == scale);
        if self.profile != profile || self.layout != layout || !sizes_match {
            return Err("guest ran another bar matrix than the one requested".into());
        }
        let expected = match (&self.run, scenario) {
            (Run::Fixed { clients }, "fixed") => {
                both(clients, profile, |client| {
                    client.served(profile, outputs, layout)
                })?;
                fixed_cases(profile, outputs, layout)
            }
            (
                Run::Layout {
                    clients,
                    thickness: THICKNESS,
                    golden_differs,
                },
                "layout",
            ) if golden_differs.m07.thickness == 26 && golden_differs.m07.heights == [26, 52] => {
                both(clients, profile, |client| client.placed(outputs, layout))?;
                vec!["m04", "m05", "m06", "m07"]
            }
            (Run::Change { clients }, "change") => {
                both(clients, profile, |client| client.recovered(outputs, layout))?;
                vec!["m11", "m12", "m13", "m14", "m17", "m25"]
            }
            (Run::Lock { clients }, "lock") => {
                let cover = lock::Cover::new(outputs);
                both(clients, profile, |client| {
                    client.restored(outputs, layout, &cover)
                })?;
                vec!["m19"]
            }
            (
                Run::Move {
                    clients,
                    golden_differs,
                },
                "move",
            ) if golden_differs.m16 == "rows are always published by output id" => {
                both(clients, profile, |client| client.moved(outputs, layout))?;
                vec!["m15"]
            }
            (Run::Loss { clients }, "loss") => {
                both(clients, profile, |client| {
                    client.ended_with_its_output(outputs, layout)
                })?;
                vec!["m32", "m33"]
            }
            (Run::Mirror { clients }, "mirror") => {
                both(clients, profile, |client| client.grouped(outputs, layout))?;
                vec!["m09"]
            }
            (Run::Pressure { clients }, "pressure") => {
                both(clients, profile, |client| client.retried(outputs, layout))?;
                vec!["m20"]
            }
            (
                Run::Capacity {
                    clients,
                    golden_differs,
                },
                "capacity",
            ) if golden_differs.stated() => {
                both(clients, profile, |client| client.served(outputs, layout))?;
                vec!["m08", "m10"]
            }
            (Run::Unplug { clients }, "unplug") => {
                both(clients, profile, |client| client.returned(outputs, layout))?;
                vec!["m11", "m12", "m13", "m14"]
            }
            _ => return Err("guest did not run the requested bar scenario".into()),
        };
        let left: Vec<_> = (1..=33)
            .map(|n| format!("m{n:02}"))
            .filter(|case| !expected.contains(&case.as_str()))
            .collect();
        let held =
            profile.bars() == 2 && matches!(scenario, "fixed" | "change" | "pressure" | "unplug");
        if self.cases != expected || self.not_run != left || self.held_request != held {
            return Err("guest result claims other matrix rows than this run covers".into());
        }
        Ok(())
    }
}

fn fixed_cases(profile: Profile, outputs: &[Output; 2], layout: &str) -> Vec<&'static str> {
    if profile.bars() == 1 {
        return if layout == "vertical" {
            vec!["m29", "m31"]
        } else {
            vec!["m29"]
        };
    }
    let [a, b] = outputs;
    let mut cases = vec![if (a.width, a.height) == (b.width, b.height) {
        "m01"
    } else {
        "m02"
    }];
    if layout == "vertical" {
        cases.push("m03");
    }
    cases.push("m21");
    cases
}

impl Fixed {
    fn served(&self, profile: Profile, outputs: &[Output; 2], layout: &str) -> bool {
        let count = profile.bars();
        let several = count == 2;
        let start = usize::from(!several && layout == "vertical");
        // A binding starts at 1 and a source belongs to one output.
        let distinct = match self.bars.as_slice() {
            [one] => !several && one.binding == 0 && one.source == 1,
            [one, two] => {
                several
                    && matches!((one.binding, two.binding), (1, 2) | (2, 1))
                    && matches!((one.source, two.source), (1, 2) | (2, 1))
            }
            _ => false,
        };
        distinct
            && self
                .bars
                .iter()
                .zip(&outputs[start..])
                .all(|(bar, output)| {
                    bar.output == output.id
                        && (bar.width, bar.height) == (output.width, THICKNESS)
                        && !bar.picture.is_empty()
                        && bar.picture == bar.presented
                })
            && self.work_areas.iter().enumerate().all(|(n, area)| {
                let [x, y, width, height] = *area;
                let top = if several || n == start { THICKNESS } else { 0 };
                let area = WorkArea {
                    x,
                    y,
                    width,
                    height,
                };
                area == work_area(outputs, n, layout, top)
            })
            && match &self.held {
                None => !several,
                Some(held) => {
                    several && held.shown == 0 && held.other_shown >= 2 && held.settled == 1
                }
            }
    }
}

impl Bar {
    fn shown(&self, output: &Output, scale: u32) -> bool {
        self.matches_picture(output, scale) && self.picture == self.presented
    }

    fn matches_picture(&self, output: &Output, scale: u32) -> bool {
        self.output == output.id
            && self.width == output.width
            && self.height == THICKNESS * scale
            && Self::is_digest(&self.picture)
    }

    fn is_digest(text: &str) -> bool {
        text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
    }
}

#[derive(Deserialize)]
struct Golden {
    m07: Thickness,
}

#[derive(Deserialize)]
struct Thickness {
    thickness: u32,
    heights: [u32; 2],
}

#[derive(Deserialize)]
struct Layout {
    thickness: u32,
    bars: [Bar; 2],
    outputs: [Placement; 2],
    work_areas: [[u32; 4]; 2],
    clicks: [Click; 3],
    popout: Popout,
}

#[derive(Deserialize)]
struct Placement {
    output: u32,
    scale: u32,
    pixels: [u32; 2],
    asked: [i32; 2],
    bounds: [u32; 4],
}

#[derive(Deserialize)]
struct Click {
    output: u32,
    target: u32,
    actions: u32,
    other_actions: u32,
}

#[derive(Deserialize)]
struct Popout {
    parent: u32,
    pressed: u32,
    actions: u32,
    dismissed: u32,
    width: u32,
    height: u32,
    picture: String,
    presented: String,
}

impl Layout {
    fn placed(&self, outputs: &[Output; 2], layout: &str) -> bool {
        let [first, second] = outputs;
        let (x, y) = if layout == "horizontal" {
            (first.width + 40, 40)
        } else {
            (40, first.height + 40)
        };
        let [a, b] = &self.outputs;
        let popout = &self.popout;
        self.thickness == THICKNESS
            && a.asked == [-(x as i32), -(y as i32)]
            && b.asked == [0, 0]
            && a.bounds == [0, 0, first.width, first.height]
            && b.bounds == [x, y, second.width / 2, second.height / 2]
            && matches!(
                (self.bars[0].binding, self.bars[1].binding),
                (1, 2) | (2, 1)
            )
            && matches!((self.bars[0].source, self.bars[1].source), (1, 2) | (2, 1))
            && self
                .outputs
                .iter()
                .zip(outputs)
                .enumerate()
                .all(|(i, (row, expected))| {
                    let [x, y, w, h] = row.bounds;
                    row.output == expected.id
                        && row.scale == if i == 0 { 1 } else { 2 }
                        && row.pixels == [expected.width, expected.height]
                        && self.work_areas[i] == [x, y + THICKNESS, w, h - THICKNESS]
                        && self.bars[i].shown(expected, row.scale)
                })
            && self
                .clicks
                .iter()
                .zip([(1, 1), (2, 1), (2, 2)])
                .all(|(click, key)| {
                    (click.output, click.target) == key
                        && click.actions == 1
                        && click.other_actions == 0
                })
            && (
                popout.parent,
                popout.pressed,
                popout.actions,
                popout.dismissed,
            ) == (2, 1, 0, 1)
            && (popout.width, popout.height) == (400, 240)
            && !popout.picture.is_empty()
            && popout.picture == popout.presented
    }
}

#[derive(Deserialize)]
struct Change {
    reserved: Reservation,
    steps: Vec<Step>,
    popouts: [End; 2],
    held: CopyHold,
    targets: TargetChecks,
}

#[derive(Deserialize)]
struct TargetChecks {
    absent: u32,
    returned: u32,
    retiring: u32,
    replaced: u32,
    current: u32,
    rescaled: u32,
}

#[derive(Deserialize)]
struct Reservation {
    outputs: u32,
    sources: [u64; 2],
}

#[derive(Deserialize)]
struct Step {
    step: String,
    outputs: Vec<LogicalOutput>,
    bars: Vec<Bar>,
    work_areas: Vec<[u32; 4]>,
    allocation: [u64; 2],
    actions: [u32; 2],
}

#[derive(Deserialize, PartialEq)]
struct LogicalOutput {
    id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    scale: u32,
}

#[derive(Deserialize)]
struct End {
    output: u32,
    binding: u64,
    end: String,
    dismissed: u32,
}

#[derive(Deserialize)]
struct CopyHold {
    output: u32,
    binding: u64,
    requests: u32,
    retiring: bool,
    other_shown: u32,
    settled_while_held: u32,
    settled: u32,
}

impl Change {
    fn recovered(&self, outputs: &[Output; 2], layout: &str) -> bool {
        // The second binding is absent from the scene as soon as removal
        // commits, even while the old copy still holds the source.
        let expected = [
            ("alone", None, [0, 0]),
            ("added", Some(2), [0, 0]),
            ("popout-removed", None, [0, 1]),
            ("popout-dismissed", None, [1, 0]),
            ("replugged", Some(3), [0, 0]),
            ("held-removed", None, [1, 1]),
            ("settled", None, [1, 0]),
            ("replugged-again", Some(4), [0, 1]),
            ("rescaled", Some(5), [0, 0]),
            ("last-click", Some(5), [1, 0]),
        ];
        let [lost, closed] = &self.popouts;
        let hold = &self.held;
        let targets = &self.targets;
        self.reserved.outputs == 1
            && self.reserved.sources == [4_194_304; 2]
            && (lost.output, lost.binding, lost.end.as_str(), lost.dismissed)
                == (2, 2, "removed", 0)
            && (
                closed.output,
                closed.binding,
                closed.end.as_str(),
                closed.dismissed,
            ) == (1, 1, "dismissed", 1)
            && (hold.output, hold.binding, hold.requests) == (2, 3, 1)
            && hold.retiring
            && hold.other_shown == 1
            && hold.settled_while_held == 0
            && hold.settled == 1
            && targets.absent == 0
            && targets.returned == 0
            && targets.retiring == 0
            && targets.replaced == 0
            && targets.current == 1
            && targets.rescaled == 0
            && self.steps.len() == expected.len()
            && self.steps[0].allocation.iter().all(|n| *n != 0)
            && self
                .steps
                .iter()
                .zip(expected)
                .all(|(step, (name, binding, actions))| {
                    step.step == name
                        && step.actions == actions
                        && step.allocation == self.steps[0].allocation
                        && step.matches(outputs, layout, binding, None)
                })
            && self.steps[4].bars[1].picture != self.steps[7].bars[1].picture
    }
}

impl Step {
    fn matches(
        &self,
        outputs: &[Output; 2],
        layout: &str,
        second: Option<u64>,
        cover: Option<&[String; 2]>,
    ) -> bool {
        let count = 1 + usize::from(second.is_some());
        self.outputs.len() == count
            && self.bars.len() == count
            && self.work_areas.len() == count
            && self.outputs.iter().enumerate().all(|(i, row)| {
                let wanted = &outputs[i];
                let bar = &self.bars[i];
                let binding = if i == 0 {
                    1
                } else {
                    second.unwrap_or_default()
                };
                let scale = if binding == 5 { 2 } else { 1 };
                let pos = work_area(outputs, i, layout, 0);
                let (w, h) = (wanted.width / scale, wanted.height / scale);
                row.id == wanted.id
                    && row.scale == scale
                    && (row.x, row.y, row.width, row.height) == (pos.x, pos.y, w, h)
                    && self.work_areas[i] == [pos.x, pos.y + THICKNESS, w, h - THICKNESS]
                    && bar.binding == binding
                    && u32::from(bar.source) == row.id
                    && bar.matches_picture(wanted, scale)
                    && bar.presented == cover.map_or(&bar.picture, |digests| &digests[i]).as_str()
            })
    }
}
