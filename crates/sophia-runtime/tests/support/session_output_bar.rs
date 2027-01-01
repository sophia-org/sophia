//! Supply only the completed selection, decoded inbound request and copy
//! lifetime. Session and Runtime still use the live export and registry.
use super::*;
use crate::OutputBindingKey;
use crate::shell_transport::{ShellSessionTransport, ShellTransportConnection, files};
use sophia_protocol::{ContentAllocationRequest, ContentLimits, ShellV1ServerWelcome};
use std::os::unix::net::UnixStream;
use std::path::Path;

impl ShellSessionTransport {
    #[doc(hidden)]
    pub fn output_bar_for_test(
        directory: &Path,
        uid: u32,
        limits: ContentLimits,
    ) -> (Self, UnixStream) {
        let epoch = limits.grant.connection_epoch;
        let mut owner = Self::bind_for_supervised_uid(directory, uid).unwrap();
        owner
            .state
            .reserve_output_bars(&mut owner.content_epochs, limits.clone())
            .unwrap();
        let (server, peer) = UnixStream::pair().unwrap();
        let mut export = ShellFiles::awaiting_negotiation(
            epoch,
            "bar",
            false,
            files::journal_bounds(wire::allocation::RESULT_BYTES),
            100,
            Instant::now(),
        );
        let welcome = ShellV1ServerWelcome {
            selected_revision: wire::selection::REVISION,
            connection_epoch: epoch,
            capabilities: wire::selection::BASE
                | sophia_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION,
            max_descriptors: sophia_protocol::SOPHIA_SHELL_MAX_DESCRIPTORS as u16,
            max_label_bytes: sophia_protocol::MAX_CHROME_LABEL_LEN as u16,
            max_pending_activations: sophia_protocol::SOPHIA_SHELL_MAX_PENDING_ACTIVATIONS as u16,
        };
        let encoded = wire::selection::Limits {
            base: crate::panel_r20::r20_limits(&limits, Default::default()),
            max_bar_sources: 2,
        }
        .encode(
            ShellFileHeader {
                kind: ShellFileKind::Limits,
                connection_epoch: epoch,
                submission_id: 0,
                sequence: 0,
            },
            0,
        )
        .unwrap();
        export.attached = true;
        export
            .complete_negotiation_with_image_revision(
                Some((encoded, limits.clone())),
                welcome.capabilities,
                welcome.selected_revision,
            )
            .unwrap();
        owner.state.wire = Some(Box::new(
            files::ShellFileWire::adopt(server, export, None, false).unwrap(),
        ));
        owner.state.install_negotiated(welcome, Some(limits));
        (owner, peer)
    }
}

impl ShellTransportConnection<'_> {
    #[doc(hidden)]
    pub fn output_request_for_test(
        &mut self,
        key: OutputBindingKey,
        request: ContentAllocationRequest,
    ) {
        let value = ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(request.allocation_request_id),
            record: ShellContentRecord::AllocationRequest(request),
        };
        let input = wire::allocation::BoundRecord {
            value,
            binding_generation: key.binding_generation,
        };
        self.state
            .files_mut()
            .unwrap()
            .export_mut()
            .inbound
            .push_back(Inbound::BoundAllocation(Box::new(input)));
    }

    #[doc(hidden)]
    pub fn with_output_loan_for_test(
        &mut self,
        key: OutputBindingKey,
        run: impl FnOnce(&mut Self),
    ) {
        let loan = self
            .state
            .files_mut()
            .unwrap()
            .export_mut()
            .bindings
            .as_mut()
            .unwrap()
            .begin_loan(key)
            .unwrap();
        run(self);
        self.state
            .files_mut()
            .unwrap()
            .export_mut()
            .bindings
            .as_mut()
            .unwrap()
            .settle_loan(loan)
            .unwrap();
    }
}
