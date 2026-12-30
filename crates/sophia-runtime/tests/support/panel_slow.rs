//! One output may retain both its destinations indefinitely. Only a
//! request that actually went into the journal can occupy the stream.
use super::*;
use sophia_9p::ReadOutcome;
use sophia_9p_client::records::Fid;
use sophia_protocol::{
    ContentReason, ShellContentRecord, shell_files::decode_shell_file_resource_status,
};
use std::io::Write;

struct Panels {
    f: Fixture,
    client: Pipeline,
    file: Fid,
    tx: UnixStream,
    engine: EngineInstance,
    offset: u64,
}
impl Panels {
    fn new() -> Self {
        Self::with_sources(ImageBudget::new(2))
    }
    fn with_sources(sources: ImageBudget) -> Self {
        let (mut f, mut client, root) = Fixture::attach(560);
        let (file, tx) = f.open_for(&mut client, root, sources);
        Self {
            f,
            client,
            file,
            tx,
            engine: EngineInstance::next().unwrap(),
            offset: 0,
        }
    }
    fn offer(&mut self, index: usize, n: u64) {
        self.submit(index, n, false);
    }
    fn submit(&mut self, index: usize, n: u64, one_pixel: bool) {
        self.submit_version(index, n, n, one_pixel);
    }
    fn submit_version(&mut self, index: usize, n: u64, generation: u64, one_pixel: bool) {
        let s = self.f.sites[index];
        let mut b = first();
        for (offset, v) in [
            (32, n),
            (40, 9 + index as u64),
            (48, generation),
            (56, s.allocation[0]),
            (72, s.output[0]),
        ] {
            b[offset..offset + 8].copy_from_slice(&v.to_le_bytes());
        }
        for (offset, v) in [
            (96, s.size.width),
            (100, s.size.height),
            (104, s.size.width * 4),
            (120, s.size.width),
            (124, s.size.height),
        ] {
            b[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
        }
        if one_pixel {
            b[120..124].copy_from_slice(&1u32.to_le_bytes());
            b[124..128].copy_from_slice(&1u32.to_le_bytes());
        }
        self.client.write(self.file, 0, &b).unwrap();
        let reply = self.f.reply(&mut self.client);
        assert!(
            matches!(reply, Reply::Write(128)),
            "offer {n} got {reply:?}"
        );
    }
    fn read(&mut self, n: u32) -> Vec<u8> {
        let ReadOutcome::Ready(bytes) =
            self.f.wire.export().journal().read(self.offset, n).unwrap()
        else {
            panic!("missing journal record at {}", self.offset)
        };
        assert_eq!(bytes.len(), n as usize);
        self.offset += u64::from(n);
        bytes
    }
    fn request(&mut self, n: u64, index: usize) {
        let b = self.read(96);
        assert_eq!(&b[..4], b"ST1Q");
        assert_eq!(b[40..48], n.to_le_bytes());
        assert_eq!(b[48..56], (9 + index as u64).to_le_bytes());
        let size = self.f.sites[index].size;
        assert_eq!(
            b[80..88],
            ((size.width * size.height * 4) as u64).to_le_bytes()
        );
    }
    fn terminal(&mut self, n: u64, status: u16, reason: ContentReason) {
        let status_bytes = self.read(88);
        let r = decode_shell_file_resource_status(&status_bytes).unwrap();
        let header = sophia_protocol::shell_files::decode_shell_file_record_at_revision(
            &status_bytes,
            sophia_protocol::shell_files::ShellFileClass::Event,
            8,
        )
        .unwrap()
        .header;
        assert_eq!(r.transaction.raw(), n);
        let ShellContentRecord::ResourceStatus(s) = r.record else {
            panic!()
        };
        assert_eq!(s.grant, GRANT);
        assert_eq!((s.status, s.reason), (status, reason as u16));
        let site = self.f.sites[(s.resource.id - 9) as usize];
        let bytes = (site.size.width * site.size.height * 4) as u64;
        assert_eq!(s.admitted_bytes, if status == 2 { bytes } else { 0 });
        let b = self.read(96);
        assert_eq!(&b[..4], b"ST1R");
        assert_eq!(b[32..40], (header.sequence + 1).to_le_bytes());
        assert_eq!(b[48..56], s.resource.id.to_le_bytes());
        assert_eq!(b[56..64], s.resource.generation.to_le_bytes());
        assert_eq!(b[40..48], n.to_le_bytes());
        assert_eq!(b[88..96], (reason as u64).to_le_bytes());
    }
    fn deliver(&mut self, n: u64, index: usize, clock: Instant) -> usize {
        let size = self.f.sites[index].size;
        let len = (size.width * size.height * 4) as usize;
        self.deliver_bytes(n, vec![n as u8; len], clock);
        len
    }
    fn deliver_bytes(&mut self, n: u64, bytes: Vec<u8>, clock: Instant) {
        assert_eq!(self.send_bytes(n, bytes, clock), Some(Step::Complete));
        self.terminal(n, 2, ContentReason::None);
    }
    fn send_bytes(&mut self, n: u64, bytes: Vec<u8>, clock: Instant) -> Option<Step> {
        let mut stream = self.tx.try_clone().unwrap();
        let len = bytes.len();
        let writer = std::thread::spawn(move || {
            stream.set_write_timeout(Some(WAIT)).unwrap();
            stream.write_all(&n.to_le_bytes()).unwrap();
            stream.write_all(&(len as u64).to_le_bytes()).unwrap();
            stream.write_all(&bytes).unwrap();
        });
        let end = Instant::now() + WAIT;
        let result = loop {
            assert!(Instant::now() < end);
            match self.f.visit(TOPOLOGY, clock).unwrap() {
                end @ (Some(Step::Complete) | None) => break end,
                Some(Step::Progress | Step::Waiting) => std::thread::yield_now(),
                other => panic!("unexpected transfer state {other:?}"),
            }
        };
        writer.join().unwrap();
        result
    }
    fn finish(&mut self, n: u64, index: usize, clock: Instant) -> crate::WindowImageRef {
        let len = self.deliver(n, index, clock);
        let p = self
            .f
            .wire
            .export_mut()
            .transfer_picture(index, self.engine)
            .unwrap();
        assert_eq!(p.bytes().len(), len);
        assert!(p.bytes().iter().all(|&v| v == n as u8));
        p
    }
    fn used(&mut self, index: usize, p: &crate::WindowImageRef) {
        self.f.wire.export_mut().transfer_used(index, p).unwrap();
    }
    fn hold_first(&mut self) -> crate::WindowImageRef {
        self.offer(0, 1);
        self.request(1, 0);
        let p = self.finish(1, 0, Instant::now());
        self.used(0, &p);
        drop(p);
        self.offer(0, 2);
        self.request(2, 0);
        let next = self.finish(2, 0, Instant::now());
        self.offer(0, 3);
        assert_eq!(self.f.wire.export().journal().size(), self.offset);
        next
    }
}

#[test]
fn the_other_panel_draws_while_the_display_still_uses_the_first_image() {
    let _resident_slot = resident_test_slot();
    let mut p = Panels::new();
    let next = p.hold_first();
    let before = p.f.budget.used();
    for n in 4..=7 {
        p.offer(1, n);
        p.request(n, 1);
        let other = p.finish(n, 1, Instant::now());
        p.used(1, &other);
        assert_eq!(p.f.wire.export().journal().size(), p.offset);
        assert_eq!(p.f.budget.used(), before);
    }
    let late = Instant::now() + Duration::from_secs(60);
    assert_eq!(p.f.visit(TOPOLOGY, late), Ok(Some(Step::Waiting)));
    p.used(0, &next);
    drop(next);
    assert_eq!(p.f.visit(TOPOLOGY, late), Ok(Some(Step::Progress)));
    p.request(3, 0);
    let image = p.finish(3, 0, late + Duration::from_millis(1900));
    assert_eq!(image.layout().frame, 3);
    assert_eq!(p.f.budget.used(), before);
}

#[test]
fn giving_up_one_unsent_offer_leaves_the_other_request_in_step() {
    let _resident_slot = resident_test_slot();
    let mut p = Panels::new();
    let next = p.hold_first();
    p.offer(1, 4);
    p.request(4, 1);
    let files = p.f.wire.export_mut();
    assert_eq!(files.cancel_waiting(1, 4, None), Err(Errno::ESTALE));
    files.cancel_waiting(0, 3, None).unwrap();
    p.terminal(3, 4, ContentReason::Cancelled);
    assert_eq!(
        p.f.faults.as_ref().unwrap().try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );
    p.used(0, &next);
    p.submit(0, 5, true);
    assert_eq!(
        p.f.wire.export_mut().cancel_waiting(0, 3, None),
        Err(Errno::ESTALE)
    );
    assert_eq!(p.f.wire.export().journal().size(), p.offset);
    let other = p.finish(4, 1, Instant::now());
    p.used(1, &other);
    assert_eq!(
        p.f.visit(TOPOLOGY, Instant::now()),
        Ok(Some(Step::Progress))
    );
    p.request(5, 0);
    let image = p.finish(5, 0, Instant::now());
    // Since tracks the preceding acceptance, even when repaint is full.
    assert_eq!(image.damage().since, Some(2));
    assert_eq!(
        image.damage().rect,
        sophia_protocol::Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 24
        }
    );
    assert_eq!(p.f.wire.export().journal().size(), p.offset);
}

