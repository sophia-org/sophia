//! Golden case m18-rollback-after-retirement, as the peer reads it.
use super::*;

/// Output 2 goes and returns while its copy is held. The peer reads one end of
/// its bar, one end of its stream and, later, one new binding.
#[test]
fn a_returned_output_ends_its_old_bar_once_before_its_new_binding() {
    let mut w = Wire::start(TARGET_POINTER);
    let first = bar(1, 64, 24);
    let second = bar(2, 64, 24);
    w.acquire(1, &first, 1, false);
    w.acquire(2, &second, 2, false);
    w.open(&first, 1, 1);
    w.open(&second, 2, 2);
    let rows = |w: &mut Wire| {
        let t = w.host.connection();
        t.content_output_bindings().unwrap().rows.clone()
    };
    let [OutputBindingRow::Bound(first), OutputBindingRow::Bound(old)] = rows(&mut w)[..] else {
        panic!("two bars")
    };
    let bindings = |w: &mut Wire, run: &mut dyn FnMut(&mut crate::OutputBindings)| {
        let export = w.host.state.files_mut().unwrap().export_mut();
        run(export.bindings.as_mut().unwrap());
    };
    let mut loan = None;
    bindings(&mut w, &mut |owner| loan = owner.begin_loan(old).ok());
    w.publish(8, 1);
    w.publish(9, 2);
    let retiring = [
        OutputBindingRow::Bound(first),
        OutputBindingRow::Retiring(old),
    ];
    assert_eq!(rows(&mut w), retiring);
    let settle = |w: &mut Wire, now| {
        let id = TransactionId::from_raw(300 + now);
        w.host
            .connection()
            .settle_content_output_binding(id, old, now)
    };
    assert!(!settle(&mut w, 3).unwrap());
    let end = decode_result(&w.event()).unwrap();
    assert_eq!(end.binding_generation, old.binding_generation);
    let ShellContentRecord::AllocationResult(result) = end.value.record else {
        panic!()
    };
    assert_eq!((result.output, result.status), (old.output, 4));
    let closed = wire::frame::decode(&w.event(), ShellFileClass::Event).unwrap();
    assert_eq!(closed.binding_generation, old.binding_generation);
    assert!(matches!(closed.record, ShellFrameRecord::Closed { key, .. } if key.stream_id == 2));
    // Each further attempt finds the copy. It neither ends the bar again nor binds it.
    for now in [4, 5] {
        assert!(!settle(&mut w, now).unwrap());
        w.peer.quiet(&mut w.host.state);
        assert_eq!(rows(&mut w), retiring);
    }
    let loan = loan.expect("a copy on output 2");
    bindings(&mut w, &mut |owner| owner.settle_loan(loan).unwrap());
    assert!(settle(&mut w, 6).unwrap());
    let fresh = decode_shell_file_object_published_at_revision(&w.event(), REVISION).unwrap();
    assert_eq!(
        (fresh.object, fresh.generation),
        (ShellFileKind::OutputBindings, 9)
    );
    let last = rows(&mut w);
    let [OutputBindingRow::Bound(kept), OutputBindingRow::Bound(new)] = last[..] else {
        panic!("two bars")
    };
    assert_eq!(
        (kept, new.output, new.source),
        (first, old.output, old.source)
    );
    assert!(new.binding_generation > old.binding_generation);
    assert!(settle(&mut w, 7).is_err());
    bindings(&mut w, &mut |owner| {
        assert!(owner.settle_loan(loan).is_err())
    });
    assert_eq!(rows(&mut w), last);
    w.peer.quiet(&mut w.host.state);
}
