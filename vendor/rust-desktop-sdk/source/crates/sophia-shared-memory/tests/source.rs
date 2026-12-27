use sophia_shared_memory::{
    Layout, MAX_BYTES, SourceError, SourceLayout, SourceReader, SourceRole::*,
};

#[test]
fn role_grant_and_wire_extents_are_separate_limits() {
    fn shareable<T: Send + Sync>() {}
    shareable::<SourceReader>();
    for (role, slots, capacity, max, expected) in [
        (ShellR10, 1, 4, 4, 8192),
        (ShellR10, 4, MAX_BYTES, usize::MAX, 16_793_600),
        (Shell, 2, MAX_BYTES, MAX_BYTES, 8_396_800),
        (Application, 2, 4_194_308, 4_194_308, 8_404_992),
        (Application, 3, 8_294_400, 33_177_600, 24_895_488),
        (Application, 3, 33_177_600, 33_177_600, 99_545_088),
        (Application, 4, 33_177_600, usize::MAX, 132_726_784),
    ] {
        let layout = SourceLayout::new(role, slots, capacity, max).unwrap();
        assert_eq!(layout.source_bytes(), expected);
        assert_eq!(layout.slot_extent(), expected / slots);
        assert_eq!(
            layout.slot_offset(slots - 1).unwrap(),
            (expected - expected / slots) as u64
        );
        assert!(matches!(
            layout.slot_offset(slots),
            Err(SourceError::Invalid)
        ));
        assert!(layout.slot_offset(usize::MAX).is_err());
        assert!(SourceLayout::new(role, slots, capacity, capacity - 1).is_err());
    }
    for (role, slots, capacity) in [
        (ShellR10, 0, 4),
        (ShellR10, 1, MAX_BYTES + 4),
        (Shell, 1, 4),
        (Shell, 2, MAX_BYTES + 4),
        (Application, 1, 4),
        (Application, 5, 4),
        (Application, 2, 0),
        (Application, 2, 6),
        (Application, 2, 33_177_604),
        (Application, usize::MAX, 4),
        (Application, 2, usize::MAX),
    ] {
        assert!(matches!(
            SourceLayout::new(role, slots, capacity, usize::MAX),
            Err(SourceError::Invalid)
        ));
    }
    assert!(Layout::new(2, MAX_BYTES + 4).is_err());
}

#[cfg(all(unix, not(target_os = "linux")))]
#[test]
fn no_external_import_on_this_host() {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    let (fd, mut peer) = UnixStream::pair().unwrap();
    peer.set_nonblocking(true).unwrap();
    let layout = SourceLayout::new(ShellR10, 1, 4, 4).unwrap();
    assert!(matches!(
        SourceReader::import_r10(fd.into(), layout),
        Err(SourceError::Unsupported)
    ));
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
}

#[cfg(target_os = "linux")]
#[path = "support/linux_source.rs"]
mod linux;

#[test]
fn shared_layout_vectors_set_the_role_ceilings() {
    let rows = include_str!("../../../spec/golden/sophia-shared-pixel-memory-layout-v1.tsv");
    let mut count = 0;
    for row in rows
        .lines()
        .filter(|r| !r.starts_with('#') && !r.is_empty())
    {
        let c: Vec<_> = row.split_whitespace().collect();
        assert_eq!(c.len(), 6);
        let role = match c[1] {
            "app" => Application,
            "shell" => Shell,
            _ => panic!("{row}"),
        };
        let size = |i: usize| usize::try_from(c[i].parse::<u64>().unwrap()).ok();
        let layout = size(2)
            .zip(size(3))
            .and_then(|(n, c)| SourceLayout::new(role, n, c, usize::MAX).ok());
        match layout {
            Some(l) => assert_eq!(
                (Some(l.slot_extent()), Some(l.source_bytes())),
                (size(4), size(5)),
                "{row}"
            ),
            None => assert_eq!(&c[4..], &["reject", "-"], "{row}"),
        }
        count += 1;
    }
    assert_eq!(count, 35);
}

#[cfg(all(unix, target_has_atomic = "64", not(target_os = "linux")))]
#[test]
#[allow(unsafe_code)]
fn application_writer_refuses_and_consumes_the_handle() {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    let (fd, mut peer) = UnixStream::pair().unwrap();
    peer.set_nonblocking(true).unwrap();
    let layout = SourceLayout::new(Application, 2, 4, 4).unwrap();
    // SAFETY: no mapping is available on this host. The test owns both ends.
    let handle = unsafe { sophia_shared_memory::SessionSource::from_session(fd.into()) };
    assert!(matches!(handle.map(layout), Err(SourceError::Unsupported)));
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
}
