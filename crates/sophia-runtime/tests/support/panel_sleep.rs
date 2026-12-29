//! Use the real owner subscription after setup. No timer advances the
//! protocol. A safety ceiling only fails the test, never retries a turn.
use super::*;
use rustix::event::{Timespec, poll};
use sophia_9p_client::records::Fid;
use std::time::Duration;

fn offer(c: &mut Pipeline, file: Fid, n: u64, i: usize) {
    let mut meta = first();
    let a = snapshot(i);
    for (offset, value) in [
        (32, n),
        (40, n),
        (56, a.allocation.id),
        (64, a.allocation.generation),
        (72, a.output.id),
    ] {
        meta[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let width = a.pixel.width;
    for (offset, value) in [(96, width), (104, width * 4), (120, width)] {
        meta[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    c.write(file, 0, &meta).unwrap();
    c.poll().unwrap();
}
fn frame(n: u64, i: usize) -> Vec<u8> {
    let mut data = n.to_le_bytes().to_vec();
    let len = site(i).size.width as u64 * 24 * 4;
    data.extend(len.to_le_bytes());
    data.resize(len as usize + 16, 255);
    data
}

impl Bound {
    fn sleep_turn(&mut self, pending: &str) -> Result<Option<Step>, ShellTransportError> {
        let observation = {
            let sub = self.state.readiness_subscription().unwrap();
            let mut fds = self.state.poll_fds();
            let now = Instant::now();
            let limit = self
                .state
                .authentication_wait(now)
                .min(Duration::from_secs(2));
            let span = Timespec::try_from(limit).unwrap();
            let ready = poll(&mut fds, Some(&span)).unwrap();
            assert!(
                ready != 0 && now.elapsed() < limit,
                "sleep expired: {pending}, limit={limit:?}, ready={ready}, fds={fds:?}"
            );
            sub.observe(&fds).unwrap()
        };
        self.state
            .service_owner_observed(&mut self.epochs, Some(observation))?;
        if self.state.peer_closed {
            return Err(ShellTransportError::NotConnected);
        }
        let step = self.visit().unwrap();
        self.state.service_content_resources(&mut self.epochs, 82)?;
        Ok(step)
    }
    fn quiet(&self) -> bool {
        let mut fds = self.state.poll_fds();
        poll(&mut fds, Some(&Timespec::default())).unwrap() == 0
    }
    fn drain_wakes(&mut self) {
        for _ in 0..8 {
            if self.quiet() {
                return;
            }
            self.sleep_turn("drain publications").unwrap();
        }
        panic!("interest stayed ready without any new work");
    }
    fn finish_read(&mut self, pending: &str) {
        for _ in 0..18 {
            if self.sleep_turn(pending).unwrap() == Some(Step::Complete) {
                return;
            }
        }
        panic!("too many turns: {pending}")
    }
}

fn sleeping_owner(queued: bool, omit_wake: bool) {
    let (f, mut c, root) = Fixture::attach(2048);
    let mut b = Bound::new(f);
    b.state.store_grant = GRANT;
    b.state.connection_epoch = GRANT.connection_epoch;
    let (rx, mut tx_socket) = UnixStream::pair().unwrap();
    tx_socket.set_write_timeout(Some(WAIT)).unwrap();
    let cfg = b.config(rx);
    b.start(cfg).unwrap();
    let (_, file) = c.walk(root, &[b"pixel-transfer-v1"]).unwrap();
    assert!(matches!(b.reply(&mut c), Reply::Walk(_)));
    c.lopen(file, 2).unwrap();
    assert!(matches!(b.reply(&mut c), Reply::Lopen { .. }));
    b.drain_wakes();
    // Bytes queued before the owner adds the descriptor. Even this
    // ordering must not require an edge after registration.
    let data = frame(1, 0);
    tx_socket.write_all(&data[..16]).unwrap();
    assert!(b.quiet());
    offer(&mut c, file, 1, 0);
    assert_eq!(b.sleep_turn("first offer").unwrap(), Some(Step::Progress));
    assert_eq!(b.watches(), 1);
    // Queue a second site's metadata while site 0 owns the byte stream.
    if queued {
        offer(&mut c, file, 2, 1);
    }
    assert!(matches!(
        b.sleep_turn("header and second offer").unwrap(),
        Some(Step::Progress | Step::Waiting)
    ));
    let mut tx2 = tx_socket.try_clone().unwrap();
    let writer = std::thread::spawn(move || tx2.write_all(&data[16..]).unwrap());
    b.finish_read("remaining slices of 1");
    writer.join().unwrap();
    assert_eq!(b.watches(), 0);
    if queued {
        // No bytes or new command. Only the owner's completion wake
        // makes the second site's request eligible.
        assert_eq!(b.sleep_turn("2 behind 1").unwrap(), Some(Step::Progress));
        assert_eq!(b.watches(), 1);
        let mut tx2 = tx_socket.try_clone().unwrap();
        let writer = std::thread::spawn(move || tx2.write_all(&frame(2, 1)).unwrap());
        b.finish_read("remaining slices of 2");
        writer.join().unwrap();
        b.drain_wakes();
        return;
    }
    b.drain_wakes();
    let resource = ContentResourceId {
        id: 1,
        generation: 1,
    };
    let store = b.epochs.resources_mut(GRANT).unwrap();
    let held = store
        .lease(GRANT, resource)
        .unwrap()
        .into_cpu()
        .ok()
        .unwrap();
    store
        .retire(
            tx(41),
            &ContentResourceRetire {
                grant: GRANT,
                resource,
            },
        )
        .unwrap();
    offer(&mut c, file, 3, 0);
    assert_eq!(b.sleep_turn("offer 3").unwrap(), Some(Step::Progress));
    let mut tx2 = tx_socket.try_clone().unwrap();
    let writer = std::thread::spawn(move || tx2.write_all(&frame(3, 0)).unwrap());
    b.finish_read("remaining slices of 3");
    writer.join().unwrap();
    b.drain_wakes();
    offer(&mut c, file, 4, 0);
    assert_eq!(
        b.sleep_turn("offer 4 without a spare").unwrap(),
        Some(Step::Waiting)
    );
    b.drain_wakes();
    assert_eq!(b.watches(), 0);
    // A second reader keeps it unavailable after the first leaves.
    let last = held.clone();
    drop(held);
    assert!(b.quiet(), "another reader still holds the picture");
    assert_eq!(b.watches(), 0);
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(3));
        drop(last);
    });
    if omit_wake {
        releaser.join().unwrap();
        // Control only. Consume the edge without visiting the store.
        b.wire().panel.as_ref().unwrap().work.clear().unwrap();
    }
    for _ in 0..6 {
        b.sleep_turn("last external reader of 1, 4 awaits spare")
            .unwrap();
        if b.watches() == 1 {
            break;
        }
    }
    assert_eq!(b.watches(), 1);
    let mut tx2 = tx_socket.try_clone().unwrap();
    let writer = std::thread::spawn(move || tx2.write_all(&frame(4, 0)).unwrap());
    b.finish_read("remaining slices of 4");
    writer.join().unwrap();
    b.drain_wakes();
    let exit = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(3));
        drop(c);
    });
    assert!(matches!(
        b.sleep_turn("9P peer exit"),
        Err(ShellTransportError::NotConnected)
    ));
    exit.join().unwrap();
}

#[test]
fn sleeping_owner_flush_cannot_consume_the_next_outputs_wake() {
    let _resident_slot = resident_test_slot();
    sleeping_owner(true, false);
}

#[test]
fn sleeping_owner_last_reader_frees_a_spare_then_peer_exits() {
    let _resident_slot = resident_test_slot();
    sleeping_owner(
        false,
        std::env::var_os("SOPHIA_T533_TEST_DROP_WAKE").is_some(),
    );
}
