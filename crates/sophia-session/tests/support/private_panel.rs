#![cfg(test)]
use super::*;
use sophia_protocol::ContentGrant;

// A scheduled trial must have a selected program, just as it does
// after the package digest has been verified at Session startup.
impl Pilot {
    pub(in super::super) fn scheduled_fixture(slot: usize, mode: &str) -> Option<Self> {
        let pilot = Self::select(slot, mode)?;
        #[cfg(feature = "experimental-panel-default")]
        let pilot = Self {
            program: Some("/bar-panel-trial".into()),
            ..pilot
        };
        Some(pilot)
    }
}

#[cfg(not(feature = "experimental-panel-default"))]
#[test]
fn rehearsal_uses_the_selected_bar_sibling_once() {
    let mut pilot = Pilot::select(1, "observe").unwrap();
    let bar = Path::new("/opt/example/bin/top");
    assert!(pilot.take_program(2, bar).is_none());
    assert_eq!(
        pilot.take_program(1, bar).as_deref(),
        Some(Path::new("/opt/example/bin/top-panel-trial"))
    );
    assert!(pilot.take_program(1, bar).is_none());
}

fn key(epoch: u64) -> ComponentConnectionKey {
    ComponentConnectionKey {
        slot: 1,
        grant: ContentGrant {
            connection_epoch: epoch,
            content_grant_epoch: 3,
        },
    }
}

const FIRST: (ContentOutputId, u64, u64) = (
    ContentOutputId {
        id: 1,
        generation: 1,
    },
    5,
    9,
);
const CHANGED: (ContentOutputId, u64, u64) = (FIRST.0, 6, 10);

const SECOND: (ContentOutputId, u64, u64) = (
    ContentOutputId {
        id: 2,
        generation: 8,
    },
    7,
    31,
);

#[test]
fn before_once_and_only_for_this_attempt() {
    let now = Instant::now();
    let mut pilot = Pilot::select(1, "before").unwrap();
    pilot.started(0, None, now);
    assert_eq!(pilot.stage, Stage::Trial);
    pilot.started(1, Some(key(1)), now);
    assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
    assert!(!pilot.before(key(2)));
    assert!(pilot.before(key(1)));
    assert!(!pilot.before(key(1)));
    assert_eq!(pilot.stage, Stage::Rollback);
    pilot.started(1, Some(key(2)), now);
    assert!(!pilot.before(key(2)));
    assert!(!pilot.shown(key(1), FIRST));
    assert_eq!(pilot.stage, Stage::Rollback);
    assert!(!pilot.shown(key(2), FIRST));
    assert_eq!(pilot.stage, Stage::Ordinary);
    pilot.started(1, Some(key(3)), now);
    assert!(pilot.key().is_none());
}

#[test]
fn after_needs_a_second_candidate_on_the_same_incarnation() {
    let mut pilot = Pilot::select(1, "after").unwrap();
    pilot.started(1, Some(key(1)), Instant::now());
    assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
    assert!(!pilot.before(key(1)));
    for picture in [
        FIRST,
        FIRST,
        (
            ContentOutputId {
                id: 2,
                generation: 1,
            },
            6,
            10,
        ),
        (
            ContentOutputId {
                id: 1,
                generation: 2,
            },
            6,
            10,
        ),
        (FIRST.0, 5, 10),
        (FIRST.0, 6, 9),
    ] {
        assert!(!pilot.shown(key(1), picture));
    }
    assert!(!pilot.shown(key(2), CHANGED));
    assert!(pilot.shown(key(1), CHANGED));
    assert!(!pilot.shown(key(1), CHANGED));
    assert_eq!(pilot.stage, Stage::Rollback);
    pilot.started(1, None, Instant::now());
    assert_eq!(pilot.stage, Stage::Ordinary);
    pilot.started(1, Some(key(3)), Instant::now());
    assert_eq!(pilot.key(), None);
}

#[test]
fn negative_controls_cannot_schedule_the_known_panel() {
    for mode in ["before-control", "after-control"] {
        let mut pilot = Pilot::select(1, mode).unwrap();
        pilot.started(1, Some(key(1)), Instant::now());
        assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
        if !pilot.before(key(1)) {
            assert!(!pilot.shown(key(1), FIRST));
            assert!(pilot.shown(key(1), CHANGED));
        }
        assert_eq!(pilot.stage, Stage::Disabled);
        pilot.started(1, Some(key(2)), Instant::now());
        assert_eq!(pilot.key(), None);
    }
    assert!(Pilot::select(1, "other").is_none());
}

