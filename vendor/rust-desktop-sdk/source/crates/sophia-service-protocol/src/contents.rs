//! The `theme` and `settings` services of revision 6. They share one layout.
use crate::{HEADER, Invalid, SETTINGS, Service, State, THEME, check, get, open, state};

/// The most bytes that `theme` or `settings` can have.
pub const MAX_CONTENTS_BYTES: usize = 65_536;
/// The largest `theme` or `settings` record. Every other record is smaller.
pub const MAX_CONTENTS_RECORD_BYTES: usize = HEADER + PREFIX + MAX_CONTENTS_BYTES;
const PREFIX: usize = 32;

/// One whole version of the session's theme file, or of the component's own
/// settings file. Session does not check what the bytes say.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Contents<'a> {
    /// Grows whenever the bytes change.
    pub version: u64,
    /// Empty for an empty file, which is valid.
    pub bytes: &'a [u8],
}

/// The length of a record's body.
pub(crate) fn body_bytes(record: &[u8]) -> Result<usize, Invalid> {
    check(record.len() >= HEADER + PREFIX)?;
    let contents = get(record, HEADER + 16, 4) as usize;
    check(contents <= MAX_CONTENTS_BYTES)?;
    Ok(PREFIX + contents)
}

/// Returns the object's generation and state, which is never `Unsupported`.
/// `service` is `Theme` or `Settings`.
pub fn decode_contents(
    bytes: &[u8],
    epoch: u64,
    service: Service,
) -> Result<(u64, State<Contents<'_>>), Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(match service {
        Service::Theme => kind == THEME,
        Service::Settings => kind == SETTINGS,
        _ => false,
    })?;
    let generation = get(body, 0, 8);
    check(generation != 0 && get(body, 10, 6) == 0 && get(body, 20, 4) == 0)?;
    let contents = Contents {
        version: get(body, 24, 8),
        bytes: &body[PREFIX..],
    };
    let state = state(body, contents, |contents| check(contents.version != 0))?;
    check(match state {
        State::Available(_) => true,
        State::Waiting => contents.version == 0,
        State::Unsupported => false,
    })?;
    Ok((generation, state))
}
