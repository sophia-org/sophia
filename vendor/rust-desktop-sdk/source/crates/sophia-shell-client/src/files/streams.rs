//! One frame stream for each binding of a draft revision 22 connection, and what
//! the binding shows. Pure state beside the client and the loans.
//!
//! What is shown belongs to the binding and not to the stream: a new stream goes
//! on from the last picture of the old one.
use crate::{FrameStream, FrameStreamState};
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r20::{self, commit::CommitError};
use sophia_shell_protocol::shell_r22::{
    BindingState,
    client::{Client, NotAsked},
    discovery::TargetRole,
    frame::{self, BoundCommit, BoundFrame},
    loans::{Live, Loans},
    matching::Held,
    selection::Limits,
};
use sophia_shell_protocol::{
    ContentAllocationResult, ContentCandidate, ContentPixelRect, ContentPlacement,
    ContentResourceId, ContentResourceRetire, ContentSurface, ContentTarget, ShellContentRecord,
    TransactionId,
};

/// What a commit changes. The other pictures stay as they are shown.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    /// The input targets only.
    Nothing,
    /// The bar gets its newest accepted picture.
    Bar,
    /// The popout gets its newest accepted picture.
    Popout,
    /// The popout goes.
    PopoutLeaves,
}

/// One commit, for the bar of a binding and its popout.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scene {
    pub binding_generation: u64,
    pub change: Change,
    /// Of the bar, at most the granted `allowed_reservation_extent`.
    pub reservation_extent: u32,
    /// Surface 0 is the bar and 1 the popout. The number holds the flags of
    /// `TARGET_POINTER`, and is 0 without them.
    pub targets: Vec<(ContentTarget, u32)>,
}

/// The bar and the popout.
type Pictures = [Option<ContentResourceId>; 2];

#[derive(Debug, Default)]
struct Output {
    binding_generation: u64,
    /// Its `facts_generation` holds the binding.
    frame: FrameStream,
    shown: Pictures,
    /// Of the commit in flight, and what it retires.
    next: Option<(Pictures, Option<ShellFrameRetire>)>,
}

/// Stream ids, candidate generations and transactions are three series of the
/// connection. A number is used once, also if what it named was refused.
pub(super) struct Streams {
    limits: shell_r20::Limits,
    stream: u64,
    candidate: u64,
    transaction: u64,
    /// By source.
    outputs: Vec<Output>,
    /// The last result of each allocation that is held.
    granted: Vec<ContentAllocationResult>,
    /// Retired by us and not released yet.
    retiring: Vec<(TransactionId, ContentResourceId)>,
}

const NOT_NOW: NotAsked = NotAsked::NotNow;

fn malformed(error: CommitError) -> NotAsked {
    NotAsked::Malformed(match error {
        CommitError::Record(error) => error,
        CommitError::OverLimits => ShellFilePayloadError::Value,
    })
}

fn held(client: &Client, binding_generation: u64, role: TargetRole) -> Option<&Held> {
    let of = |held: &&Held| held.binding_generation == binding_generation && held.role == role;
    client.held().iter().find(of)
}

impl Streams {
    pub(super) fn new(limits: &Limits) -> Self {
        let sources = (0..limits.max_bar_sources).map(|_| Output::default());
        Self {
            limits: limits.base.clone(),
            stream: 0,
            candidate: 0,
            transaction: 0,
            outputs: sources.collect(),
            granted: Vec::new(),
            retiring: Vec::new(),
        }
    }

    /// A grant that the client has taken.
    pub(super) fn granted(&mut self, client: &Client, result: &ContentAllocationResult) {
        let is = |a: &ContentAllocationResult| {
            client.held().iter().any(|h| h.allocation == a.allocation)
        };
        self.granted.retain(is);
        self.granted.push(result.clone());
    }

    fn output(&mut self, binding_generation: u64) -> Option<&mut Output> {
        let of = |output: &&mut Output| output.binding_generation == binding_generation;
        self.outputs
            .iter_mut()
            .filter(|_| binding_generation != 0)
            .find(of)
    }

