//! Draft shell revision 22 on a live connection, as far as it goes: the
//! `OutputBindings` object is announced, fetched and delivered. No Sophia host
//! offers the revision yet, and nothing falls back to an older one.
//!
//! shortcut: the connection only reads. Allow submissions once the client has
//! the revision's `AllocationRequest`, `SP2D` and binding generations.
use super::FileWire;
use crate::{ShellClientError as Error, ShellClientOptions, ShellConnection, wire::Inbound};
use sophia_shell_protocol::{
    ContentLimits,
    shell_files::{ShellFileKind, ShellFileNegotiated},
    shell_r22::{
        OutputBindings,
        client::{Client, Ended, File, Pin},
        selection,
    },
};

pub(super) use selection::REVISION;

pub(super) struct Bindings {
    pub(super) max_bar_sources: u32,
    client: Client,
    /// Of the one file that is being fetched.
    pin: Option<Pin>,
}

fn file(feed: ShellFileKind) -> Option<File> {
    match feed {
        ShellFileKind::Outputs => Some(File::Outputs),
        ShellFileKind::OutputBindings => Some(File::OutputBindings),
        _ => None,
    }
}

fn refused(ended: Ended) -> Error {
    match ended {
        Ended::Malformed(error) => error.into(),
        Ended::Foreign => Error::Protocol("outputs or bindings from another grant"),
        Ended::WentBack => Error::Protocol("outputs or bindings went back"),
        Ended::Contradicts => Error::Protocol("outputs and bindings contradict"),
    }
}

pub(super) fn offered(options: &ShellClientOptions) -> bool {
    options.required_capabilities & selection::MULTI_OUTPUT_BAR != 0
}

pub(super) fn validate_offer(options: &ShellClientOptions, role: &str) -> Result<(), Error> {
    if role != "bar" || *options != ShellClientOptions::panel_outputs(options.handshake_timeout) {
        return Err(Error::MissingCapability);
    }
    Ok(())
}

pub(super) fn validate_negotiated(
    options: &ShellClientOptions,
    reply: &ShellFileNegotiated,
) -> Result<(), Error> {
    if reply.welcome.selected_revision != REVISION {
        return Err(Error::UnsupportedRevision);
    }
    let accepted = selection::offer(options.required_capabilities & !selection::BASE)
        .is_some_and(|offer| selection::accepts(offer, reply));
    accepted.then_some(()).ok_or(Error::MissingCapability)
}

impl Bindings {
    /// shortcut: no pixel channel is known here, so this state can judge no
    /// `SP2D`. Pass the real one once the connection opens that channel.
    pub(super) fn new(limits: &[u8]) -> Result<(Self, ContentLimits), Error> {
        let limits = selection::Limits::decode(limits, 0)?;
        let client = Client::new(&limits, None).ok_or(Error::Protocol("bar sources"))?;
        let state = Self {
            max_bar_sources: limits.max_bar_sources.into(),
            client,
            pin: None,
        };
        Ok((state, limits.base.base))
    }

    /// One whole `ObjectPublished` event, before anything else is done with it.
    pub(super) fn announced(&mut self, event: &[u8]) -> Result<(), Error> {
        self.client.announced(event).map_err(refused)
    }

    /// The open of `feed` is being sent, and `qid` is the one asked for.
    pub(super) fn opening(&mut self, feed: ShellFileKind, qid: u64) {
        self.pin = file(feed).map(|file| self.client.opened(file, qid));
    }

    /// The whole file behind that open, before it is delivered. Other feeds are
    /// not judged here.
    pub(super) fn read(&mut self, feed: ShellFileKind, bytes: &[u8]) -> Result<(), Error> {
        if file(feed).is_none() {
            return Ok(());
        }
        let pin = self.pin.take().ok_or(Error::Protocol("no open to read"))?;
        self.client.read(pin, bytes).map_err(refused)
    }

    pub(super) fn ended(&self) -> bool {
        self.client.ended().is_some()
    }
}

impl FileWire {
    /// Events wait while a file is fetched. An announcement among them already
    /// counts, although the state has not been told.
    pub(crate) fn may_ask_for_bar(&self, binding_generation: u64) -> bool {
        let waiting = |feed| self.superseded(feed);
        !self.peer_closed()
            && !waiting(ShellFileKind::Outputs)
            && !waiting(ShellFileKind::OutputBindings)
            && self
                .bindings
                .as_ref()
                .is_some_and(|bindings| bindings.client.may_ask(binding_generation))
    }

    /// Every other event belongs to a request that this connection cannot make.
    pub(super) fn check_bindings_event(&self, kind: ShellFileKind) -> Result<(), Error> {
        if self.bindings.is_some()
            && !matches!(
                kind,
                ShellFileKind::Submitted | ShellFileKind::Refused | ShellFileKind::ObjectPublished
            )
        {
            return Err(Error::Protocol("unexpected event kind"));
        }
        Ok(())
    }

    pub(super) fn refuse_submission(&self) -> Result<(), Error> {
        if self.bindings.is_some() {
            return Err(Error::UnsupportedOnWire);
        }
        Ok(())
    }
}

impl ShellClientOptions {
    /// Exact draft revision 22 offer for a protected bar on several outputs,
    /// with no optional extension. Use [`ShellConnection::from_attached`]:
    /// [`Connecting`](crate::Connecting) refuses it. The connection reads
    /// snapshots and refuses every submission.
    pub const fn panel_outputs(handshake_timeout: std::time::Duration) -> Self {
        Self {
            minimum_revision: REVISION,
            maximum_revision: REVISION,
            required_capabilities: selection::BASE,
            handshake_timeout,
        }
    }
}

impl ShellConnection {
    /// Whether a bar could be asked for on this binding now: the newest
    /// announced `Outputs` and `OutputBindings` are read and agree, and the
    /// binding is Bound. This connection cannot send the request yet.
    pub fn may_ask_for_bar(&self, binding_generation: u64) -> bool {
        self.wire.may_ask_for_bar(binding_generation)
    }

    /// The newest `OutputBindings` not taken yet, without socket I/O. It may
    /// name other facts than the last `Outputs` taken: compare
    /// `facts_generation` before using the two together.
    ///
    /// # Errors
    /// `PeerClosed` once the connection has ended and nothing is buffered.
    pub fn take_output_bindings(&mut self) -> Result<Option<OutputBindings>, Error> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::OutputBindings(_)));
        match at.and_then(|index| self.inbox.remove(index)) {
            Some(Inbound::OutputBindings(value)) => Ok(Some(value)),
            _ if self.wire.peer_closed() => Err(Error::PeerClosed),
            _ => Ok(None),
        }
    }
}
