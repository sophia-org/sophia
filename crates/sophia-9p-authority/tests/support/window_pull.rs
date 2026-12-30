//! The real authentication wrapper with the supplied login in window_login.
use super::*;
use sophia_protocol::pixel_ring::{ChannelClosedReason, Family, Record, Role};

const FILE: &[u8] = b"pixel-pull-v1";

fn record<const N: usize>(magic: &[u8; 4]) -> [u8; N] {
    let mut bytes = [0; N];
    bytes[..4].copy_from_slice(magic);
    bytes[4..8].copy_from_slice(&(N as u32).to_le_bytes());
    bytes[N - 1] = 173; // The owner, not the export, interprets the payload.
    bytes
}

impl Application {
    fn open_path(&mut self, fid: u32, path: &[&[u8]], flags: u32) -> Answer {
        let mut body = 0u32.to_le_bytes().to_vec();
        body.extend(fid.to_le_bytes());
        body.extend((path.len() as u16).to_le_bytes());
        for part in path {
            body.extend((part.len() as u16).to_le_bytes());
            body.extend(*part);
        }
        let walked = self.ask(110, &body)?;
        if walked[..2] != (path.len() as u16).to_le_bytes() {
            return Err(ENOENT);
        }
        self.ask(12, &[fid.to_le_bytes(), flags.to_le_bytes()].concat())
    }
    fn write(&mut self, fid: u32, bytes: &[u8]) -> Answer {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend((bytes.len() as u32).to_le_bytes());
        body.extend(bytes);
        self.ask(118, &body)
    }
    fn read(&mut self, fid: u32) -> Answer {
        let bytes = self.ask(116, &Peer::read_body(fid))?;
        Ok(bytes[4..].to_vec())
    }
}

fn ready() -> (Application, WindowName, PixelGrant) {
    let original = super::super::pixels::grant().with_pull();
    let grant = original.for_channel(*original.channel()).unwrap();
    assert_eq!(original, grant);
    assert_eq!((grant.version(), grant.guarantees()), (19, Some(0)));
    let mut app = Application::new();
    app.files.files_mut().expect(ID, ImagePath::Granted(grant));
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    for legacy in [b"pixel-channel-v1", b"pixel-channel-v2"] {
        assert_eq!(app.open_path(2, &[legacy], 0), Err(ENOENT));
    }
    app.open_path(2, &[b"pixel-channel-pull-v1"], 0).unwrap();
    let read = |app: &mut Application| {
        Record::decode(Role::Application, Family::Channel, &app.read(2).unwrap()).unwrap()
    };
    assert!(matches!(read(&mut app), Record::Channel(_)));
    let create = |app: &mut Application, request| {
        app.write(
            1,
            &AppRequest::Create {
                request,
                width: 0,
                height: 0,
            }
            .encode()
            .unwrap(),
        )
        .unwrap();
        AppReply::decode(&app.read(1).unwrap()).unwrap()
    };
    assert!(matches!(
        create(&mut app, 1),
        AppReply::Refused {
            cause: CreateRefusal::NotPermitted,
            ..
        }
    ));
    assert!(app.files.files_mut().channel_opened(ID));
    assert!(matches!(read(&mut app), Record::ChannelReady(_)));
    let AppReply::Created { window, .. } = create(&mut app, 2) else {
        panic!("no window")
    };
    assert_eq!(
        app.files.files_mut().pixel_work(ID),
        Some(PixelWork::Opened(window))
    );
    app.open_path(3, &[WINDOWS, window.as_bytes(), EVENTS], 2)
        .unwrap();
    assert!(app.files.files_mut().configure(ID, window, (64, 32), 120));
    app.read(3).unwrap();
    let files = app.files.files_mut();
    assert_eq!(files.transfer_configure(ID, window, grant, 1), None);
    assert_eq!(
        files.enable_pull(ID, window, grant, record(b"SP1D")),
        Err(Errno::ESTALE)
    );
    app.write(3, &WindowAck { serial: 1 }.encode().unwrap())
        .unwrap();
    assert_eq!(
        app.files.files().transfer_configure(ID, window, grant, 1),
        Some((64, 32))
    );
    for name in [FILE, b"frames", b"pixel-ring-v1", b"pixel-ring-v2"] {
        assert_eq!(
            app.open_path(4, &[WINDOWS, window.as_bytes(), name], 2),
            Err(ENOENT)
        );
    }
    let files = app.files.files_mut();
    assert_eq!(
        files.enable_pull(ID, window, grant, record(b"ST1D")),
        Err(Errno::EINVAL)
    );
    files
        .enable_pull(ID, window, grant, record(b"SP1D"))
        .unwrap();
    assert_eq!(
        files.enable_pull(ID, window, grant, record(b"SP1D")),
        Err(EBUSY)
    );
    let qid = app
        .open_path(4, &[WINDOWS, window.as_bytes(), FILE], 2)
        .unwrap();
    assert_eq!(qid[5] & 7, 5);
    (app, window, grant)
}

