use sophia_protocol::AuthorityLayoutComparisonResult;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XPresentCompleteRouteOutcome {
    pub routed: bool,
    /// Effective completion mode after current frontend validation.
    pub mode: crate::AuthorityPresentCompletionMode,
    pub layout_comparison: Option<AuthorityLayoutComparisonResult>,
}