    /// Whether the binding shows a popout's picture, or may do so soon. The
    /// first commit after a change of its bar could not replace both.
    pub(super) fn shows_popout(&self, binding_generation: u64) -> bool {
        self.outputs.iter().any(|output| {
            let next = output.next.and_then(|(next, _)| next[1]);
            output.binding_generation == binding_generation && output.shown[1].or(next).is_some()
        })
    }

    fn is_retiring(&self, resource: ContentResourceId) -> bool {
        self.retiring
            .iter()
            .any(|(_, retired)| *retired == resource)
    }

    pub(super) fn last_candidate(&self) -> u64 {
        self.candidate
    }

    /// For a record that this does not make itself.
    pub(super) fn next_transaction(&self) -> Option<TransactionId> {
        self.transaction.checked_add(1).map(TransactionId::from_raw)
    }

    pub(super) fn transaction_sent(&mut self, transaction: TransactionId) {
        self.transaction = transaction.raw();
    }

    /// The next number of a series, with its use noted.
    fn next(series: &mut u64) -> Result<u64, NotAsked> {
        *series = series.checked_add(1).ok_or(NOT_NOW)?;
        Ok(*series)
    }

    /// A stream for the bar of this binding, once the last one is drained.
    pub(super) fn open(
        &mut self,
        header: ShellFileHeader,
        client: &Client,
        binding_generation: u64,
    ) -> Result<Vec<u8>, NotAsked> {
        let row = client.binding(binding_generation).ok_or(NOT_NOW)?;
        let BindingState::Bound { source, .. } = row.state else {
            return Err(NOT_NOW);
        };
        let bar = held(client, binding_generation, TargetRole::Bar).ok_or(NOT_NOW)?;
        let output = (source as usize)
            .checked_sub(1)
            .and_then(|at| self.outputs.get_mut(at));
        let output = output.ok_or(NOT_NOW)?;
        if client.ended().is_some() || output.frame.state() != FrameStreamState::Closed {
            return Err(NOT_NOW);
        }
        // Session returns what the old binding showed.
        let shows = output.shown != Pictures::default();
        if output.binding_generation != binding_generation && shows {
            return Err(NOT_NOW);
        }
        let transaction = TransactionId::from_raw(Self::next(&mut self.transaction)?);
        let mut key = ShellFrameStreamKey {
            grant: self.limits.base.grant,
            output: bar.output,
            allocation: bar.allocation,
            facts_generation: 0,
            stream_id: Self::next(&mut self.stream)?,
        };
        let record = ShellFrameRecord::Open { transaction, key };
        let record = BoundFrame {
            record,
            binding_generation,
        };
        let bytes = frame::encode(header, &record).map_err(NotAsked::Malformed)?;
        output.binding_generation = binding_generation;
        key.facts_generation = binding_generation;
        output.frame.opening(transaction, key);
        Ok(bytes)
    }

    /// Stops new commits. The one in flight still gets its answer.
    pub(super) fn close(
        &mut self,
        header: ShellFileHeader,
        binding_generation: u64,
    ) -> Result<Vec<u8>, NotAsked> {
        let next = self.transaction.checked_add(1).ok_or(NOT_NOW)?;
        let output = self.output(binding_generation).ok_or(NOT_NOW)?;
        let mut key = output.frame.key().ok_or(NOT_NOW)?;
        if !output.frame.can_close() {
            return Err(NOT_NOW);
        }
        key.facts_generation = 0;
        let transaction = TransactionId::from_raw(next);
        let record = ShellFrameRecord::Close { transaction, key };
        let record = BoundFrame {
            record,
            binding_generation,
        };
        let bytes = frame::encode(header, &record).map_err(NotAsked::Malformed)?;
        output.frame.closing(transaction);
        self.transaction = next;
        Ok(bytes)
    }

