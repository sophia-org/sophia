//! Host-selected, disposable Linux fixtures for role files outside the WM agent's grants.
//! The client executables and guest builders must come from the trusted operator.
use super::{USAGE, bar_matrix, disposable};
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use serde::Deserialize;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

const RESULT: &str = "SOPHIA_AGENT_RESULT ";
const MAX_TRANSCRIPT: usize = 4 * 1024 * 1024;

#[derive(Debug, Deserialize, Eq, PartialEq)]
pub(super) struct Output {
    pub id: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Deserialize, PartialEq)]
pub(super) struct WorkArea {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub(super) fn work_area(
    outputs: &[Output; 2],
    index: usize,
    direction: &str,
    top: u32,
) -> WorkArea {
    let (x, y) = match (index, direction) {
        (1, "horizontal") => (outputs[0].width, 0),
        (1, "vertical") => (0, outputs[0].height),
        _ => (0, 0),
    };
    WorkArea {
        x,
        y: y + top,
        width: outputs[index].width,
        height: outputs[index].height - top,
    }
}

fn output(id: u32, text: &str) -> Result<Output, String> {
    let invalid = || format!("output {id} requires WIDTHxHEIGHT in 320..3840 by 240..2160");
    let (width, height) = text.split_once('x').ok_or_else(invalid)?;
    let width = width.parse().map_err(|_| invalid())?;
    let height = height.parse().map_err(|_| invalid())?;
    if !(320..=3840).contains(&width)
        || !(240..=2160).contains(&height)
        || text != format!("{width}x{height}")
    {
        return Err(invalid());
    }
    Ok(Output { id, width, height })
}

fn executable(name: &str) -> Result<(), String> {
    let path = Path::new(name);
    if path.is_absolute()
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    {
        return Ok(());
    }
    Err("expected an absolute path to a trusted executable file".into())
}

enum Check<'a> {
    Bar {
        outputs: [Output; 2],
        layout: &'a str,
    },
    BarMatrix {
        scenario: &'a str,
        profile: bar_matrix::Profile,
        outputs: [Output; 2],
        layout: &'a str,
    },
    NativeWindows,
}

impl<'a> Check<'a> {
    fn parse(args: &'a [String]) -> Result<Self, String> {
        match args {
            [flag, client, a, b, layout]
                if flag == "--bar" && matches!(layout.as_str(), "horizontal" | "vertical") =>
            {
                executable(client)?;
                Ok(Self::Bar {
                    outputs: [output(1, a)?, output(2, b)?],
                    layout,
                })
            }
            [flag, scenario, profile, c, rust, a, b, layout]
                if flag == "--bar-matrix"
                    && c != rust
                    && matches!(layout.as_str(), "horizontal" | "vertical") =>
            {
                let profile = bar_matrix::Profile::parse(profile).ok_or(USAGE)?;
                let outputs = [output(1, a)?, output(2, b)?];
                bar_matrix::validate_request(scenario, profile, &outputs[1])?;
                executable(c)?;
                executable(rust)?;
                Ok(Self::BarMatrix {
                    scenario,
                    profile,
                    outputs,
                    layout,
                })
            }
            [flag, c, rust] if flag == "--native-windows" && c != rust => {
                executable(c)?;
                executable(rust)?;
                Ok(Self::NativeWindows)
            }
            _ => Err(USAGE.into()),
        }
    }

    fn launcher(&self) -> (&'static str, &'static str) {
        match self {
            Self::Bar { .. } => ("launcher.sh", "--agent-bar"),
            Self::BarMatrix { .. } => ("launcher.sh", "--bar-matrix"),
            Self::NativeWindows => ("applications.sh", "--agent-windows"),
        }
    }

    fn receipt<'b>(&self, transcript: &'b [u8]) -> Result<&'b str, String> {
        let log = std::str::from_utf8(transcript).map_err(|_| "invalid guest output")?;
        let mut results = log.lines().filter_map(|line| line.strip_prefix(RESULT));
        let json = results.next().ok_or("missing guest receipt")?;
        if results.next().is_some()
            || log
                .lines()
                .last()
                .and_then(|line| line.strip_prefix(RESULT))
                != Some(json)
        {
            return Err("expected exactly one final guest receipt".into());
        }
        let reply: Receipt = serde_json::from_str(json).map_err(|_| "invalid guest receipt")?;
        if reply.desktop != "disposable" || !reply.stopped || !reply.groups_empty {
            return Err("guest did not confirm clean shutdown and empty process groups".into());
        }
        match (self, reply.case) {
            (
                Self::Bar { outputs, layout },
                Case::Bar {
                    outputs: seen,
                    layout: direction,
                    revision: 20,
                    placements,
                    output_bindings,
                    loss,
                },
            ) if *outputs == seen && *layout == direction => {
                if output_bindings != "unavailable"
                    || loss.output != 2
                    || loss.bar_on_1 != "kept"
                    || loss.bar_on_2 != "disconnected"
                {
                    return Err("unexpected revision 20 binding or output loss result".into());
                }
                for (placed, index) in placements.iter().zip([1, 0]) {
                    let target = &outputs[index];
                    let (requested, connector) =
                        [("unplugged", "DP-2"), ("HDMI-A-2", "HDMI-A-2")][index];
                    if placed.output != target.id
                        || placed.requested != requested
                        || placed.connector != connector
                        || placed.width != target.width
                        || placed.reserved != 24
                        || placed.other.output != 3 - target.id
                        || placed.other.reserved != 0
                        || placed.primary != 1
                        || placed.supplied_flips != 1
                        || placed.work_area != work_area(outputs, index, layout, 24)
                        || placed.other.work_area != work_area(outputs, 1 - index, layout, 0)
                    {
                        return Err(
                            "bar placement or reservation differs from the requested output".into(),
                        );
                    }
                }
            }
            (
                Self::NativeWindows,
                Case::NativeWindows {
                    max_slot_bytes: 4_194_304,
                    clients,
                },
            ) => {
                for (client, expected) in clients.iter().zip(["colour-c", "colour-rs"]) {
                    if client.name != expected
                        || client.initial != "budget"
                        || client.resize != "preserved"
                        || !client.shrunk
                        || client.frames != [[540, 352], [540, 352], [480, 300]]
                        || client.refused_size != [1266, 1396]
                        || client.outstanding_bytes.initial != 0
                        || client.outstanding_bytes.resize != 765_952
                    {
                        return Err(format!(
                            "{expected} did not confirm refusal and resize recovery"
                        ));
                    }
                }
            }
            (
                Self::BarMatrix {
                    scenario,
                    profile,
                    outputs,
                    layout,
                },
                Case::BarMatrix(result),
            ) => result.check(scenario, *profile, outputs, layout)?,
            _ => return Err("guest result does not match the requested check".into()),
        }
        Ok(json)
    }
}

