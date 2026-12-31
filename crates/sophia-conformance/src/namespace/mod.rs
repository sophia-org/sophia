//! `xtask namespace`: private namespaces for test and measurement tools.
//!
//! NOT A SECURITY BOUNDARY FOR ROLES. Protected launches have their own fixed
//! policy in `sophia-linux-peer`. This one takes a mount list from a trusted
//! runner, may start from the host's root and may be nested. It exists so that
//! a test cannot reach the operator's display, sockets, devices or network by
//! accident, and so that no process outlives it.
//!
//! The command runs twice. The first run replaces itself with a monitor whose
//! child is the second run: process 1 of new namespaces, with `CAP_SYS_ADMIN`
//! there and nothing else. That one builds the root, drops the capability,
//! starts the program and collects orphans until the program ends.
//!
//! The environment and descriptors pass through unchanged, so the caller
//! clears and delegates them. The exit status is the program's, 128 + N for
//! signal N, or 125 when the program was never started.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};

#[cfg(target_os = "linux")]
mod linux;

pub const USAGE: &str =
    "xtask namespace MOUNT... [--map-root [--allow-mount]] [--chdir DIR] -- PROGRAM [ARGUMENT...]
  the first MOUNT gives the root: --tmpfs / | --ro / / | --rw / /
  then, in order: --ro SRC DST | --rw SRC DST | --tmpfs DST | --dir DST
                  --symlink TARGET DST | --proc DST | --dev DST
  --map-root runs the program as uid 0 with CAP_SETFCAP, so that it can map
  uid 0 again in a namespace of its own
  --allow-mount also keeps CAP_SYS_ADMIN, over a mount namespace of its own";

/// Neither the program's own failure nor a signal.
const NOT_STARTED: u8 = 125;

#[derive(Debug, PartialEq)]
pub enum Mount {
    Bind(PathBuf, PathBuf, bool),
    Tmpfs(PathBuf),
    Dir(PathBuf),
    Symlink(PathBuf, PathBuf),
    Proc(PathBuf),
    Dev(PathBuf),
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub mounts: Vec<Mount>,
    pub chdir: Option<PathBuf>,
    pub map_root: bool,
    pub allow_mount: bool,
    pub program: Vec<OsString>,
}

pub fn parse(arguments: Vec<OsString>) -> Result<Plan, String> {
    let mut mounts = Vec::new();
    let mut chdir = None;
    let mut map_root = false;
    let mut allow_mount = false;
    let mut rest = arguments.into_iter();
    loop {
        let flag = rest.next().ok_or("missing -- and a program")?;
        let mut path = || {
            rest.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{flag:?} needs another argument"))
        };
        mounts.push(match flag.to_str() {
            Some("--ro") => Mount::Bind(path()?, absolute(path()?)?, false),
            Some("--rw") => Mount::Bind(path()?, absolute(path()?)?, true),
            Some("--tmpfs") => Mount::Tmpfs(absolute(path()?)?),
            Some("--dir") => Mount::Dir(absolute(path()?)?),
            Some("--symlink") => Mount::Symlink(path()?, absolute(path()?)?),
            Some("--proc") => Mount::Proc(absolute(path()?)?),
            Some("--dev") => Mount::Dev(absolute(path()?)?),
            Some("--chdir") => {
                chdir = Some(absolute(path()?)?);
                continue;
            }
            Some("--map-root") => {
                map_root = true;
                continue;
            }
            Some("--allow-mount") => {
                allow_mount = true;
                continue;
            }
            Some("--") => break,
            _ => return Err(format!("unknown option {flag:?}\n{USAGE}")),
        });
    }
    if allow_mount && !map_root {
        return Err(format!("--allow-mount needs --map-root\n{USAGE}"));
    }
    let root = Path::new("/");
    if !matches!(mounts.first(), Some(Mount::Bind(_, to, _) | Mount::Tmpfs(to)) if to == root) {
        return Err(format!("the first mount must give the root\n{USAGE}"));
    }
    let program = rest.collect::<Vec<_>>();
    if program.is_empty() {
        return Err("missing program".into());
    }
    Ok(Plan {
        mounts,
        chdir,
        map_root,
        allow_mount,
        program,
    })
}

fn absolute(path: PathBuf) -> Result<PathBuf, String> {
    let plain = path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    plain
        .then_some(path)
        .ok_or_else(|| "a destination must be absolute, without . or ..".into())
}

/// This program's own namespace command, never one found through `PATH`.
pub fn command() -> Result<Command, String> {
    let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    command.arg("namespace");
    Ok(command)
}

/// Runs `namespace` or its second half, and returns the status to exit with.
pub fn run(half: &str, arguments: Vec<OsString>) -> ExitCode {
    #[cfg(target_os = "linux")]
    let result = match half {
        "namespace" => linux::enter(arguments),
        _ => linux::init(arguments),
    };
    #[cfg(not(target_os = "linux"))]
    let result: Result<u8, String> =
        parse(arguments).and(Err(format!("{half} needs Linux namespaces")));
    match result {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("xtask namespace: {error}");
            ExitCode::from(NOT_STARTED)
        }
    }
}
