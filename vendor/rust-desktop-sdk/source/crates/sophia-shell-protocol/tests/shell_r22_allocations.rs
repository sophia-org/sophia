//! The allocation records of draft shell revision 22, from the bytes that both
//! SDKs share. A script wrote them from the layout, without either codec.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_files::{
    SHELL_FILE_HEADER_BYTES, ShellFileClass, ShellFileHeader, ShellFileKind,
    decode_shell_file_allocation_request, decode_shell_file_allocation_result,
    decode_shell_file_record,
};
use sophia_shell_protocol::shell_r22::allocation::*;

fn rows() -> impl Iterator<Item = (&'static str, bool, bool, Vec<u8>)> {
    include_str!("fixtures/shell_r22_allocations.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let cells: Vec<_> = line.split('\t').collect();
            let [name, _, kind, result, hex] = cells[..] else {
                panic!("{line}")
            };
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            (name, kind == "request", result == "accept", bytes)
        })
}

/// The envelope, which the shared rows fix for each kind.
fn header(request: bool) -> ShellFileHeader {
    ShellFileHeader {
        kind: if request {
            ShellFileKind::AllocationRequest
        } else {
            ShellFileKind::AllocationResult
        },
        connection_epoch: 17,
        submission_id: if request { 9 } else { 0 },
        sequence: if request { 0 } else { 8 },
    }
}

#[test]
fn every_shared_record_is_read_and_written_as_the_table_says() {
    let mut seen = [0; 2];
    for (name, request, accept, bytes) in rows() {
        seen[usize::from(accept)] += 1;
        let read = if request {
            decode_request(&bytes)
        } else {
            decode_result(&bytes)
        };
        assert_eq!(read.is_ok(), accept, "{name}: {read:?}");
        let Ok(record) = read else { continue };
        assert_eq!(
            record.binding_generation.to_le_bytes(),
            bytes[bytes.len() - 8..],
            "{name}"
        );
        let written = if request {
            encode_request(header(true), &record)
        } else {
            encode_result(header(false), &record)
        };
        assert_eq!(written.unwrap(), bytes, "{name}");
    }
    assert_eq!(seen, [90, 24]);
}

#[test]
fn a_zero_binding_is_not_written_and_the_other_kind_is_not_read() {
    for (name, request, accept, bytes) in rows() {
        if !accept {
            continue;
        }
        if request {
            let mut record = decode_request(&bytes).unwrap();
            record.binding_generation = 0;
            assert!(encode_request(header(true), &record).is_err(), "{name}");
            assert!(encode_result(header(false), &record).is_err(), "{name}");
            assert!(decode_result(&bytes).is_err(), "{name}");
        } else {
            let mut record = decode_result(&bytes).unwrap();
            record.binding_generation = 0;
            assert!(encode_result(header(false), &record).is_err(), "{name}");
            assert!(decode_request(&bytes).is_err(), "{name}");
        }
    }
}

/// The older decoders keep their own sizes, and do not read the new records.
#[test]
fn older_revisions_do_not_read_the_longer_records() {
    for (name, request, accept, mut bytes) in rows() {
        if !accept {
            continue;
        }
        let class = if request {
            ShellFileClass::Candidate
        } else {
            ShellFileClass::Event
        };
        let old = |bytes: &[u8]| {
            if request {
                decode_shell_file_allocation_request(bytes)
            } else {
                decode_shell_file_allocation_result(bytes)
            }
        };
        assert!(old(&bytes).is_err(), "{name}");
        let size = SHELL_FILE_HEADER_BYTES + if request { 128 } else { 168 };
        bytes.truncate(size);
        bytes[..4].copy_from_slice(&(size as u32).to_le_bytes());
        assert!(old(&bytes).is_ok(), "{name}");
        assert!(decode_shell_file_record(&bytes, class).is_ok(), "{name}");
    }
}
