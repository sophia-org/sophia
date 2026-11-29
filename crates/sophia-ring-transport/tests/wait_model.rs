//! Enumerate the two SC handoffs: input arrival wakes a reader, and a
//! released slot wakes a writer. The same steps apply to each direction.
//! Preemption is possible between publication and checking the armed flag,
//! and between arming, rechecking the cursor, and entering poll.
#[derive(Clone, Copy, Default)]
struct State {
    waiter: u8,
    publisher: u8,
    armed: bool,
    ready: bool,
    bell: bool,
    observed: bool,
}

fn schedules(s: State, recheck: bool, missed: &mut usize) -> usize {
    if s.waiter == 3 && s.publisher == 2 {
        if !(s.observed || s.bell) {
            *missed += 1;
        }
        return 1;
    }
    let mut paths = 0;
    if s.waiter < 3 {
        let mut next = s;
        match s.waiter {
            0 => next.armed = true,
            1 => next.observed = recheck && s.ready,
            2 => next.observed |= s.bell,
            _ => unreachable!(),
        }
        next.waiter += 1;
        paths += schedules(next, recheck, missed);
    }
    if s.publisher < 2 {
        let mut next = s;
        if s.publisher == 0 {
            next.ready = true;
        } else {
            next.bell |= s.armed;
        }
        next.publisher += 1;
        paths += schedules(next, recheck, missed);
    }
    paths
}

#[test]
fn every_publication_reaches_the_waiter() {
    for recheck in [false, true] {
        let mut missed = 0;
        assert_eq!(schedules(State::default(), recheck, &mut missed), 10);
        assert_eq!(missed == 0, recheck);
    }
}
