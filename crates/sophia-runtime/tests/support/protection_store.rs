//! Plan the real store mounts independently of the build host.
#![cfg(test)]
use super::*;

const STORE: &str = "/nix/store";

fn shell_domain() -> ProtectionDomainSpec {
    ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell]).unwrap()
}

fn plan(
    domain: &ProtectionDomainSpec,
    program: &str,
    store: bool,
) -> Result<Vec<ProtectionPath>, ProtectionDomainLaunchError> {
    namespace::bindings(domain, Path::new(program), store)
}

#[test]
fn an_absent_store_leaves_the_domain_exactly_as_before() {
    let domain = shell_domain()
        .path(ProtectionPath::read_only("/run/sophia-test"))
        .unwrap();
    let args = plan(&domain, "/usr/bin/true", false).unwrap();
    assert!(!args.iter().any(|arg| arg.destination.starts_with("/nix")));
    // Without a store, a grant beneath /nix is an ordinary grant.
    let nix = shell_domain()
        .path(ProtectionPath::read_only("/nix/store/fixture"))
        .unwrap();
    assert!(plan(&nix, "/usr/bin/true", false).is_ok());
}

#[test]
fn a_present_store_is_bound_read_only_before_any_grant() {
    let domain = shell_domain()
        .path(ProtectionPath::read_write("/run/sophia-test"))
        .unwrap();
    let args = plan(&domain, "/usr/bin/true", true).unwrap();
    assert_eq!(
        args,
        [
            ProtectionPath::read_only("/usr"),
            ProtectionPath::read_only(STORE),
            ProtectionPath::read_write("/run/sophia-test"),
        ]
    );
}

#[test]
fn no_grant_may_replace_or_shadow_a_present_store() {
    for destination in [
        "/nix",
        STORE,
        "/nix/store/fixture",
        "/nix/store/fixture/bin",
    ] {
        for path in [
            ProtectionPath::read_only_at("/run/sophia-test", destination),
            ProtectionPath::read_write_at("/run/sophia-test", destination),
        ] {
            let domain = shell_domain().path(path).unwrap();
            assert_eq!(
                plan(&domain, "/usr/bin/true", true),
                Err(ProtectionDomainLaunchError::InvalidBinding(PathBuf::from(
                    destination
                ))),
                "{destination}"
            );
        }
    }
    // A neighbour that only shares a prefix of the name is not the store.
    let neighbour = shell_domain()
        .path(ProtectionPath::read_write("/nixos"))
        .unwrap();
    assert!(plan(&neighbour, "/usr/bin/true", true).is_ok());
}

#[test]
fn a_program_in_the_store_runs_from_the_store_binding() {
    let program = "/nix/store/0000-fixture/bin/fixture";
    let args = plan(&shell_domain(), program, true).unwrap();
    assert_eq!(
        args,
        [
            ProtectionPath::read_only("/usr"),
            ProtectionPath::read_only(STORE)
        ]
    );
    let program = "/opt/fixture/bin/fixture";
    let args = plan(&shell_domain(), program, true).unwrap();
    assert_eq!(args.last(), Some(&ProtectionPath::read_only(program)));
}

#[test]
fn an_explicit_grant_cannot_shadow_a_system_executable() {
    let domain = shell_domain()
        .path(ProtectionPath::read_write_at("/tmp/other", "/usr/bin/sh"))
        .unwrap();
    assert!(matches!(
        plan(&domain, "/usr/bin/true", false),
        Err(ProtectionDomainLaunchError::InvalidBinding(_))
    ));
}

#[test]
fn only_the_exact_read_only_parent_can_cover_a_program() {
    let program = "/work/bin/peer";
    let directory = ProtectionPath::read_only("/work/bin");
    let domain = shell_domain().path(directory.clone()).unwrap();
    assert_eq!(
        plan(&domain, program, false).unwrap(),
        [ProtectionPath::read_only("/usr"), directory]
    );
    for path in [
        ProtectionPath::read_only_at("/work/other", "/work/bin"),
        ProtectionPath::read_write("/work/bin"),
        ProtectionPath::read_only("/work"),
        ProtectionPath::read_write(program),
        ProtectionPath::read_only_at("/work/other", program),
    ] {
        let domain = shell_domain().path(path).unwrap();
        assert!(matches!(
            plan(&domain, program, false),
            Err(ProtectionDomainLaunchError::InvalidBinding(_))
        ));
    }
}
