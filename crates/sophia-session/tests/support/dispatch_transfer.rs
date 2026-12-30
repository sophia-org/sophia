//! Real recipe login and window dispatch with a private copy input.
//! This test owns the poll loop so it can pause between receipt and
//! publication. There is no transfer capability on the application wire.
#![cfg(test)]
use super::*;
use crate::namespace_launch::{
    image_service::{ImageCommand, ImageHost, ImageLink},
    images::ImageEvent,
};
use sophia_9p_authority::windows::PixelGrant;
use sophia_engine::WindowImageQueue;
use sophia_protocol::{
    ClientAdmissionContext, Rect, Size, SurfaceId, application_files::WindowName,
};
use sophia_runtime::{
    WindowImageLayout,
    private_transfer::{Grant, Input, MAX_TURN, Offer, Receiver, Scope, Step, Target},
};
use std::io;
#[cfg(not(t461_slot))]
use std::io::{Cursor, IoSliceMut, Read};

#[cfg(t461_slot)]
#[path = "dispatch_slot.rs"]
pub(in crate::namespace_launch) mod slot;
#[cfg(t461_slot)]
use slot::Pixels;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::namespace_launch) enum Case {
    Current,
    Superseded,
    Revoked,
    #[cfg(t461_slot)]
    Interrupted,
}

#[cfg(not(t461_slot))]
const SIZE: (u32, u32) = (9, 5);
#[cfg(t461_slot)]
const SIZE: (u32, u32) = (1920, 512);
const BYTES: usize = SIZE.0 as usize * SIZE.1 as usize * 4;

#[cfg(not(t461_slot))]
struct Pixels(Cursor<Vec<u8>>);
#[cfg(not(t461_slot))]
impl Input for Pixels {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(to)
    }
}

// Vary pixels by position as well as by frame. A repeated payload
// from another turn must be observable at the retained reader.
fn picture(frame: u64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(BYTES);
    for i in 0..BYTES / 4 {
        bytes.extend_from_slice(&[
            i as u8,
            (i >> 8) as u8,
            ((i >> 16) as u8) ^ (frame as u8 * 64),
            255,
        ]);
    }
    bytes
}

struct Trial {
    live: Box<NativeConnection>,
    link: ImageLink,
    grant: PixelGrant,
    window: WindowName,
    surface: SurfaceId,
    admission: ClientAdmissionContext,
    deadline: Instant,
}

fn pump(live: &mut NativeConnection, deadline: Instant) {
    assert!(Instant::now() < deadline, "application dispatch");
    assert!(live.poll().unwrap());
    std::thread::sleep(Duration::from_millis(1));
}

impl Trial {
    fn configure(&mut self, serial: u64) {
        assert!(self.link.send(ImageCommand::Configure {
            window: self.window,
            size: SIZE,
            scale: 120
        }));
        loop {
            pump(&mut self.live, self.deadline);
            let (files, id) = self.live.windows.files();
            if files
                .files()
                .transfer_configure(id, self.window, self.grant, serial)
                == Some(SIZE)
            {
                break;
            }
        }
    }

    // Check the real lease and WorkerAuthority before consulting the
    // connection's current grant and delivered Configure history.
    fn check(&mut self, serial: u64) -> Result<(), Refused> {
        let (files, id) = self.live.windows.files();
        let admission = files
            .check_side_channel(id, Instant::now())
            .map_err(Refused::Login)?;
        assert_eq!(admission, self.admission);
        if files
            .files()
            .transfer_configure(id, self.window, self.grant, serial)
            != Some(SIZE)
        {
            return Err(Refused::Configure);
        }
        let (grant, surface, _) = self
            .live
            .images
            .as_ref()
            .unwrap()
            .0
            .trial_images()
            .trial_window(self.window);
        assert_eq!((grant, surface), (self.grant, self.surface));
        Ok(())
    }