    /// The pictures after this change, each of an allocation as it is held now.
    fn pictures(
        &self,
        shown: Pictures,
        loans: &Loans,
        at: [Option<&Held>; 2],
        change: Change,
    ) -> Option<Pictures> {
        let of =
            |at: Option<&Held>, live: &Live| at.is_some_and(|at| at.allocation == live.allocation);
        let newest = |place: usize| {
            let own = loans.pictures().filter(|live| of(at[place], live));
            let usable = own.filter(|live| !self.is_retiring(live.resource));
            let newest = usable.max_by_key(|live| live.number)?.resource;
            (shown[place] != Some(newest)).then_some(newest)
        };
        let mut next = shown;
        match change {
            Change::Nothing => {}
            Change::Bar => next[0] = Some(newest(0)?),
            Change::Popout => next[1] = Some(newest(1)?),
            Change::PopoutLeaves => {
                next[1].take()?;
            }
        }
        let good = |place: usize, resource| {
            loans
                .pictures()
                .any(|live| live.resource == resource && of(at[place], &live))
        };
        let whole = good(0, next[0]?) && next[1].is_none_or(|popout| good(1, popout));
        whole.then_some(next)
    }

    /// Changes one picture at most and retires the one that it replaces.
    pub(super) fn commit(
        &mut self,
        header: ShellFileHeader,
        client: &Client,
        loans: &Loans,
        scene: &Scene,
    ) -> Result<Vec<u8>, NotAsked> {
        let binding_generation = scene.binding_generation;
        let shown = self.output(binding_generation).ok_or(NOT_NOW)?;
        let (key, credit, shown) = (shown.frame.key(), shown.frame.has_credit(), shown.shown);
        let key = key
            .filter(|_| credit && client.ended().is_none())
            .ok_or(NOT_NOW)?;
        let at = [TargetRole::Bar, TargetRole::Popout]
            .map(|role| held(client, binding_generation, role));
        // A bar that has changed needs a new stream.
        if at[0].is_none_or(|bar| bar.allocation != key.allocation) {
            return Err(NOT_NOW);
        }
        let next = self
            .pictures(shown, loans, at, scene.change)
            .ok_or(NOT_NOW)?;
        let count = next.iter().flatten().count();
        let limits = &self.limits.base;
        if count
            > (limits
                .max_candidate_surfaces
                .min(limits.max_candidate_placements)) as usize
        {
            return Err(NOT_NOW);
        }
        let (mut surfaces, mut placements) = (Vec::new(), Vec::new());
        for (place, resource) in next.into_iter().flatten().enumerate() {
            let held = at[place].ok_or(NOT_NOW)?;
            let grant = self
                .granted
                .iter()
                .find(|a| a.allocation == held.allocation);
            let grant = grant.ok_or(NOT_NOW)?;
            let bar = place == 0;
            if bar && scene.reservation_extent > grant.allowed_reservation_extent {
                return Err(NotAsked::Malformed(ShellFilePayloadError::Value));
            }
            surfaces.push(ContentSurface {
                allocation: grant.allocation,
                scale_generation: grant.scale_generation,
                role: place as u16 + 1,
                edge: 1,
                margins: grant.margins,
                reservation_extent: if bar { scene.reservation_extent } else { 0 },
                parent_surface_index: if bar { u16::MAX } else { 0 },
                anchor_parent_rect: if bar {
                    ContentPixelRect::default()
                } else {
                    grant.acknowledged_anchor
                },
            });
            placements.push(ContentPlacement {
                resource,
                surface_index: place as u16,
                destination_x_px: 0,
                destination_y_px: 0,
            });
        }
        let replaced = shown
            .into_iter()
            .zip(next)
            .find(|(old, new)| old != new)
            .and_then(|(old, _)| old);
        let first = self.transaction.checked_add(1).ok_or(NOT_NOW)?;
        let last = first
            .checked_add(replaced.is_some().into())
            .ok_or(NOT_NOW)?;
        let generation = self.candidate.checked_add(1).ok_or(NOT_NOW)?;
        let transaction = TransactionId::from_raw(first);
        let retire = replaced.map(|resource| ShellFrameRetire {
            transaction: TransactionId::from_raw(last),
            resource,
        });
        let commit = ShellFrameCommit {
            transaction,
            candidate: ContentCandidate {
                grant: key.grant,
                output: key.output,
                candidate_generation: generation,
                facts_generation: 0,
                pacing_permit: key.stream_id,
                // The only value that Session takes.
                interaction_generation: 1,
                surfaces,
                placements,
                targets: Vec::new(),
            },
            image: None,
            retire,
        };
        let record = BoundCommit {
            commit,
            binding_generation,
            targets: scene.targets.clone(),
        };
        let bytes = frame::encode_commit(header, &self.limits, &record).map_err(malformed)?;
        if bytes.len() > self.limits.base.max_candidate_bytes as usize {
            return Err(NotAsked::Malformed(ShellFilePayloadError::Value));
        }
        (self.transaction, self.candidate) = (last, generation);
        if let Some(output) = self.output(binding_generation) {
            output
                .frame
                .submitted(&ShellFrameRecord::Commit(record.commit));
            output.next = Some((next, retire));
        }
        Ok(bytes)
    }

