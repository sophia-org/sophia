use super::*;

#[test]
fn output_retirement_uses_only_its_own_reserved_end_credits() {
    for reason in [6, 7] {
        for drag in [true, false] {
            let mut state = PointerState::default();
            let mut peer = peer(20);
            let mut pressed = target(1);
            pressed.pointer.drag_x = drag;
            let other = ContentOutputId {
                id: 2,
                generation: 1,
            };
            let start = drag.then_some(value(17));
            assert!(state.start(&mut peer, &pressed, start).unwrap());
            peer.free = 0;
            let before = peer.records.len();
            state.retire_output(&mut peer, other, reason).unwrap();
            assert_eq!(peer.records.len(), before);
            assert!(state.press.is_some());
            state
                .retire_output(&mut peer, pressed.output, reason)
                .unwrap();
            assert_eq!(peer.held, 0);
            assert!(!peer.place);
            assert!(peer.actions.is_empty());
            assert!(matches!(
                &peer.records[before], Message::Hover { over: None, reason: end } if *end == reason
            ));
            if drag {
                assert!(matches!(
                    peer.records[before + 1],
                    Message::Drag {
                        x: 17,
                        last: true,
                        ..
                    }
                ));
            }
            assert!(matches!(
                peer.records.last(),
                Some(Message::PressEnd { outcome: 3, reason: end, .. }) if *end == reason
            ));
            let after = peer.records.len();
            state
                .retire_output(&mut peer, pressed.output, reason)
                .unwrap();
            assert_eq!(after, peer.records.len());
        }
    }
}

#[test]
fn crossing_outputs_leaves_the_old_target_before_hovering_the_new_one() {
    let a = target(1);
    let mut b = target(2);
    b.output.id = 2;
    let mut state = PointerState::default();
    let mut q = peer(8);
    let motion = input(None);
    route(&mut state, &mut q, &[&a, &b], Some(&a), &motion);
    route(&mut state, &mut q, &[&a, &b], Some(&b), &motion);
    assert_eq!(q.records.len(), 2);
    assert_eq!(
        q.records[1],
        Message::Hover {
            over: None,
            reason: 1
        }
    );
    q.progress.hover.acked = 2;
    state.flush(&mut q, 11, 60_000).unwrap();
    assert_eq!(
        q.records[2],
        Message::Hover {
            over: Some(place(&b)),
            reason: 0
        }
    );
}