#[test]
fn first_picture_clock_is_not_an_idle_clock() {
    let now = Instant::now();
    let wait = Duration::from_secs(30);
    let mut pilot = Pilot::select(1, "observe").unwrap();
    pilot.started(1, Some(key(1)), now);
    assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
    assert_eq!(pilot.limit_wait(now, wait), FIRST_PICTURE);
    assert_eq!(
        pilot.limit_wait(now, Duration::from_millis(2)),
        Duration::from_millis(2)
    );
    assert_eq!(pilot.limit_wait(now + FIRST_PICTURE, wait), Duration::ZERO);
    assert!(!pilot.shown(key(1), FIRST));
    assert!(!pilot.shown(key(1), SECOND));
    assert_eq!(pilot.limit_wait(now + wait, wait), wait);
    assert!(!pilot.shown(key(1), CHANGED));
    assert_eq!(pilot.stage, Stage::Trial);
}

#[test]
fn only_the_first_reservation_of_the_selected_bar_takes_the_private_program() {
    let mut pilot = Pilot::select(1, "observe").unwrap();
    assert!(!pilot.selects(0));
    assert!(pilot.selects(1));
    pilot.started(1, Some(key(1)), Instant::now());
    assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
    assert!(!pilot.selects(1));
    for p in [FIRST, SECOND, SECOND, CHANGED] {
        assert!(!pilot.shown(key(1), p));
    }
    assert_eq!(
        pilot.active.as_ref().unwrap().seen,
        [Some(CHANGED), Some(SECOND)]
    );
    pilot.fail("outputs_changed");
    assert_eq!(pilot.stage, Stage::Rollback);
    assert!(!pilot.selects(1));
    pilot.started(1, Some(key(2)), Instant::now());
    pilot.fail("launch");
    assert_eq!(pilot.stage, Stage::Ordinary);
    assert!(!pilot.selects(1));
}

#[test]
fn one_output_alone_cannot_stop_the_start_clock() {
    let now = Instant::now();
    let wait = Duration::from_secs(30);
    let almost = now + FIRST_PICTURE - Duration::from_millis(1);
    for (first, missing) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let mut pilot = Pilot::select(1, "observe").unwrap();
        pilot.started(1, Some(key(1)), now);
        assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
        let (mut other_incarnation, candidate, epoch) = first;
        other_incarnation.generation += 1;
        for picture in [
            first,
            first,
            (first.0, candidate + 1, epoch + 1),
            (other_incarnation, candidate + 2, epoch + 2),
        ] {
            assert!(!pilot.shown(key(1), picture));
        }
        assert!(!pilot.shown(key(2), missing));
        assert_eq!(pilot.limit_wait(almost, wait), Duration::from_millis(1));
        assert_eq!(pilot.limit_wait(now + FIRST_PICTURE, wait), Duration::ZERO);
        // The other output can still finish on this pass before expiry is judged.
        assert!(!pilot.shown(key(1), missing));
        assert_eq!(pilot.limit_wait(now + wait, wait), wait);
    }
}

#[test]
fn the_after_control_keeps_the_deadline_for_a_missing_output() {
    let now = Instant::now();
    for mode in ["after", "after-control"] {
        let mut pilot = Pilot::select(1, mode).unwrap();
        pilot.started(1, Some(key(1)), now);
        assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
        assert!(!pilot.shown(key(1), SECOND));
        assert_eq!(
            pilot.limit_wait(now + FIRST_PICTURE, FIRST_PICTURE),
            Duration::ZERO
        );
        assert!(!pilot.shown(key(1), FIRST));
        assert_eq!(
            pilot.limit_wait(now + FIRST_PICTURE, FIRST_PICTURE),
            FIRST_PICTURE
        );
    }
}

#[test]
fn missing_output_spends_only_the_trial_and_never_stops_an_ordinary_retry() {
    let now = Instant::now();
    let due = now + FIRST_PICTURE;
    for mode in ["observe", "after", "after-control"] {
        let mut pilot = Pilot::select(1, mode).unwrap();
        pilot.started(1, Some(key(1)), now);
        assert!(pilot.bind_outputs(1, [FIRST.0, SECOND.0].into_iter()));
        assert!(!pilot.shown(key(1), FIRST));
        assert!(!pilot.expire_start(due - Duration::from_millis(1)));
        assert!(pilot.expire_start(due));
        assert!(!pilot.expire_start(due));
        assert!(!pilot.selects(1));
        assert!(pilot.key().is_none());
        if mode == "after-control" {
            assert_eq!(pilot.stage, Stage::Disabled);
            continue;
        }
        assert_eq!(pilot.stage, Stage::Rollback);
        pilot.started(1, Some(key(2)), due);
        assert!(!pilot.shown(key(1), SECOND));
        assert!(!pilot.expire_start(due + FIRST_PICTURE));
        assert_eq!(pilot.stage, Stage::Ordinary);
        assert!(!pilot.selects(1));
    }
}

