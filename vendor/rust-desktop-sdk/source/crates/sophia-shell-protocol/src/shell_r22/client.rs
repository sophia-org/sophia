//! What a trial client holds on one connection: both files, its grants and the
//! last `SP2D`. Each input is judged with all that came before it. Something
//! that no order of reads can explain ends the connection for good. A file that
//! is only older than another one makes the client read again.
//!
//! Trial policy, which the draft does not state in full. It opens nothing and
//! sends nothing. The loans stay outside, so they settle whatever is said here.
mod requests;
pub use requests::{Ask, NotAsked, Want};

use super::discovery::TargetRole;
use super::matching::{Held, Known, Pair, Row, pair};
use super::record::{Connection, Record, Refused};
use super::{
    BindingState, OutputBinding, OutputBindings, SOURCES, allocation,
    selection::{Limits, REVISION},
};
use crate::shell_files::{
    ShellFileKind, ShellFilePayloadError, decode_shell_file_object_published_at_revision,
    decode_shell_file_outputs,
};
use crate::{
    ContentGrant, ContentLimits, ContentOutputFacts, ContentOutputId, ShellContentRecord,
    TransactionId,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum File {
    Outputs,
    OutputBindings,
}

/// Why the connection has to end. Send nothing more and close it. A source with
/// an open loan stays taken, because Session may still read it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ended {
    Malformed(ShellFilePayloadError),
    /// Of another connection, grant or channel.
    Foreign,
    /// A file or an announcement is older than the one before it.
    WentBack,
    /// One publication with two contents, or two objects that cannot both hold.
    Contradicts,
}

/// A file that is open. What it must not be older than is fixed here.
#[derive(Debug)]
#[must_use]
pub struct Pin {
    file: File,
    qid: u64,
    announced: u64,
    announcements: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Feed {
    /// The facts and the qid of the last announcement, and how many there were.
    announced: (u64, u64),
    announcements: u64,
    /// Of the object that was read: its facts, its qid and the announcements
    /// before it was opened. The facts are 0 before the first read.
    facts: u64,
    qid: u64,
    opened_after: u64,
}

impl Feed {
    /// A newer object is announced. Two publications under the same facts
    /// differ only by qid, so an older one can ask for one more read.
    fn behind(&self) -> bool {
        self.facts == 0
            || self.announcements > self.opened_after
                && self.announced.1 != self.qid
                && self.announced.0 >= self.facts
    }

    /// One qid names one object, and its announcement carries its facts.
    fn agrees(&self) -> bool {
        self.facts == 0 || self.announced.1 != self.qid || self.announced.0 == self.facts
    }
}

/// The state of one connection. A method that fails has ended it, and every
/// later one gives the same answer.
#[derive(Debug)]
pub struct Client {
    connection: Connection,
    limits: ContentLimits,
    ended: Option<Ended>,
    /// By [`File`].
    feeds: [Feed; 2],
    outputs: ContentOutputFacts,
    bindings: OutputBindings,
    held: Vec<Held>,
    /// In any file. `SP2D` can be ahead of the files, so it does not count.
    highest_binding: u64,
    highest_allocation: u64,
    /// In the order asked. The last id counts for the connection.
    asked: Vec<requests::Asked>,
    last_request: u64,
    record: Option<Record>,
    /// By source, the newest binding that a file or an `SP2D` showed.
    newest: [Option<(u64, ContentOutputId)>; 3],
}

impl Client {
    /// `limits` are those of the connection. `None` if they have no source or
    /// more than three. Take `channel` from what the connection was granted, and
    /// never from an `SP2D`.
    pub fn new(limits: &Limits, channel: u64) -> Option<Self> {
        let content = limits.base.base.clone();
        let grant = content.grant;
        let connection = Connection {
            grant,
            channel,
            max_bar_sources: limits.max_bar_sources,
            // The bit can be selected and the overlay still not granted. The
            // decoder refuses a 1 here without the bit.
            overlay: limits.base.max_overlays == 1,
        };
        SOURCES
            .contains(&limits.max_bar_sources.into())
            .then(|| Self {
                connection,
                limits: content,
                ended: None,
                feeds: [Feed::default(); 2],
                outputs: ContentOutputFacts {
                    grant,
                    facts_generation: 0,
                    outputs: Vec::new(),
                },
                bindings: OutputBindings {
                    transaction: TransactionId::from_raw(0),
                    grant,
                    facts_generation: 0,
                    bindings_revision: 0,
                    rows: Vec::new(),
                },
                held: Vec::new(),
                highest_binding: 0,
                highest_allocation: 0,
                asked: Vec::new(),
                last_request: 0,
                record: None,
                newest: [None; 3],
            })
    }

