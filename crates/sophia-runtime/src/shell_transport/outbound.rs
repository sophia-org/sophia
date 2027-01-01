//! Session-to-client obligations as typed values. The shared FIFO holds these,
//! never wire bytes: the export encodes a record when it takes custody.
//!
//! A record's queue charge is its body in the surviving native encoding
//! (`sophia-shell-files-v1.kdl`), without any wire header. The FIFO and content
//! registry charge that same unit.
use sophia_protocol::shell_files::{
    ShellFileCatalogActionRecord, ShellFileIndicatorActivationOutcome, ShellFileKind,
    ShellFileNativeLauncherRecord, ShellFileTransactionRecord,
    encode_shell_file_allocation_result_body, encode_shell_file_catalog_action_body,
    encode_shell_file_indicator_activation_outcome_body, encode_shell_file_native_input_body,
    encode_shell_file_native_launcher_transaction_body, encode_shell_file_outputs_body,
    encode_shell_file_resource_released_body, encode_shell_file_resource_status_body,
    encode_shell_file_transaction_body, shell_file_transaction_kind,
};
use sophia_protocol::{
    ShellCatalogActionRecord, ShellContentRecord, ShellIndicatorActivationOutcome,
    ShellNativeLauncherRecord, TransactionId,
};

use super::ShellTransportError;
#[cfg(feature = "experimental-native-frame-transaction")]
mod frame;

/// Body prefix and per-output row of the `Outputs` object
/// (`body-prefix "Outputs" size=40`, one 40-byte row per output).
const OUTPUT_FACTS_PREFIX_BYTES: usize = 40;
const OUTPUT_FACT_BYTES: usize = 40;

/// One Session-to-client record owed to the component.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum OutboundRecord {
    #[cfg(feature = "experimental-native-frame-transaction")]
    Frame(sophia_protocol::shell_files::ShellFrameRecord),
    Descriptor(sophia_protocol::shell_files::ShellFileDescriptorRecord),
    Content(TransactionId, ShellContentRecord),
    #[cfg(feature = "experimental-output-bindings")]
    BoundAllocation(sophia_protocol::shell_r22::allocation::BoundRecord),
    NativeLauncher(TransactionId, ShellNativeLauncherRecord),
    CatalogAction(TransactionId, ShellCatalogActionRecord),
    IndicatorOutcome(TransactionId, ShellIndicatorActivationOutcome),
    /// Its journal sequence is a placeholder until the journal takes it.
    #[cfg(feature = "experimental-target-pointer")]
    Pointer(sophia_protocol::shell_r20::pointer::PointerEvent),
}

/// A record whose encoding and wire bounds were checked before any owner
/// changed state. Only `ShellComponentTransport::admit_record` creates one, and
/// moving it into the FIFO is the one infallible custody transfer.
#[derive(Debug)]
pub(super) struct Admitted {
    /// Internal provenance, set only when taking a terminal store event.
    pub(super) resource_settlement: bool,
    pub(super) record: OutboundRecord,
    pub(super) control: bool,
    pub(super) charge: usize,
}

impl OutboundRecord {
    /// Validate a content obligation and calculate its queue charge without
    /// allocating the bytes that the export will encode when it takes custody.
    pub(super) fn body_len(&self) -> Result<usize, ShellTransportError> {
        #[cfg(feature = "experimental-native-frame-transaction")]
        if let Self::Frame(record) = self {
            return frame::body_len(record);
        }
        #[cfg(feature = "experimental-target-pointer")]
        if let Self::Pointer(event) = self {
            return event
                .encode()
                .map(|bytes| bytes.len() - sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES)
                .map_err(|_| ShellTransportError::WrongContentRecord);
        }
        #[cfg(feature = "experimental-target-pointer")]
        if let Some(body) = self.secondary_action() {
            return body.map(|body| body.len());
        }
        let Self::Content(transaction, record) = self else {
            return self.native().map(|(_, body)| body.len());
        };
        let refused = || ShellTransportError::WrongContentRecord;
        if !transaction.is_valid() {
            return Err(refused());
        }
        match record {
            ShellContentRecord::ResourceStatus(_)
            | ShellContentRecord::ResourceReleased(_)
            | ShellContentRecord::OutputFacts(_)
            | ShellContentRecord::AllocationResult(_) => {}
            _ if shell_file_transaction_kind(record).is_some() => {}
            _ => return Err(refused()),
        }
        let payload = sophia_protocol::shell::encoding::content::shell_content_value_bytes(record)
            .map_err(|_| refused())?;
        let body = payload.checked_add(8).ok_or_else(refused)?;
        if matches!(record, ShellContentRecord::OutputFacts(_))
            && body
                > sophia_protocol::shell_files::SHELL_FILE_OUTPUTS_MAX_BYTES
                    - sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES
        {
            return Err(refused());
        }
        Ok(body)
    }

