//! A 9P refusal, for callers that speak [`io::Error`].
//!
//! THE RULE. Wire numbers are constants owned by the protocol, never the
//! host's errno macros. 9P2000.L carries the same numbers on every host, and a
//! host may give the same name another value: "try again" is always 11 on the
//! wire but 35 on the BSDs and macOS, where 11 means deadlock. So a wire number
//! is never compared with, built from or converted to a local error number, and
//! this module names no host constant.

use std::io;

use crate::records::Errno;

/// The refusal as an [`io::Error`] whose kind says what the number means.
///
/// It carries no OS error, since the number is not this host's. A number
/// outside Sophia's vocabulary is still a refusal, of kind
/// [`io::ErrorKind::Other`], as is one whose meaning has no stable kind.
pub fn refusal_error(errno: Errno) -> io::Error {
    use io::ErrorKind as Kind;
    let (name, kind) = match errno.0 {
        1 => ("EPERM", Kind::PermissionDenied),
        2 => ("ENOENT", Kind::NotFound),
        5 => ("EIO", Kind::Other),
        9 => ("EBADF", Kind::Other),
        11 => ("EAGAIN", Kind::WouldBlock),
        13 => ("EACCES", Kind::PermissionDenied),
        16 => ("EBUSY", Kind::ResourceBusy),
        20 => ("ENOTDIR", Kind::NotADirectory),
        21 => ("EISDIR", Kind::IsADirectory),
        22 => ("EINVAL", Kind::InvalidInput),
        24 => ("EMFILE", Kind::Other),
        28 => ("ENOSPC", Kind::StorageFull),
        34 => ("ERANGE", Kind::Other),
        38 => ("ENOSYS", Kind::Unsupported),
        42 => ("ENOMSG", Kind::Other),
        71 => ("EPROTO", Kind::Other),
        90 => ("EMSGSIZE", Kind::Other),
        93 => ("EPROTONOSUPPORT", Kind::Other),
        95 => ("EOPNOTSUPP", Kind::Unsupported),
        110 => ("ETIMEDOUT", Kind::TimedOut),
        114 => ("EALREADY", Kind::Other),
        116 => ("ESTALE", Kind::StaleNetworkFileHandle),
        125 => ("ECANCELED", Kind::Other),
        _ => ("unlisted", Kind::Other),
    };
    io::Error::new(kind, format!("9P server refused: {name} ({})", errno.0))
}
