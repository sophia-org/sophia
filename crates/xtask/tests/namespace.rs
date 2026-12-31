//! `xtask namespace`, run as its callers run it. The kernel cases need Linux
//! with unprivileged user namespaces, and fail where they are unavailable.
use sophia_conformance::namespace::parse;
use std::ffi::OsString;

fn words(text: &str) -> Vec<OsString> {
    text.split(' ').map(OsString::from).collect()
}

#[test]
fn a_plan_needs_a_root_a_program_and_plain_destinations() {
    let plan = parse(words("--tmpfs / --ro /usr /usr --chdir /usr -- a --ro b")).unwrap();
    assert_eq!(plan.mounts.len(), 2);
    assert_eq!(plan.program, ["a", "--ro", "b"]);
    assert!(!plan.map_root);
    for bad in [
        "-- true",
        "--ro /usr /usr -- true",
        "--dir / -- true",
        "--tmpfs / --",
        "--tmpfs / true",
        "--tmpfs / --ro /usr -- true",
        "--tmpfs / --dir work -- true",
        "--tmpfs / --ro /usr /work/../usr -- true",
        "--tmpfs / --share-net -- true",
        "--tmpfs / --allow-mount -- true",
    ] {
        assert!(parse(words(bad)).is_err(), "{bad}");
    }
}

#[cfg(target_os = "linux")]
mod kernel {
    use std::io::Write as _;
    use std::process::{Command, Output, Stdio};

    const SYSTEM: &str = "--tmpfs / --ro /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib \
                          --symlink usr/lib /lib64 --proc /proc --dev /dev --tmpfs /tmp";

    fn command(options: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .arg("namespace")
            .args(options.split_ascii_whitespace());
        command
    }

    fn shell(options: &str, script: &str) -> Output {
        command(options)
            .args(["--chdir", "/", "--", "sh", "-c", script])
            .output()
            .unwrap()
    }

    #[track_caller]
    fn says(output: &Output, expected: &str) {
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{error}");
        assert_eq!(output.status.code(), Some(0), "{error}");
    }

    #[test]
    fn every_namespace_is_new_and_no_privilege_is_left() {
        let output = shell(
            SYSTEM,
            "for n in mnt net pid user ipc uts; do readlink /proc/self/ns/$n; done
             grep -E '^(Cap(Inh|Prm|Eff|Amb)|NoNewPrivs)' /proc/self/status | tr -s '\\t' ' '
             ls /; test $$ != 1",
        );
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        let mut lines = text.lines();
        for name in ["mnt", "net", "pid", "user", "ipc", "uts"] {
            let ours = std::fs::read_link(format!("/proc/self/ns/{name}")).unwrap();
            assert_ne!(lines.next(), ours.to_str(), "{name}");
        }
        let rest = lines.collect::<Vec<_>>();
        let none = "0000000000000000";
        assert_eq!(
            rest[..5],
            [
                format!("CapInh: {none}"),
                format!("CapPrm: {none}"),
                format!("CapEff: {none}"),
                format!("CapAmb: {none}"),
                "NoNewPrivs: 1".into(),
            ]
        );
        assert_eq!(
            rest[5..],
            ["bin", "dev", "lib", "lib64", "proc", "tmp", "usr"]
        );
    }

    #[test]
    fn binds_keep_their_access_and_the_host_root_can_be_covered() {
        let work = std::env::temp_dir().join(format!("sophia-namespace-{}", std::process::id()));
        std::fs::create_dir_all(work.join("a b")).unwrap();
        std::fs::write(work.join("a b/file"), "host").unwrap();
        let path = work.to_str().unwrap();
        let script =
            "cat '/tmp/work/a b/file'; echo new > '/tmp/work/a b/file' && echo wrote || echo refused
             touch /usr/x 2>/dev/null && echo wrote || echo refused
             ls /tmp | wc -l";
        let system = "--ro / / --proc /proc --dev /dev --tmpfs /tmp";
        says(
            &shell(&format!("{system} --ro {path} /tmp/work"), script),
            "hostrefused\nrefused\n1\n",
        );
        says(
            &shell(&format!("{system} --rw {path} /tmp/work"), script),
            "hostwrote\nrefused\n1\n",
        );
        assert_eq!(std::fs::read(work.join("a b/file")).unwrap(), b"new\n");
        std::fs::remove_dir_all(&work).unwrap();
    }

    #[test]
    fn a_device_works_only_when_it_is_named() {
        let script = "head -c1 /x/zero | wc -c; head -c1 /zero | wc -c";
        let output = shell(
            &format!("{SYSTEM} --ro /dev /x --rw /dev/zero /zero"),
            script,
        );
        assert_eq!(output.stdout, b"0\n1\n", "{output:?}");
    }