    fn publish(&mut self, pending: &mut Lane, queue: &mut WindowImageQueue) -> Result<(), Refused> {
        self.check(pending.serial)?;
        let (files, id) = self.live.windows.files();
        pending.rx.publish(pending.scope).unwrap();
        assert!(
            files
                .files_mut()
                .accept_transfer(id, self.window, self.grant, pending.serial)
        );
        let image = pending.rx.reference(pending.scope, queue.engine()).unwrap();
        queue.accept(image).unwrap();
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Refused {
    Login(Errno),
    Configure,
}

struct Lane {
    rx: Receiver<Pixels>,
    scope: Scope,
    serial: u64,
    #[cfg(t461_slot)]
    driver: slot::Driver,
}

impl Lane {
    fn new(trial: &mut Trial, #[cfg(t461_slot)] launch: slot::Launch) -> Self {
        trial.check(1).unwrap();
        let (grant, surface, budget) = trial
            .live
            .images
            .as_ref()
            .unwrap()
            .0
            .trial_images()
            .trial_window(trial.window);
        let limits = grant.channel();
        let epochs = limits.epochs;
        let scope = Scope {
            connection: epochs.connection_epoch,
            grant: epochs.content_grant_epoch,
            channel: epochs.channel_generation,
            target: Target::Window(surface),
        };
        let grant = Grant {
            scope,
            capacity: BYTES,
            max_width: SIZE.0 as i32,
            max_height: SIZE.1 as i32,
            queue_bytes: MAX_TURN as u64,
        };
        #[cfg(t461_slot)]
        let (rx, driver) = launch.fund(grant, &budget);
        #[cfg(not(t461_slot))]
        let rx = {
            let mut bytes = Vec::new();
            for frame in 1u64..=2 {
                bytes.extend(frame.to_le_bytes());
                bytes.extend((BYTES as u64).to_le_bytes());
                bytes.extend(picture(frame));
            }
            Receiver::supplied(
                Pixels(Cursor::new(bytes)),
                grant,
                &budget,
                |b| b.len(),
                || {},
            )
            .unwrap()
        };
        Self {
            rx,
            scope,
            serial: 0,
            #[cfg(t461_slot)]
            driver,
        }
    }
    fn receive(&mut self, trial: &mut Trial, serial: u64, frame: u64) {
        trial.check(serial).unwrap();
        self.serial = serial;
        let now = Instant::now();
        let offer = Offer {
            layout: WindowImageLayout {
                frame,
                size: Size {
                    width: SIZE.0 as i32,
                    height: SIZE.1 as i32,
                },
                stride: SIZE.0 * 4,
                format: 1,
            },
            damage: Rect {
                x: 0,
                y: 0,
                width: SIZE.0 as i32,
                height: SIZE.1 as i32,
            },
            deadline: now + Duration::from_secs(2),
        };
        assert_eq!(self.rx.begin(self.scope, offer, now).unwrap().bytes, BYTES);
        #[cfg(t461_slot)]
        self.driver
            .receive(trial, &mut self.rx, self.scope, offer, serial);
        #[cfg(not(t461_slot))]
        assert_eq!(self.rx.turn(self.scope, Instant::now()), Ok(Step::Complete));
    }
}

pub(in crate::namespace_launch) fn run(
    endpoint: ClientEndpoint,
    pid: u32,
    host: ImageHost,
    wake: sophia_wake::Notifier,
    deadline: Instant,
    #[cfg(not(t461_slot))] case: Case,
    #[cfg(t461_slot)] launch: slot::Launch,
    revoke: impl FnOnce(),
) {
    let engine = host.engine;
    let (links, linked) = mpsc::channel();
    let owner = Owner::Application {
        windows: Box::new(ApplicationWindows {
            recipe: "demo".into(),
            images: ImagePath::Unproved,
            links,
            keymap: Arc::from(&b"map"[..]),
            host: Some(host),
        }),
        wake,
        peer: Some(pid),
    };
    let from = Listener {
        endpoint: endpoint.listener,
        _view: endpoint.view,
        grant: endpoint.grant,
        factory: SharedFactory(Arc::new(Mutex::new(endpoint.factory))),
    };
    from.endpoint.listener.set_nonblocking(true).unwrap();
    let stream = loop {
        assert!(Instant::now() < deadline);
        match from.endpoint.listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1))
            }
            Err(e) => panic!("{e}"),
        }
    };
    let Connection::Application(mut live) = owner.adopt(&from, stream).unwrap() else {
        panic!("application")
    };
    let mut link = linked.try_recv().unwrap();
    let images = link.images.take().unwrap();
    let (admission, window, surface) = loop {
        pump(&mut live, deadline);
        if let Ok((client, ImageEvent::Opened(window, surface))) = images.events.try_recv() {
            break (client, window, surface);
        }
    };
    let grant = live.images.as_ref().unwrap().0.trial_grant();
    let pidfd = sophia_linux_peer::child_exit_handle(pid).unwrap();
    let mut trial = Trial {
        live,
        link: images,
        grant,
        window,
        surface,
        admission,
        deadline,
    };
    trial.configure(1);
    let mut queue = WindowImageQueue::new(engine);
    queue.open(surface);
    #[cfg(t461_slot)]
    let case = launch.case;
    let mut lane = Lane::new(
        &mut trial,
        #[cfg(t461_slot)]
        launch,
    );
    lane.receive(&mut trial, 1, 1);
    trial.publish(&mut lane, &mut queue).unwrap();
    let held = queue.use_next(surface, true).unwrap();
    let id = held.image.id();
    queue.shown(id).unwrap();
    // Serial 2 remains the oldest unanswered Configure. Serial 4
    // supersedes 3 despite having exactly the same dimensions.
    trial.configure(2);
    trial.configure(3);
    if case == Case::Superseded {
        lane.receive(&mut trial, 3, 2);
    }
    trial.configure(4);
    loop {
        pump(&mut trial.live, deadline);
        if let Ok((client, ImageEvent::Opened(other, sibling))) = trial.link.events.try_recv() {
            assert_eq!(client, admission);
            assert_ne!(other, window);
            assert_ne!(sibling, surface);
            break;
        }
    }
    assert!(from.grant.is_live());
    trial.check(4).unwrap();
    if case != Case::Superseded {
        lane.receive(&mut trial, 4, 2);
        trial.check(4).unwrap();
    }
    let revoke = || {
        revoke();
        assert!(!from.grant.is_live());
    };
    let expected = match case {
        Case::Current => {
            trial.publish(&mut lane, &mut queue).unwrap();
            let next = queue.use_next(surface, true).unwrap();
            assert_eq!(next.image.bytes(), picture(2));
            let shown = next.image.id();
            assert_eq!(shown.frame, 2);
            queue.shown(shown).unwrap();
            revoke();
            shown
        }
        Case::Superseded => {
            assert_eq!(
                trial.publish(&mut lane, &mut queue),
                Err(Refused::Configure)
            );
            revoke();
            id
        }
        #[cfg(t461_slot)]
        Case::Interrupted => {
            revoke();
            assert_eq!(trial.check(4), Err(Refused::Login(Errno::ESTALE)));
            lane.rx.close();
            lane.driver.cancel();
            assert_eq!(
                trial.publish(&mut lane, &mut queue),
                Err(Refused::Login(Errno::ESTALE))
            );
            id
        }
        Case::Revoked => {
            revoke();
            let (files, connection) = trial.live.windows.files();
            assert_eq!(
                files
                    .files()
                    .transfer_configure(connection, window, grant, 4),
                Some(SIZE)
            );
            assert_eq!(
                trial.publish(&mut lane, &mut queue),
                Err(Refused::Login(Errno::ESTALE))
            );
            id
        }
    };
    #[cfg(t461_slot)]
    lane.driver.child_ready(deadline);
    // The client is still present. Peer exit cannot explain refusal.
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(&pidfd, PollFlags::IN)];
    assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
    lane.rx.close();
    assert!(queue.use_next(surface, true).is_none());
    assert_eq!(queue.current(surface).unwrap().id(), expected);
    assert_eq!(held.image.bytes(), picture(1));
    #[cfg(t461_slot)]
    println!(
        "slot authority case={case:?} peer=live previous=held current={}",
        expected.frame
    );
}
