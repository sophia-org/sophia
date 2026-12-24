use super::*;

const BOUNDS: JournalBounds = JournalBounds {
    bytes: 65_536,
    reserve_bytes: 12_288,
};

fn body(size: usize) -> Vec<u8> {
    // A Submitted body: nonzero submission, a candidate kind, reserved zeros.
    let mut body = vec![0; size];
    body[0] = 1;
    body[8..10].copy_from_slice(&(ShellFileKind::Negotiate as u16).to_le_bytes());
    body
}

fn ack(sequence: u64) -> ShellFileAck {
    ShellFileAck {
        connection_epoch: 1,
        sequence,
    }
}

#[test]
fn only_an_ack_covering_the_latest_outcome_ends_the_shutdown_wait() {
    let now = Instant::now();
    for kind in [ShellFileKind::CandidateOutcome, ShellFileKind::FrameOutcome] {
        let mut journal = Journal::new(1, BOUNDS, now);
        if kind == ShellFileKind::FrameOutcome {
            journal.enable_frame_revision();
        }
        let other = ShellFileKind::Submitted;
        journal.append(other, &body(16), true).unwrap();
        assert!(!journal.outcome_ack_pending());
        let first = journal.append(kind, &[], true).unwrap();
        let last = journal.append(kind, &[], true).unwrap();
        let later = journal.append(other, &body(16), true).unwrap();
        journal.ack(ack(first), now).unwrap();
        let wrong_epoch = ShellFileAck {
            connection_epoch: 2,
            ..ack(last)
        };
        assert_eq!(journal.ack(wrong_epoch, now), Err(Errno::ESTALE));
        assert!(journal.outcome_ack_pending());
        journal.ack(ack(last), now).unwrap();
        assert!(!journal.outcome_ack_pending());
        assert_eq!(journal.records(), 1);
        journal.append(kind, &[], true).unwrap();
        let through = journal.append(other, &body(16), true).unwrap();
        journal.ack(ack(later), now).unwrap();
        assert!(journal.outcome_ack_pending());
        journal.ack(ack(through), now).unwrap();
        assert!(!journal.outcome_ack_pending());
    }
}

#[test]
fn held_close_survives_credited_record_and_byte_exhaustion() {
    use sophia_protocol::shell_files::{ShellChannelClosed, ShellChannelClosedReason};
    let closed = ShellChannelClosed {
        channel_generation: 2,
        reason: ShellChannelClosedReason::PeerDisconnect,
    }
    .encode()
    .unwrap();
    for bounds in [
        BOUNDS,
        JournalBounds {
            bytes: 192,
            reserve_bytes: 48,
        },
    ] {
        let mut journal = Journal::new(1, bounds, Instant::now());
        journal.enable_image_revision();
        let reservation = journal.hold_reservation(48).unwrap();
        while journal
            .append(ShellFileKind::Submitted, &body(16), true)
            .is_ok()
        {}
        assert!(!journal.fits(48, true));
        let size = journal.size();
        let records = journal.records();
        assert_eq!(
            journal.append_consuming_reservation(
                reservation,
                ShellFileKind::ImageLimits,
                &closed,
                true
            ),
            Err(Errno::EINVAL)
        );
        assert_eq!(
            journal.append_consuming_reservation(
                reservation,
                ShellFileKind::ChannelClosed,
                &closed[..8],
                true
            ),
            Err(Errno::EINVAL)
        );
        assert_eq!((journal.size(), journal.records()), (size, records));
        assert_eq!(
            journal.append_consuming_reservation(
                reservation,
                ShellFileKind::ChannelClosed,
                &closed,
                true
            ),
            Ok(records as u64 + 1)
        );
        assert_eq!(
            journal.append_consuming_reservation(
                reservation,
                ShellFileKind::ChannelClosed,
                &closed,
                true
            ),
            Err(Errno::EINVAL)
        );
        assert_eq!(journal.size(), size + 48);
    }
}