#[test]
fn a_broken_issued_transfer_settles_the_waiting_output_once() {
    let _resident_slot = resident_test_slot();
    let mut p = Panels::new();
    let _next = p.hold_first();
    p.offer(1, 4);
    p.request(4, 1);
    p.tx.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(p.f.visit(TOPOLOGY, Instant::now()), Ok(None));
    p.terminal(4, 3, ContentReason::Incomplete);
    p.terminal(3, 4, ContentReason::Cancelled);
    assert_eq!(p.f.wire.export().journal().size(), p.offset);
    assert!(!p.f.wire.export().disclose_transfer());
    let retained = p.f.wire.export_mut().take_transfer_displayed(0).unwrap();
    assert_eq!(retained.for_output(p.engine).unwrap().layout().frame, 1);
}

/// The ordinary outbox still owns an older release. Its tx can even
/// coincide with the new offer's private sequence number.
#[test]
fn picture_three_settles_while_release_of_one_waits_for_the_outbox() {
    let _resident_slot = resident_test_slot();
    use sophia_protocol::{ContentResourceId, ContentResourceRetire, TransactionId};
    let (mut f, mut client, root) = Fixture::attach(2048);
    let (rx, tx) = UnixStream::pair().unwrap();
    f.store = Some(crate::ContentResourceStore::new(ContentLimits::prototype(GRANT)).unwrap());
    f.grant(rx).unwrap();
    let (_, file) = client.walk(root, &[b"pixel-transfer-v1"]).unwrap();
    assert!(matches!(f.reply(&mut client),Reply::Walk(ref q) if q.len()==1));
    client.lopen(file, 2).unwrap();
    assert!(matches!(f.reply(&mut client), Reply::Lopen { .. }));
    let mut p = Panels {
        f,
        client,
        file,
        tx,
        engine: EngineInstance::next().unwrap(),
        offset: 0,
    };
    let first = ContentResourceId {
        id: 9,
        generation: 1,
    };
    let mut old = None;
    for (i, lane) in [0, 1, 0].into_iter().enumerate() {
        let n = i as u64 + 1;
        p.submit_version(lane, n, n.div_ceil(2), false);
        assert_eq!(
            p.f.visit(TOPOLOGY, Instant::now()).unwrap(),
            Some(Step::Progress)
        );
        p.request(n, lane);
        if n == 3 {
            drop(old.take());
            let store = p.f.store.as_mut().unwrap();
            store.collect();
            let event = store.pending_event().expect("release before status");
            assert_eq!(event.transaction.raw(), 3);
            assert!(
                matches!(&event.record,ShellContentRecord::ResourceReleased(r) if r.resource==first)
            );
        }
        p.deliver(n, lane, Instant::now());
        if n == 1 {
            let store = p.f.store.as_mut().unwrap();
            old = Some(store.lease(GRANT, first).unwrap());
            store
                .retire(
                    TransactionId::from_raw(3),
                    &ContentResourceRetire {
                        grant: GRANT,
                        resource: first,
                    },
                )
                .unwrap();
            assert!(store.pending_event().is_none());
        }
    }
    assert!(p.f.wire.export().disclose_transfer());
    let store = p.f.store.as_mut().unwrap();
    assert!(
        matches!(store.take_event().unwrap().record,ShellContentRecord::ResourceReleased(r) if r.resource==first)
    );
    assert!(store.take_event().is_none());
    store.confirm_isb_release(first).unwrap();
}