#[test]
fn one_live_output_needs_its_exact_picture_and_no_second_panel() {
    let now = Instant::now();
    let end = now + FIRST_PICTURE;
    let mut pilot = Pilot::select(1, "observe").unwrap();
    pilot.started(1, Some(key(1)), now);
    assert_eq!(pilot.limit_wait(end, FIRST_PICTURE), Duration::ZERO);
    assert!(!pilot.shown(key(1), FIRST));
    assert!(pilot.bind_outputs(11, [SECOND.0].into_iter()));
    for other in [
        FIRST,
        (
            ContentOutputId {
                generation: SECOND.0.generation + 1,
                ..SECOND.0
            },
            5,
            10,
        ),
    ] {
        assert!(!pilot.shown(key(1), other));
    }
    assert!(!pilot.shown(key(2), SECOND));
    assert_eq!(pilot.limit_wait(end, FIRST_PICTURE), Duration::ZERO);
    assert!(!pilot.shown(key(1), SECOND));
    assert!(!pilot.expire_start(end));
    assert_eq!(pilot.limit_wait(end, FIRST_PICTURE), FIRST_PICTURE);
    assert!(pilot.bind_outputs(11, [SECOND.0].into_iter()));
    assert!(!pilot.bind_outputs(11, [FIRST.0].into_iter()));
    assert!(!pilot.bind_outputs(12, [SECOND.0].into_iter()));
    assert!(!pilot.bind_outputs(11, [FIRST.0, SECOND.0].into_iter()));
}

#[test]
fn trial_rejects_empty_duplicate_and_extra_outputs_before_counting_pictures() {
    let mut pilot = Pilot::select(1, "observe").unwrap();
    pilot.started(1, Some(key(1)), Instant::now());
    assert!(!pilot.bind_outputs(11, [].into_iter()));
    assert!(!pilot.bind_outputs(0, [FIRST.0].into_iter()));
    assert!(
        !pilot.bind_outputs(
            11,
            [
                FIRST.0,
                ContentOutputId {
                    generation: 2,
                    ..FIRST.0
                }
            ]
            .into_iter()
        )
    );
    assert!(
        !pilot.bind_outputs(
            11,
            [
                FIRST.0,
                SECOND.0,
                ContentOutputId {
                    id: 3,
                    generation: 1
                }
            ]
            .into_iter()
        )
    );
    assert!(pilot.active.unwrap().topology.is_none());
}

#[cfg(feature = "experimental-panel-default")]
#[test]
fn panel_default_all_shown_once_per_complete_set() {
    use std::process::Command;
    const CHILD: &str = "SOPHIA_TEST_PANEL_FIRST_SET";
    if std::env::var_os(CHILD).is_some() {
        crate::output::install(crate::output::SessionOutput::new(
            |_| {},
            |s| println!("{s}"),
        ))
        .unwrap();
        for count in 1..=2 {
            let mut pilot = Pilot::select(1, "observe").unwrap();
            pilot.started(1, Some(key(1)), Instant::now());
            assert!(pilot.bind_outputs(7, [FIRST.0, SECOND.0].into_iter().take(count)));
            let mut wrong = FIRST;
            wrong.0.generation += 1;
            for picture in [wrong, FIRST, FIRST, CHANGED, SECOND, SECOND] {
                assert!(!pilot.shown(key(2), picture));
                assert!(!pilot.shown(key(1), picture));
            }
        }
        return;
    }
    let test = concat!(
        module_path!(),
        "::panel_default_all_shown_once_per_complete_set"
    );
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test.split_once("::").unwrap().1, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");
    let log = String::from_utf8(child.stdout).unwrap();
    let rows: Vec<_> = log
        .lines()
        .filter(|line| line.contains(" status=all_shown "))
        .collect();
    assert_eq!(rows.len(), 2, "{log}");
    assert!(rows[0].ends_with("outputs=1 topology=7"));
    assert!(rows[1].ends_with("outputs=2 topology=7"));
    let last = log.rsplit_once(" status=start ").unwrap().1;
    let (before, _) = last.split_once(" status=all_shown ").unwrap();
    assert!(
        before.contains(&format!(
            " output={} output_generation={}",
            SECOND.0.id, SECOND.0.generation
        )),
        "{last}"
    );
}
