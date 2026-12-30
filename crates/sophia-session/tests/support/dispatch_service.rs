//! Only the diskless guest supplies the owner descriptor and this test
//! adapter. Drive the same application connection as the normal worker.
//! A visit takes at most one chunk and never waits for the producer.
#![cfg(test)]
use super::*;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
#[cfg(t461_pull)]
use slot::Key;
use sophia_runtime::{EndpointGrantLease, WindowImageRef};
use std::os::fd::OwnedFd;
#[cfg(not(t461_pull))]
use t461_slot::{COPYING, Key, STATUS};

pub(in crate::namespace_launch) struct Signals {
    pub(in crate::namespace_launch) revoke: mpsc::Receiver<Option<Key>>,
    pub(in crate::namespace_launch) done: mpsc::Receiver<WindowImageRef>,
}

#[derive(Clone)]
pub(in crate::namespace_launch) struct Setup(Arc<Mutex<Option<Start>>>);

struct Start {
    links: mpsc::Receiver<ApplicationLink>,
    launch: slot::Launch,
    deadline: Instant,
    pidfd: OwnedFd,
    engine: sophia_runtime::EngineInstance,
    revoke: mpsc::Sender<Option<Key>>,
    done: mpsc::Sender<WindowImageRef>,
}

pub(in crate::namespace_launch) fn setup(
    mut host: ImageHost,
    launch: slot::Launch,
    pid: u32,
    deadline: Instant,
) -> (ApplicationWindows, Signals) {
    #[cfg(t461_pull)]
    {
        host.grant = host.grant.with_pull();
    }
    let (links, linked) = mpsc::channel();
    let (revoke, requested) = mpsc::channel();
    let (done, finished) = mpsc::channel();
    host.trial = Some(Setup(Arc::new(Mutex::new(Some(Start {
        links: linked,
        launch,
        deadline,
        pidfd: sophia_linux_peer::child_exit_handle(pid).unwrap(),
        engine: host.engine,
        revoke,
        done,
    })))));
    let windows = ApplicationWindows {
        recipe: "demo".into(),
        images: ImagePath::Unproved,
        links,
        keymap: Arc::from(&b"map"[..]),
        host: Some(host),
    };
    (
        windows,
        Signals {
            revoke: requested,
            done: finished,
        },
    )
}

impl Setup {
    pub(in crate::namespace_launch::dispatch) fn attach(
        &self,
        live: Box<NativeConnection>,
        lease: EndpointGrantLease,
    ) -> Box<Service> {
        let start = self.0.lock().unwrap().take().unwrap();
        let mut primary = start.links.try_recv().unwrap();
        let link = primary.images.take().unwrap();
        Box::new(Service {
            live,
            lease,
            _primary: primary,
            links: start.links,
            link,
            pidfd: start.pidfd,
            deadline: start.deadline,
            revoke: start.revoke,
            done: start.done,
            #[cfg(not(t461_pull))]
            device: io::stdin(),
            queue: WindowImageQueue::new(start.engine),
            case: start.launch.case,
            launch: Some(start.launch),
            phase: Phase::Opening,
            window: None,
            lane: None,
            previous: None,
        })
    }
}

pub(in crate::namespace_launch) fn check_live(pidfd: &OwnedFd) {
    let mut fds = [PollFd::new(pidfd, PollFlags::IN)];
    assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
}