fn refused_sources(sources: &ImageBudget, bytes: &ImageBudget) {
    let (mut f, _client, _) = Fixture::attach(560);
    let (rx, _tx) = UnixStream::pair().unwrap();
    let before = sources.used();
    let budget = PanelBudget {
        bytes: bytes.clone(),
        sources: sources.clone(),
    };
    assert_eq!(f.grant_with(rx, budget), Err(Errno::ENOSPC));
    assert_eq!(sources.used(), before);
    assert_eq!(bytes.used(), 0);
    assert!(!f.wire.export().disclose_transfer());
    #[cfg(feature = "experimental-resident-transfer")]
    assert!(!bytes.disposal_started());
}

#[test]
fn source_count_is_independent_of_bytes_and_rolls_back_the_whole_offer() {
    let _slot = resident_test_slot();
    let all = ImageBudget::new(3);
    let a = all.within(2);
    let b = all.within(2);
    let bytes = ImageBudget::new(2 << 20);
    refused_sources(&a, &ImageBudget::new(1));
    assert_eq!(all.used(), 0);

    let held = a.reserve(1).unwrap();
    refused_sources(&a, &bytes);
    assert_eq!(all.used(), 1);
    let mut sibling = Panels::with_sources(b.clone());
    assert_eq!((a.used(), b.used(), all.used()), (1, 2, 3));
    drop(held);
    // Two available in the component, just one in the parent.
    refused_sources(&a, &bytes);
    assert_eq!(all.used(), 2);
    sibling.offer(0, 1);
    sibling.request(1, 0);
    let image = sibling.finish(1, 0, Instant::now());
    sibling.used(0, &image);
    drop(image);
    #[cfg(feature = "experimental-resident-transfer")]
    let byte_account = sibling.f.budget.clone();
    drop(sibling);
    #[cfg(feature = "experimental-resident-transfer")]
    byte_account.check_disposals();
    assert_eq!(all.used(), 0);
}