#[test]
fn pull_releases_only_after_the_last_record_is_read() {
    let (mut app, name, g) = ready();
    let offer = record::<128>(b"SP1O");
    let q = record::<96>(b"SP1Q");
    let r = record::<96>(b"SP1R");
    let mut status = [0; 88];
    status[..8].copy_from_slice(&[88, 0, 0, 0, 1, 0, 33, 0]);
    assert_eq!(app.write(4, &offer), Err(EAGAIN));
    let mut short = Peer::read_body(4);
    short[12..].copy_from_slice(&87u32.to_le_bytes());
    assert_eq!(app.ask(116, &short), Err(EINVAL));
    assert_eq!(app.read(4).unwrap(), record::<88>(b"SP1D"));
    assert_eq!(app.write(4, &offer[..127]), Err(EINVAL));
    assert_eq!(app.write(4, &record::<128>(b"ST1O")), Err(EINVAL));
    app.write(4, &offer).unwrap();
    assert_eq!(app.write(4, &offer), Err(EAGAIN));
    let files = app.files.files_mut();
    assert_eq!(
        files.take_pull_offer(ConnectionId(2), name, g),
        Err(Errno::ESTALE)
    );
    assert_eq!(
        files.take_pull_offer(ID, name, super::super::pixels::grant()),
        Err(Errno::ESTALE)
    );
    assert_eq!(files.take_pull_offer(ID, name, g), Ok(Some(offer)));
    assert_eq!(files.take_pull_offer(ID, name, g), Ok(None));
    assert_eq!(files.queue_pull(ID, name, g, &status), Err(Errno::EINVAL));
    app.send(116, &Peer::read_body(4));
    assert!(app.wire.output().is_empty());
    app.files.files_mut().queue_pull(ID, name, g, &q).unwrap();
    assert_eq!(app.files.files().pull_drained(ID, name, g), Ok(false));
    app.wire.retry_waiting(&mut app.files).unwrap();
    let reply = app.wire.output().to_vec();
    assert_eq!(&reply[11..], q);
    app.wire.sent(reply.len());
    let files = app.files.files_mut();
    assert_eq!(files.pull_drained(ID, name, g), Ok(true));
    assert_eq!(files.release_pull(ID, name, g, r), Err(Errno::EINVAL));
    files.queue_pull(ID, name, g, &status).unwrap();
    files.release_pull(ID, name, g, r).unwrap();
    assert_eq!(app.read(4).unwrap(), status);
    assert_eq!(app.write(4, &offer), Err(EAGAIN));
    assert_eq!(app.read(4).unwrap(), r);
    assert_eq!(app.files.files().pull_drained(ID, name, g), Ok(true));
    app.write(4, &offer).unwrap();
}

#[test]
fn pull_is_bound_to_the_live_window_and_grant() {
    let (mut app, name, g) = ready();
    app.open_path(5, &[WINDOWS, name.as_bytes()], 0).unwrap();
    let listing = app.ask(40, &Peer::read_body(5)).unwrap();
    for (file, present) in [(FILE, true), (FRAMES, false), (b"pixel-ring-v1", false)] {
        assert_eq!(
            listing.windows(file.len()).any(|part| part == file),
            present
        );
    }
    assert!(app.files.files_mut().configure(ID, name, (80, 40), 120));
    app.read(3).unwrap();
    assert_eq!(
        app.files.files().transfer_configure(ID, name, g, 1),
        Some((64, 32))
    );
    assert_eq!(
        app.files.files().transfer_configure(ID, name, g, 2),
        Some((80, 40))
    );
    app.files
        .files_mut()
        .end_images(ID, ChannelClosedReason::GrantRevoked);
    assert_eq!(app.read(4), Err(ESTALE));
    assert_eq!(
        app.files.files_mut().take_pull_offer(ID, name, g),
        Err(Errno::ESTALE)
    );
    assert_eq!(
        app.open_path(7, &[WINDOWS, name.as_bytes(), FILE], 2),
        Err(ENOENT)
    );
}

#[test]
fn pull_rechecks_login_on_deferred_reads() {
    let (mut app, name, g) = ready();
    app.read(4).unwrap();
    app.write(4, &record::<128>(b"SP1O")).unwrap();
    app.files
        .files_mut()
        .take_pull_offer(ID, name, g)
        .unwrap()
        .unwrap();
    app.send(116, &Peer::read_body(4));
    app.files
        .files_mut()
        .queue_pull(ID, name, g, &record::<96>(b"SP1Q"))
        .unwrap();
    app.verified.store(false, Relaxed);
    app.wire.retry_waiting(&mut app.files).unwrap();
    let reply = app.wire.output();
    assert_eq!(reply[4], 7);
    assert_eq!(&reply[7..], ESTALE.to_le_bytes());
}