#[test]
fn four_offer_pairs_and_close_keep_independent_terminal_capacity() {
    for bounds in [
        BOUNDS,
        JournalBounds {
            bytes: 800,
            reserve_bytes: 640,
        },
    ] {
        let mut journal = Journal::new(1, bounds, Instant::now());
        let sizes = [48, 80, 64, 80, 64, 80, 64, 80, 64];
        let held: Vec<_> = sizes
            .into_iter()
            .map(|size| journal.hold_reservation(size).unwrap())
            .collect();
        assert!(journal.hold_reservation(48).is_none());
        while journal
            .append(ShellFileKind::Submitted, &body(16), false)
            .is_ok()
        {}
        while journal
            .append(ShellFileKind::Submitted, &body(16), true)
            .is_ok()
        {}
        // Interleave offers in a different completion order. Every other
        // reservation must survive each spend, even with a full journal.
        for index in [5, 2, 8, 0, 7, 1, 4, 6, 3] {
            let before = journal.records();
            journal
                .append_consuming_reservation(
                    held[index],
                    ShellFileKind::Submitted,
                    &body(sizes[index] - 32),
                    true,
                )
                .unwrap();
            assert_eq!(journal.records(), before + 1);
            assert_eq!(
                journal.append_consuming_reservation(
                    held[index],
                    ShellFileKind::Submitted,
                    &body(sizes[index] - 32),
                    true
                ),
                Err(Errno::EINVAL)
            );
        }
    }
}

#[test]
fn released_and_foreign_epoch_handles_cannot_spend_a_reused_slot() {
    let mut journal = Journal::new(1, BOUNDS, Instant::now());
    let old = journal.hold_reservation(48).unwrap();
    journal.release_reservation(old);
    let new = journal.hold_reservation(48).unwrap();
    assert_ne!(old, new);
    journal.release_reservation(old);
    assert_eq!(
        journal.append_consuming_reservation(old, ShellFileKind::Submitted, &body(16), true),
        Err(Errno::EINVAL)
    );
    journal
        .append_consuming_reservation(new, ShellFileKind::Submitted, &body(16), true)
        .unwrap();
    let mut successor = Journal::new(2, BOUNDS, Instant::now());
    let own = successor.hold_reservation(48).unwrap();
    assert_eq!(
        successor.append_consuming_reservation(old, ShellFileKind::Submitted, &body(16), true),
        Err(Errno::EINVAL)
    );
    successor
        .append_consuming_reservation(own, ShellFileKind::Submitted, &body(16), true)
        .unwrap();
}

#[test]
fn holds_cannot_overbook_terminal_bytes_even_with_free_record_slots() {
    let mut journal = Journal::new(
        1,
        JournalBounds {
            bytes: 4096,
            reserve_bytes: 96,
        },
        Instant::now(),
    );
    assert!(journal.hold_reservation(31).is_none());
    let first = journal.hold_reservation(48).unwrap();
    let second = journal.hold_reservation(48).unwrap();
    assert!(journal.hold_reservation(48).is_none());
    journal.release_reservation(first);
    let replacement = journal.hold_reservation(48).unwrap();
    while journal
        .append(ShellFileKind::Submitted, &body(16), true)
        .is_ok()
    {}
    journal
        .append_consuming_reservation(second, ShellFileKind::Submitted, &body(16), true)
        .unwrap();
    journal
        .append_consuming_reservation(replacement, ShellFileKind::Submitted, &body(16), true)
        .unwrap();
}

#[test]
fn unsolicited_records_leave_the_terminal_reserve_to_credited_responses() {
    let now = Instant::now();
    let mut journal = Journal::new(1, BOUNDS, now);
    let general = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS - SHELL_FILE_TERMINAL_RESERVE_RECORDS);
    for _ in 0..general {
        journal
            .append(ShellFileKind::Submitted, &body(16), false)
            .unwrap();
    }
    // A refused append spends no sequence, offset or byte.
    let size = journal.size();
    assert_eq!(
        journal.append(ShellFileKind::Submitted, &body(16), false),
        Err(Errno::EAGAIN)
    );
    assert_eq!(journal.size(), size);
    for _ in 0..SHELL_FILE_TERMINAL_RESERVE_RECORDS {
        journal
            .append(ShellFileKind::Submitted, &body(16), true)
            .unwrap();
    }
    assert_eq!(
        journal.records(),
        usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS)
    );
    assert_eq!(
        journal.append(ShellFileKind::Submitted, &body(16), true),
        Err(Errno::EAGAIN)
    );
    // The next sequence is the one after the last committed record.
    journal.ack(ack(1), now).unwrap();
    assert_eq!(
        journal.append(ShellFileKind::Submitted, &body(16), true),
        Ok(u64::from(SHELL_FILE_MAX_JOURNAL_RECORDS) + 1)
    );
}

