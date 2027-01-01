//! Two pre-funded sources on one bar connection. The host supplies logical
//! outputs, already grouped for mirrors. Positions are deliberately absent.
//! This owner neither negotiates a revision nor grants an allocation.

use sophia_protocol::{
    ContentGrant, ContentLimits, ContentOutputFacts, ContentOutputFactsEntry, ContentOutputId,
};

pub(super) const SOURCES: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputEligibility {
    Eligible,
    UnsupportedScale,
    Excluded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnboundReason {
    UnsupportedScale,
    AllBound,
    Excluded,
    Settling,
    GenerationExhausted,
}

/// Source numbers start at one. All fields participate in settlement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputBindingKey {
    pub grant: ContentGrant,
    pub output: ContentOutputId,
    pub binding_generation: u64,
    pub source: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputBindingRow {
    Bound(OutputBindingKey),
    Retiring(OutputBindingKey),
    Unbound(ContentOutputId, UnboundReason),
}

impl OutputBindingRow {
    pub fn output(self) -> ContentOutputId {
        match self {
            Self::Bound(key) | Self::Retiring(key) => key.output,
            Self::Unbound(output, _) => output,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutputBindingsSnapshot {
    pub grant: ContentGrant,
    pub facts_generation: u64,
    pub bindings_revision: u64,
    pub rows: Vec<OutputBindingRow>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputBindingError {
    InvalidFacts,
    Stale,
    LoanHeld,
    PublicationFailed,
    Exhausted,
    Disconnected,
}

/// An old completion cannot settle a later loan, even on an unchanged binding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputBindingLoan {
    key: OutputBindingKey,
    sequence: u64,
}

#[derive(Clone, Copy)]
struct Occupant {
    key: OutputBindingKey,
    retiring: bool,
    loan: Option<OutputBindingLoan>,
}

type Outputs = Vec<(ContentOutputFactsEntry, OutputEligibility)>;

#[derive(Clone)]
struct Table {
    outputs: Outputs,
    sources: [Option<Occupant>; SOURCES],
    last_generation: u64,
}

impl Table {
    fn occupant(&self, key: OutputBindingKey) -> Result<usize, OutputBindingError> {
        self.sources
            .iter()
            .position(|slot| slot.is_some_and(|s| s.key == key))
            .ok_or(OutputBindingError::Stale)
    }

    fn eligible(&self, id: u64) -> Option<&ContentOutputFactsEntry> {
        self.outputs.iter().find_map(|(facts, eligibility)| {
            (facts.output.id == id && *eligibility == OutputEligibility::Eligible).then_some(facts)
        })
    }

    fn bind(&mut self, grant: ContentGrant, output: ContentOutputId, index: usize) {
        let Some(generation) = self.last_generation.checked_add(1) else {
            return;
        };
        self.last_generation = generation;
        self.sources[index] = Some(Occupant {
            key: OutputBindingKey {
                grant,
                output,
                binding_generation: generation,
                source: (index + 1) as u16,
            },
            retiring: false,
            loan: None,
        });
    }

    fn rows(&mut self, grant: ContentGrant) -> Vec<OutputBindingRow> {
        let mut rows = Vec::with_capacity(self.outputs.len() + SOURCES);
        // Reserve *all* occupants first, including old generations of outputs
        // which returned during retirement, even when another source is free.
        for slot in self.sources.iter().flatten() {
            rows.push(if slot.retiring {
                OutputBindingRow::Retiring(slot.key)
            } else {
                OutputBindingRow::Bound(slot.key)
            });
        }
        for i in 0..self.outputs.len() {
            let (entry, eligibility) = &self.outputs[i];
            let output = entry.output;
            if rows.iter().any(|row| row.output().id == output.id) {
                continue;
            }
            let reason = match eligibility {
                OutputEligibility::UnsupportedScale => UnboundReason::UnsupportedScale,
                OutputEligibility::Excluded => UnboundReason::Excluded,
                OutputEligibility::Eligible if self.last_generation == u64::MAX => {
                    UnboundReason::GenerationExhausted
                }
                OutputEligibility::Eligible => {
                    if let Some(index) = self.sources.iter().position(Option::is_none) {
                        self.bind(grant, output, index);
                        rows.push(OutputBindingRow::Bound(
                            self.sources[index].expect("generation available").key,
                        ));
                        continue;
                    }
                    if self
                        .sources
                        .iter()
                        .flatten()
                        .any(|s| s.retiring && self.eligible(s.key.output.id).is_none())
                    {
                        UnboundReason::Settling
                    } else {
                        UnboundReason::AllBound
                    }
                }
            };
            rows.push(OutputBindingRow::Unbound(output, reason));
        }
        rows
    }
}

pub struct OutputBindings {
    grant: ContentGrant,
    table: Table,
    published: Option<OutputBindingsSnapshot>,
    last_loan: u64,
    disconnected: bool,
}

impl OutputBindings {
    pub fn new(grant: ContentGrant) -> Result<Self, OutputBindingError> {
        if grant.connection_epoch == 0 || grant.content_grant_epoch == 0 {
            return Err(OutputBindingError::InvalidFacts);
        }
        Ok(Self {
            grant,
            table: Table {
                outputs: Vec::new(),
                sources: [None; SOURCES],
                last_generation: 0,
            },
            published: None,
            last_loan: 0,
            disconnected: false,
        })
    }

    pub fn snapshot(&self) -> Option<&OutputBindingsSnapshot> {
        self.published.as_ref()
    }

    pub fn last_issued(&self) -> u64 {
        self.table.last_generation
    }

    /// After checking the grant and request id. Retired generations take
    /// precedence over output lookup. Only the last comparison uses the
    /// claimed output generation.
    pub fn resolve(
        &self,
        output: ContentOutputId,
        generation: u64,
    ) -> Result<OutputBindingKey, super::ContentAllocationError> {
        use super::ContentAllocationError as Error;
        if generation == 0 || generation > self.last_issued() {
            return Err(Error::Malformed);
        }
        let key = self
            .table
            .sources
            .iter()
            .flatten()
            .find(|slot| !slot.retiring && slot.key.binding_generation == generation)
            .ok_or(Error::Stale)?
            .key;
        if !self
            .table
            .outputs
            .iter()
            .any(|(f, _)| f.output.id == output.id)
        {
            return Err(Error::OutputLost);
        }
        if self.snapshot().is_some_and(|s| {
            s.rows
                .iter()
                .any(|row| matches!(row, OutputBindingRow::Unbound(o,_) if o.id == output.id))
        }) {
            return Err(Error::Budget);
        }
        (key.output == output).then_some(key).ok_or(Error::Stale)
    }

    pub fn current(&self, key: OutputBindingKey) -> bool {
        !self.disconnected
            && self
                .table
                .sources
                .iter()
                .flatten()
                .any(|s| !s.retiring && s.key == key)
    }

    /// The caller must commit Outputs and bindings together, in that order,
    /// or return false without publishing either. The callback runs once on a
    /// proposed change, never on a no-op. No staged loan or key escapes as live.
    pub fn publish(
        &mut self,
        facts: &ContentOutputFacts,
        eligibility: impl Fn(&ContentOutputFactsEntry) -> OutputEligibility,
        commit: impl FnOnce(&OutputBindingsSnapshot) -> bool,
    ) -> Result<(), OutputBindingError> {
        if self.disconnected {
            return Err(OutputBindingError::Disconnected);
        }
        let limits = ContentLimits::prototype(self.grant);
        if facts.grant != self.grant
            || facts.facts_generation == 0
            || facts.outputs.len() > limits.max_outputs as usize
            || facts.outputs.iter().enumerate().any(|(i, f)| {
                f.output.id == 0
                    || f.output.generation == 0
                    || f.local_width == 0
                    || f.local_height == 0
                    || f.scale_generation == 0
                    || f.scale_numerator == 0
                    || f.scale_denominator == 0
                    || f.scale_numerator > limits.max_scale_numerator
                    || f.scale_denominator > limits.max_scale_denominator
                    || (2..=f.scale_denominator).any(|n| {
                        f.scale_denominator.is_multiple_of(n) && f.scale_numerator.is_multiple_of(n)
                    })
                    || facts.outputs[..i]
                        .iter()
                        .any(|prior| prior.output.id == f.output.id)
            })
        {
            return Err(OutputBindingError::InvalidFacts);
        }
        let mut outputs: Outputs = facts
            .outputs
            .iter()
            .map(|f| (f.clone(), eligibility(f)))
            .collect();
        outputs.sort_unstable_by_key(|(f, _)| f.output.id);
        if let Some(previous) = &self.published {
            if facts.facts_generation < previous.facts_generation {
                return Err(OutputBindingError::Stale);
            }
            if facts.facts_generation == previous.facts_generation {
                if outputs
                    .iter()
                    .map(|(f, _)| f)
                    .ne(self.table.outputs.iter().map(|(f, _)| f))
                {
                    return Err(OutputBindingError::InvalidFacts);
                }
                if outputs == self.table.outputs {
                    return Ok(());
                }
            }
        }
        let mut next = Table {
            outputs,
            sources: self.table.sources,
            last_generation: self.table.last_generation,
        };
        // Once retirement is published, even a return to the original
        // geometry must finish draining and receive a fresh generation.
        for (index, source) in self.table.sources.iter().enumerate() {
            if let Some(mut slot) = *source {
                let id = slot.key.output.id;
                slot.retiring |= self.table.eligible(id) != next.eligible(id);
                next.sources[index] = Some(slot);
            }
        }
        self.commit(next, facts.facts_generation, commit)
    }

    fn commit(
        &mut self,
        mut next: Table,
        facts_generation: u64,
        commit: impl FnOnce(&OutputBindingsSnapshot) -> bool,
    ) -> Result<(), OutputBindingError> {
        let revision = self.published.as_ref().map_or(0, |p| p.bindings_revision);
        let snapshot = OutputBindingsSnapshot {
            grant: self.grant,
            facts_generation,
            bindings_revision: revision
                .checked_add(1)
                .ok_or(OutputBindingError::Exhausted)?,
            rows: next.rows(self.grant),
        };
        if !commit(&snapshot) {
            return Err(OutputBindingError::PublicationFailed);
        }
        self.table = next;
        self.published = Some(snapshot);
        Ok(())
    }

    pub fn begin_loan(
        &mut self,
        key: OutputBindingKey,
    ) -> Result<OutputBindingLoan, OutputBindingError> {
        if self.disconnected {
            return Err(OutputBindingError::Disconnected);
        }
        let index = self.table.occupant(key)?;
        let slot = self.table.sources[index].as_mut().expect("occupied");
        if slot.retiring {
            return Err(OutputBindingError::Stale);
        }
        if slot.loan.is_some() {
            return Err(OutputBindingError::LoanHeld);
        }
        self.last_loan = self
            .last_loan
            .checked_add(1)
            .ok_or(OutputBindingError::Exhausted)?;
        let loan = OutputBindingLoan {
            key,
            sequence: self.last_loan,
        };
        slot.loan = Some(loan);
        Ok(loan)
    }

    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer"
    ))]
    pub(super) fn current_loan(&self, loan: OutputBindingLoan) -> bool {
        self.current(loan.key) && self.holds_loan(loan)
    }

    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer"
    ))]
    pub(super) fn holds_loan(&self, loan: OutputBindingLoan) -> bool {
        self.table.sources[usize::from(loan.key.source - 1)].is_some_and(|s| s.loan == Some(loan))
    }

    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer"
    ))]
    pub(super) fn loan_free(&self, key: OutputBindingKey) -> bool {
        self.table
            .sources
            .iter()
            .flatten()
            .any(|s| s.key == key && s.loan.is_none())
    }

    /// Only after confirmed completion or cancellation before the copy began.
    /// Uncertain completion requires disconnect, never settlement by timeout.
    pub fn settle_loan(&mut self, loan: OutputBindingLoan) -> Result<(), OutputBindingError> {
        let index = self.table.occupant(loan.key)?;
        let slot = self.table.sources[index].as_mut().expect("occupied");
        if slot.loan != Some(loan) {
            return Err(OutputBindingError::Stale);
        }
        slot.loan = None;
        Ok(())
    }

    /// Called after all pending work, children and destination readers have
    /// settled. A refused publication can be retried without redoing that work.
    pub fn settle_retirement(
        &mut self,
        key: OutputBindingKey,
        commit: impl FnOnce(&OutputBindingsSnapshot) -> bool,
    ) -> Result<(), OutputBindingError> {
        let index = self.table.occupant(key)?;
        let slot = self.table.sources[index].expect("occupied");
        if !slot.retiring {
            return Err(OutputBindingError::Stale);
        }
        if slot.loan.is_some() {
            return Err(OutputBindingError::LoanHeld);
        }
        if self.disconnected {
            self.table.sources[index] = None;
            return Ok(());
        }
        let mut next = self.table.clone();
        next.sources[index] = None;
        // A resized or returning occupant has priority over every waiter.
        if let Some(entry) = self.table.eligible(key.output.id) {
            next.bind(self.grant, entry.output, index);
        }
        self.commit(
            next,
            self.published
                .as_ref()
                .expect("published binding")
                .facts_generation,
            commit,
        )
    }

    /// Closing the connection never releases an outstanding source loan.
    pub fn disconnect(&mut self) {
        self.disconnected = true;
        self.published = None;
        for slot in self.table.sources.iter_mut().flatten() {
            slot.retiring = true;
        }
    }

    /// No sources have occupants. This does not prove process custody or
    /// release the launch reservation.
    pub fn drained(&self) -> bool {
        self.table.sources.iter().all(Option::is_none)
    }
}