#[test]
fn a_reader_keeps_one_target_across_close_and_reuse_until_final_release() {
    let _slot = resident_test_slot();
    let all = ImageBudget::new(4);
    let account = all.within(2);
    let mut first = Panels::with_sources(account.clone());
    let bytes = first.f.budget.clone();
    for n in 1..=3 {
        first.offer(0, n);
        first.request(n, 0);
        let image = first.finish(n, 0, Instant::now());
        first.used(0, &image);
        assert_eq!(account.used(), 2);
    }
    first.offer(0, 4);
    first.request(4, 0);
    let held = first.finish(4, 0, Instant::now());
    first.used(0, &held);
    let other = held.clone();
    drop(first);
    #[cfg(feature = "experimental-resident-transfer")]
    bytes.check_disposals();
    assert_eq!((account.used(), all.used()), (1, 1));
    assert!(bytes.used() > 0);
    drop(held);
    refused_sources(&account, &ImageBudget::new(2 << 20));
    assert!(other.bytes().iter().all(|&b| b == 4));
    drop(other);
    #[cfg(feature = "experimental-resident-transfer")]
    bytes.check_disposals();
    assert_eq!((account.used(), all.used(), bytes.used()), (0, 0, 0));
    let restarted = Panels::with_sources(account.clone());
    assert_eq!(account.used(), 2);
    drop(restarted);
    assert_eq!(all.used(), 0);
}