    /// Gives back a picture that is neither shown nor in flight.
    pub(super) fn retire(
        &mut self,
        header: ShellFileHeader,
        loans: &Loans,
        resource_id: u64,
    ) -> Result<Vec<u8>, NotAsked> {
        let live = loans
            .pictures()
            .find(|live| live.resource.id == resource_id);
        let resource = live.ok_or(NOT_NOW)?.resource;
        let used = self.outputs.iter().any(|output| {
            let next = output.next.map_or(Pictures::default(), |(next, _)| next);
            output
                .shown
                .iter()
                .chain(&next)
                .any(|used| *used == Some(resource))
        });
        if used || self.is_retiring(resource) {
            return Err(NOT_NOW);
        }
        let transaction = TransactionId::from_raw(Self::next(&mut self.transaction)?);
        let grant = self.limits.base.grant;
        let record = ShellContentRecord::ResourceRetire(ContentResourceRetire { grant, resource });
        let record = ShellFileTransactionRecord {
            transaction,
            record,
        };
        let bytes =
            encode_shell_file_resource_retire(header, &record).map_err(NotAsked::Malformed)?;
        self.retiring.push((transaction, resource));
        Ok(bytes)
    }

    /// One frame event. False if it answers nothing that is open: then the
    /// connection has to end.
    pub(super) fn event(&mut self, loans: &Loans, record: &ShellFrameRecord) -> bool {
        let stream = match record {
            ShellFrameRecord::Opened { key, .. } | ShellFrameRecord::Closed { key, .. } => {
                key.stream_id
            }
            ShellFrameRecord::Refused { stream_id, .. }
            | ShellFrameRecord::Outcome { stream_id, .. } => *stream_id,
            _ => return false,
        };
        let of = |output: &&mut Output| {
            output
                .frame
                .key()
                .is_some_and(|key| key.stream_id == stream)
        };
        let Some(output) = self.outputs.iter_mut().find(of) else {
            return false;
        };
        if output.frame.observe(record).is_err() {
            return false;
        }
        let presented = match record {
            ShellFrameRecord::Outcome { outcome, .. } if outcome.kind != 1 => outcome.kind == 2,
            ShellFrameRecord::Refused {
                request_kind: ShellFileKind::FrameCommit,
                ..
            } => false,
            _ => return true,
        };
        let Some((next, retire)) = output.next.take() else {
            return false;
        };
        if presented {
            let is_live = |resource: &ContentResourceId| {
                loans.pictures().any(|live| live.resource == *resource)
            };
            if let Some(retire) = retire.filter(|retire| is_live(&retire.resource)) {
                self.retiring.push((retire.transaction, retire.resource));
            }
            // At the end of a binding Session can have returned the new one.
            output.shown = next.map(|resource| resource.filter(is_live));
        }
        true
    }

    /// The submit of this request was refused, so nothing answers it.
    pub(super) fn not_taken(&mut self, kind: ShellFileKind, transaction: TransactionId) {
        if kind == ShellFileKind::ResourceRetire {
            self.retiring.retain(|(retired, _)| *retired != transaction);
        }
        for output in &mut self.outputs {
            if output.frame.not_taken(kind, transaction) && kind == ShellFileKind::FrameCommit {
                output.next = None;
            }
        }
    }

    /// Session has returned this picture.
    pub(super) fn returned(&mut self, resource: ContentResourceId) {
        self.retiring.retain(|(_, retired)| *retired != resource);
        for shown in self.outputs.iter_mut().flat_map(|output| &mut output.shown) {
            shown.take_if(|shown| *shown == resource);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/support/output_streams.rs"]
mod tests;