#[test]
fn byte_reserve_binds_before_the_record_count() {
    let mut journal = Journal::new(1, BOUNDS, Instant::now());
    // 32-byte header plus a 2000-byte body: bytes bind before 192 records.
    let record = 2032;
    let fitting = (BOUNDS.bytes - BOUNDS.reserve_bytes) / record;
    assert!(fitting < 192);
    let large = body(2000);
    let mut appended = 0;
    while journal
        .append(ShellFileKind::Submitted, &large, false)
        .is_ok()
    {
        appended += 1;
    }
    assert_eq!(appended, fitting);
    // The byte reserve still admits a credited response of the same size.
    assert!(journal.fits(record, true));
    assert!(!journal.fits(record, false));
}

#[test]
fn acknowledgement_releases_retention_and_records_progress() {
    let start = Instant::now();
    let mut journal = Journal::new(1, BOUNDS, start);
    for _ in 0..3 {
        journal
            .append(ShellFileKind::Submitted, &body(16), true)
            .unwrap();
    }
    assert_eq!(journal.last_progress(), start);
    let later = start + std::time::Duration::from_millis(5);
    journal.ack(ack(2), later).unwrap();
    assert_eq!(journal.records(), 1);
    assert_eq!(journal.last_progress(), later);
    // Below the floor is stale; past the tail is invalid; a repeat is idempotent.
    assert_eq!(journal.read(0, 64), Err(Errno::ESTALE));
    assert_eq!(journal.read(journal.size() + 1, 64), Err(Errno::EINVAL));
    assert!(matches!(
        journal.read(journal.size(), 64),
        Ok(ReadOutcome::Pending)
    ));
    journal.ack(ack(2), later).unwrap();
    assert_eq!(journal.ack(ack(1), later), Err(Errno::EINVAL));
    assert_eq!(
        journal.ack(
            ShellFileAck {
                connection_epoch: 2,
                sequence: 3
            },
            later
        ),
        Err(Errno::ESTALE)
    );
}

mod terminal_reserve {
    use super::super::super::{
        ALLOCATION_RESULT_RECORD_BYTES, NATIVE_INPUT_RECORD_BYTES, role_bounds,
    };
    use super::*;
    use crate::ContentStoreProfile;
    use crate::shell_transport::outbound::OutboundRecord;
    use sophia_protocol::shell_files::SHELL_FILE_HEADER_BYTES;
    use sophia_protocol::*;

    const GRANT: ContentGrant = ContentGrant {
        connection_epoch: 1,
        content_grant_epoch: 1,
    };

    /// The bar's and dock's largest credited response, a rejected
    /// `AllocationResult`, in its surviving native encoding.
    fn allocation_result() -> (ShellFileKind, Vec<u8>) {
        OutboundRecord::Content(
            TransactionId::from_raw(1),
            ShellContentRecord::AllocationResult(ContentAllocationResult {
                grant: GRANT,
                allocation_request_id: 1,
                status: 2,
                reason: ContentReason::Budget as u16,
                output: ContentOutputId {
                    id: 1,
                    generation: 1,
                },
                allocation: ContentAllocationId::default(),
                parent: ContentAllocationId::default(),
                scale_generation: 0,
                logical: ContentLogicalRect::default(),
                pixel: ContentPixelRect::default(),
                scale_numerator: 0,
                scale_denominator: 0,
                allowed_reservation_extent: 0,
                margins: ContentMargins::default(),
                acknowledged_anchor: ContentPixelRect::default(),
            }),
        )
        .native()
        .unwrap()
    }

    /// The launcher's largest credited record, a `NativeInput` with the
    /// longest admitted text, in its surviving native encoding.
    fn native_input() -> (ShellFileKind, Vec<u8>) {
        let binding = NativeLauncherBinding {
            grant: GRANT,
            output: ContentOutputId {
                id: 1,
                generation: 1,
            },
            opening: 1,
            allocation: ContentAllocationId {
                id: 1,
                generation: 1,
            },
            catalog_generation: 1,
            candidate_generation: 1,
            presentation_epoch: 1,
            interaction_generation: 1,
            state_revision: 1,
            focus_lease: 1,
        };
        OutboundRecord::NativeLauncher(
            TransactionId::from_raw(1),
            ShellNativeLauncherRecord::Input(NativeLauncherInput {
                event: NativeLauncherEvent {
                    binding,
                    event_id: 1,
                    state_revision: 2,
                },
                issued_mono_usec: 1,
                kind: NativeLauncherInputKind::Text,
                text: "a".repeat(SOPHIA_SHELL_NATIVE_LAUNCHER_MAX_TEXT_BYTES),
            }),
        )
        .native()
        .unwrap()
    }

