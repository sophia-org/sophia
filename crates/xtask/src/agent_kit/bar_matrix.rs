//! The result of `agent-kit --bar-matrix`. The guest's checker judges each
//! measurement. This holds the result to what the caller asked for.
use super::guest::{Output, WorkArea, work_area};
use serde::Deserialize;

const THICKNESS: u32 = 24;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Profile {
    /// Revision 20 on one output, with the output bindings compiled in.
    Legacy,
    /// The same without them.
    LegacyOff,
    Base,
    Pointer,
}

impl Profile {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "legacy" => Self::Legacy,
            "legacy-off" => Self::LegacyOff,
            "base" => Self::Base,
            "pointer" => Self::Pointer,
            _ => return None,
        })
    }

    fn welcome(self) -> (u32, &'static str) {
        match self {
            Self::Legacy | Self::LegacyOff => (20, "0x70040783"),
            Self::Base => (22, "0x430040783"),
            Self::Pointer => (22, "0x470040783"),
        }
    }

    fn bars(self) -> usize {
        match self {
            Self::Legacy | Self::LegacyOff => 1,
            Self::Base | Self::Pointer => 2,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Matrix {
    scenario: String,
    profile: Profile,
    layout: String,
    outputs: [Output; 2],
    clients: [Client; 2],
    cases: Vec<String>,
    not_run: Vec<String>,
    held_request: bool,
}

#[derive(Deserialize)]
struct Client {
    client: String,
    launches: u32,
    revision: u32,
    capabilities: String,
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

impl Matrix {
    pub fn check(
        &self,
        profile: Profile,
        outputs: &[Output; 2],
        layout: &str,
    ) -> Result<(), String> {
        if self.scenario != "fixed"
            || self.profile != profile
            || self.layout != layout
            || self.outputs != *outputs
        {
            return Err("guest ran another bar matrix than the one requested".into());
        }
        let several = profile.bars() == 2;
        let mut expected = if !several {
            vec!["m29"]
        } else if (outputs[0].width, outputs[0].height) == (outputs[1].width, outputs[1].height) {
            vec!["m01"]
        } else {
            vec!["m02"]
        };
        if several && layout == "vertical" {
            expected.push("m03");
        }
        if several {
            expected.push("m21");
        }
        let left: Vec<_> = (1..=33)
            .map(|n| format!("m{n:02}"))
            .filter(|case| !expected.contains(&case.as_str()))
            .collect();
        if self.cases != expected || self.not_run != left || self.held_request != several {
            return Err("guest result claims other matrix rows than this run covers".into());
        }
        for (client, name) in self.clients.iter().zip(["c", "rust"]) {
            if client.client != name || !client.served(profile, outputs, layout) {
                return Err(format!("{name} client did not hold the bars it must"));
            }
        }
        Ok(())
    }
}

impl Client {
    fn served(&self, profile: Profile, outputs: &[Output; 2], layout: &str) -> bool {
        let count = profile.bars();
        let several = count == 2;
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
            && self.launches == 1
            && (self.revision, self.capabilities.as_str()) == profile.welcome()
            && self.bars.iter().zip(outputs).all(|(bar, output)| {
                bar.output == output.id
                    && (bar.width, bar.height) == (output.width, THICKNESS)
                    && !bar.picture.is_empty()
                    && bar.picture == bar.presented
            })
            && self.work_areas.iter().enumerate().all(|(n, area)| {
                let [x, y, width, height] = *area;
                let top = if n < count { THICKNESS } else { 0 };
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
