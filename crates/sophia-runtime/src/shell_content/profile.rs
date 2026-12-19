/// Immutable store vocabulary selected by the Session admission owner.
/// This prepares storage; it is not a negotiated capability or focus grant.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ContentStoreProfile {
    #[default]
    Legacy,
    NativeLauncher,
    /// Persistent catalog content; independently negotiated from transient menus.
    PersistentCatalog,
    /// One operator-selected edge, with ordinary content actions only.
    Edge,
}

impl ContentStoreProfile {
    pub(super) fn plain_candidates(self) -> bool {
        matches!(self, Self::Legacy | Self::Edge)
    }
}
