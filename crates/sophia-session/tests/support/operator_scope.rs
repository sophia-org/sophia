//! A checkpoint belongs to one owner, one authority and one desktop. The
//! launcher keeps each under its own child directory of the two protected
//! roots, and the receipt names all three. This case shows that a checkpoint
//! cannot be recovered under any other scope, even when both directories
//! are renamed to match, and that a refused attempt changes nothing.
use super::*;
use std::{
    fs::{DirBuilder, File, Permissions},
    num::NonZeroU64,
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::PathBuf,
};

const ROOTS: [&str; 2] = ["policies", "receipts"];

fn scope(owner: u64, authority: u64, desktop: Desktop) -> CheckpointScope {
    CheckpointScope {
        owner: NonZeroU64::new(owner).unwrap(),
        authority: NonZeroU64::new(authority).unwrap(),
        desktop,
    }
}

/// Every name, mode and file body below both roots. Symlinks are not followed.
fn state() -> Vec<(PathBuf, u32, Vec<u8>)> {
    let mut seen = Vec::new();
    let mut pending: Vec<_> = ROOTS.iter().map(PathBuf::from).collect();
    while let Some(path) = pending.pop() {
        let meta = std::fs::symlink_metadata(&path).unwrap();
        let mut bytes = Vec::new();
        if meta.is_dir() {
            pending.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
        } else if meta.is_file() {
            bytes = std::fs::read(&path).unwrap();
        }
        seen.push((path, meta.mode(), bytes));
    }
    seen.sort();
    seen
}

fn rename(from: &str, to: &str) {
    for root in ROOTS {
        std::fs::rename(format!("{root}/{from}"), format!("{root}/{to}")).unwrap();
    }
}

