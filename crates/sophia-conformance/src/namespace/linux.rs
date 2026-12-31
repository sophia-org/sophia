//! The kernel half: isolation, the root, privilege and process 1.
use super::{Mount, Plan, parse};
use rustix::fs::Mode;
use rustix::mount::{
    MountFlags, MountPropagationFlags, UnmountFlags, mount, mount_bind_recursive, mount_change,
    mount_remount, unmount,
};
use rustix::thread::{
    CapabilitySet, CapabilitySets, clear_ambient_capability_set, set_capabilities, set_no_new_privs,
};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::FileTypeExt as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const OLD: &str = "/old";
const NEW: &str = "/new";

pub(super) fn enter(arguments: Vec<OsString>) -> Result<u8, String> {
    parse(arguments.clone())?;
    let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    command.arg("namespace-init").args(arguments);
    sophia_linux_peer::namespace::isolate(&mut command).map_err(|e| e.to_string())?;
    // The kernel ends everything inside when this process ends. End this one
    // with its caller, so that a killed test leaves nothing behind.
    rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL))
        .map_err(|e| e.to_string())?;
    let status = command
        .status()
        .map_err(|e| format!("cannot isolate: {e}"))?;
    let signal = status.signal().map(|signal| 128 + signal);
    Ok(status.code().or(signal).unwrap_or(1) as u8)
}

pub(super) fn init(arguments: Vec<OsString>) -> Result<u8, String> {
    if std::process::id() != 1 {
        return Err("namespace-init is started only by xtask namespace".into());
    }
    start(&parse(arguments)?)
}

