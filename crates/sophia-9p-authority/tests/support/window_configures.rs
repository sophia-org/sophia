//! Which sizes stay live as Configures are sent and answered.
use super::super::configures::{Configures, Sized, pixels};

fn size(serial: u64) -> Sized {
    Sized {
        serial,
        width: serial,
        height: 1,
    }
}

fn live(sizes: &Configures) -> Vec<u64> {
    (1..10)
        .filter(|serial| sizes.live(*serial).is_some())
        .collect()
}

#[test]
fn sizes_round_to_the_nearest_pixel_and_a_half_goes_up() {
    assert_eq!(pixels(1001, 150), 1251);
    assert_eq!(pixels(1, 60), 1);
    assert_eq!(pixels(1, 1), 1);
    assert_eq!(pixels(u32::MAX, u32::MAX), 153_722_867_209_330_142);
}

/// The contract's example: A answered, B oldest, C newest.
#[test]
fn the_oldest_unanswered_size_stays_and_the_newest_is_replaced() {
    let mut sizes = Configures::default();
    sizes.sent(size(1));
    sizes.accepted(size(1));
    sizes.sent(size(2));
    sizes.sent(size(3));
    assert_eq!(live(&sizes), [1, 2, 3]);
    sizes.sent(size(4));
    assert_eq!(live(&sizes), [1, 2, 4], "3 is retired");
    // An offer for 3 was admitted before that.
    sizes.accepted(size(3));
    assert_eq!(live(&sizes), [3, 4]);
    assert_eq!(sizes.answered_serial(), 3);
    sizes.accepted(size(2));
    assert_eq!(live(&sizes), [3, 4], "an older answer changes nothing");
    sizes.sent(size(5));
    sizes.sent(size(6));
    assert_eq!(live(&sizes), [3, 4, 6], "4 had moved to the oldest place");
}
