//! The wire numbering against literals, never against this host's constants.

use sophia_9p::{Errno, refusal_error};
use std::io::ErrorKind as Kind;

const VOCABULARY: [(u32, &str, Kind); 23] = [
    (1, "EPERM", Kind::PermissionDenied),
    (2, "ENOENT", Kind::NotFound),
    (5, "EIO", Kind::Other),
    (9, "EBADF", Kind::Other),
    (11, "EAGAIN", Kind::WouldBlock),
    (13, "EACCES", Kind::PermissionDenied),
    (16, "EBUSY", Kind::ResourceBusy),
    (20, "ENOTDIR", Kind::NotADirectory),
    (21, "EISDIR", Kind::IsADirectory),
    (22, "EINVAL", Kind::InvalidInput),
    (24, "EMFILE", Kind::Other),
    (28, "ENOSPC", Kind::StorageFull),
    (34, "ERANGE", Kind::Other),
    (38, "ENOSYS", Kind::Unsupported),
    (42, "ENOMSG", Kind::Other),
    (71, "EPROTO", Kind::Other),
    (90, "EMSGSIZE", Kind::Other),
    (93, "EPROTONOSUPPORT", Kind::Other),
    (95, "EOPNOTSUPP", Kind::Unsupported),
    (110, "ETIMEDOUT", Kind::TimedOut),
    (114, "EALREADY", Kind::Other),
    (116, "ESTALE", Kind::StaleNetworkFileHandle),
    (125, "ECANCELED", Kind::Other),
];

#[test]
fn every_wire_number_keeps_its_name_and_meaning() {
    for (number, name, kind) in VOCABULARY {
        let error = refusal_error(Errno(number));
        assert_eq!(error.kind(), kind, "{name}");
        assert_eq!(
            error.to_string(),
            format!("9P server refused: {name} ({number})")
        );
        assert_eq!(error.raw_os_error(), None, "{name} is not a host number");
    }
    assert_eq!(Errno::EAGAIN, Errno(11));
}

#[test]
fn an_unlisted_number_is_still_a_refusal() {
    // 35 is the BSDs' and macOS's own "try again", which the wire never means.
    for number in [0, 35, 4096, u32::MAX] {
        let error = refusal_error(Errno(number));
        assert_eq!(error.kind(), Kind::Other);
        assert_eq!(
            error.to_string(),
            format!("9P server refused: unlisted ({number})")
        );
    }
}

/// Linux used the wire numbers before the portable mapping. Rust 1.96
/// grouped EIO and EMFILE under Uncategorized. Newer host names must
/// leave those same wire refusals mapped to Other on every platform.
#[cfg(target_os = "linux")]
#[test]
fn kinds_match_what_linux_callers_saw_before() {
    for (number, name, kind) in VOCABULARY {
        let host = std::io::Error::from_raw_os_error(number as i32).kind();
        if kind == Kind::Other {
            let label = format!("{host:?}");
            assert!(
                matches!(
                    (number, label.as_str()),
                    (_, "Uncategorized") | (5, "InputOutputError") | (24, "TooManyOpenFiles")
                ),
                "{name}: {label}"
            );
        } else {
            assert_eq!(kind, host, "{name}");
        }
    }
}

/// Linux cannot show a host constant by running, because the numbers agree.
#[test]
fn the_helper_names_no_host_error_source() {
    let source = include_str!("../src/refusal.rs");
    let imports: Vec<_> = source
        .lines()
        .filter(|line| line.trim_start().starts_with("use "))
        .map(str::trim)
        .collect();
    assert_eq!(
        imports,
        [
            "use std::io;",
            "use crate::records::Errno;",
            "use io::ErrorKind as Kind;"
        ]
    );
    for host in ["libc", "rustix", "raw_os_error", "last_os_error"] {
        assert!(!source.contains(host), "{host}");
    }
}