fn start(plan: &Plan) -> Result<u8, String> {
    let cwd = match &plan.chdir {
        Some(directory) => directory.clone(),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    root(&plan.mounts)?;
    std::env::set_current_dir(&cwd).map_err(|e| format!("{}: {e}", cwd.display()))?;
    let kept = if plan.map_root {
        map_root().map_err(|e| format!("cannot map uid 0: {e}"))?;
        if plan.allow_mount {
            CapabilitySet::SETFCAP | CapabilitySet::SYS_ADMIN
        } else {
            CapabilitySet::SETFCAP
        }
    } else {
        CapabilitySet::empty()
    };
    drop_privilege(kept).map_err(|e| format!("cannot drop privilege: {e}"))?;
    let child = Command::new(&plan.program[0])
        .args(&plan.program[1..])
        .spawn()
        .map_err(|e| format!("{:?}: {e}", plan.program[0]))?;
    // Process 1 inherits every orphan. Its own end takes the rest with it.
    loop {
        match rustix::process::wait(rustix::process::WaitOptions::empty()) {
            Ok(Some((pid, status))) if pid.as_raw_nonzero().get() as u32 == child.id() => {
                let signal = status.terminating_signal().map(|signal| 128 + signal);
                let code = status.exit_status().or(signal).unwrap_or(1);
                return Ok(code as u8);
            }
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(e) => return Err(format!("wait: {e}")),
        }
    }
}

/// One more user namespace, where the caller's own ids are 0. Its own mount
/// namespace locks the mounts made so far.
fn map_root() -> std::io::Result<()> {
    let (uid, gid) = (rustix::process::getuid(), rustix::process::getgid());
    if uid.is_root() {
        // Mapping uid 0 again needs CAP_SETFCAP, which isolation did not keep.
        return Err(std::io::Error::other("the caller already is uid 0"));
    }
    nix::sched::unshare(
        nix::sched::CloneFlags::CLONE_NEWUSER | nix::sched::CloneFlags::CLONE_NEWNS,
    )?;
    // Needs --proc /proc in the plan. Without it this fails, and nothing starts.
    std::fs::write("/proc/self/uid_map", format!("0 {uid} 1\n"))?;
    std::fs::write("/proc/self/setgroups", "deny")?;
    std::fs::write("/proc/self/gid_map", format!("0 {gid} 1\n"))
}

fn drop_privilege(kept: CapabilitySet) -> rustix::io::Result<()> {
    // Without this a program run by root would get every capability back.
    set_no_new_privs(true)?;
    clear_ambient_capability_set()?;
    set_capabilities(
        None,
        CapabilitySets {
            effective: kept,
            permitted: kept,
            inheritable: CapabilitySet::empty(),
        },
    )
}

/// Build the root beside the old one, then leave the old one behind.
/// `pivot_root` rather than `chroot`, because the kernel refuses a nested user
/// namespace to a process that was only chrooted.
fn root(mounts: &[Mount]) -> Result<(), String> {
    // Sources are resolved while their links still mean what the caller saw.
    let sources = mounts
        .iter()
        .map(|entry| match entry {
            Mount::Bind(from, ..) => {
                std::fs::canonicalize(from).map_err(|e| format!("{}: {e}", from.display()))
            }
            _ => Ok(PathBuf::new()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let step = |what: &'static str| move |e: rustix::io::Errno| format!("{what}: {e}");
    let private = MountPropagationFlags::PRIVATE | MountPropagationFlags::REC;
    mount_change("/", private).map_err(step("private mounts"))?;
    tmpfs(Path::new("/tmp"))?;
    for name in ["/tmp/old", "/tmp/new"] {
        std::fs::create_dir(name).map_err(|e| format!("{name}: {e}"))?;
    }
    rustix::process::pivot_root("/tmp", "/tmp/old").map_err(step("first pivot"))?;
    std::env::set_current_dir("/").map_err(|e| e.to_string())?;
    for (entry, source) in mounts.iter().zip(&sources) {
        place(entry, source).map_err(|e| format!("{entry:?}: {e}"))?;
    }
    unmount(OLD, UnmountFlags::DETACH).map_err(step("old root"))?;
    std::env::set_current_dir(NEW).map_err(|e| e.to_string())?;
    rustix::process::pivot_root(".", ".").map_err(step("second pivot"))?;
    unmount(".", UnmountFlags::DETACH).map_err(step("staging root"))?;
    std::env::set_current_dir("/").map_err(|e| e.to_string())
}

fn below(base: &str, path: &Path) -> PathBuf {
    Path::new(base).join(path.strip_prefix("/").unwrap_or(path))
}

/// Create a missing destination. Refuse one reached through a link, which
/// would name another place than the caller asked for.
fn target(path: &Path, directory: bool) -> Result<PathBuf, String> {
    let at = below(NEW, path);
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    if directory {
        std::fs::create_dir_all(&at).map_err(io)?;
    } else {
        std::fs::create_dir_all(at.parent().ok_or("no parent")?).map_err(io)?;
        if std::fs::symlink_metadata(&at).is_err() {
            std::fs::File::create_new(&at).map_err(io)?;
        }
    }
    if std::fs::canonicalize(&at).map_err(io)? != at {
        return Err(format!("{} leads through a link", path.display()));
    }
    Ok(at)
}

fn place(entry: &Mount, source: &Path) -> Result<(), String> {
    match entry {
        Mount::Bind(_, to, writable) => {
            let from = below(OLD, source);
            let at = target(to, from.is_dir())?;
            mount_bind_recursive(&from, &at).map_err(|e| e.to_string())?;
            let device = std::fs::metadata(&at).is_ok_and(|meta| meta.file_type().is_char_device());
            restrict(&at, *writable, device)
        }
        Mount::Tmpfs(to) => tmpfs(&target(to, true)?),
        Mount::Dir(to) => target(to, true).map(drop),
        Mount::Symlink(link, to) => {
            let at = below(NEW, to);
            std::os::unix::fs::symlink(link, at).map_err(|e| e.to_string())
        }
        Mount::Proc(to) => {
            let flags = MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC;
            mount("proc", target(to, true)?, "proc", flags, None).map_err(|e| e.to_string())
        }
        Mount::Dev(to) => devices(&target(to, true)?),
    }
}

fn tmpfs(at: &Path) -> Result<(), String> {
    let flags = MountFlags::NOSUID | MountFlags::NODEV;
    mount("tmpfs", at, "tmpfs", flags, Some(c"mode=0755"))
        .map_err(|e| format!("tmpfs on {}: {e}", at.display()))
}

fn devices(at: &Path) -> Result<(), String> {
    let error = |e: std::io::Error| e.to_string();
    tmpfs(at)?;
    for name in ["null", "zero", "full", "random", "urandom", "tty"] {
        std::fs::File::create_new(at.join(name)).map_err(error)?;
        mount_bind_recursive(Path::new(OLD).join("dev").join(name), at.join(name))
            .map_err(|e| format!("{name}: {e}"))?;
    }
    for (link, name) in [
        ("/proc/self/fd", "fd"),
        ("/proc/self/fd/0", "stdin"),
        ("/proc/self/fd/1", "stdout"),
        ("/proc/self/fd/2", "stderr"),
        ("pts/ptmx", "ptmx"),
    ] {
        std::os::unix::fs::symlink(link, at.join(name)).map_err(error)?;
    }
    std::fs::create_dir(at.join("shm")).map_err(error)?;
    rustix::fs::chmod(at.join("shm"), Mode::from_raw_mode(0o1777)).map_err(|e| e.to_string())?;
    std::fs::create_dir(at.join("pts")).map_err(error)?;
    mount(
        "devpts",
        at.join("pts"),
        "devpts",
        MountFlags::NOSUID | MountFlags::NOEXEC,
        Some(c"newinstance,ptmxmode=0666,mode=620"),
    )
    .map_err(|e| format!("pts: {e}"))
}

/// A bind keeps the flags of its source, also on the mounts below it, and a
/// remount replaces them all. So read each one's flags and only add to them.
/// A device stays usable only when it is what the caller named.
fn restrict(at: &Path, writable: bool, device: bool) -> Result<(), String> {
    let table = std::fs::read(Path::new(OLD).join("proc/self/mountinfo"))
        .map_err(|e| format!("mountinfo: {e}"))?;
    let mut found = false;
    for (id, point, kept) in mountinfo(&table) {
        // The table also lists mounts that this one now covers. Their paths
        // lead somewhere else, or nowhere, for the program as well.
        if !point.starts_with(at) || mount_id(&point) != Some(id) {
            continue;
        }
        let mut flags = kept | MountFlags::BIND | MountFlags::NOSUID;
        if !device {
            flags |= MountFlags::NODEV;
        }
        if !writable {
            flags |= MountFlags::RDONLY;
        }
        mount_remount(&point, flags, c"")
            .map_err(|e| format!("restrict {}: {e}", point.display()))?;
        found |= point == at;
    }
    found
        .then_some(())
        .ok_or_else(|| format!("no mount at {}", at.display()))
}

fn mount_id(point: &Path) -> Option<u64> {
    use rustix::fs::{AtFlags, CWD, StatxFlags, statx};
    let flags = AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT;
    let found = statx(CWD, point, flags, StatxFlags::MNT_ID).ok()?;
    Some(found.stx_mnt_id)
}

/// Id, mount point and per-mount flags of each line of proc_pid_mountinfo(5).
fn mountinfo(table: &[u8]) -> Vec<(u64, PathBuf, MountFlags)> {
    table
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            let mut fields = line.split(|byte| *byte == b' ');
            let id = std::str::from_utf8(fields.next()?).ok()?.parse().ok()?;
            let mut fields = fields.skip(3);
            let point = PathBuf::from(OsString::from_vec(unescape(fields.next()?)));
            let flags = fields.next()?.split(|byte| *byte == b',').fold(
                MountFlags::empty(),
                |flags, name| {
                    flags
                        | match name {
                            b"ro" => MountFlags::RDONLY,
                            b"nosuid" => MountFlags::NOSUID,
                            b"nodev" => MountFlags::NODEV,
                            b"noexec" => MountFlags::NOEXEC,
                            b"noatime" => MountFlags::NOATIME,
                            b"nodiratime" => MountFlags::NODIRATIME,
                            b"relatime" => MountFlags::RELATIME,
                            b"nosymfollow" => MountFlags::NOSYMFOLLOW,
                            _ => MountFlags::empty(),
                        }
                },
            );
            Some((id, point, flags))
        })
        .collect()
}

/// The kernel writes space, tab, newline and backslash as `\ooo`.
fn unescape(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut rest = field;
    while let [first, tail @ ..] = rest {
        let octal = (*first == b'\\')
            .then(|| tail.get(..3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        out.push(octal.unwrap_or(*first));
        rest = if octal.is_some() { &tail[3..] } else { tail };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mountinfo_keeps_flags_and_unescapes_the_mount_point() {
        let line = br"36 35 98:0 /mnt1 /mnt\0402\134x ro,noexec,relatime master:1 - ext3 /dev/r rw";
        let flags = MountFlags::RDONLY | MountFlags::NOEXEC | MountFlags::RELATIME;
        assert_eq!(mountinfo(line), [(36, PathBuf::from(r"/mnt 2\x"), flags)]);
        assert_eq!(mountinfo(b"\nshort line\n"), []);
    }
}