#[path = "ring_workload/pixels.rs"]
mod pixels;

// The same drawing and independent byte check as revision 10. This
// fixture supplies the owner and observes the private channel's journal.
fn exact_frames(height: u32) {
    let _slot = resident_test_slot();
    let sources = ImageBudget::new(1);
    use sophia_protocol::shell_files::{ShellFileAck, encode_shell_file_ack};
    let (mut f, mut client, root) = Fixture::attach(560);
    f.sites.truncate(1);
    f.sites[0].size.height = height as i32;
    f.budget = ImageBudget::new(10 << 20);
    let (file, tx) = f.open_for(&mut client, root, sources.clone());
    let (_, ack) = client.walk(root, &[b"ack"]).unwrap();
    assert!(matches!(f.reply(&mut client), Reply::Walk(ref q) if q.len()==1));
    client.lopen(ack, 1).unwrap();
    assert!(matches!(f.reply(&mut client), Reply::Lopen { .. }));
    let mut p = Panels {
        f,
        client,
        file,
        tx,
        engine: EngineInstance::next().unwrap(),
        offset: 0,
    };
    let bytes = p.f.budget.clone();
    let funded = bytes.used();
    assert!(funded > 0);
    for frame in 1..=120 {
        let mut data = vec![0; (pixels::WIDTH * height * 4) as usize];
        pixels::paint(frame, &mut data);
        p.offer(0, frame);
        p.request(frame, 0);
        p.deliver_bytes(frame, data, Instant::now());
        let image = p.f.wire.export_mut().transfer_picture(0, p.engine).unwrap();
        assert_eq!(image.layout().frame, frame);
        pixels::check_pixels(frame, height, image.bytes()).unwrap();
        p.used(0, &image);
        assert_eq!(p.f.wire.export().journal().size(), p.offset);
        // One request, one status and one release per accepted frame.
        let record = encode_shell_file_ack(ShellFileAck {
            connection_epoch: GRANT.connection_epoch,
            sequence: 3 * frame,
        })
        .unwrap();
        p.client.write(ack, 0, &record).unwrap();
        assert!(
            matches!(p.f.reply(&mut p.client), Reply::Write(16)),
            "ack {frame}"
        );
        assert_eq!(p.f.wire.export().journal().records(), 0);
        assert_eq!((sources.used(), bytes.used()), (1, funded));
    }
    assert_eq!(p.f.visit(TOPOLOGY, Instant::now()), Ok(None));
    assert!(p.f.wire.export().transfer_interest().is_none());
    drop(p);
    #[cfg(feature = "experimental-resident-transfer")]
    bytes.check_disposals();
    assert_eq!((sources.used(), bytes.used()), (0, 0));
}

#[test]
fn private_panel_matches_revision_ten_pixels() {
    exact_frames(24);
}

#[cfg(all(feature = "experimental-resident-transfer", target_os = "linux"))]
#[test]
#[ignore = "isolated resident registration for two 1920 by 512 destinations"]
fn resident_large_panel_matches_revision_ten_pixels() {
    exact_frames(512);
}

#[cfg(not(feature = "experimental-resident-transfer"))]
#[test]
fn supplied_large_panel_matches_revision_ten_pixels() {
    exact_frames(512);
}

#[path = "panel_mixed.rs"]
mod mixed;

#[cfg(all(
    feature = "experimental-resident-transfer",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "panel_pull_mixed.rs"]
mod pull_mixed;
