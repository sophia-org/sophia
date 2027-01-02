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

fn borrowed_picture(cause: std::io::Error) -> Box<dyn std::error::Error> {
    let head = RenderHeadId::from_raw(2);
    blame_first_picture::<()>(true, head, Err(cause.into())).unwrap_err()
}

#[test]
fn only_a_borrowing_heads_first_picture_is_named_and_its_cause_is_kept() {
    let busy = || std::io::Error::from_raw_os_error(16);
    let head = RenderHeadId::from_raw(2);
    let own = blame_first_picture::<()>(false, head, Err(busy().into())).unwrap_err();
    assert!(
        own.is::<std::io::Error>(),
        "an owning head's error is itself"
    );
    let borrowed = borrowed_picture(busy());
    let refused = borrowed
        .downcast_ref::<LiveBorrowedPictureRefusal>()
        .unwrap();
    assert_eq!(refused.head, head);
    assert!(refused.to_string().ends_with(&busy().to_string()));
    let cause = borrowed.source().unwrap();
    let cause = cause.downcast_ref::<std::io::Error>().unwrap();
    assert_eq!(cause.raw_os_error(), Some(16));
    assert_eq!(blame_first_picture(true, head, Ok(1)).unwrap(), 1);
}

#[test]
fn a_refused_first_picture_keeps_its_head_cause_and_every_failed_cleanup() {
    let error = borrowed_picture(std::io::Error::from_raw_os_error(16));
    let text = error.to_string();
    let error = live_production_initialization_error(error, "renderer abort", "still at work");
    let error =
        finish_live_production_native_initialization(Err(error), true, || Err("held".into()))
            .unwrap_err();
    let refused = error.downcast_ref::<LiveBorrowedPictureRefusal>().unwrap();
    assert_eq!(refused.head, RenderHeadId::from_raw(2));
    assert!(error.source().unwrap().is::<std::io::Error>());
    assert_eq!(
        error.to_string(),
        format!("{text}; renderer abort failed: still at work; rollback failed: held")
    );
}
