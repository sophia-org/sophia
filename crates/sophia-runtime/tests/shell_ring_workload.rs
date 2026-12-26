//! Baseline for the shell pixel ring's receiver (t448): the exact pixels
//! Session keeps for every frame, one settlement for every offer, and no work
//! once the last frame has settled.
//! It must pass unchanged when the receiver changes. No display or GPU.
#![cfg(target_os = "linux")]

#[path = "support/ring_workload.rs"]
#[allow(dead_code)]
mod workload;
use std::time::Duration;
use workload::{
    Fate, IdleUse, Settled, Workload, check_idle, check_pixels, check_settlement, paint, run,
};

fn every_frame_keeps_its_exact_pixels(height: u32) {
    const FRAMES: u64 = 120;
    let mut inspected = Vec::new();
    let run = run(Workload::accepted(height, FRAMES), |frame, bytes| {
        check_pixels(frame, height, bytes).unwrap();
        inspected.push(frame);
    });
    // Two copies found finished in one owner pass may be accepted in either order.
    inspected.sort_unstable();
    assert!(inspected.into_iter().eq(1..=FRAMES));
    check_settlement(&run.offers, &run.records).unwrap();
}

#[test]
fn panel_frames_keep_their_exact_pixels() {
    every_frame_keeps_its_exact_pixels(24);
}

#[test]
fn largest_frames_keep_their_exact_pixels() {
    every_frame_keeps_its_exact_pixels(512);
}

/// Every kind of outcome, between accepted frames that use the same slots.
fn mixed_fate(frame: u64) -> Fate {
    match frame % 12 {
        2 => Fate::WrongGeneration,
        4 => Fate::Unpremultiplied,
        7 => Fate::StaleTopology,
        9 => Fate::Expired,
        11 => Fate::Cancelled,
        _ => Fate::Accepted,
    }
}

fn mixed(frames: u64) -> workload::Run {
    let mut inspected = Vec::new();
    let run = run(
        Workload {
            fate: mixed_fate,
            ..Workload::accepted(24, frames)
        },
        |frame, bytes| {
            check_pixels(frame, 24, bytes).unwrap();
            inspected.push(frame);
        },
    );
    inspected.sort_unstable();
    let accepted = run.offers.iter().filter(|o| o.fate == Fate::Accepted);
    assert!(
        inspected
            .into_iter()
            .eq(accepted.map(|o| o.request.slot.offer))
    );
    run
}

#[test]
fn every_offer_settles_once_before_its_slot_is_released() {
    let run = mixed(960);
    assert_eq!(run.offers.len(), 960);
    check_settlement(&run.offers, &run.records).unwrap();
    let count = |fate| run.offers.iter().filter(|o| o.fate == fate).count();
    for fate in [
        Fate::WrongGeneration,
        Fate::Unpremultiplied,
        Fate::StaleTopology,
        Fate::Expired,
    ] {
        assert_eq!(count(fate), 80, "{fate:?}");
    }
    // A cancel that Session could not hold a result for was never sent.
    let cancelled = count(Fate::Cancelled);
    println!("{cancelled} of 80 cancels reached a held result");
    assert!(cancelled > 0);
}

#[test]
fn a_wrong_byte_or_a_stale_slot_fails_the_pixel_check() {
    const WRONG_BYTE: u64 = 7;
    const STALE_SLOT: u64 = 12;
    let mut failed = Vec::new();
    run(
        Workload {
            fill: |frame, bytes| {
                if frame != STALE_SLOT {
                    paint(frame, bytes);
                }
                if frame == WRONG_BYTE {
                    // Colour, not alpha, so Session still accepts the frame.
                    bytes[100_000] ^= 1;
                }
            },
            ..Workload::accepted(24, 16)
        },
        |frame, bytes| {
            if let Err(error) = check_pixels(frame, 24, bytes) {
                failed.push((frame, error));
            }
        },
    );
    assert_eq!(
        failed.iter().map(|(frame, _)| *frame).collect::<Vec<_>>(),
        [WRONG_BYTE, STALE_SLOT]
    );
    assert!(failed[0].1.ends_with("Some(100000)"), "{}", failed[0].1);
}

#[test]
fn a_missing_repeated_or_reordered_record_fails_the_settlement_check() {
    let run = mixed(12);
    check_settlement(&run.offers, &run.records).unwrap();
    for index in 0..run.records.len() {
        let is_outcome = matches!(run.records[index], Settled::Outcome(..));
        let refused = |change: fn(&mut Vec<Settled>, usize), expected: &str| {
            let mut records = run.records.clone();
            change(&mut records, index);
            let error = check_settlement(&run.offers, &records).unwrap_err();
            assert!(error.contains(expected), "record {index}: {error}");
        };
        if is_outcome {
            refused(
                |r, i| {
                    r.remove(i);
                },
                "released before its outcome",
            );
            refused(|r, i| r.insert(i, r[i].clone()), "second outcome");
            refused(|r, i| r.push(r[i].clone()), "second outcome");
        } else {
            refused(
                |r, i| {
                    r.remove(i);
                },
                "unsettled at the end",
            );
            refused(|r, i| r.insert(i, r[i].clone()), "slot released twice");
            refused(
                |r, i| {
                    let release = r.remove(i);
                    r.insert(0, release);
                },
                "released before its outcome",
            );
        }
    }
    // An offer that got another offer's kind of outcome.
    let mut offers = run.offers.clone();
    offers[0].fate = Fate::Expired;
    assert!(check_settlement(&offers, &run.records).is_err());
}

fn idle_after_frames(busy_poll: bool) -> IdleUse {
    let run = run(
        Workload {
            idle: Duration::from_millis(500),
            busy_poll,
            ..Workload::accepted(24, 12)
        },
        |frame, bytes| check_pixels(frame, 24, bytes).unwrap(),
    );
    check_settlement(&run.offers, &run.records).unwrap();
    run.idle.unwrap()
}

#[test]
fn a_settled_panel_costs_its_receiver_nothing() {
    check_idle(&idle_after_frames(false)).unwrap();
}

#[test]
fn a_busy_polling_owner_fails_the_idle_check() {
    let idle = idle_after_frames(true);
    println!("{idle:?}");
    assert!(idle.passes > 0);
    check_idle(&idle).unwrap_err();
}
