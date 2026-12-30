//! Test the actual sandbox separately from the authenticated service protocol.
//! The parent supplies only two sockets. No command-line choice reaches a child.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use sophia_protocol::service_files::ServiceId;
    use sophia_runtime::{
        LaunchChannel, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec, SERVICE_FD_ENV,
        SupervisedProcessKind,
    };
    use std::{io::Read, time::Duration};

    if let Ok(value) = std::env::var(SERVICE_FD_ENV) {
        let fd: i32 = value.parse().unwrap();
        assert!(fd > 2);
        use std::{io::Write, os::unix::net::UnixStream};
        let mut role = UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(fd).unwrap());
        let found = [
            "com.apple.PowerManagement.control",
            "com.apple.audio.audiohald",
        ]
        .map(|port| u8::from(procage::macos::testing::mach_lookup(port) == 0));
        role.write_all(&found).unwrap();
        return;
    }

    let program = std::env::current_exe().unwrap().canonicalize().unwrap();
    for (service, expected) in [
        (ServiceId::System, [0, 0]),
        (ServiceId::Battery, [1, 0]),
        (ServiceId::Volume, [0, 1]),
    ] {
        let spec = ProcessLaunchSpec::new(&program)
            .process_group()
            .protection_domain(ProtectionDomainSpec::procage_service(service));
        let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::ServiceProvider, spec);
        let (_owner, channel) = LaunchChannel::reserve(1).unwrap();
        let mut role = supervisor.start_with_private_role(channel).unwrap();
        role.set_nonblocking(false).unwrap();
        role.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut result = [2; 2];
        let read = role.read_exact(&mut result);
        supervisor.terminate().unwrap();
        read.unwrap();
        assert_eq!(result, expected, "{service:?} power and audio lookups");
    }
    println!("battery alone reaches power, and volume alone reaches audio");
}
