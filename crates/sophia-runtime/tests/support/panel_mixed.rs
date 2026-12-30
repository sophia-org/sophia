//! Replay the twelve attempts from the revision 10 mixed workload.
//! An issued error retires a stream. A stale submission spends no
//! journal space. Only an admitted offer gets a status and release.
use super::*;
use crate::private_transfer::Failure;

const BYTES: usize = pixels::WIDTH as usize * 24 * 4;

fn painted(n: u64) -> Vec<u8> {
    let mut bytes = vec![0; BYTES];
    pixels::paint(n, &mut bytes);
    bytes
}

impl Panels {
    fn stale(&mut self, n: u64, generation: u64, topology: u64) {
        let mut offer = first();
        for (at, word) in [(32, n), (48, generation), (88, topology)] {
            offer[at..at + 8].copy_from_slice(&word.to_le_bytes());
        }
        self.client.write(self.file, 0, &offer).unwrap();
        assert!(matches!(
            self.f.reply(&mut self.client),
            Reply::Error(sophia_9p_client::records::Errno::ESTALE)
        ));
        assert_eq!(self.f.wire.export().journal().size(), self.offset);
        assert!(self.f.wire.export().transfer_interest().is_none());
    }

    fn accept(&mut self, n: u64) {
        self.offer(0, n);
        self.request(n, 0);
        self.show(n);
    }

    fn show(&mut self, n: u64) {
        self.deliver_bytes(n, painted(n), Instant::now());
        let image = self
            .f
            .wire
            .export_mut()
            .transfer_picture(0, self.engine)
            .unwrap();
        pixels::check_pixels(n, 24, image.bytes()).unwrap();
        self.used(0, &image);
    }

    fn fault(&mut self, n: u64, cause: Failure, reason: ContentReason) {
        self.offer(0, n);
        self.request(n, 0);
        match cause {
            Failure::Format => {
                let mut bytes = painted(n);
                bytes[BYTES - 4..].copy_from_slice(&[255, 0, 0, 0]);
                assert_eq!(self.send_bytes(n, bytes, Instant::now()), None);
            }
            Failure::Deadline => {
                assert_eq!(self.f.visit(TOPOLOGY, Instant::now() + WAIT), Ok(None));
            }
            _ => unreachable!(),
        }
        self.terminal(n, 3, reason);
        let fault = self.f.faults.as_ref().unwrap().try_recv().unwrap();
        assert_eq!((fault.number, fault.cause), (n, cause));
        assert!(!self.f.wire.export().disclose_transfer());
        let last = self.f.wire.export_mut().take_transfer_displayed(0).unwrap();
        pixels::check_pixels(n - 1, 24, last.for_output(self.engine).unwrap().bytes()).unwrap();
    }

    fn settled(self, sources: &ImageBudget, records: usize) {
        let journal = self.f.wire.export().journal();
        assert_eq!(journal.size(), self.offset);
        assert_eq!(journal.records(), records);
        assert!(self.f.wire.export().transfer_interest().is_none());
        let bytes = self.f.budget.clone();
        drop(self);
        #[cfg(feature = "experimental-resident-transfer")]
        bytes.check_disposals();
        assert_eq!((sources.used(), bytes.used()), (0, 0));
    }
}

#[test]
fn mixed_offers_settle_once_and_keep_the_last_good_image() {
    let _slot = resident_test_slot();
    let sources = ImageBudget::new(2);
    for base in (0..960).step_by(12) {
        let mut p = Panels::with_sources(sources.clone());
        p.accept(base + 1);
        p.stale(base + 2, base + 1, TOPOLOGY);
        p.accept(base + 3);
        p.fault(base + 4, Failure::Format, ContentReason::Malformed);
        p.settled(&sources, 9);

        let mut p = Panels::with_sources(sources.clone());
        p.accept(base + 5);
        p.accept(base + 6);
        p.stale(base + 7, base + 7, TOPOLOGY - 1);
        p.accept(base + 8);
        p.fault(base + 9, Failure::Deadline, ContentReason::Timeout);
        p.settled(&sources, 12);

        let mut p = Panels::with_sources(sources.clone());
        p.offer(0, base + 10);
        p.request(base + 10, 0);
        p.offer(1, base + 11);
        p.f.wire
            .export_mut()
            .cancel_waiting(1, base + 11, None)
            .unwrap();
        p.terminal(base + 11, 4, ContentReason::Cancelled);
        p.show(base + 10);
        p.accept(base + 12);
        p.settled(&sources, 8);
    }
}
