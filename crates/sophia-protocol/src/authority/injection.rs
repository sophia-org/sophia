//! What an authority answers a caller that asks to inject input.
//!
//! Passive answers only. Who may inject, and the grant that says so, stay
//! with whoever issues the means: an admission context alone is not an
//! injection grant, and no grant record is named here until a caller
//! consumes one.

/// Why a caller was not given the means to inject.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InjectionIssueRefusal {
    /// The instance issues no injection at all.
    Unavailable,
    /// This admission exists and may not inject. Distinguished from the above
    /// because one describes the server and the other describes the client,
    /// and a record that collapsed them could not say which.
    Denied,
}

impl core::fmt::Display for InjectionIssueRefusal {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("X11 synthetic input unavailable"),
            Self::Denied => formatter.write_str("X11 synthetic input denied"),
        }
    }
}

impl std::error::Error for InjectionIssueRefusal {}

/// Work accepted into the authority's order.
///
/// Acceptance and not completion. The request this answers has been ordered,
/// not processed, and a caller that treated this as the end of the work would
/// release its client before the input had happened. What says the work
/// finished is the completion the authority reports separately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InjectionAccepted {
    /// Where the work sits in an authority's single order, as that order
    /// numbers it. `None` for an injector that submits to a shared routed
    /// ingress, which has no such order to name.
    pub sequence: Option<u64>,
}

/// Why injected work was not accepted.
///
/// Each cause keeps its own answer, because a caller acts on them
/// differently: one says wait, one says stop, and one says nothing was
/// established at all. Collapsing them would tell a client to give up when it
/// should retry, or report a decision where none was made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InjectionRefusal {
    /// The grant's one completion cell is still held by the request before
    /// this one. Worth retrying, and the retry becomes possible exactly when
    /// that request is observed.
    Saturated,
    /// The consumer is gone.
    Disconnected,
    /// Nothing could be established: the ledger or the shared queue could not
    /// be reached. Not a refusal on the terms of the request.
    Unavailable,
    /// Refused on its terms. A transition is in flight, or routing is closed.
    Denied,
    /// No identity remains to carry the work. Terminal: retrying cannot
    /// create a number that does not exist.
    Exhausted,
}
