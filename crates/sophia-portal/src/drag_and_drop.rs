use crate::prelude::*;
use crate::types::*;

#[derive(Debug, Default)]
pub struct DragAndDropPortal {
    transfers: crate::pending::PendingTransfers,
}

impl DragAndDropPortal {
    pub fn new() -> Self {
        Self::default()
    }

    /// The live adapter keeps the full offer and chooses a type before it
    /// requests a grant. No compatibility-ledger entry is created here.
    pub fn prepare_copy(
        request: &DragAndDropTransferRequest,
        selected: &str,
    ) -> Result<PortalTransfer, PortalError> {
        validate_drag_and_drop_request(request)?;
        if !crate::handlers::valid_selection(&request.offered_types, selected) {
            return Err(PortalError::UnsupportedTarget);
        }
        Ok(Self::transfer_for(request, selected))
    }

    pub fn request_handoff(
        &mut self,
        request: DragAndDropTransferRequest,
    ) -> Result<PortalCommand, PortalError> {
        validate_drag_and_drop_request(&request)?;

        let transfer = Self::transfer_for(&request, &request.offered_types[0]);
        self.transfers.insert(transfer.clone())?;
        Ok(PortalCommand::PromptDragAndDropTransfer(transfer))
    }

    fn transfer_for(request: &DragAndDropTransferRequest, selected: &str) -> PortalTransfer {
        PortalTransfer {
            transfer: request.transfer,
            source_namespace: request.source_namespace,
            target_namespace: request.target_namespace,
            kind: PortalTransferKind::DragAndDrop,
            mime_type: Some(selected.to_owned()),
            byte_size: request.byte_size,
            decision: PortalDecision::Pending,
            generation: request.generation,
        }
    }

    pub fn deny(&mut self, transfer: PortalTransferId) -> Result<PortalCommand, PortalError> {
        self.transfers.deny(transfer)
    }

    pub fn approve_generation(
        &mut self,
        transfer: PortalTransferId,
        generation: u64,
    ) -> Result<PortalCommand, PortalError> {
        self.transfers.approve_generation(transfer, generation)
    }

    pub fn source_owner_changed(
        &mut self,
        source_namespace: NamespaceId,
        generation: u64,
    ) -> Vec<PortalCommand> {
        self.transfers
            .source_owner_changed(source_namespace, generation)
    }

    pub fn transfer(&self, transfer: PortalTransferId) -> Option<&PortalTransfer> {
        self.transfers.get(&transfer)
    }
}
fn validate_drag_and_drop_request(request: &DragAndDropTransferRequest) -> Result<(), PortalError> {
    if !request.transfer.is_valid() {
        return Err(PortalError::InvalidTransfer);
    }

    if !request.source_namespace.is_valid() || !request.target_namespace.is_valid() {
        return Err(PortalError::InvalidNamespace);
    }

    if request.offered_types.is_empty() || request.offered_types.iter().any(|kind| kind.is_empty())
    {
        return Err(PortalError::MissingTransferType);
    }

    if request.offered_types.len() > MAX_DRAG_AND_DROP_TYPES {
        return Err(PortalError::TooManyTransferTypes);
    }

    Ok(())
}