    /// The last allocation id that was granted.
    pub fn highest_allocation(&self) -> u64 {
        self.highest_allocation
    }

    /// The allocations that are granted and not over.
    pub fn held(&self) -> &[Held] {
        &self.held
    }

    /// The row of this binding in the last `OutputBindings`, if it is there.
    pub fn binding(&self, generation: u64) -> Option<&OutputBinding> {
        let of =
            |row: &&OutputBinding| row.state.held().is_some_and(|(held, _)| held == generation);
        self.bindings.rows.iter().find(of)
    }

    pub fn ended(&self) -> Option<&Ended> {
        self.ended.as_ref()
    }

    /// One whole `ObjectPublished` event, in the order of the journal. Those of
    /// other objects change nothing.
    ///
    /// # Errors
    /// [`Ended`], as for every input below.
    pub fn announced(&mut self, event: &[u8]) -> Result<(), Ended> {
        self.input(|client| {
            let value = decode_shell_file_object_published_at_revision(event, REVISION)
                .map_err(Ended::Malformed)?;
            client.epoch(event)?;
            let file = match value.object {
                ShellFileKind::Outputs => File::Outputs,
                ShellFileKind::OutputBindings => File::OutputBindings,
                _ => return Ok(()),
            };
            let feed = &mut client.feeds[file as usize];
            if value.generation < feed.announced.0 {
                return Err(Ended::WentBack);
            }
            if value.qid == feed.announced.1 && value.generation != feed.announced.0 {
                return Err(Ended::Contradicts);
            }
            feed.announced = (value.generation, value.qid);
            feed.announcements += 1;
            feed.agrees().then_some(()).ok_or(Ended::Contradicts)
        })
    }

    /// The file is being opened and `qid` is the one expected. Call it when the
    /// open is sent, because a newer announcement can cross it. If the open
    /// fails or gives another qid, drop the pin.
    pub fn opened(&self, file: File, qid: u64) -> Pin {
        let feed = self.feeds[file as usize];
        Pin {
            file,
            qid,
            announced: feed.announced.0,
            announcements: feed.announcements,
        }
    }

    /// The whole file behind `pin`. One that was opened before a newer
    /// announcement is still good, and [`Client::to_read`] names it again.
    ///
    /// # Errors
    /// [`Ended`]
    pub fn read(&mut self, pin: Pin, bytes: &[u8]) -> Result<(), Ended> {
        self.input(|client| {
            let last = client.feeds[pin.file as usize];
            let same_qid = last.facts != 0 && pin.qid == last.qid;
            let facts = match pin.file {
                File::Outputs => client.read_outputs(bytes, same_qid)?,
                File::OutputBindings => client.read_bindings(bytes, same_qid)?,
            };
            if facts < pin.announced {
                return Err(Ended::WentBack);
            }
            let feed = &mut client.feeds[pin.file as usize];
            (feed.facts, feed.qid, feed.opened_after) = (facts, pin.qid, pin.announcements);
            feed.agrees().then_some(()).ok_or(Ended::Contradicts)
        })
    }

