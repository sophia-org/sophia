use sophia_input_authority::{Capacity, InjectionSeat};
use sophia_protocol::{NamespaceId, SeatId};

#[test]
fn capacity_is_shared_across_namespaces_and_close_is_permanent_for_each_copy() {
    let seat = SeatId::from_raw(1);
    let (a, b) = (NamespaceId::from_raw(3), NamespaceId::from_raw(4));
    let mut owner = InjectionSeat::new(seat);
    assert!(owner.switch(a).is_none());
    let first = owner.enable(a).unwrap();
    let second = owner.enable(b).unwrap();
    assert!(first.reserve(seat, b).is_none());
    assert!(second.reserve(SeatId::from_raw(2), b).is_none());
    let mut holders: Vec<_> = (0..Capacity::PLANNED.grants)
        .map(|_| first.reserve(seat, a).unwrap())
        .collect();
    assert!(second.reserve(seat, b).is_none());
    holders.pop();
    let survivor = second.reserve(seat, b).unwrap();
    owner.disable(a);
    assert!(survivor.active());
    assert!(holders.iter().all(|h| !h.active()));
    let next = owner.enable(a).unwrap();
    drop(holders);
    assert!(first.reserve(seat, a).is_none());
    let current = next.reserve(seat, a).unwrap();
    drop(owner);
    assert!(!survivor.active() && !current.active());
}
