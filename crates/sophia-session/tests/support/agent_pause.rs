//! While the person uses the desktop, their agent does nothing, and does not go on
//! by an old view of it.
use super::*;
use sophia_protocol::Point;

const EBUSY: u32 = 16;
const EAGAIN: u32 = 11;

fn moved(x: f64, y: f64) -> InputEventPacket {
    InputEventPacket {
        serial: 1,
        seat: SEAT,
        device: DeviceId::from_raw(KEYBOARD),
        time_msec: 1,
        kind: InputEventKind::PointerMotion,
        global_position: Some(Point { x, y }),
        target_surface: None,
        local_position: None,
    }
}

impl Login {
    /// The error that a key press gets.
    fn refused(&mut self, agent: &mut Agent, file: Fid) -> u32 {
        agent.pipe.write(file, 0, &press(SECRET, true)).unwrap();
        match self.answer(&mut agent.pipe) {
            Reply::Error(error) => error.0,
            other => panic!("{other:?}"),
        }
    }

    fn paused(&self) -> bool {
        let paused = self.status().contains("\npaused\n");
        let (paused_lines, resumed) = (" paused\n", " resumed\n");
        let log = self.log();
        let more = log.matches(paused_lines).count() - log.matches(resumed).count();
        assert_eq!(more, usize::from(paused), "{log}");
        paused
    }

    fn turns(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.turn();
        }
    }

    fn pointer(&mut self, x: f64, y: f64) {
        self.access
            .physical(&mut vec![moved(x, y)], false, &self.input);
    }
}

#[test]
fn between_two_keys_nothing_of_the_agent_arrives_and_nothing_is_played_later() {
    let (mut login, _kept) = login("pause-keys", LONG);
    let (mut agent, file) = login.holding();
    login.write(&mut agent, file, SECRET, false);
    assert_eq!(login.result(&mut agent, file), 0);
    login.sent();
    // This one waits when the person begins to type.
    login.input.accepts.set(false);
    login.write(&mut agent, file, SECRET, true);
    login.person(vec![key(30, true), key(30, false)]);
    login.input.accepts.set(true);
    assert_eq!(login.result(&mut agent, file), 3);
    for _ in 0..3 {
        assert!(login.paused());
        assert_eq!(login.refused(&mut agent, file), EBUSY);
        // Looking now does not count.
        assert_eq!(login.windows(&mut agent).len(), 1);
        login.turns(QUIET / 2);
        login.person(vec![key(30, true), key(30, false)]);
    }
    login.turns(QUIET_AND_MORE);
    assert!(!login.paused());
    assert_eq!(login.refused(&mut agent, file), EAGAIN);
    assert!(login.sent().is_empty());
    assert_eq!(login.windows(&mut agent).len(), 1);
    login.write(&mut agent, file, SECRET, true);
    assert_eq!(login.result(&mut agent, file), 0);
    assert_eq!(login.sent(), [key(SECRET, true)]);
}

#[test]
fn what_is_held_comes_up_at_the_persons_first_event() {
    let (mut login, _kept) = login("pause-held", LONG);
    let (mut agent, file) = login.holding();
    login.person(vec![InputEventKind::PointerAxis {
        horizontal_v120: 0,
        vertical_v120: 120,
    }]);
    assert_eq!(login.sent(), [key(SECRET, false)]);
    assert_eq!(login.refused(&mut agent, file), EBUSY);
    assert!(login.sent().is_empty() && login.access.is_on());
}

#[test]
fn trembling_neither_begins_nor_prolongs_a_pause_and_a_slow_motion_does() {
    let (mut login, _kept) = login("pause-tremble", LONG);
    login.pointer(500.0, 500.0);
    login.chord();
    let mut agent = login.connect().unwrap();
    login.rested(&mut agent);
    // As much as a mouse reports in a minute.
    let tremble = |login: &mut Login, n: u32| {
        let off = f64::from(n % 3) - 1.0;
        login.pointer(500.0 + off, 500.0 - off);
    };
    for n in 0..7500 {
        tremble(&mut login, n);
    }
    login.turn();
    assert!(!login.paused());
    login.person(vec![key(30, true), key(30, false)]);
    assert!(login.paused());
    let end = Instant::now() + QUIET_AND_MORE;
    for n in 0.. {
        if Instant::now() >= end {
            break;
        }
        tremble(&mut login, n);
        login.turn();
    }
    assert!(!login.paused());
    // Half a pixel at a time, one way.
    let steps = (0..=6).find(|step| {
        login.pointer(500.0 + f64::from(*step) / 2.0, 500.0);
        login.paused()
    });
    assert_eq!(steps, Some(6));
}

#[test]
fn a_held_key_pauses_all_the_time_and_an_unplugged_keyboard_does_not_for_ever() {
    for unplugged in [false, true] {
        let name = if unplugged {
            "pause-unplugged"
        } else {
            "pause-long"
        };
        let (mut login, _kept) = login(name, LONG);
        login.chord();
        let mut agent = login.connect().unwrap();
        login.rested(&mut agent);
        login.person(vec![key(30, true)]);
        login.turns(QUIET * 5);
        assert!(login.paused());
        // Nothing to wake up for but the end of access.
        assert!(login.access.wait(Instant::now()).unwrap() > QUIET * 5);
        login.person(vec![if unplugged {
            InputEventKind::DeviceRemoved
        } else {
            key(30, false)
        }]);
        login.turn();
        assert!(login.paused());
        assert!(login.access.wait(Instant::now()).unwrap() <= QUIET);
        login.turns(QUIET_AND_MORE);
        assert!(!login.paused(), "{name}");
    }
}

#[test]
fn the_time_limit_ends_access_during_a_pause() {
    let (mut login, _kept) = login("pause-time", QUIET);
    login.chord();
    login.person(vec![key(30, true)]);
    login.turns(QUIET_AND_MORE);
    assert!(!login.access.is_on() && login.status().contains(" time\n"));
}
