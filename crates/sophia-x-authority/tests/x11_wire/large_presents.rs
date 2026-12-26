// Presents too large to copy while everybody waits, over the loop a session
// runs (t437).

#[cfg(unix)]
mod large_presents {
    use super::client_lifetime::connected;
    use super::service_enders::{beside_a_bystander, memory_file, send_with};
    use super::*;
    use rustix::fs::MemfdFlags;
    use std::io::{Read, Write};
    use std::os::unix::fs::FileExt;
    use std::os::unix::net::UnixStream;
    use std::path::Path;

    const ORDER: XByteOrder = XByteOrder::LittleEndian;
    pub(super) const UHD: (u16, u16) = (3840, 2160);

    /// A client that shows frames from shared memory and reads what became of
    /// each.
    pub(super) struct Shower {
        client: UnixStream,
        base: u32,
        size: (u16, u16),
    }

    impl Shower {
        pub(super) fn new(path: &Path, size: (u16, u16)) -> Self {
            let (mut client, base) = connected(path, ORDER);
            let bytes = usize::from(size.0) * usize::from(size.1) * 4;
            let file = std::fs::File::from(memory_file(MemfdFlags::empty(), bytes as u64));
            file.write_all_at(&vec![0x5a; bytes], 0).unwrap();
            let [window, segment, pixmap, events] = [1, 2, 3, 4].map(|n| base + n);
            client.write_all(&create_window_request(ORDER, window, 0, 0, size.0, size.1)).unwrap();
            send_with(&client, &mit_shm_attach_fd_request(ORDER, segment, false), &file.into());
            let mut create = mit_shm_create_pixmap_request(ORDER, pixmap, window, segment, 0);
            create[12..14].copy_from_slice(&size.0.to_le_bytes());
            create[14..16].copy_from_slice(&size.1.to_le_bytes());
            client.write_all(&create).unwrap();
            // Complete only.
            client.write_all(&present_select_input_request(ORDER, events, window, 2)).unwrap();
            Self { client, base, size }
        }

        /// Presents `areas`, or everything.
        pub(super) fn present(&mut self, serial: u32, areas: &[Rect]) {
            let [window, pixmap] = [1, 3].map(|n| XResourceId::new((self.base + n).into(), 1));
            let region = self.base + 100 + serial;
            let mut present = present_pixmap_request(ORDER, window, pixmap, serial);
            if !areas.is_empty() {
                self.client.write_all(&xfixes_create_region_request(ORDER, region, areas)).unwrap();
                present[20..24].copy_from_slice(&region.to_le_bytes());
            }
            self.client.write_all(&present).unwrap();
        }

        pub(super) fn whole(&self) -> Rect {
            Rect { x: 0, y: 0, width: self.size.0.into(), height: self.size.1.into() }
        }

        /// The next frame that completed: its serial, and whether it was shown.
        pub(super) fn completed(&mut self) -> (u32, bool) {
            let mut event = [0u8; 40];
            self.client.read_exact(&mut event).unwrap();
            assert_eq!((event[0], event[1], event[8]), (35, X_PRESENT_MAJOR_OPCODE, 1), "{event:?}");
            let serial = u32::from_le_bytes(event[20..24].try_into().unwrap());
            (serial, event[11] == AuthorityPresentCompletionMode::Copy as u8)
        }
    }

    /// Only drawing in the window during its own Present may cost a frame.
    #[test]
    fn a_client_showing_4k_frames_one_after_another_loses_none() {
        let (_, counted, outcome) = beside_a_bystander("4k-frames", |path| {
            let mut shower = Shower::new(path, UHD);
            for serial in 1..=20 {
                shower.present(serial, &[]);
                assert_eq!(shower.completed(), (serial, true));
            }
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(counted.wire_executions, 20);
        assert_eq!((counted.copies_out_of_date, counted.copies_given_up), (0, 0));
    }

    /// Large and small by turns, and none waited for.
    #[test]
    fn presents_to_one_window_complete_in_the_order_sent() {
        let (_, _, outcome) = beside_a_bystander("4k-order", |path| {
            let mut shower = Shower::new(path, UHD);
            let corner = Rect { x: 0, y: 0, width: 8, height: 8 };
            for serial in 1..=20 {
                let areas = if serial % 2 == 0 { vec![corner] } else { vec![shower.whole()] };
                shower.present(serial, &areas);
            }
            for serial in 1..=20 {
                assert_eq!(shower.completed().0, serial);
            }
        });
        assert_eq!(outcome, Ok(()));
    }

    /// One worker serves everybody, so whoever floods it has to take turns.
    #[test]
    fn a_client_that_floods_the_worker_does_not_keep_it() {
        const LARGE: (u16, u16) = (1920, 1200);
        let (_, counted, outcome) = beside_a_bystander("4k-flood", |path| {
            let mut flood: Vec<_> = (0..4).map(|_| Shower::new(path, LARGE)).collect();
            for flooder in &mut flood {
                for serial in 1..=30 {
                    flooder.present(serial, &[]);
                }
            }
            let mut shower = Shower::new(path, LARGE);
            for serial in 1..=5 {
                shower.present(serial, &[]);
                assert_eq!(shower.completed(), (serial, true));
            }
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(counted.copies_given_up, 0);
    }

    /// Its frames end, unseen, and it goes on once it is mapped.
    #[test]
    fn a_client_whose_window_is_hidden_still_hears_of_its_frames() {
        let (frames, _, outcome) = beside_a_bystander("hidden", |path| {
            let mut shower = Shower::new(path, (1920, 1200));
            let (window, top) = (shower.base + 1, shower.base + 9);
            shower.client.write_all(&create_window_request(ORDER, top, 0, 0, 1920, 1200)).unwrap();
            let mut reparent = vec![7, 0, 4, 0];
            for word in [window, top, 0] {
                reparent.extend_from_slice(&u32::to_le_bytes(word));
            }
            shower.client.write_all(&reparent).unwrap();
            let mut frames = Vec::new();
            for serial in 1..=4 {
                if serial == 3 {
                    shower.client.write_all(&[8, 0, 2, 0]).unwrap();
                    shower.client.write_all(&window.to_le_bytes()).unwrap();
                }
                shower.present(serial, &[]);
                frames.push(shower.completed());
            }
            frames
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(frames, [(1, false), (2, false), (3, true), (4, true)]);
    }
}