    /// Fills the unsolicited share of the journal as tightly as whole records
    /// allow, largest first, so the credited share is only the reserve.
    fn fill_unsolicited(journal: &mut Journal) {
        for size in [2000, 400, 80, 16, 10] {
            while journal
                .append(ShellFileKind::Submitted, &body(size), false)
                .is_ok()
            {}
        }
    }

    fn assert_reserve_holds(
        profile: ContentStoreProfile,
        (kind, record): (ShellFileKind, Vec<u8>),
    ) {
        let (_, bounds) = role_bounds(Some(profile));
        let whole = SHELL_FILE_HEADER_BYTES + record.len();
        assert_eq!(
            bounds.reserve_bytes,
            whole * usize::from(SHELL_FILE_TERMINAL_RESERVE_RECORDS)
        );
        assert!(whole * usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS) <= bounds.bytes);
        let mut journal = Journal::new(1, bounds, Instant::now());
        fill_unsolicited(&mut journal);
        // Every promised response has space: all 64 credited maximal records.
        for _ in 0..SHELL_FILE_TERMINAL_RESERVE_RECORDS {
            journal.append(kind, &record, true).unwrap();
        }
    }

    #[test]
    fn the_bar_and_dock_reserve_holds_64_encoded_allocation_results() {
        let record = allocation_result();
        assert_eq!(
            SHELL_FILE_HEADER_BYTES + record.1.len(),
            ALLOCATION_RESULT_RECORD_BYTES
        );
        assert_eq!(ALLOCATION_RESULT_RECORD_BYTES, 200);
        for profile in [
            ContentStoreProfile::Legacy,
            ContentStoreProfile::PersistentCatalog,
        ] {
            assert_reserve_holds(profile, record.clone());
        }
        assert_eq!(
            role_bounds(Some(ContentStoreProfile::Legacy)).1,
            JournalBounds {
                bytes: 65_536,
                reserve_bytes: 12_800,
            }
        );
    }

    #[test]
    fn the_launcher_reserve_holds_64_encoded_native_inputs() {
        let record = native_input();
        assert_eq!(
            SHELL_FILE_HEADER_BYTES + record.1.len(),
            NATIVE_INPUT_RECORD_BYTES
        );
        assert_eq!(NATIVE_INPUT_RECORD_BYTES, 430);
        assert_reserve_holds(ContentStoreProfile::NativeLauncher, record);
        assert_eq!(
            role_bounds(Some(ContentStoreProfile::NativeLauncher)).1,
            JournalBounds {
                bytes: 131_072,
                reserve_bytes: 27_520,
            }
        );
    }
}

#[test]
fn deferred_records_stay_unread_until_the_next_published_record() {
    let mut journal = Journal::new(1, BOUNDS, Instant::now());
    let before = journal.size();
    let status = journal.hold_reservation(48).unwrap();
    let release = journal.hold_reservation(48).unwrap();
    journal
        .append_consuming_reservation(status, ShellFileKind::Submitted, &body(16), false)
        .unwrap();
    journal
        .append_consuming_reservation(release, ShellFileKind::Submitted, &body(16), false)
        .unwrap();
    assert_eq!(journal.records(), 2, "deferred records are journaled");
    assert_eq!(journal.size(), before, "but not yet visible");
    assert_eq!(journal.readable(), (0, 0), "nor counted as readable");
    assert_eq!(journal.read(before, u32::MAX), Ok(ReadOutcome::Pending));
    assert_eq!(
        journal.read(before + 48, u32::MAX),
        Ok(ReadOutcome::Pending)
    );
    journal
        .append(ShellFileKind::Submitted, &body(16), false)
        .unwrap();
    assert_eq!(journal.size(), before + 144);
    assert_eq!(journal.readable(), (3, 144));
    let Ok(ReadOutcome::Ready(bytes)) = journal.read(before, u32::MAX) else {
        panic!("one read carries the deferred run and its publisher");
    };
    assert_eq!(bytes.len(), 144);
    // A published consuming append reveals what it follows; a later
    // deferred record starts a fresh run.
    let next = journal.hold_reservation(48).unwrap();
    journal
        .append_consuming_reservation(next, ShellFileKind::Submitted, &body(16), false)
        .unwrap();
    assert_eq!(journal.size(), before + 144);
    let last = journal.hold_reservation(48).unwrap();
    journal
        .append_consuming_reservation(last, ShellFileKind::Submitted, &body(16), true)
        .unwrap();
    assert_eq!(journal.size(), before + 240);
    assert_eq!(
        journal.read(before + 240, u32::MAX),
        Ok(ReadOutcome::Pending)
    );
}
