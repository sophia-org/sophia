//! The pull file through the public API of a build without `cfg(test)`, behind
//! the real authentication wrapper with a supplied login.
use super::admission;
use sophia_9p::{
    AttachContext, Connection, ConnectionId, Errno, Fid, Limits, ReadOutcome,
    authentication::Attempt,
};
use sophia_9p_authority::windows::{ImagePath, PixelGrant, PixelWork, WindowExport};
use sophia_file_authentication::{AuthenticatedFiles, FileAuthentication};
use sophia_protocol::ClientAdmissionContext;
use sophia_protocol::application_files::{
    AppReply, AppRequest, CreateRefusal, WindowAck, WindowName,
};
use sophia_protocol::pixel_ring::{Channel, ChannelClosedReason, Epochs, Family, Record, Role};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use std::time::{Duration, Instant};

#[path = "window_application.rs"]
mod application;
use application::Application;
#[path = "window_pull_served.rs"]
mod served;

type Answer = Result<Vec<u8>, u32>;

const ID: ConnectionId = ConnectionId(1);
const ENOENT: u32 = 2;
const EAGAIN: u32 = 11;
const EINVAL: u32 = 22;
const ESTALE: u32 = 116;
const FILE: &[u8] = b"pixel-pull-v1";
const WINDOWS: &[u8] = b"windows";
const EVENTS: &[u8] = b"events";
const FRAMES: &[u8] = b"frames";

fn ring_grant() -> PixelGrant {
    let mut endpoint = [0; 64];
    endpoint[..10].copy_from_slice(b"image.sock");
    PixelGrant::new(Channel {
        serial: 0,
        epochs: Epochs {
            connection_epoch: 101,
            content_grant_epoch: 102,
            channel_generation: 103,
        },
        max_slot_bytes: 33_177_600,
        max_grant_bytes: 268_435_456,
        max_width: 3840,
        max_height: 2160,
        max_slots: 2,
        hello_timeout_ms: 500,
        validation_timeout_ms: 200,
        endpoint_length: 10,
        endpoint,
    })
    .unwrap()
}

fn read_body(fid: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend(0u64.to_le_bytes());
    body.extend(4096u32.to_le_bytes());
    body
}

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
    fn create(&mut self, request: u64) -> AppReply {
        let create = AppRequest::Create {
            request,
            width: 0,
            height: 0,
        };
        self.write(1, &create.encode().unwrap()).unwrap();
        AppReply::decode(&self.read(1).unwrap()).unwrap()
    }
    fn login(images: ImagePath) -> Self {
        let mut app = Self::new(images);
        app.auth(9).unwrap();
        app.attach(0, 9).unwrap();
        app.open_app(0, 1).unwrap();
        app
    }
    fn acknowledge(&mut self, serial: u64) {
        self.write(3, &WindowAck { serial }.encode().unwrap())
            .unwrap();
    }
    fn read(&mut self, fid: u32) -> Answer {
        let bytes = self.ask(116, &read_body(fid))?;
        Ok(bytes[4..].to_vec())
    }
}

fn opened() -> (Application, WindowName, PixelGrant) {
    let original = ring_grant().with_pull();
    let grant = original.for_channel(*original.channel()).unwrap();
    assert_eq!(original, grant);
    assert_eq!((grant.version(), grant.guarantees()), (19, Some(0)));
    let mut app = Application::login(ImagePath::Granted(grant));
    for legacy in [b"pixel-channel-v1", b"pixel-channel-v2"] {
        assert_eq!(app.open_path(2, &[legacy], 0), Err(ENOENT));
    }
    app.open_path(2, &[b"pixel-channel-pull-v1"], 0).unwrap();
    let read = |app: &mut Application| {
        Record::decode(Role::Application, Family::Channel, &app.read(2).unwrap()).unwrap()
    };
    assert!(matches!(read(&mut app), Record::Channel(_)));
    assert!(matches!(
        app.create(1),
        AppReply::Refused {
            cause: CreateRefusal::NotPermitted,
            ..
        }
    ));
    assert!(app.files.files_mut().channel_opened(ID));
    assert!(matches!(read(&mut app), Record::ChannelReady(_)));
    let AppReply::Created { window, .. } = app.create(2) else {
        panic!("no window")
    };
    assert_eq!(
        app.files.files_mut().pixel_work(ID),
        Some(PixelWork::Opened(window))
    );
    app.open_path(3, &[WINDOWS, window.as_bytes(), EVENTS], 2)
        .unwrap();
    (app, window, grant)
}

