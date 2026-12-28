use super::linux::rounded;

#[test]
fn extent_covers_both_panel_sizes_at_each_page_granularity() {
    for (page, small, large) in [
        (4096, 184_320, 245_760),
        (16_384, 196_608, 245_760),
        (65_536, 196_608, 262_144),
    ] {
        assert_eq!(rounded(1920 * 24 * 4, page).unwrap(), small);
        assert_eq!(rounded(2560 * 24 * 4, page).unwrap(), large);
        assert_eq!(rounded(page, page).unwrap(), page);
        assert_eq!(rounded(page + 1, page).unwrap(), 2 * page);
    }
    for page in [0, 1024, 12288] {
        assert!(rounded(8, page).is_err());
    }
}

#[test]
fn only_a_confirmed_rollback_returns_the_setup_error() {
    use super::{ResidentReserveError, linux::rollback};
    use std::io::ErrorKind;
    let setup = ErrorKind::PermissionDenied;
    assert!(matches!(
        rollback(setup.into(), Ok(())),
        ResidentReserveError::Refused(e) if e.kind() == setup
    ));
    assert!(matches!(
        rollback(setup.into(), Err(ErrorKind::Other.into())),
        ResidentReserveError::Unreleased(e) if e.kind() == ErrorKind::Other
    ));
}