    fn read_outputs(&mut self, bytes: &[u8], same_qid: bool) -> Result<u64, Ended> {
        let value = decode_shell_file_outputs(bytes).map_err(Ended::Malformed)?;
        self.epoch(bytes)?;
        let ShellContentRecord::OutputFacts(mut value) = value.record else {
            return Err(Ended::Contradicts);
        };
        self.of_this_grant(value.grant)?;
        // The order of the rows has no meaning, and the transaction is no fact.
        value.outputs.sort_unstable_by_key(|row| row.output.id);
        let (facts, last) = (value.facts_generation, self.outputs.facts_generation);
        if facts < last {
            return Err(Ended::WentBack);
        }
        if (facts == last || same_qid) && value != self.outputs {
            return Err(Ended::Contradicts);
        }
        self.outputs = value;
        Ok(facts)
    }

    fn read_bindings(&mut self, bytes: &[u8], same_qid: bool) -> Result<u64, Ended> {
        let mut value = OutputBindings::decode(bytes, self.connection.max_bar_sources.into())
            .map_err(Ended::Malformed)?;
        self.of_this_grant(value.grant)?;
        value.transaction = self.bindings.transaction;
        value.rows.sort_unstable_by_key(|row| row.output.id);
        let (facts, revision) = (value.facts_generation, value.bindings_revision);
        let last = &self.bindings;
        if facts < last.facts_generation || revision < last.bindings_revision {
            return Err(Ended::WentBack);
        }
        // Each publication has its own revision and its own qid.
        if (revision == last.bindings_revision) != same_qid || same_qid && value != *last {
            return Err(Ended::Contradicts);
        }
        for row in &value.rows {
            let Some((generation, source)) = row.state.held() else {
                continue;
            };
            if !self.follows(row, generation) {
                return Err(Ended::Contradicts);
            }
            self.same_binding(generation, Some(source), row.output)?;
        }
        for row in &value.rows {
            if let Some((generation, source)) = row.state.held() {
                self.highest_binding = self.highest_binding.max(generation);
                self.keep(generation, source, row.output);
            }
        }
        self.bindings = value;
        Ok(facts)
    }

    /// One whole `AllocationResult` event, judged with the grants alone. It does
    /// not name a role, so `role` is that of the request, or of the allocation
    /// that ends. A connection that asks uses [`Client::answered`].
    ///
    /// # Errors
    /// [`Ended`]
    pub fn allocated(&mut self, event: &[u8], role: TargetRole) -> Result<(), Ended> {
        self.input(|client| {
            let bound = allocation::decode_result(event).map_err(Ended::Malformed)?;
            client.epoch(event)?;
            let ShellContentRecord::AllocationResult(value) = bound.value.record else {
                return Err(Ended::Contradicts);
            };
            client.of_this_grant(value.grant)?;
            // A refused request changes nothing that is held.
            if value.status == 2 {
                return Ok(());
            }
            let granted = value.status == 1;
            let new = Held {
                allocation: value.allocation,
                output: value.output,
                width: value.pixel.width,
                height: value.pixel.height,
                binding_generation: bound.binding_generation,
                role,
            };
            let (id, generation) = (new.allocation.id, new.allocation.generation);
            let Some(at) = client.held.iter().position(|h| h.allocation.id == id) else {
                if granted {
                    if id <= client.highest_allocation || !client.has_room(&new) {
                        return Err(Ended::Contradicts);
                    }
                    client.same_binding(new.binding_generation, None, new.output)?;
                    client.highest_allocation = id;
                    client.held.push(new);
                }
                return Ok(());
            };
            // An allocation keeps its output and binding. A change gives it the
            // next generation, and an end names the one it has.
            let old = client.held[at];
            let kept = (old.output, old.binding_generation) == (new.output, new.binding_generation);
            let changed = u64::from(granted);
            let current = old.allocation.generation.checked_add(changed) == Some(generation);
            if !kept || !current || granted && old.role != role {
                return Err(Ended::Contradicts);
            }
            if granted {
                client.held[at] = new;
            } else {
                client.held.remove(at);
            }
            Ok(())
        })
    }

