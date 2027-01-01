#![cfg(test)]

use super::unclocked_errno;
use std::collections::BTreeMap;

const INVAL: i32 = 22;
const CRTC: u32 = 37;

fn route(changed: Option<(&str, Option<u64>)>) -> BTreeMap<String, u64> {
    let mut route = BTreeMap::from([
        ("connector.CRTC_ID".to_owned(), 37),
        ("crtc.ACTIVE".to_owned(), 1),
        ("plane.CRTC_ID".to_owned(), 37),
        ("plane.FB_ID".to_owned(), 90),
    ]);
    match changed {
        Some((name, Some(value))) => drop(route.insert(name.to_owned(), value)),
        Some((name, None)) => drop(route.remove(name)),
        None => {}
    }
    route
}

fn answer(
    errno: i32,
    crtc: u32,
    borrowed: bool,
    route: Option<BTreeMap<String, u64>>,
) -> Option<i32> {
    unclocked_errno(
        &std::io::Error::from_raw_os_error(errno),
        crtc,
        borrowed,
        || route,
    )
}

#[test]
fn a_borrowed_screen_without_a_counter_is_unclocked_only_while_it_shows_a_picture() {
    assert_eq!(answer(INVAL, CRTC, true, Some(route(None))), Some(INVAL));
    for changed in [
        ("connector.CRTC_ID", Some(38)),
        ("crtc.ACTIVE", Some(0)),
        ("plane.CRTC_ID", Some(0)),
        ("plane.FB_ID", Some(0)),
        ("connector.CRTC_ID", None),
        ("crtc.ACTIVE", None),
        ("plane.CRTC_ID", None),
        ("plane.FB_ID", None),
    ] {
        let state = Some(route(Some(changed)));
        assert_eq!(answer(INVAL, CRTC, true, state), None, "{changed:?}");
    }
    assert_eq!(answer(INVAL, CRTC, true, None), None, "unreadable");
    assert_eq!(answer(INVAL, 0, true, Some(route(None))), None);
}

#[test]
fn a_screen_with_its_own_gpu_and_every_other_errno_keep_their_answer() {
    let unread = || -> Option<BTreeMap<String, u64>> { panic!("the card is not asked") };
    let error = std::io::Error::from_raw_os_error;
    assert_eq!(unclocked_errno(&error(INVAL), CRTC, false, unread), None);
    for borrowed in [false, true] {
        for unsupported in [95, 25] {
            let given = unclocked_errno(&error(unsupported), CRTC, borrowed, unread);
            assert_eq!(given, Some(unsupported));
        }
        for other in [5, 13, 16] {
            assert_eq!(unclocked_errno(&error(other), CRTC, borrowed, unread), None);
        }
    }
    let unnumbered = std::io::Error::other("no errno");
    assert_eq!(unclocked_errno(&unnumbered, CRTC, true, unread), None);
}
