use super::SeatDevices;
use std::path::{Path, PathBuf};

const CARD: &str = "/dev/dri/card0";

#[test]
fn a_device_opened_twice_is_shared_and_closed_by_its_last_holder() {
    let mut devices = SeatDevices::default();
    let token = devices.insert(PathBuf::from(CARD), "card");

    assert_eq!(devices.share(Path::new(CARD)), Some((token, &"card")));
    assert_eq!(devices.share(Path::new("/dev/dri/card1")), None);
    assert_eq!(devices.in_use(), 2);

    assert_eq!(devices.close(token, false), None);
    assert_eq!(devices.close(token, false), Some("card"));
    assert_eq!(devices.close(token, false), None);
    assert_eq!(devices.share(Path::new(CARD)), None);
}

#[test]
fn a_holder_aside_keeps_the_device_but_not_the_seat() {
    let mut devices = SeatDevices::default();
    let token = devices.insert(PathBuf::from(CARD), "card");
    devices.hold_aside(token);
    assert_eq!(devices.in_use(), 1, "the owner that still draws counts");

    assert_eq!(devices.close(token, false), None);
    assert_eq!(devices.in_use(), 0);

    // The next owner of the card shares it with the part aside.
    assert_eq!(devices.share(Path::new(CARD)), Some((token, &"card")));
    assert_eq!(devices.in_use(), 1);
    assert_eq!(devices.close(token, true), None);
    assert_eq!(devices.in_use(), 1);
    assert_eq!(devices.close(token, false), Some("card"));
}