// The second connection requests only Tversion. It has neither a login
// nor a pixel grant. Both observations surround the whole exchange.
pub(in crate::namespace_launch) fn check_sibling(key: Key, directory: &std::path::Path) {
    use sophia_9p_client::pipeline::{Pipeline, PipelineLimits};
    #[cfg(t461_pull)]
    key.check_held();
    #[cfg(not(t461_pull))]
    assert_eq!(key.control(STATUS), COPYING);
    let names = sophia_namespace_client::Namespace::open(directory).unwrap();
    let stream = names.connect("roles/application").unwrap();
    let _wire = Pipeline::over(
        stream,
        PipelineLimits::default(),
        Duration::from_millis(500),
    )
    .unwrap();
    #[cfg(t461_pull)]
    key.check_held();
    #[cfg(not(t461_pull))]
    assert_eq!(key.control(STATUS), COPYING);
    #[cfg(t461_pull)]
    println!(
        "pull sibling epoch={} before=stopped version=9P2000.L after=stopped",
        key.1
    );
    #[cfg(not(t461_pull))]
    println!(
        "slot sibling epoch={} before=copying version=9P2000.L after=copying",
        key.1
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Opening,
    Configure(u64),
    Receiving,
    SecondWindow,
    Marker,
    Revoking,
}

pub(in crate::namespace_launch) struct Service {
    live: Box<NativeConnection>,
    lease: EndpointGrantLease,
    _primary: ApplicationLink,
    links: mpsc::Receiver<ApplicationLink>,
    link: ImageLink,
    pidfd: OwnedFd,
    deadline: Instant,
    revoke: mpsc::Sender<Option<Key>>,
    done: mpsc::Sender<WindowImageRef>,
    #[cfg(not(t461_pull))]
    device: io::Stdin,
    queue: WindowImageQueue,
    case: Case,
    launch: Option<slot::Launch>,
    phase: Phase,
    window: Option<(ClientAdmissionContext, WindowName, SurfaceId)>,
    lane: Option<Lane>,
    previous: Option<WindowImageRef>,
}

fn configure(link: &ImageLink, window: WindowName, serial: u64) -> Phase {
    assert!(link.send(ImageCommand::Configure {
        window,
        size: SIZE,
        scale: 120
    }));
    Phase::Configure(serial)
}

impl Service {
    pub(in crate::namespace_launch) fn poll_fds(&self) -> Vec<PollFd<'_>> {
        if self.phase == Phase::Revoking {
            // No consumer for pending window or image traffic while parked.
            // The listener and other clients keep their ordinary interests.
            return Vec::new();
        }
        let mut fds = self.live.poll_fds();
        match self.phase {
            #[cfg(t461_pull)]
            Phase::Receiving => {
                let lane = self.lane.as_ref().unwrap();
                fds.extend(lane.driver.interest(&lane.rx));
            }
            #[cfg(not(t461_pull))]
            Phase::Receiving => fds.push(PollFd::new(&self.device, slot::interests(self.case))),
            #[cfg(not(t461_pull))]
            Phase::Marker => fds.push(PollFd::new(
                self.lane.as_ref().unwrap().driver.marker(),
                PollFlags::IN,
            )),
            _ => {}
        }
        fds
    }

    pub(in crate::namespace_launch) fn poll(&mut self) -> io::Result<bool> {
        assert!(Instant::now() < self.deadline, "application worker");
        if self.phase == Phase::Revoking {
            // The next ordinary window poll would destroy the login.
            // Leave it intact for the publication attempt at removal.
            return Ok(self.lease.is_live());
        }
        if !self.live.poll()? {
            return Ok(false);
        }
        self.visit();
        Ok(true)
    }

    fn visit(&mut self) {
        assert!(self.lease.is_live());
        if self.phase == Phase::Opening {
            if let Ok((client, ImageEvent::Opened(window, surface))) = self.link.events.try_recv() {
                self.window = Some((client, window, surface));
                self.queue.open(surface);
                self.phase = configure(&self.link, window, 1);
            }
            return;
        }
        let (admission, window, surface) = self.window.unwrap();
        let grant = self.live.images.as_ref().unwrap().0.trial_grant();
        let mut trial = Trial {
            live: &mut self.live,
            grant,
            window,
            surface,
            admission,
        };
        match self.phase {
            Phase::Configure(serial) => {
                let (files, id) = trial.live.windows.files();
                if files.files().transfer_configure(id, window, grant, serial) != Some(SIZE) {
                    return;
                }
                trial.check(serial).unwrap();
                self.phase = match serial {
                    1 => {
                        let mut lane = Lane::new(&mut trial, self.launch.take().unwrap());
                        lane.receive(&mut trial, 1, 1);
                        self.lane = Some(lane);
                        Phase::Receiving
                    }
                    2 => configure(&self.link, window, 3),
                    3 if self.case == Case::Superseded => {
                        self.lane.as_mut().unwrap().receive(&mut trial, 3, 2);
                        Phase::Receiving
                    }
                    3 => configure(&self.link, window, 4),
                    4 => Phase::SecondWindow,
                    _ => unreachable!(),
                };
            }
            Phase::SecondWindow => {
                let Ok((client, ImageEvent::Opened(other, sibling))) = self.link.events.try_recv()
                else {
                    return;
                };
                assert_eq!(client, admission);
                assert_ne!(other, window);
                assert_ne!(sibling, surface);
                trial.check(4).unwrap();
                let lane = self.lane.as_mut().unwrap();
                if self.case == Case::Superseded {
                    assert_eq!(
                        trial.publish(lane, &mut self.queue),
                        Err(Refused::Configure)
                    );
                    #[cfg(t461_pull)]
                    lane.driver.settle(
                        &mut trial,
                        lane.scope,
                        sophia_protocol::ContentReason::Cancelled,
                    );
                    self.phase = Phase::Marker;
                } else {
                    lane.receive(&mut trial, 4, 2);
                    self.phase = Phase::Receiving;
                }
            }
            Phase::Receiving => {
                let lane = self.lane.as_mut().unwrap();
                match lane
                    .driver
                    .advance(&mut trial, &mut lane.rx, lane.scope, lane.serial)
                {
                    slot::Turn::Pending => {}
                    slot::Turn::Expired => {
                        assert_eq!(self.case, Case::Silent);
                        self.phase = Phase::Marker;
                    }
                    slot::Turn::Held(key) => {
                        assert_eq!(self.case, Case::Interrupted);
                        trial.check(4).unwrap();
                        self.phase = Phase::Revoking;
                        self.revoke.send(Some(key)).unwrap();
                    }
                    slot::Turn::Complete if lane.serial == 1 => {
                        trial.publish(lane, &mut self.queue).unwrap();
                        #[cfg(t461_pull)]
                        lane.driver.settle(
                            &mut trial,
                            lane.scope,
                            sophia_protocol::ContentReason::None,
                        );
                        let previous = self.queue.use_next(surface, true).unwrap().image;
                        self.queue.shown(previous.id()).unwrap();
                        self.previous = Some(previous);
                        self.phase = configure(&self.link, window, 2);
                    }
                    slot::Turn::Complete if self.case == Case::Superseded => {
                        trial.check(3).unwrap();
                        self.phase = configure(&self.link, window, 4);
                    }
                    slot::Turn::Complete => {
                        trial.check(4).unwrap();
                        if self.case.replaces() {
                            trial.publish(lane, &mut self.queue).unwrap();
                            #[cfg(t461_pull)]
                            lane.driver.settle(
                                &mut trial,
                                lane.scope,
                                sophia_protocol::ContentReason::None,
                            );
                            let next = self.queue.use_next(surface, true).unwrap().image;
                            assert_eq!(next.bytes(), picture(2));
                            self.queue.shown(next.id()).unwrap();
                            // This tests local storage reuse only. No third
                            // offer was admitted over the application channel.
                            let now = Instant::now();
                            assert_eq!(
                                lane.rx.begin(lane.scope, Lane::offer(3, now), now),
                                Err(sophia_runtime::private_transfer::Failure::Busy)
                            );
                            println!(
                                "slot reuse epoch={} frame=3 held=1 refused=busy",
                                lane.scope.connection
                            );
                        }
                        self.phase = Phase::Marker;
                    }
                }
            }
            Phase::Marker => {
                #[cfg(t461_pull)]
                let done = slot::Driver::drained(&mut trial);
                #[cfg(not(t461_pull))]
                let done = self.lane.as_ref().unwrap().driver.child_ready();
                if done {
                    trial.check(4).unwrap();
                    self.phase = Phase::Revoking;
                    self.revoke.send(None).unwrap();
                }
            }
            Phase::Opening | Phase::Revoking => unreachable!(),
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        // Listener revocation can end dispatch without a further visit.
        // The parent requires an explicit completion in every case.
        if std::thread::panicking() || self.phase != Phase::Revoking {
            return;
        }
        assert!(!self.lease.is_live());
        check_live(&self.pidfd);
        let (admission, window, surface) = self.window.unwrap();
        let grant = self.live.images.as_ref().unwrap().0.trial_grant();
        let mut trial = Trial {
            live: &mut self.live,
            grant,
            window,
            surface,
            admission,
        };
        let lane = self.lane.as_mut().unwrap();
        let (files, id) = trial.live.windows.files();
        assert_eq!(
            files.files().transfer_configure(id, window, grant, 4),
            Some(SIZE)
        );
        assert_eq!(trial.check(4), Err(Refused::Login(Errno::ESTALE)));
        if self.case == Case::Interrupted {
            assert!(self.links.try_recv().unwrap().images.is_none());
            lane.rx.close();
            lane.driver.cancel();
        }
        if matches!(self.case, Case::Revoked | Case::Interrupted) {
            assert_eq!(
                trial.publish(lane, &mut self.queue),
                Err(Refused::Login(Errno::ESTALE))
            );
        }
        lane.rx.close();
        let previous = self.previous.as_ref().unwrap();
        let current = self.queue.current(surface).unwrap().id();
        assert_eq!(current.frame, if self.case.replaces() { 2 } else { 1 });
        if !self.case.replaces() {
            assert_eq!(current, previous.id());
        }
        assert!(self.queue.use_next(surface, true).is_none());
        assert_eq!(previous.bytes(), picture(1));
        println!(
            "slot authority case={:?} peer=live previous=held current={}",
            self.case, current.frame
        );
        self.done.send(self.previous.take().unwrap()).unwrap();
    }
}
