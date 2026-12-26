// A client's resource ids: which name something now, and what a range given
// out again must not bring with it (t428). Included by runtime.rs.

impl XAuthorityRuntime {
    /// Every id in the client's range that names a resource of its own.
    pub(crate) fn client_ids_in_use(
        &self,
        namespace: NamespaceId,
        range: crate::XWireClientResourceRange,
    ) -> BTreeSet<u32> {
        self.resources
            .records_for_namespace_in_client_range(namespace, range)
            .into_iter()
            .map(|record| record.id)
            .chain(self.graphics_contexts.ids_for_namespace_in_client_range(namespace, range))
            .chain(self.shm_segments.ids_for_namespace_in_client_range(namespace, range))
            .chain(self.glx_contexts.keys().copied())
            .chain(self.glx_drawables.keys().copied())
            .filter_map(|id| u32::try_from(id.local.raw()).ok())
            .filter(|id| range.owns_new_resource(*id))
            .collect()
    }

    /// Drops what others asked of the windows a departed client had here.
    pub(crate) fn forget_client_range(&mut self, range: crate::XWireClientResourceRange) {
        self.visibility_interest.retain(|window| !range.names(*window));
        self.visibility_reported.retain(|window, _| !range.names(*window));
        self.input_authority_mut().forget_client_range(range);
    }
}