#[derive(Deserialize)]
struct Receipt {
    desktop: String,
    stopped: bool,
    groups_empty: bool,
    #[serde(flatten)]
    case: Case,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
enum Case {
    Bar {
        outputs: [Output; 2],
        layout: String,
        revision: u32,
        placements: [Placement; 2],
        output_bindings: String,
        loss: Loss,
    },
    BarMatrix(bar_matrix::Matrix),
    NativeWindows {
        max_slot_bytes: u64,
        clients: [Client; 2],
    },
}

#[derive(Deserialize)]
struct Placement {
    output: u32,
    requested: String,
    connector: String,
    width: u32,
    reserved: u32,
    primary: u32,
    work_area: WorkArea,
    supplied_flips: u32,
    other: Other,
}

#[derive(Deserialize)]
struct Other {
    output: u32,
    reserved: u32,
    work_area: WorkArea,
}

#[derive(Deserialize)]
struct Loss {
    output: u32,
    bar_on_1: String,
    bar_on_2: String,
}

#[derive(Deserialize)]
struct Client {
    name: String,
    initial: String,
    // The events file might not yet be open. Require the observation in
    // both cases and let the guest checker verify the corresponding records.
    #[serde(rename = "end_observed")]
    _end_observed: bool,
    resize: String,
    shrunk: bool,
    frames: [[u32; 2]; 3],
    refused_size: [u32; 2],
    outstanding_bytes: Charges,
}

#[derive(Deserialize)]
struct Charges {
    initial: u64,
    resize: u64,
}

pub(super) fn run(
    repo: &Path,
    args: &[String],
    mut report: impl FnMut(&str),
) -> Result<String, String> {
    let check = Check::parse(args)?;
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("these guest checks require Linux x86-64 with KVM".into());
    }
    if std::env::var_os("CARGO_TARGET_DIR").is_none_or(|dir| dir.is_empty()) {
        return Err("run under cargo-slot sophia".into());
    }
    let (script, flag) = check.launcher();
    report(&format!(
        "agent-kit checkout {} disposable KVM guest",
        args[0]
    ));
    let mut command = Command::new("timeout");
    disposable(&mut command)
        .current_dir(repo)
        .args(["-k", "10s", "900s", "bash"])
        .arg(repo.join("tools/probes/t461/linux/pull").join(script))
        .arg(flag)
        .args(&args[1..])
        .env("SOPHIA_AGENT_KIT_SLOT", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1");
    let transcript = capture(&mut command)?;
    check
        .receipt(&transcript)
        .map(str::to_owned)
        .map_err(|error| format!("{error}\n{}", diagnostic_tail(&transcript)))
}

fn diagnostic_tail(bytes: &[u8]) -> String {
    let tail = &bytes[bytes.len().saturating_sub(4096)..];
    String::from_utf8_lossy(tail)
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}

fn capture(command: &mut Command) -> Result<Vec<u8>, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("start guest check: {e}"))?;
    let mut bytes = Vec::new();
    let read = read_transcript(&mut child, &mut bytes);
    let status = child
        .wait()
        .map_err(|e| format!("wait for guest check: {e}"))?;
    read.map_err(|e| format!("read guest check: {e}\n{}", diagnostic_tail(&bytes)))?;
    if !status.success() {
        return Err(format!(
            "guest check failed ({status})\n{}",
            diagnostic_tail(&bytes)
        ));
    }
    Ok(bytes)
}

fn read_transcript(child: &mut std::process::Child, bytes: &mut Vec<u8>) -> std::io::Result<()> {
    // A descendant may inherit stdout and outlive the timed command. Drain
    // what was written before exit and require EOF without waiting on it.
    let mut pipe = child.stdout.take().expect("piped stdout");
    fcntl_setfl(&pipe, fcntl_getfl(&pipe)? | OFlags::NONBLOCK)?;
    let mut block = [0; 16384];
    loop {
        let exited = child.try_wait()?.is_some();
        match pipe.read(&mut block) {
            Ok(0) => return Ok(()),
            Ok(n) if bytes.len() + n > MAX_TRANSCRIPT => {
                return Err(std::io::Error::other("guest transcript exceeded 4 MiB"));
            }
            Ok(n) => bytes.extend_from_slice(&block[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if exited {
                    return Err(std::io::Error::other("guest left stdout open"));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}
#[path = "../../tests/support/agent_kit_guest.rs"]
mod tests;