#[test]
fn a_pull_resize_cannot_outgrow_the_first_delivered_source() {
    use sophia_9p_authority::windows::ConfigureRefusal::ResizeBudget;
    let (mut app, window, grant) = opened();
    let files = app.files.files_mut();
    // A queued size can still be replaced before the first read.
    assert!(files.configure(ID, window, (320, 240), 120));
    assert!(files.configure(ID, window, (540, 352), 120));
    app.read(3).unwrap();
    app.acknowledge(1);
    let files = app.files.files_mut();
    assert_eq!(
        files.transfer_configure(ID, window, grant, 1),
        Some((540, 352))
    );
    files
        .enable_pull(ID, window, grant, record(b"SP1D"))
        .unwrap();
    assert!(files.accept_transfer(ID, window, grant, 1));
    assert_eq!(
        files.try_configure(ID, window, (640, 360), 120),
        Err(ResizeBudget)
    );
    assert!(files.accept_transfer(ID, window, grant, 1));
    app.send(116, &read_body(3));
    assert!(app.wire.output().is_empty());
}

#[test]
fn pull_growth_uses_the_original_pixel_capacity_even_after_a_shrink() {
    use sophia_9p_authority::windows::ConfigureRefusal::ResizeBudget;
    let (mut app, window, grant) = sized();
    // Serial 1 already determines the source even before its acknowledgment.
    assert_eq!(
        app.files
            .files_mut()
            .try_configure(ID, window, (65, 32), 120),
        Err(ResizeBudget)
    );
    app.acknowledge(1);
    let files = app.files.files_mut();
    files
        .enable_pull(ID, window, grant, record(b"SP1D"))
        .unwrap();
    assert!(files.accept_transfer(ID, window, grant, 1));
    for (serial, logical, scale, expected) in [
        (2, (32, 16), 120, (32, 16)),
        (3, (64, 32), 120, (64, 32)),
        (4, (16, 32), 240, (32, 64)),
    ] {
        let files = app.files.files_mut();
        assert!(files.configure(ID, window, logical, scale));
        // A refusal cannot displace the pending, usable Configure.
        assert_eq!(
            files.try_configure(ID, window, (33, 16), 240),
            Err(ResizeBudget)
        );
        app.read(3).unwrap();
        app.acknowledge(serial);
        let files = app.files.files_mut();
        assert_eq!(
            files.transfer_configure(ID, window, grant, serial),
            Some(expected)
        );
        assert!(files.accept_transfer(ID, window, grant, serial));
    }
}

/// A window whose first size, 64 by 32, was sent and not acknowledged.
fn sized() -> (Application, WindowName, PixelGrant) {
    let (mut app, window, grant) = opened();
    assert!(app.files.files_mut().configure(ID, window, (64, 32), 120));
    app.read(3).unwrap();
    (app, window, grant)
}

