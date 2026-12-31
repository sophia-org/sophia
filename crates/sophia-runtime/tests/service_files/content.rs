//! `theme` and `settings`, which Session reads from the operator's files.
use super::*;

const BOTH_FILES: [ServiceId; 2] = [ServiceId::Theme, ServiceId::Settings];

fn component(service: &HostServices, epoch: u64, identity: &str, grant: &[ServiceId]) -> Peer {
    let mut peer = Peer::with(&service.for_component(identity), epoch, reads(grant));
    peer.negotiate_up_to(SERVICE_FILE_REVISION);
    peer
}

/// A whole record, read in pieces that end in the middle of both parts.
fn read_open(peer: &mut Peer, node: Node, handle: &mut ServiceFileHandle) -> Vec<u8> {
    let size = peer.export.describe(&node, Some(handle)).size;
    let mut record = Vec::new();
    loop {
        let offset = record.len() as u64;
        match peer.export.read(&node, handle, offset, 50_001).unwrap() {
            ReadOutcome::Ready(bytes) if bytes.is_empty() => break,
            ReadOutcome::Ready(bytes) => record.extend(bytes),
            ReadOutcome::Pending => panic!("{node:?} pending"),
        }
    }
    assert_eq!(record.len() as u64, size);
    record
}

/// The version and bytes, or nothing while the service waits.
fn contents(record: &[u8]) -> Option<(u64, Vec<u8>)> {
    match decode_service_file_content(record).unwrap().1.state {
        Available(content) => Some((content.version, content.bytes.to_vec())),
        Waiting => None,
        Unsupported => panic!("never unsupported"),
    }
}

fn read(peer: &mut Peer, node: Node) -> Result<Option<(u64, Vec<u8>)>, Errno> {
    let mut handle = peer.export.open(&node, READ)?;
    let record = read_open(peer, node, &mut handle);
    peer.export.release(node, Some(handle));
    Ok(contents(&record))
}

fn is(version: u64, bytes: &[u8]) -> Result<Option<(u64, Vec<u8>)>, Errno> {
    Ok(Some((version, bytes.to_vec())))
}

#[test]
fn two_components_share_a_theme_and_neither_gets_the_others_settings() {
    let service = HostServices::new(false);
    service.state().publish_settings("panel", b"mine").unwrap();
    let mut panel = component(&service, 1, "panel", &BOTH_FILES);
    let mut dock = component(&service, 2, "dock", &BOTH_FILES);
    assert_eq!(read(&mut panel, Node::Theme), Ok(None), "never read");
    assert_eq!(read(&mut panel, Node::Settings), is(1, b"mine"));
    assert_eq!(read(&mut dock, Node::Settings), Ok(None));

    service.state().publish_theme(b"dark").unwrap();
    service.state().publish_settings("dock", b"yours").unwrap();
    assert_eq!(published(&panel.drain()), [ServiceId::Theme]);
    assert_eq!(published(&dock.drain()), BOTH_FILES);
    for peer in [&mut panel, &mut dock] {
        assert_eq!(read(peer, Node::Theme), is(1, b"dark"));
    }
    assert_eq!(read(&mut panel, Node::Settings), is(1, b"mine"));
    assert_eq!(read(&mut dock, Node::Settings), is(1, b"yours"));

    assert_eq!(service.state().publish_theme(b"dark"), Ok(false));
    assert_eq!(published(&panel.drain()), [], "the same bytes");

    // A component that returns gets the same version again.
    let mut later = component(&service, 3, "panel", &BOTH_FILES);
    assert_eq!(read(&mut later, Node::Theme), is(1, b"dark"));
}

#[test]
fn each_file_needs_a_grant_and_revision_six() {
    let service = HostServices::new(false);
    service.state().publish_theme(b"dark").unwrap();
    service.state().publish_settings("panel", b"mine").unwrap();
    let mut panel = component(&service, 1, "panel", &[ServiceId::Theme]);
    assert!(!panel.entries().contains(&"settings".to_owned()));
    assert_eq!(
        panel
            .export
            .lookup(&Node::Root, WalkName::Child(b"settings")),
        Err(Errno::ENOENT)
    );
    assert_eq!(read(&mut panel, Node::Settings), Err(Errno::EACCES));
    assert_eq!(read(&mut panel, Node::Theme), is(1, b"dark"));
    let mut ungranted = component(&service, 2, "dock", &[ServiceId::System]);
    assert_eq!(read(&mut ungranted, Node::Theme), Err(Errno::EACCES));

    let older = service.for_component("panel");
    let mut older = Peer::with(&older, 3, reads(&BOTH_FILES));
    assert_eq!(published(&older.negotiate_up_to(5)), []);
    for node in [Node::Theme, Node::Settings] {
        assert_eq!(read(&mut older, node), Err(Errno::EACCES));
    }
}

