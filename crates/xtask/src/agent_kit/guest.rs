//! Host-selected, disposable Linux fixtures for role files outside the WM agent's grants.
//! The client executables and guest builders must come from the trusted operator.
use super::{USAGE, disposable};
use serde::Deserialize;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

const RESULT: &str = "SOPHIA_AGENT_RESULT ";
const MAX_TRANSCRIPT: usize = 4 * 1024 * 1024;

#[derive(Debug, Deserialize, Eq, PartialEq)]
struct Output {
    id: u32,
    width: u32,
    height: u32,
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
                for (placed, target) in placements.iter().zip(outputs.iter().rev()) {
                    if placed.output != target.id
                        || placed.width != target.width
                        || placed.reserved != 24
                        || placed.other.output != 3 - target.id
                        || placed.other.reserved != 0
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
                    {
                        return Err(format!(
                            "{expected} did not confirm refusal and resize recovery"
                        ));
                    }
                }
            }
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
    NativeWindows {
        max_slot_bytes: u64,
        clients: [Client; 2],
    },
}

#[derive(Deserialize)]
struct Placement {
    output: u32,
    width: u32,
    reserved: u32,
    other: Other,
}

#[derive(Deserialize)]
struct Other {
    output: u32,
    reserved: u32,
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
    resize: String,
    shrunk: bool,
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
    check.receipt(&transcript).map(str::to_owned)
}

fn capture(command: &mut Command) -> Result<Vec<u8>, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("start guest check: {e}"))?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .expect("piped stdout")
        .take((MAX_TRANSCRIPT + 1) as u64)
        .read_to_end(&mut bytes);
    let status = child
        .wait()
        .map_err(|e| format!("wait for guest check: {e}"))?;
    if bytes.len() > MAX_TRANSCRIPT {
        return Err("guest transcript exceeded 4 MiB".into());
    }
    read.map_err(|e| format!("read guest check: {e}"))?;
    if !status.success() {
        return Err(format!("guest check failed ({status})"));
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "../../tests/support/agent_kit_guest.rs"]
mod tests;
