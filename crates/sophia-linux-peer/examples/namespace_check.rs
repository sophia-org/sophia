//! Fixed Linux guest and host checks through the desktop namespace launcher.
//! There is no arbitrary mount language or inherited environment here.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use sophia_linux_peer::namespace::Namespace;
    use std::{env, fs, path::Path, process::Command};
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let self_path = env::current_exe()?;
    if args == ["--inside"] {
        let status = fs::read_to_string("/proc/self/status")?;
        if std::process::id() != 1
            || !status.contains("NoNewPrivs:\t1")
            || !status.contains("CapEff:\t0000000000000000")
            || fs::read_to_string("/proc/sys/kernel/hostname")? != "sophia-check\n"
            || Path::new("/etc/passwd").try_exists()?
            || Path::new("/dev/dri").try_exists()?
        {
            return Err("guest namespace admission failed".into());
        }
        fs::write("/tmp/ready", "ok")?;
        return Ok(());
    }

    let mut root = Namespace::new("sophia-check", Path::new("/tmp"))?;
    root.desktop()?;
    for name in ["/usr", "/nix/store", "/etc/ld.so.cache"] {
        let path = Path::new(name);
        if name == "/usr" || path.try_exists()? {
            root.bind(path, path, false)?;
        }
    }
    let mut child = match args.as_slice() {
        [mode] if mode == "--smoke" => {
            if !self_path.starts_with("/usr") {
                root.bind(&self_path, &self_path, false)?;
            }
            let mut child = Command::new(self_path);
            child.env_clear().arg("--inside");
            child
        }
        [mode, work] if mode == "--clipboard" => {
            root.bind(Path::new(work), Path::new("/tmp/work"), true)?;
            let mut child = Command::new("/usr/bin/python3");
            child
                .env_clear()
                .env("DISPLAY", ":99")
                .env("HOME", "/tmp")
                .env("XAUTHORITY", "/tmp/absent")
                .args(["-B", "/tmp/work/clipboard_check.py", "--inside"]);
            child
        }
        [mode, run, binary, node, dev, inode, rdev] if mode == "--render" => {
            let run = Path::new(run);
            let node = Path::new(node);
            let Some(digits) = node
                .to_str()
                .and_then(|s| s.strip_prefix("/dev/dri/renderD"))
            else {
                return Err("expected a render node".into());
            };
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err("invalid render node".into());
            }
            let id = (
                dev.to_str().ok_or("dev")?.parse()?,
                inode.to_str().ok_or("inode")?.parse()?,
                rdev.to_str().ok_or("rdev")?.parse()?,
            );
            root.device(node, node, id)?;
            root.bind(Path::new("/sys"), Path::new("/sys"), false)?;
            root.bind(&run.join("runner.py"), Path::new("/work/runner.py"), false)?;
            root.bind(
                &run.join("config.json"),
                Path::new("/work/config.json"),
                false,
            )?;
            root.bind(Path::new(binary), Path::new("/work/test"), false)?;
            root.bind(&run.join("artifacts"), Path::new("/results"), true)?;
            let mut child = Command::new("/usr/bin/python3");
            child
                .env_clear()
                .env("HOME", "/home/test")
                .env("XDG_RUNTIME_DIR", "/run/test")
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .env("SOPHIA_TEST_RENDER_NODE", node)
                .env("RUST_TEST_THREADS", "1")
                .args(["-B", "/work/runner.py", "--inside"]);
            child
        }
        _ => return Err("expected a guest, clipboard or render-node check".into()),
    };
    child.env("PATH", "/usr/bin:/bin").env("LANG", "C.UTF-8");
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut child);
    root.install(&mut child)?;
    let status = child.status()?;
    std::process::exit(status.code().unwrap_or(125))
}

#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn main() {
    eprintln!("namespace checks require Linux x86-64 or ARM64");
    std::process::exit(125)
}