#[test]
fn a_stalled_component_keeps_its_whole_version_while_another_moves_on() {
    let service = HostServices::new(false);
    let old = vec![1; SERVICE_FILE_MAX_CONTENT_BYTES];
    service.state().publish_theme(&old).unwrap();
    let mut stalled = component(&service, 1, "panel", &[ServiceId::Theme]);
    let mut quick = component(&service, 2, "dock", &[ServiceId::Theme]);
    let mut open = stalled.export.open(&Node::Theme, READ).unwrap();
    let start = stalled.export.read(&Node::Theme, &mut open, 0, 100);
    assert!(matches!(start, Ok(ReadOutcome::Ready(bytes)) if bytes.len() == 100));

    for next in [&b"second"[..], b"third", b"newest"] {
        assert_eq!(service.state().publish_theme(next), Ok(true));
        stalled.export.advance(Instant::now()).unwrap();
    }
    assert_eq!(published(&quick.drain()), [ServiceId::Theme], "merged");
    assert_eq!(read(&mut quick, Node::Theme), is(4, b"newest"));

    let record = read_open(&mut stalled, Node::Theme, &mut open);
    assert_eq!(record.len(), SERVICE_FILE_MAX_CONTENT_RECORD_BYTES);
    assert_eq!(contents(&record), Some((1, old)));
    stalled.export.release(Node::Theme, Some(open));
    stalled.drain();
    assert_eq!(read(&mut stalled, Node::Theme), is(4, b"newest"));
}

#[test]
fn a_file_past_the_limit_changes_nothing() {
    let service = HostServices::new(false);
    let mut panel = component(&service, 1, "panel", &BOTH_FILES);
    let largest = vec![3; SERVICE_FILE_MAX_CONTENT_BYTES];
    let past = vec![4; SERVICE_FILE_MAX_CONTENT_BYTES + 1];
    assert_eq!(service.state().publish_theme(&largest), Ok(true));
    assert_eq!(service.state().publish_theme(&past), Err(Errno::EINVAL));
    let refused = service.state().publish_settings("panel", &past);
    assert_eq!(refused, Err(Errno::EINVAL));
    assert_eq!(read(&mut panel, Node::Theme), is(1, &largest));
    assert_eq!(read(&mut panel, Node::Settings), Ok(None));
    assert_eq!(service.state().publish_theme(b""), Ok(true));
    assert_eq!(read(&mut panel, Node::Theme), is(2, b""));
}

#[test]
fn a_lock_withdraws_neither_file_and_holds_back_a_new_version() {
    let service = HostServices::new(false);
    service.state().publish_theme(b"dark").unwrap();
    let mut panel = component(&service, 1, "panel", &[ServiceId::System, ServiceId::Theme]);
    let mut open = panel.export.open(&Node::Theme, READ).unwrap();

    service.state().set_locked(true, Instant::now());
    assert_eq!(published(&panel.drain()), [], "nothing is withdrawn");
    let record = read_open(&mut panel, Node::Theme, &mut open);
    assert_eq!(contents(&record), Some((1, b"dark".to_vec())));
    panel.export.release(Node::Theme, Some(open));
    service.state().publish_theme(b"light").unwrap();
    assert_eq!(published(&panel.drain()), []);
    assert_eq!(read(&mut panel, Node::Theme), Err(Errno::EAGAIN));

    service.state().set_locked(false, Instant::now());
    assert_eq!(published(&panel.drain()), [ServiceId::Theme]);
    assert_eq!(read(&mut panel, Node::Theme), is(2, b"light"));

    // A lock during which nothing changed is not heard of at all.
    service.state().set_locked(true, Instant::now());
    service.state().set_locked(false, Instant::now());
    assert_eq!(published(&panel.drain()), []);
}