    #[cfg(feature = "experimental-target-pointer")]
    fn secondary_action(&self) -> Option<Result<Vec<u8>, ShellTransportError>> {
        let Self::Content(transaction, ShellContentRecord::Action(action)) = self else {
            return None;
        };
        (action.kind == sophia_protocol::shell_r20::pointer::ACTION_SECONDARY).then(|| {
            crate::panel_r20::encode_secondary_action(*transaction, action)
                .ok_or(ShellTransportError::WrongContentRecord)
        })
    }

    /// The surviving native encoding: the file event or object kind, and its
    /// body. A record the file contract does not carry fails closed here; it
    /// never falls back to another wire's framing.
    pub(super) fn native(&self) -> Result<(ShellFileKind, Vec<u8>), ShellTransportError> {
        #[cfg(feature = "experimental-target-pointer")]
        if let Some(body) = self.secondary_action() {
            return body.map(|body| (ShellFileKind::Action, body));
        }
        let refused = |_| ShellTransportError::WrongContentRecord;
        match self {
            #[cfg(feature = "experimental-native-frame-transaction")]
            Self::Frame(record) => frame::native(record),
            Self::Descriptor(value) => {
                sophia_protocol::shell_files::encode_shell_file_descriptor_body(value)
                    .map_err(refused)
            }
            Self::Content(transaction, record) => content_body(*transaction, record),
            #[cfg(feature = "experimental-output-bindings")]
            Self::BoundAllocation(value) => {
                use sophia_protocol::shell_files::{SHELL_FILE_HEADER_BYTES, ShellFileHeader};
                let ShellContentRecord::AllocationResult(result) = &value.value.record else {
                    return Err(ShellTransportError::WrongContentRecord);
                };
                let header = ShellFileHeader {
                    kind: ShellFileKind::AllocationResult,
                    connection_epoch: result.grant.connection_epoch,
                    submission_id: 0,
                    sequence: 1,
                };
                let mut encoded =
                    sophia_protocol::shell_r22::allocation::encode_result(header, value)
                        .map_err(|_| ShellTransportError::WrongContentRecord)?;
                encoded.drain(..SHELL_FILE_HEADER_BYTES);
                Ok((header.kind, encoded))
            }
            Self::NativeLauncher(transaction, record) => {
                let value = ShellFileNativeLauncherRecord {
                    transaction: *transaction,
                    record: record.clone(),
                };
                if matches!(record, ShellNativeLauncherRecord::Input(_)) {
                    let body = encode_shell_file_native_input_body(&value).map_err(refused)?;
                    Ok((ShellFileKind::NativeInput, body))
                } else {
                    encode_shell_file_native_launcher_transaction_body(&value).map_err(refused)
                }
            }
            Self::CatalogAction(transaction, record) => {
                encode_shell_file_catalog_action_body(&ShellFileCatalogActionRecord {
                    transaction: *transaction,
                    record: record.clone(),
                })
                .map_err(refused)
            }
            Self::IndicatorOutcome(transaction, outcome) => {
                let body = encode_shell_file_indicator_activation_outcome_body(
                    &ShellFileIndicatorActivationOutcome {
                        transaction: *transaction,
                        outcome: *outcome,
                    },
                )
                .map_err(refused)?;
                Ok((ShellFileKind::IndicatorActivationOutcome, body))
            }
            // Its kind is not one of `ShellFileKind`; the drain appends it whole.
            #[cfg(feature = "experimental-target-pointer")]
            Self::Pointer(_) => Err(ShellTransportError::WrongContentRecord),
        }
    }
}

/// The queue charge of an `OutputFacts` record with `outputs` rows, which the
/// content registry holds until the record moves into the FIFO. It equals the
/// native body length `OutboundRecord::native` produces.
pub(crate) const fn output_facts_charge(outputs: usize) -> usize {
    OUTPUT_FACTS_PREFIX_BYTES + OUTPUT_FACT_BYTES * outputs
}

fn content_body(
    transaction: TransactionId,
    record: &ShellContentRecord,
) -> Result<(ShellFileKind, Vec<u8>), ShellTransportError> {
    let refused = |_| ShellTransportError::WrongContentRecord;
    let value = ShellFileTransactionRecord {
        transaction,
        record: record.clone(),
    };
    match record {
        ShellContentRecord::ResourceStatus(_) => Ok((
            ShellFileKind::ResourceStatus,
            encode_shell_file_resource_status_body(&value).map_err(refused)?,
        )),
        ShellContentRecord::ResourceReleased(_) => Ok((
            ShellFileKind::ResourceReleased,
            encode_shell_file_resource_released_body(&value).map_err(refused)?,
        )),
        ShellContentRecord::OutputFacts(_) => Ok((
            ShellFileKind::Outputs,
            encode_shell_file_outputs_body(&value).map_err(refused)?,
        )),
        ShellContentRecord::AllocationResult(_) => Ok((
            ShellFileKind::AllocationResult,
            encode_shell_file_allocation_result_body(&value).map_err(refused)?,
        )),
        // Candidate outcomes, frame permits and actions: the caller admits
        // only server records.
        _ if shell_file_transaction_kind(record).is_some() => {
            encode_shell_file_transaction_body(&value).map_err(refused)
        }
        _ => Err(ShellTransportError::WrongContentRecord),
    }
}