    /// The bytes of one `SP2D` read, in place of the record before.
    ///
    /// # Errors
    /// [`Ended`]
    pub fn discovered(&mut self, bytes: &[u8]) -> Result<(), Ended> {
        self.input(|client| {
            let record = Record::read(bytes, client.connection, &client.known())?;
            for t in &record.discovery().targets {
                client.same_binding(t.binding_generation, Some(t.source), t.output)?;
            }
            for t in &record.discovery().targets {
                client.keep(t.binding_generation, t.source, t.output);
            }
            client.record = Some(record);
            Ok(())
        })
    }

    /// The record to offer from, judged with everything read so far. Only its
    /// held rows are usable. They stay so while the client has to read.
    pub fn record(&self) -> Option<&Record> {
        self.record.as_ref()
    }

    /// The file to read next, or `None` if both are read and agree. Until then
    /// make no new allocation and change none. There is no time limit.
    pub fn to_read(&self) -> Option<File> {
        let [outputs, bindings] = &self.feeds;
        if outputs.behind() || outputs.facts < bindings.facts {
            Some(File::Outputs)
        } else if bindings.behind() || bindings.facts < outputs.facts {
            Some(File::OutputBindings)
        } else {
            None
        }
    }

    /// Whether an allocation may be asked for or changed now. A release is
    /// allowed until the connection has ended.
    pub fn may_request(&self) -> bool {
        self.ended.is_none() && self.to_read().is_none()
    }

    /// Whether a bar may be asked for on this binding. The caller leaves out one
    /// whose request has no answer yet.
    pub fn may_ask(&self, binding_generation: u64) -> bool {
        let bar =
            |h: &Held| (h.role, h.binding_generation) == (TargetRole::Bar, binding_generation);
        // Such a row shows that Session has granted it. The result is on its way.
        let granted = self.record.as_ref().is_some_and(|record| {
            let rows = record
                .discovery()
                .targets
                .iter()
                .zip(&record.matching().rows);
            rows.into_iter().any(|(target, row)| {
                *row == Row::Ungranted && target.binding_generation == binding_generation
            })
        });
        self.may_request()
            && self.bound(binding_generation)
            && !granted
            && !self.held.iter().any(bar)
    }

    /// Whether a change may be asked for, of an allocation that is held.
    pub fn may_change(&self, allocation_id: u64) -> bool {
        let held = self.held.iter().find(|h| h.allocation.id == allocation_id);
        self.may_request() && held.is_some_and(|h| self.bound(h.binding_generation))
    }

    fn bound(&self, binding_generation: u64) -> bool {
        let bound = |row: &OutputBinding| matches!(row.state, BindingState::Bound { generation, .. } if generation == binding_generation);
        self.bindings.rows.iter().any(bound)
    }

    fn known(&self) -> Known<'_> {
        Known {
            outputs: &self.outputs,
            bindings: &self.bindings,
            held: &self.held,
            highest_binding: self.highest_binding,
            highest_allocation: self.highest_allocation,
        }
    }

    /// Takes one input and then judges everything together.
    fn input(&mut self, take: impl FnOnce(&mut Self) -> Result<(), Ended>) -> Result<(), Ended> {
        if let Some(ended) = &self.ended {
            return Err(ended.clone());
        }
        let result = take(self).and_then(|()| self.judge());
        if let Err(ended) = &result {
            self.ended = Some(ended.clone());
            self.record = None;
        }
        result
    }

    fn judge(&mut self) -> Result<(), Ended> {
        if let Some(record) = self.record.take() {
            self.record = Some(record.again(&self.known())?);
        }
        // A file that was not read has facts 0, so a pair of one file only differs.
        if pair(&self.outputs, &self.bindings) == Pair::Mismatch {
            return Err(Ended::Contradicts);
        }
        Ok(())
    }

