use super::*;

#[test]
fn unit_boundaries_include_headers_but_never_wrap_or_call_on_refusal() {
    let layout = SourceLayout::new(SourceRole::ShellR10, 2, MAX_BYTES, MAX_BYTES).unwrap();
    let mut buf = vec![0; MAX_READ_BYTES + 1];
    let end = layout.source_bytes() as u64;
    for (at, size) in [
        (0, 0),
        (0, MAX_READ_BYTES + 1),
        (end, 1),
        (end - 7, 8),
        (u64::MAX, 1),
    ] {
        assert!(matches!(
            read_unit(layout, at, &mut buf[..size], |_, _| panic!("invalid read")),
            Err(SourceError::Invalid)
        ));
    }
    for (at, size) in [
        (0, 8),
        (1, 8),
        (layout.slot_offset(1).unwrap(), 8),
        (end - 1, 1),
        (4096, MAX_READ_BYTES),
    ] {
        read_unit(layout, at, &mut buf[..size], |dst, offset| {
            assert_eq!((offset, dst.len()), (at, size));
            Ok(size)
        })
        .unwrap();
    }
}

#[test]
fn short_and_interrupted_units_are_never_retried() {
    let layout = SourceLayout::new(SourceRole::ShellR10, 1, 4, 4).unwrap();
    let mut buf = [0; 8];
    for n in [0, 7] {
        assert!(matches!(
            read_unit(layout, 0, &mut buf, |_, _| Ok(n)),
            Err(SourceError::ShortRead)
        ));
    }
    for kind in [io::ErrorKind::Interrupted, io::ErrorKind::Other] {
        assert!(
            matches!(read_unit(layout, 0, &mut buf, |_,_| Err(kind.into())), Err(SourceError::System(e)) if e.kind()==kind)
        );
    }
}