    #[test]
    fn status_input_and_environment_pass_through() {
        assert_eq!(shell(SYSTEM, "exit 7").status.code(), Some(7));
        assert_eq!(shell(SYSTEM, "kill -9 $$").status.code(), Some(137));
        let mut child = command(SYSTEM)
            .env("GIVEN", "yes")
            .args(["--chdir", "/", "--", "sh", "-c", "cat; echo $GIVEN"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"input ").unwrap();
        says(&child.wait_with_output().unwrap(), "input yes\n");
    }

    #[test]
    fn what_cannot_be_built_is_never_started() {
        for options in [
            format!("{SYSTEM} --ro /nonexistent /work"),
            format!("{SYSTEM} --ro /usr /bin/sub"),
        ] {
            let output = shell(&options, "echo started");
            assert_eq!(output.status.code(), Some(125), "{output:?}");
            assert!(output.stdout.is_empty());
            assert!(output.stderr.starts_with(b"xtask namespace: "));
        }
        let missing = command(SYSTEM)
            .args(["--chdir", "/", "--", "/nonexistent"])
            .output()
            .unwrap();
        assert_eq!(missing.status.code(), Some(125));
        let direct = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["namespace-init", "--tmpfs", "/", "--", "true"])
            .output()
            .unwrap();
        assert_eq!(direct.status.code(), Some(125));
    }

    #[test]
    fn a_bind_may_cover_a_directory_that_holds_a_mount() {
        let xtask = env!("CARGO_BIN_EXE_xtask");
        let outer = format!("{SYSTEM} --tmpfs /tmp/inside --ro {xtask} /xtask");
        let inner = "/xtask namespace --rw / / --proc /proc --dev /dev --ro /usr /tmp \
                     --chdir / -- sh -c 'test -d /tmp/bin && ! touch /tmp/x && echo covered'";
        says(&shell(&outer, inner), "covered\n");
    }

    /// The kernel escapes such a name in the table that the runner reads.
    #[test]
    fn a_destination_may_hold_a_space_and_a_backslash() {
        let output = command(SYSTEM)
            .args([
                "--ro",
                "/usr",
                r"/tmp/a b\040c",
                "--chdir",
                r"/tmp/a b\040c",
            ])
            .args([
                "--",
                "sh",
                "-c",
                "test -d bin && ! touch x && echo read-only",
            ])
            .output()
            .unwrap();
        says(&output, "read-only\n");
    }

    /// A tool that maps uid 0 itself needs `--map-root` around it.
    #[test]
    fn namespaces_nest_with_and_without_uid_zero() {
        let xtask = env!("CARGO_BIN_EXE_xtask");
        let outer = format!("{SYSTEM} --ro {xtask} /xtask");
        for (root, uid) in [("", rustix::process::getuid().as_raw()), ("--map-root", 0)] {
            let inner = format!("/xtask namespace {SYSTEM} --chdir / -- id -u");
            says(
                &shell(&format!("{outer} {root}"), &format!("id -u; {inner}")),
                &format!("{uid}\n{uid}\n"),
            );
        }
        // Each level can start another one that maps uid 0 again.
        let inner = format!("/xtask namespace {SYSTEM} --map-root --chdir / --");
        let innermost = format!("{inner} grep CapEff /proc/self/status");
        let script = format!("{inner} id -u; {innermost} | tr -s '\\t' ' '");
        says(
            &shell(&format!("{outer} --map-root"), &script),
            "0\nCapEff: 0000000080000000\n",
        );
        // Without --map-root a program that already is uid 0 keeps nothing.
        let plain = format!("/xtask namespace {SYSTEM} --chdir / --");
        let script = format!("{plain} grep -E 'Cap(Prm|Eff|Amb)' /proc/self/status");
        let none = shell(&format!("{outer} --map-root"), &script);
        assert_eq!(
            String::from_utf8_lossy(&none.stdout)
                .matches("0000000000000000")
                .count(),
            3,
            "{none:?}"
        );
        let kept = shell(
            &format!("{SYSTEM} --map-root"),
            "grep CapEff /proc/self/status | tr -s '\\t' ' '",
        );
        says(&kept, "CapEff: 0000000080000000\n");
        let mounts = "mkdir /tmp/m && mount -t tmpfs none /tmp/m && echo mounted
                      mount -o remount,bind,rw /usr 2>/dev/null || echo still read-only";
        says(
            &shell(&format!("{SYSTEM} --map-root --allow-mount"), mounts),
            "mounted\nstill read-only\n",
        );
    }

    #[test]
    fn nothing_outlives_the_program_or_its_caller() {
        let marker = format!("86{:07}", std::process::id());
        says(
            &shell(
                SYSTEM,
                &format!("setsid sleep {marker} >&- 2>&- & echo done"),
            ),
            "done\n",
        );
        gone(&marker);
        let marker = format!("87{:07}", std::process::id());
        let mut child = command(SYSTEM)
            .args(["--chdir", "/", "--", "sleep", &marker])
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !running(&marker) {
            assert!(std::time::Instant::now() < deadline, "never started");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        gone(&marker);
    }

    /// A `sleep` with this argument. The namespace command also carries it.
    fn running(marker: &str) -> bool {
        std::fs::read_dir("/proc").unwrap().flatten().any(|entry| {
            std::fs::read(entry.path().join("cmdline"))
                .is_ok_and(|line| line == format!("sleep\0{marker}\0").as_bytes())
        })
    }

    fn gone(marker: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while running(marker) {
            assert!(std::time::Instant::now() < deadline, "{marker} still runs");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
