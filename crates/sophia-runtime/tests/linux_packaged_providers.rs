#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64",
    feature = "experimental-linux-services"
))]
//! Role inputs and refusal before exec in the disposable provider image.
#[path = "support/provider_access.rs"]
mod access;

use access::{PROVIDER, check_access, spec};
use sophia_protocol::service_files::ServiceId::System;
use sophia_runtime::{LaunchChannel, ProcessSupervisor};
use std::path::Path;

#[test]
fn providers_may_only_narrow_their_existing_abi() {
    use sophia_linux_peer::{ProcessPackage, SingleProcess};
    let libc = Path::new("/nix/store/a/lib/libc.so.6");
    let gcc = Path::new("/nix/store/b/lib/libgcc_s.so.1");
    for profile in [
        SingleProcess::System,
        SingleProcess::Battery(Vec::new()),
        SingleProcess::Network,
        SingleProcess::Volume("/pulse".into()),
    ] {
        let accepts =
            |files: &[&Path]| ProcessPackage::accepts_code(&profile, files.iter().copied());
        assert!(accepts(&[libc]));
        assert!(accepts(&[gcc, libc]));
        assert!(!accepts(&[]));
        assert!(!accepts(&[libc, Path::new("/nix/store/b/lib/libc.so.6")]));
        assert!(!accepts(&[libc, Path::new("/nix/store/b/lib/libm.so.6")]));
    }
}

#[test]
#[ignore = "requires the disposable provider guest and its root-owned ELF lists"]
fn packaged_providers_keep_their_own_inputs_and_private_streams() {
    let program = Path::new("/usr/bin/provider-test");
    assert!(Path::new("/etc/hidden").is_file());
    let list = std::fs::read_to_string(program.with_added_extension("sophia-elf")).unwrap();
    let libc = list
        .lines()
        .find(|line| line.ends_with("/libc.so.6"))
        .unwrap()
        .split_whitespace()
        .nth(2)
        .unwrap();
    assert!(Path::new(libc).with_file_name("unlisted").is_file());
    check_access(program);
}

#[test]
#[ignore = "requires the disposable provider guest with invalid and absent ELF lists"]
fn rejected_provider_packages_never_start_a_child() {
    let missing = "/nix/store/00000000000000000000000000000000-fixture/bin/provider";
    assert!(
        !Path::new(missing)
            .with_added_extension("sophia-elf")
            .try_exists()
            .unwrap()
    );
    for (name, expected) in [
        ("/usr/bin/empty-list", "invalid Linux runtime list"),
        ("/usr/bin/bad-font", "invalid Linux runtime list"),
        ("/usr/bin/bad-library", "invalid Linux runtime list"),
        ("/usr/bin/bad-loader", "invalid Linux runtime list"),
        ("/usr/bin/bad-program", "invalid Linux runtime list"),
        ("/usr/bin/bad-mode", "bad-mode.sophia-elf"),
        (missing, "os error 2"),
    ] {
        let path = Path::new(name);
        assert!(path.is_file());
        let mut owner = ProcessSupervisor::new(PROVIDER, spec(path, System));
        let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
        let (channel, _stream) = channel.for_provider(System).unwrap();
        let error = owner.start_with_launch_channel(channel).unwrap_err();
        assert!(error.to_string().contains(expected), "{name}: {error}");
        assert!(owner.protection_evidence().is_none() && owner.child_id().is_none());
    }
}
