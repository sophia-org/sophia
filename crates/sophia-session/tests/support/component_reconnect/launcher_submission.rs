use super::*;
use sophia_backend_live::session_content_fixture::SessionContentFixture;

impl NativeLauncherContentService {
    /// Move the start of an unfinished close into the past.
    pub(in crate::live_session) fn age_close(&mut self, age: std::time::Duration) {
        let close = self.closing.as_mut().expect("close pending");
        *close.settling.as_mut().expect("close settling") -= age;
    }

    pub(in crate::live_session) fn prepare_fixture_submission(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        backend: &mut SessionContentFixture,
        heads: &[HeadlessOutput],
        catalog: &ShellApplicationCatalog,
    ) {
        let (opening, state_revision) = transport.native_launcher_state().unwrap();
        let native = NativeLauncherCandidateContext {
            opening,
            state_revision,
            catalog,
        };
        let allocations = transport.content_allocation_snapshots();
        let context = ContentCandidateContext {
            output: opening.output,
            facts_generation: 1,
            interaction_generation: 1,
            allocations: &allocations,
        };
        let now = self.content.now_msec();
        assert_eq!(
            transport
                .service_native_launcher_content(context, native, now)
                .unwrap(),
            3
        );
        let (output, generation) = transport.next_content_submission().unwrap();
        assert_eq!(output, opening.output);
        let bundle = transport
            .begin_native_launcher_submission(generation, context, native, now)
            .unwrap();
        super::super::reconnect_fixture::prepare_on(
            &mut self.content,
            transport,
            backend,
            heads,
            bundle,
        );
        self.opening = Some(opening);
        self.submitted = Some(generation);
    }
}