    /// Whether one more can be live. Session ends an allocation before it grants
    /// what takes its place. There is one popout and one overlay, and a bar for
    /// each source. So at most four are live, or five with an overlay.
    fn has_room(&self, new: &Held) -> bool {
        let count = |same: fn(&Held, &Held) -> bool| {
            let held = self.held.iter();
            held.filter(|h| same(h, new)).count()
        };
        let of_role = count(|h, new| h.role == new.role);
        let on_output = count(|h, new| h.output.id == new.output.id);
        let role_has_room = match new.role {
            // A binding has one output for good, so this is one bar for each.
            TargetRole::Bar => {
                of_role < self.connection.max_bar_sources.into()
                    && count(|h, new| (h.role, h.output.id) == (new.role, new.output.id)) == 0
            }
            TargetRole::Popout => of_role == 0 && self.limits.max_popouts_per_output != 0,
            TargetRole::Overlay => of_role == 0 && self.connection.overlay,
        };
        role_has_room
            && self.held.len() < self.limits.max_allocations_total as usize
            && on_output < self.limits.max_allocations_per_output as usize
    }

    /// Whether a row can come after the last file. Each file lists every binding
    /// that is not retired, and generations are issued in order. So one that is
    /// missing there, and not above all before it, has retired for good. Before
    /// the first file every one is new.
    fn follows(&self, row: &OutputBinding, generation: u64) -> bool {
        let mut last = self.bindings.rows.iter();
        match last.find(|last| last.state.held().is_some_and(|(g, _)| g == generation)) {
            Some(last) => {
                matches!(last.state, BindingState::Bound { .. })
                    || matches!(row.state, BindingState::Retiring { .. })
            }
            None => generation > self.highest_binding,
        }
    }

    /// A binding generation has one source and one output for good. It is
    /// compared with the last file, the held grants and the newest binding of
    /// each source. An older one that none of them names is forgotten.
    fn same_binding(
        &self,
        generation: u64,
        source: Option<u32>,
        output: ContentOutputId,
    ) -> Result<(), Ended> {
        let listed = self.bindings.rows.iter().filter_map(|row| {
            let (generation, source) = row.state.held()?;
            Some((generation, Some(source), row.output))
        });
        let newest = self.newest.iter().zip(1..).filter_map(|(newest, source)| {
            let (generation, output) = (*newest)?;
            Some((generation, Some(source), output))
        });
        // A grant does not name its source.
        let held = self.held.iter();
        let held = held.map(|h| (h.binding_generation, None, h.output));
        let same = listed.chain(newest).chain(held).all(|(g, s, o)| {
            g != generation || o == output && (s == source || s.is_none() || source.is_none())
        });
        same.then_some(()).ok_or(Ended::Contradicts)
    }

    /// `source` is 1 to 3, as the decoders require.
    fn keep(&mut self, generation: u64, source: u32, output: ContentOutputId) {
        let newest = &mut self.newest[source as usize - 1];
        if newest.is_none_or(|(last, _)| generation > last) {
            *newest = Some((generation, output));
        }
    }

    fn of_this_grant(&self, grant: ContentGrant) -> Result<(), Ended> {
        (grant == self.connection.grant)
            .then_some(())
            .ok_or(Ended::Foreign)
    }

    /// The envelope of an event or file, already decoded, names the connection too.
    fn epoch(&self, bytes: &[u8]) -> Result<(), Ended> {
        (bytes.get(8..16) == Some(&self.connection.grant.connection_epoch.to_le_bytes()))
            .then_some(())
            .ok_or(Ended::Foreign)
    }
}

impl From<Refused> for Ended {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Malformed(error) => Self::Malformed(error),
            Refused::Foreign => Self::Foreign,
            Refused::Contradicts(_) => Self::Contradicts,
        }
    }
}