fn chmod(path: &str, mode: u32) {
    std::fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

#[test]
fn checkpoint_recovers_only_under_its_own_scope() {
    let test = module_path!().split_once("::").unwrap().1;
    checkpoint_process(&format!("{test}::scope_child"), std::process::Stdio::null());
}

#[test]
#[ignore = "run by checkpoint_recovers_only_under_its_own_scope in a fresh user namespace"]
fn scope_child() {
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let directory = |name: &str| {
        DirBuilder::new().mode(0o700).create(name).unwrap();
        File::open(name).unwrap()
    };
    let policies = directory("policies");
    let receipts = directory("receipts");
    let mine = scope(7, 9, Desktop::Personal);
    let refused = |scope: CheckpointScope| {
        let before = state();
        assert!(scope.resume(&policies, &receipts).is_err());
        assert_eq!(state(), before);
    };

    // Resume never creates. Creation is exclusive and needs two roots.
    refused(mine);
    assert_eq!(state().len(), 2);
    assert!(mine.create(&policies, &policies).is_err());
    let (owner, file) = mine.create(&policies, &receipts).unwrap();
    assert!(owner.expected().is_none());
    assert!(mine.create(&policies, &receipts).is_err());
    for root in ROOTS {
        let child = std::fs::symlink_metadata(format!("{root}/personal-7-9")).unwrap();
        assert!(child.is_dir() && child.uid() == 0 && child.mode() & 0o7777 == 0o700);
    }
    assert!(
        std::fs::symlink_metadata("policies/personal-7-9/policy").is_ok_and(|m| m.is_file())
            && std::fs::symlink_metadata("receipts/personal-7-9/receipt")
                .is_ok_and(|m| m.is_file())
    );
    let f = Fixture::new();
    let seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &f.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    let digest = seat.close_checkpoint().unwrap();
    owner.commit(digest).unwrap();
    let committed = state();

    // Another owner, authority or desktop finds nothing, and still fails
    // when both directories carry its name.
    for (other, name) in [
        (scope(8, 9, Desktop::Personal), "personal-8-9"),
        (scope(7, 10, Desktop::Personal), "personal-7-10"),
        (scope(7, 9, Desktop::Disposable), "disposable-7-9"),
        #[cfg(feature = "remote-login")]
        (scope(7, 9, Desktop::RemoteOnly), "remote-7-9"),
    ] {
        refused(other);
        rename("personal-7-9", name);
        refused(other);
        refused(mine);
        rename(name, "personal-7-9");
    }

    // A child reached through a symbolic link is refused in either root.
    for root in ROOTS {
        let child = format!("{root}/personal-7-9");
        let moved = format!("{root}/moved");
        std::fs::rename(&child, &moved).unwrap();
        std::os::unix::fs::symlink("moved", &child).unwrap();
        refused(mine);
        std::fs::remove_file(&child).unwrap();
        std::fs::rename(&moved, &child).unwrap();
    }
    let _elsewhere = directory("policies/elsewhere");
    std::os::unix::fs::symlink("elsewhere", "policies/personal-7-11").unwrap();
    assert!(
        scope(7, 11, Desktop::Personal)
            .create(&policies, &receipts)
            .is_err()
    );
    assert!(
        std::fs::read_dir("policies/elsewhere")
            .unwrap()
            .next()
            .is_none()
    );
    std::fs::remove_file("policies/personal-7-11").unwrap();
    std::fs::remove_dir("policies/elsewhere").unwrap();
    let _ = std::fs::remove_dir("receipts/personal-7-11");

    // Each child and each root must stay private to namespace root.
    for path in [
        "policies/personal-7-9",
        "receipts/personal-7-9",
        "policies",
        "receipts",
    ] {
        for mode in [0o750, 0o701, 0o1700] {
            chmod(path, mode);
            refused(mine);
            if !path.contains('/') {
                assert!(
                    scope(7, 12, Desktop::Personal)
                        .create(&policies, &receipts)
                        .is_err()
                );
            }
        }
        chmod(path, 0o700);
    }
    let plain = File::create("plain").unwrap();
    assert!(mine.resume(&plain, &receipts).is_err());
    assert!(mine.resume(&policies, &plain).is_err());
    assert!(mine.resume(&policies, &policies).is_err());
    assert_eq!(state(), committed);

    // A second scope beside the first neither sees it nor disturbs it.
    let other = scope(7, 9, Desktop::Disposable);
    let (wrong, file) = other.create(&policies, &receipts).unwrap();
    let seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &f.coordinator,
        file,
        wrong.expected(),
    )
    .unwrap();
    assert!(wrong.commit(seat.close_checkpoint().unwrap()).is_err());
    refused(other);
    assert!(
        state()
            .into_iter()
            .filter(|(path, ..)| !path.to_string_lossy().contains("disposable-7-9"))
            .eq(committed)
    );

    #[cfg(feature = "remote-login")]
    {
        let remote = scope(7, 9, Desktop::RemoteOnly);
        let (custody, file) = remote.create(&policies, &receipts).unwrap();
        let seat =
            AuthenticatedSeat::open_checkpoint(Desktop::RemoteOnly, &f.coordinator, file, None)
                .unwrap();
        let digest = seat.close_checkpoint().unwrap();
        custody.commit(digest).unwrap();
        let (custody, file) = remote.resume(&policies, &receipts).unwrap();
        assert_eq!(custody.expected(), Some(digest));
        for wrong in [Desktop::Personal, Desktop::Disposable] {
            assert!(
                AuthenticatedSeat::open_checkpoint(
                    wrong,
                    &f.coordinator,
                    File::options()
                        .read(true)
                        .write(true)
                        .open("policies/remote-7-9/policy")
                        .unwrap(),
                    Some(digest)
                )
                .is_err()
            );
        }
        let seat = AuthenticatedSeat::open_checkpoint(
            Desktop::RemoteOnly,
            &f.coordinator,
            file,
            Some(digest),
        )
        .unwrap();
        custody.commit(seat.close_checkpoint().unwrap()).unwrap();
    }
    // After every refusal the original is still recoverable, once.
    let (owner, _file) = mine.resume(&policies, &receipts).unwrap();
    assert_eq!(owner.expected(), Some(digest));
    drop(owner);
    refused(mine);
    owner::review::refuse_handoffs(&f, &policies, &receipts);
}
