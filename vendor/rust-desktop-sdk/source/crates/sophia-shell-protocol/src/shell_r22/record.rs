//! One whole `SP2D` record, judged before any row of it is used. A record that
//! is malformed, of another connection, or wrong in one row is refused with all
//! its rows. A row that is only older or newer than what the client has read
//! refuses nothing, and cannot be used.
//!
//! What a client does after a refusal is not decided by the draft.
use super::discovery::{self, Discovery, Target};
use super::matching::{Known, Matching, Row, match_discovery};
use crate::ContentGrant;
use crate::shell_files::ShellFilePayloadError;

/// What the connection was given when it was attached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Connection {
    pub grant: ContentGrant,
    pub channel: u64,
    pub max_bar_sources: u16,
    /// `CONTENT_OVERLAY` was selected.
    pub overlay: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Malformed(ShellFilePayloadError),
    Foreign,
    /// A row is a [`Row::Mismatch`], or names a source above the Limits.
    Contradicts(Matching),
}

/// An accepted record. Only this has rows to use, and only its held ones.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    connection: Connection,
    discovery: Discovery,
    matching: Matching,
}

impl Record {
    /// Reads and judges the bytes of one record.
    ///
    /// # Errors
    /// [`Refused`], for the whole record.
    pub fn read(bytes: &[u8], connection: Connection, known: &Known<'_>) -> Result<Self, Refused> {
        let discovery = discovery::decode(bytes, connection.overlay).map_err(Refused::Malformed)?;
        Self::judge(discovery, connection, known)
    }

    /// Judges the record again. Needed each time that `known` has changed: a
    /// held row may be retiring by now. A refused record is gone for good.
    ///
    /// # Errors
    /// [`Refused`], for the whole record.
    pub fn again(self, known: &Known<'_>) -> Result<Self, Refused> {
        Self::judge(self.discovery, self.connection, known)
    }

    fn judge(
        discovery: Discovery,
        connection: Connection,
        known: &Known<'_>,
    ) -> Result<Self, Refused> {
        let matching = match_discovery(&discovery, connection.grant, connection.channel, known)
            .ok_or(Refused::Foreign)?;
        // Matching has no Limits, and a source above them can look newer.
        let beyond = |t: &Target| t.source > u32::from(connection.max_bar_sources);
        if matching.rows.contains(&Row::Mismatch) || discovery.targets.iter().any(beyond) {
            return Err(Refused::Contradicts(matching));
        }
        Ok(Self {
            connection,
            discovery,
            matching,
        })
    }

    pub fn connection(&self) -> Connection {
        self.connection
    }

    pub fn discovery(&self) -> &Discovery {
        &self.discovery
    }

    /// What each row is, by itself.
    pub fn matching(&self) -> &Matching {
        &self.matching
    }

    /// The target in row `at`, if the client holds its grant on a Bound binding.
    pub fn usable(&self, at: usize) -> Option<&Target> {
        (self.matching.rows.get(at) == Some(&Row::Held)).then(|| self.discovery.targets.get(at))?
    }
}
