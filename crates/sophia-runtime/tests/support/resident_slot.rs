#![cfg(all(test, target_os = "linux"))]
//! Share the process locked-memory limit across the panel and disposal tests.
//! The two-output case locks 860160 bytes, and the full disposal queue
//! needs 64 pages. Together they exceed the 1 MiB limit on the test host.
//! Acquire before starting any test clock or peer, outside the fixture so
//! its readers drop first. Nonresident transfers need no slot.
pub(crate) fn resident_test_slot() -> Option<std::sync::MutexGuard<'static, ()>> {
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    cfg!(feature = "experimental-resident-transfer").then(|| {
        SLOT.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    })
}
