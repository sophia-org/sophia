#![cfg(test)]

use super::*;
use crate::ContentResourceStore;
use crate::shell_transport::files::journal::JournalBounds;
use sophia_protocol::ContentLimits;

fn wire_and_store() -> (ShellFileWire, ContentResourceStore) {
    let grant = ContentGrant {
        connection_epoch: 11,
        content_grant_epoch: 23,
    };
    let mut files = ShellFiles::awaiting_negotiation(
        grant.connection_epoch,
        "bar",
        false,
        JournalBounds {
            bytes: 65536,
            reserve_bytes: 4096,
        },
        100,
        Instant::now(),
    );
    let limits = ContentLimits {
        max_resource_bytes: 8,
        max_staging_bytes: 16,
        max_resident_bytes: 48,
        max_retiring_bytes: 48,
        max_resource_ids: 8,
        max_live_resources: 6,
        max_open_transfers: 2,
        max_control_records: 8,
        ..ContentLimits::prototype(grant)
    };
    let mut slot = ContentResourceStore::new(limits.clone()).unwrap();
    slot.revoke();
    files.output_visit_store = Some(Box::new(slot));
    let store = ContentResourceStore::new_two_bars_with_popout(limits).unwrap();
    let (owner, peer) = UnixStream::pair().unwrap();
    let wire = ShellFileWire::adopt(owner, files, None, false).unwrap();
    drop(peer);
    (wire, store)
}

#[test]
fn output_visit_restores_the_registry_on_disconnect() {
    let (mut wire, mut store) = wire_and_store();
    {
        let visit = Visit::begin(&mut wire, &mut store).unwrap();
        assert!(!visit.registry.funds_popout());
        assert!(
            visit
                .wire
                .export()
                .output_visit_store
                .as_ref()
                .unwrap()
                .funds_popout()
        );
        assert!(matches!(
            visit.wire.turn(),
            Err(ShellTransportError::NotConnected)
        ));
    }
    assert!(store.funds_popout());
    assert!(
        !wire
            .export()
            .output_visit_store
            .as_ref()
            .unwrap()
            .funds_popout()
    );
}

#[cfg(panic = "unwind")]
#[test]
fn output_visit_restores_the_registry_after_unwind_during_revoke() {
    let (mut wire, mut store) = wire_and_store();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let visit = Visit::begin(&mut wire, &mut store).unwrap();
        visit.wire.export_mut().revoke();
        panic!("end the input turn");
    }));
    assert!(result.is_err());
    assert!(store.funds_popout());
    assert!(
        !wire
            .export()
            .output_visit_store
            .as_ref()
            .unwrap()
            .funds_popout()
    );
}