fn ready() -> (Application, WindowName, PixelGrant) {
    let (mut app, window, grant) = sized();
    let files = app.files.files_mut();
    assert_eq!(files.transfer_configure(ID, window, grant, 1), None);
    assert_eq!(
        files.enable_pull(ID, window, grant, record(b"SP1D")),
        Err(Errno::ESTALE)
    );
    app.acknowledge(1);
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
        Err(Errno(16))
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
    let mut short = read_body(4);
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
        files.take_pull_offer(ID, name, ring_grant()),
        Err(Errno::ESTALE)
    );
    assert_eq!(files.take_pull_offer(ID, name, g), Ok(Some(offer)));
    assert_eq!(files.take_pull_offer(ID, name, g), Ok(None));
    assert_eq!(files.queue_pull(ID, name, g, &status), Err(Errno::EINVAL));
    app.send(116, &read_body(4));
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
    let listing = app.ask(40, &read_body(5)).unwrap();
    for (file, present) in [(FILE, true), (FRAMES, false), (b"pixel-ring-v1", false)] {
        assert_eq!(
            listing.windows(file.len()).any(|part| part == file),
            present
        );
    }
    assert!(!app.files.files_mut().configure(ID, name, (80, 40), 120));
    assert!(app.files.files_mut().configure(ID, name, (80, 24), 120));
    app.read(3).unwrap();
    assert_eq!(
        app.files.files().transfer_configure(ID, name, g, 1),
        Some((64, 32))
    );
    assert_eq!(
        app.files.files().transfer_configure(ID, name, g, 2),
        Some((80, 24))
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
    app.send(116, &read_body(4));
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

/// A client may send its Ack and its next read together, so the owner can be
/// late with the discovery.
#[test]
fn discovery_may_follow_later_events_but_not_an_answered_first_size() {
    for answered in [false, true] {
        let (mut app, name, g) = sized();
        let files = app.files.files_mut();
        assert!(files.publish_keymap(ID, Arc::from(&b"keymap"[..])));
        files.focus(ID, name, Default::default(), 0).unwrap();
        assert!(!files.configure(ID, name, (80, 40), 120));
        assert!(files.configure(ID, name, (80, 24), 120));
        assert_eq!(
            files.enable_pull(ID, name, g, record(b"SP1D")),
            Err(Errno::ESTALE)
        );
        for serial in 1..=2 {
            app.acknowledge(serial);
            app.read(3).unwrap();
        }
        let files = app.files.files_mut();
        assert_eq!(files.transfer_configure(ID, name, g, 1), Some((64, 32)));
        assert_eq!(files.transfer_configure(ID, name, g, 3), Some((80, 24)));
        if answered {
            assert!(files.accept_transfer(ID, name, g, 3));
        }
        let enabled = files.enable_pull(ID, name, g, record(b"SP1D"));
        assert_eq!(enabled, if answered { Err(Errno::ESTALE) } else { Ok(()) });
        let opened = app.open_path(4, &[WINDOWS, name.as_bytes(), FILE], 2);
        assert_eq!(opened.is_ok(), !answered);
        if !answered {
            assert_eq!(app.read(4).unwrap(), record::<88>(b"SP1D"));
        }
    }
}

/// The build of an installed desktop. `test-support` keeps rings to compare.
#[cfg(not(feature = "test-support"))]
#[test]
fn a_ring_grant_has_no_pixel_path() {
    let v2 = PixelGrant::v2(*ring_grant().channel(), 0).unwrap();
    for grant in [ring_grant(), v2] {
        let mut app = Application::login(ImagePath::Granted(grant));
        for name in [
            &b"pixel-channel-v1"[..],
            b"pixel-channel-v2",
            b"pixel-channel-pull-v1",
        ] {
            assert_eq!(app.open_path(2, &[name], 0), Err(ENOENT));
        }
        assert!(!app.files.files_mut().channel_opened(ID));
        assert!(matches!(
            app.create(1),
            AppReply::Refused {
                cause: CreateRefusal::NoPixelPath,
                ..
            }
        ));
    }
}

#[test]
fn budget_refusal_of_a_new_window_keeps_the_first_pull_file_live() {
    use sophia_protocol::application_files::{WindowEnd, WindowEvent};
    let (mut app, first, grant) = ready();
    assert_eq!(app.read(4).unwrap(), record::<88>(b"SP1D"));
    let AppReply::Created { window, .. } = app.create(3) else {
        panic!("second window refused before configuration")
    };
    assert_ne!(first, window);
    assert_eq!(
        app.files.files_mut().pixel_work(ID),
        Some(PixelWork::Opened(window))
    );
    app.open_path(5, &[WINDOWS, window.as_bytes(), EVENTS], 2)
        .unwrap();
    assert!(app.files.files_mut().configure(ID, window, (64, 32), 120));
    app.read(5).unwrap();
    app.write(5, &WindowAck { serial: 1 }.encode().unwrap())
        .unwrap();
    assert!(
        app.files
            .files_mut()
            .end_window(ID, window, WindowEnd::Budget)
    );
    assert_eq!(
        app.files.files_mut().pixel_work(ID),
        Some(PixelWork::Closed(window))
    );
    assert!(matches!(
        WindowEvent::decode(&app.read(5).unwrap()),
        Ok(WindowEvent::End {
            cause: WindowEnd::Budget,
            ..
        })
    ));
    assert!(
        matches!(AppReply::decode(&app.read(1).unwrap()), Ok(AppReply::Retired {window: w, cause:WindowEnd::Budget,..}) if w == window)
    );
    let offer = record::<128>(b"SP1O");
    app.write(4, &offer).unwrap();
    assert_eq!(
        app.files.files_mut().take_pull_offer(ID, first, grant),
        Ok(Some(offer))
    );
}

#[test]
fn only_a_waiting_cancellation_can_skip_the_request() {
    let fixture = include_str!("../../../../protocol/golden/sophia-window-pull-cancel-v1.tsv");
    let mut lines = fixture.lines().map(|line| {
        let (_, hex) = line.split_once('\t').unwrap();
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>()
    });
    let offer = lines.next().unwrap();
    let status = lines.next().unwrap();
    let release: [u8; 96] = lines.next().unwrap().try_into().unwrap();
    assert!(lines.next().is_none());
    let (mut app, name, g) = ready();
    app.read(4).unwrap();
    assert!(
        app.files
            .files_mut()
            .queue_pull(ID, name, g, &status)
            .is_err()
    );
    app.write(4, &offer).unwrap();
    let files = app.files.files_mut();
    assert_eq!(
        files
            .take_pull_offer(ID, name, g)
            .unwrap()
            .unwrap()
            .as_slice(),
        offer
    );
    for (index, value) in [(72, 2), (74, 0), (76, 1), (80, 1)] {
        let mut wrong = status.clone();
        wrong[index] = value;
        assert_eq!(files.queue_pull(ID, name, g, &wrong), Err(Errno::EINVAL));
    }
    files.queue_pull(ID, name, g, &status).unwrap();
    let mut wrong = release;
    wrong[88] = 0;
    assert_eq!(files.release_pull(ID, name, g, wrong), Err(Errno::EINVAL));
    files.release_pull(ID, name, g, release).unwrap();
    assert_eq!(app.read(4).unwrap(), status);
    assert_eq!(app.write(4, &offer), Err(EAGAIN));
    assert_eq!(app.read(4).unwrap(), release);
    assert_eq!(app.files.files().pull_drained(ID, name, g), Ok(true));
}
