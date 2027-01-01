//! Session chooses a fixed destination. No caller path becomes a write target.
use std::ffi::OsStr;
use std::io;

#[cfg(target_os = "linux")]
pub(crate) mod linux;

struct Layout {
    directory: String,
    expected: Vec<u8>,
}

fn checked(
    root: Option<&OsStr>,
    membership: &[u8],
    mount: &str,
    owner: &str,
    destination: &str,
) -> io::Result<Option<Layout>> {
    let directory = format!("{mount}{destination}");
    if membership != format!("0::{owner}/session\n").as_bytes()
        || root != Some(OsStr::new(&directory))
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(Some(Layout {
        directory,
        expected: format!("0::{destination}\n").into_bytes(),
    }))
}

fn select_application(
    uid: libc::uid_t,
    root: Option<&OsStr>,
    membership: &[u8],
) -> io::Result<Option<Layout>> {
    // Missing verifier input must not leave a managed child in owner/session.
    if root.is_none()
        && !membership
            .split(|&b| b == b'\n')
            .any(|line| line.starts_with(b"0::/sophia-pull/"))
    {
        return Ok(None);
    }
    if uid == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let login = format!("/sophia-pull/u{uid}");
    checked(
        root,
        membership,
        "/sys/fs/cgroup",
        &format!("{login}/owner"),
        &format!("{login}/app"),
    )
}

#[cfg(any(
    test,
    all(feature = "experimental-resident-transfer", target_arch = "x86_64")
))]
fn select(
    packaged: bool,
    uid: libc::uid_t,
    root: Option<&OsStr>,
    membership: &[u8],
) -> io::Result<Option<Layout>> {
    // Derive the only permissible login path from Session's own identity.
    // Both the supplied root and kernel membership must match it exactly.
    let login =
        membership.starts_with(b"0::/sophia-pull/u") && membership.ends_with(b"/owner/session\n");
    let (mount, owner) = if packaged || login {
        if uid == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        ("/sys/fs/cgroup", format!("/sophia-pull/u{uid}/owner"))
    } else if membership == b"0::/lab/owner/session\n" {
        ("/cg", "/lab/owner".to_owned())
    } else if root.is_none() {
        return Ok(None);
    } else {
        return Err(io::ErrorKind::PermissionDenied.into());
    };
    checked(root, membership, mount, &owner, &format!("{owner}/intake"))
}

#[path = "../tests/support/intake_placement.rs"]
mod tests;
