//! The panel source pair is a single, exclusive companion of a shell launch.
use super::*;
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt as _;

const BYTES: u64 = 4 << 20;
const SEALS: SealFlags = SealFlags::GROW
    .union(SealFlags::SHRINK)
    .union(SealFlags::SEAL);

fn file(bytes: u64, seals: SealFlags) -> File {
    let fd = memfd_create(
        "test-panel",
        MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
    )
    .unwrap();
    let file = File::from(fd);
    file.set_len(bytes).unwrap();
    fcntl_add_seals(&file, seals).unwrap();
    file
}

#[test]
fn both_sources_must_be_distinct_fixed_writable_files() {
    let (_, channel) = LaunchChannel::reserve(1).unwrap();
    let good = file(BYTES, SEALS);
    let other = file(BYTES, SEALS);
    channel.check_panel_sources([&good, &other]).unwrap();
    assert!(channel.check_panel_sources([&good, &good]).is_err());
    for bad in [
        good.try_clone().unwrap(),
        File::open(format!("/proc/self/fd/{}", other.as_raw_fd())).unwrap(),
        file(BYTES - 1, SEALS),
        file(BYTES + 1, SEALS),
        file(BYTES, SEALS - SealFlags::GROW),
        file(BYTES, SEALS - SealFlags::SHRINK),
        file(BYTES, SEALS - SealFlags::SEAL),
        file(BYTES, SEALS | SealFlags::WRITE),
        file(BYTES, SEALS | SealFlags::FUTURE_WRITE),
    ] {
        assert!(channel.check_panel_sources([&good, &bad]).is_err());
        assert!(channel.check_panel_sources([&bad, &good]).is_err());
    }
    // F_SEAL_EXEC on a non-executable file does not imply a write seal.
    // Older kernels refuse the flag itself.
    let extra = file(BYTES, SealFlags::empty());
    rustix::fs::fchmod(&extra, rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR).unwrap();
    match fcntl_add_seals(&extra, SEALS | SealFlags::EXEC) {
        Ok(()) => assert!(channel.check_panel_sources([&good, &extra]).is_err()),
        Err(errno) => assert_eq!(errno, rustix::io::Errno::INVAL),
    }
    // A malformed internal handoff still fails at the command boundary.
    let mut channel = channel;
    channel.panel_sources = Some([good.try_clone().unwrap().into(), good.into()]);
    let mut command = Command::new("/absent");
    assert!(channel.inherit(&mut command, None).is_err());
    assert_eq!(command.get_envs().count(), 0);
}

#[test]
fn only_a_gated_shell_may_use_the_pair_without_other_companions() {
    let refuse = |process, role, mixed| {
        let domain = ProtectionDomainSpec::linux_namespace([role]).unwrap();
        let (_, mut channel) = LaunchChannel::reserve(1).unwrap();
        let files = [file(BYTES, SEALS), file(BYTES, SEALS)];
        if mixed {
            channel.panel_source = Some(file(BYTES, SEALS).into());
            assert!(channel.check_panel_sources(files.each_ref()).is_err());
        }
        channel.panel_sources = Some(files.map(Into::into));
        assert_eq!(channel.companion_count(), 1 + usize::from(mixed));
        spawn_protected_with_io(
            process,
            &ProcessLaunchSpec::new("/absent"),
            &domain,
            Some(channel),
            None,
            None,
            None,
        )
        .map(drop)
        .unwrap_err()
    };
    let shell = SupervisedProcessKind::Shell;
    let role = ProtectionDomainRole::MetadataShell;
    assert!(matches!(
        refuse(shell, role, true),
        ProtectionDomainLaunchError::Spawn(reason) if reason == "launch channel has multiple companions"
    ));
    assert!(matches!(
        refuse(shell, role, false),
        ProtectionDomainLaunchError::Spawn(reason) if reason == "shell requires pixel placement"
    ));
    assert!(matches!(
        refuse(
            SupervisedProcessKind::WindowManager,
            ProtectionDomainRole::SpatialPolicy,
            false
        ),
        ProtectionDomainLaunchError::RoleMismatch {
            required: ProtectionDomainRole::MetadataShell,
            ..
        }
    ));
}

#[test]
fn exec_preserves_the_launch_channel_and_source_order() {
    const CHILD: &str = "SOPHIA_TEST_PANEL_CHILD";
    const ONE: &str = "SOPHIA_PIXEL_SOURCE_FD";
    const PAIR: &str = "SOPHIA_PIXEL_SOURCE_FDS";
    if let Ok(key) = std::env::var(CHILD) {
        inherited_launch_channel().unwrap();
        let absent = if key == PAIR { ONE } else { PAIR };
        assert!(std::env::var_os(absent).is_none());
        let list = std::env::var(&key).unwrap();
        assert_eq!(list.split(',').count(), if key == PAIR { 2 } else { 1 });
        for (number, raw) in (1u8..).zip(list.split(',')) {
            assert!(raw.bytes().all(|b| b.is_ascii_digit()));
            let raw = raw.parse().unwrap();
            assert!(raw >= 3);
            let fd = sophia_linux_peer::duplicate_inherited_fd(raw).unwrap();
            assert_eq!(rustix::fs::fcntl_get_seals(&fd).unwrap(), SEALS);
            assert_eq!(rustix::fs::fstat(&fd).unwrap().st_size, BYTES as i64);
            assert_eq!(
                rustix::fs::fcntl_getfl(&fd).unwrap() & rustix::fs::OFlags::ACCMODE,
                rustix::fs::OFlags::RDWR
            );
            File::from(fd).write_all_at(&[number], 0).unwrap();
        }
        return;
    }
    for key in [ONE, PAIR] {
        let (_relay, mut channel) = LaunchChannel::reserve(1).unwrap();
        let second = file(BYTES, SEALS);
        let first = file(BYTES, SEALS);
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .env_clear()
            .env(CHILD, key)
            .env(LAUNCH_AUTH_FD_ENV, channel.child.as_raw_fd().to_string())
            .arg("exec_preserves_the_launch_channel_and_source_order");
        let second_fd = second.try_clone().unwrap().into();
        let first_fd = first.try_clone().unwrap().into();
        if key == PAIR {
            // Allocate in reverse order. Inheritance must never sort by fd.
            channel.panel_sources = Some([first_fd, second_fd]);
        } else {
            channel.panel_source = Some(first_fd);
        }
        channel.inherit(&mut command, None).unwrap();
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let mut byte = [0];
        first.read_exact_at(&mut byte, 0).unwrap();
        assert_eq!(byte, [1]);
        second.read_exact_at(&mut byte, 0).unwrap();
        assert_eq!(byte, [if key == PAIR { 2 } else { 0 }]);
    }
}
