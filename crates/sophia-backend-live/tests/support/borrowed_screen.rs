#![cfg(test)]

use super::*;

#[test]
fn only_a_borrowing_screen_is_blamed_and_its_cause_is_kept() {
    let busy = || std::io::Error::from_raw_os_error(16);
    let own = blame_borrowed::<(), _>(false, Err(busy())).unwrap_err();
    assert!(!own.is::<LiveBorrowedScreenRefusal>() && own.is::<std::io::Error>());
    let borrowed = blame_borrowed::<(), _>(true, Err(busy())).unwrap_err();
    assert!(borrowed.is::<LiveBorrowedScreenRefusal>());
    let cause = borrowed.source().unwrap();
    let cause = cause.downcast_ref::<std::io::Error>().unwrap();
    assert_eq!(cause.raw_os_error(), Some(16));
    assert!(blame_borrowed::<_, std::io::Error>(true, Ok(1)).is_ok());
}
