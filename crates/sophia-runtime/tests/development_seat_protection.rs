//! Exercise the production namespace inside the development seat filter.
//! No PAM, Session, device or host-root operation.
use std::process::Command;
use std::time::{Duration, Instant};

use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath, SupervisedProcessKind, SupervisorCommand,
};

#[test]
fn the_development_filter_allows_an_ordinary_namespace_launch() {
    let scratch = std::env::temp_dir().join(format!("development-entry-{}", std::process::id()));
    std::fs::create_dir(&scratch).unwrap();
    let entry = scratch.join("scope-exec");
    let built = Command::new("cc")
        .current_dir("../../tools")
        .args([
            "-std=c11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-I",
            "development_seat",
            "tests/development_seat_entry.c",
            "development_seat/restrict.c",
            "-o",
        ])
        .arg(&entry)
        .status()
        .unwrap();
    assert!(built.success());
    let result = Command::new(entry)
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "an_ordinary_protected_child_runs_under_development_restrictions",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .unwrap();
    std::fs::remove_dir_all(scratch).unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}

#[test]
#[ignore = "child of the_development_filter_allows_an_ordinary_namespace_launch"]
fn an_ordinary_protected_child_runs_under_development_restrictions() {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    assert!(status.lines().any(|line| line == "NoNewPrivs:\t1"));
    assert!(status.lines().any(|line| line == "Seccomp:\t2"));
    let evidence = std::env::temp_dir().join(format!(
        "sophia-development-protection-{}",
        std::process::id()
    ));
    // Exclusive creation: a stale run refuses rather than overwriting it.
    std::fs::create_dir(&evidence).unwrap();
    let domain = ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::SpatialPolicy])
        .unwrap()
        .path(ProtectionPath::read_write_at(&evidence, "/evidence"))
        .unwrap();
    let script = r"
import errno, fcntl, os, pathlib, socket, struct, sys
assert os.readlink('/proc/self/ns/net') != sys.argv[2], 'child net namespace must be private'
interfaces = [line.split(':')[0].strip() for line in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:]]
assert interfaces == ['lo'], interfaces
with socket.socket(socket.AF_UNIX) as query:
    flags = struct.unpack_from('H', fcntl.ioctl(query, 0x8913, struct.pack('16sH', b'lo', 0)), 16)[0]
assert flags & 1 == 0, 'private loopback must stay down'
for family in (socket.AF_INET, socket.AF_NETLINK):
    try: socket.socket(family, socket.SOCK_DGRAM, 0)
    except OSError as error: assert error.errno == errno.EPERM, error
    else: raise AssertionError('nested child bypassed parent filter')
assert os.getpid() == 1
for hidden in ('/dev/dri', '/dev/input', '/run/dbus/system_bus_socket'):
    assert not pathlib.Path(hidden).exists()
pathlib.Path(sys.argv[1]).write_text('protected')
";
    let mut supervisor = ProcessSupervisor::new(
        SupervisedProcessKind::WindowManager,
        ProcessLaunchSpec::new("/usr/bin/python3")
            .arg("-I")
            .arg("-B")
            .arg("-c")
            .arg(script)
            .arg("/evidence/result")
            .arg(
                std::fs::read_link("/proc/self/ns/net")
                    .unwrap()
                    .into_os_string(),
            )
            .protection_domain(domain),
    );
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::WindowManager,
            delay: Duration::ZERO,
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while supervisor.poll().unwrap().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        supervisor.child_id().is_none(),
        "protected child was reaped"
    );
    assert_eq!(
        std::fs::read_to_string(evidence.join("result")).unwrap(),
        "protected"
    );
    std::fs::remove_dir_all(evidence).unwrap();
}
