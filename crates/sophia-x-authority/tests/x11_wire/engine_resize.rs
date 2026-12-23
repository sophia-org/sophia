// A resize the Engine makes, as a window manager's layout does (t369). It
// follows the same bit-gravity, background and exposure rules as the client's
// own ConfigureWindow, but publishes nothing: the first frame at the new size
// answers the resize, and only the client may send it.

const RESIZE_TOP: u32 = 0x830001;
const RESIZE_CHILD: u32 = 0x830002;
const RESIZE_GC: u32 = 0x830010;
const RESIZE_PIXMAP: u32 = 0x830020;
const BACKGROUND: u32 = 0x0080_8080;
const OLD: u32 = 0x00ff_0000;
const MARK: u32 = 0x0000_ff00;
const DRAWN: u32 = 0x0000_00ff;
const PRESENTED: u32 = 0x0065_4321;

struct EngineResize {
    f: InferiorsFixture,
    ns: NamespaceId,
}

impl EngineResize {
    /// A 40 by 30 window filled red with a green pixel at (1, 1).
    fn new(gravity: u32) -> Self {
        let ns = NamespaceId::from_raw(0x5901);
        let mut f = InferiorsFixture::new();
        let order = f.order;
        f.send(ns, 1, create_window_request(order, RESIZE_TOP, 0, 0, 40, 30));
        f.send(ns, 2, cwa_request(order, RESIZE_TOP, 1 << 1, BACKGROUND));
        f.send(ns, 2, cwa_request(order, RESIZE_TOP, 1 << 4, gravity));
        f.send(ns, 8, map_window_request(order, RESIZE_TOP));
        for (index, pixel) in [OLD, MARK, DRAWN, PRESENTED].into_iter().enumerate() {
            f.gc(ns, RESIZE_GC + index as u32, RESIZE_TOP, pixel, false);
        }
        f.fill(ns, RESIZE_TOP, RESIZE_GC, (0, 0, 40, 30));
        f.fill(ns, RESIZE_TOP, RESIZE_GC + 1, (1, 1, 1, 1));
        let mut resize = Self { f, ns };
        assert_eq!(resize.screen(1, 1), MARK);
        resize
    }

    fn resize(&mut self, width: i32, height: i32) {
        self.f
            .runtime
            .configure_window_from_engine(self.ns, Self::id(RESIZE_TOP), Rect { x: 0, y: 0, width, height })
            .unwrap();
        assert!(
            self.f.runtime.take_cpu_buffer_updates().is_empty(),
            "the server sends no frame of its own"
        );
    }

    fn id(raw: u32) -> XResourceId {
        XResourceId::new(u64::from(raw), 1)
    }

    /// The client's next drawing: a small blue rectangle.
    fn draw(&mut self, x: i16, y: i16) {
        self.f.fill(self.ns, RESIZE_TOP, RESIZE_GC + 2, (x, y, 2, 2));
    }

    fn screen(&mut self, x: i32, y: i32) -> u32 {
        self.f.on_screen(RESIZE_TOP, x, y)
    }

    /// What the client reads back and what is presented, which must agree.
    fn pixel(&mut self, x: i16, y: i16) -> u32 {
        let read = self.f.read(self.ns, RESIZE_TOP, x, y);
        assert_eq!(self.screen(i32::from(x), i32::from(y)), read, "readback and screen at ({x}, {y})");
        read
    }

    fn present(&mut self, dma: bool, width: u16, height: u16) -> XDispatchResult {
        let (ns, order) = (self.ns, self.f.order);
        if dma {
            self.f
                .runtime
                .create_dri3_pixmap(
                    ns,
                    Self::id(RESIZE_PIXMAP),
                    2,
                    u32::from(width) * u32::from(height) * 4,
                    width,
                    height,
                    width * 4,
                    24,
                    32,
                )
                .unwrap();
        } else {
            self.f
                .send(ns, 53, create_pixmap_request(order, 24, RESIZE_PIXMAP, RESIZE_TOP, width, height));
            self.f.fill(ns, RESIZE_PIXMAP, RESIZE_GC + 3, (0, 0, width, height));
        }
        self.f.send(
            ns,
            X_PRESENT_MAJOR_OPCODE,
            present_pixmap_request(order, Self::id(RESIZE_TOP), Self::id(RESIZE_PIXMAP), 7),
        )
    }
}

#[test]
fn an_engine_growth_keeps_contents_by_bit_gravity_and_paints_the_rest() {
    // The gravity, where the green pixel goes, and what the old window's
    // far corner and the new corners then hold.
    for (gravity, mark, corners) in [
        (1, Some((1, 1)), [((39, 29), OLD), ((59, 49), BACKGROUND), ((0, 49), BACKGROUND)]),
        (9, Some((21, 21)), [((59, 49), OLD), ((0, 0), BACKGROUND), ((19, 49), BACKGROUND)]),
        (5, Some((11, 11)), [((49, 39), OLD), ((0, 0), BACKGROUND), ((59, 49), BACKGROUND)]),
        (0, None, [((1, 1), BACKGROUND), ((39, 29), BACKGROUND), ((59, 49), BACKGROUND)]),
    ] {
        let mut test = EngineResize::new(gravity);
        test.resize(60, 50);
        test.draw(30, 25);
        if let Some((x, y)) = mark {
            assert_eq!(test.pixel(x, y), MARK, "gravity {gravity}");
        }
        for ((x, y), expected) in corners {
            assert_eq!(test.pixel(x, y), expected, "gravity {gravity} at ({x}, {y})");
        }
        assert_eq!(test.pixel(30, 25), DRAWN, "gravity {gravity}: the client's own draw");
    }
}

#[test]
fn an_engine_shrink_keeps_what_fits_and_regrowth_does_not_bring_back_the_rest() {
    for (gravity, kept) in [(1, (1, 1)), (9, (19, 14))] {
        let mut test = EngineResize::new(gravity);
        test.resize(20, 15);
        test.draw(8, 8);
        let expected = if gravity == 1 { MARK } else { OLD };
        assert_eq!(test.pixel(kept.0, kept.1), expected, "gravity {gravity}");
        assert_eq!(test.pixel(8, 8), DRAWN);
    }
    // Back to the first size before the client draws: the size is the same,
    // the contents are not.
    let mut test = EngineResize::new(1);
    test.resize(20, 15);
    test.resize(40, 30);
    test.draw(8, 8);
    assert_eq!(test.pixel(1, 1), MARK);
    assert_eq!(test.pixel(19, 14), OLD);
    assert_eq!(test.pixel(20, 15), BACKGROUND);
    assert_eq!(test.pixel(39, 29), BACKGROUND);
}

#[test]
fn an_engine_resize_never_covers_a_newer_present_with_older_pixels() {
    // Presented before the resize: the window's drawable is older than the
    // screen, and what survives the resize is the screen.
    let mut test = EngineResize::new(1);
    test.present(false, 40, 30);
    assert_eq!(test.screen(1, 1), PRESENTED);
    test.resize(60, 50);
    test.draw(30, 25);
    assert_eq!(test.screen(1, 1), PRESENTED, "the presented frame survives");
    assert_eq!(test.screen(59, 49), BACKGROUND);
    assert_eq!(test.screen(30, 25), DRAWN);

    // Presented after the resize, which answers it: nothing is added.
    let mut test = EngineResize::new(0);
    test.resize(60, 50);
    test.present(false, 60, 50);
    test.draw(30, 25);
    for (x, y) in [(1, 1), (45, 5), (59, 49)] {
        assert_eq!(test.screen(x, y), PRESENTED, "at ({x}, {y})");
    }
    assert_eq!(test.screen(30, 25), DRAWN);

    // A GPU frame goes out as the client sent it, with no software pixels.
    let mut test = EngineResize::new(0);
    test.resize(60, 50);
    test.f.updates.clear();
    let response = test.present(true, 60, 50).response.unwrap();
    assert_eq!(response.transactions.len(), 1);
    assert!(matches!(
        response.transactions[0].target_buffer(),
        sophia_protocol::BufferSource::DmaBuf { .. }
    ));
    assert!(test.f.updates.is_empty());
}

#[test]
fn a_childs_first_draw_after_an_engine_resize_shows_the_parents_new_area() {
    for (gravity, parent_old) in [(1, (1, 1, MARK)), (9, (21, 21, MARK))] {
        let mut test = EngineResize::new(gravity);
        let (ns, order) = (test.ns, test.f.order);
        test.f
            .send(ns, 1, create_window_request_with_parent(order, RESIZE_CHILD, RESIZE_TOP, 5, 5, 10, 10));
        test.f.send(ns, 8, map_window_request(order, RESIZE_CHILD));
        test.f.fill(ns, RESIZE_CHILD, RESIZE_GC + 3, (0, 0, 10, 10));
        assert_eq!(test.screen(6, 6), PRESENTED);
        test.resize(60, 50);
        test.f.fill(ns, RESIZE_CHILD, RESIZE_GC + 2, (0, 0, 2, 2));
        assert_eq!(test.screen(5, 5), DRAWN);
        assert_eq!(test.screen(14, 14), PRESENTED, "the rest of the child");
        let (x, y, expected) = parent_old;
        assert_eq!(test.screen(x, y), expected, "gravity {gravity}: the parent's old contents");
        assert_eq!(test.screen(if gravity == 1 { 59 } else { 0 }, 49), BACKGROUND);
        // Where moving the old frame would have left a second child.
        if gravity == 9 {
            assert_eq!(test.screen(30, 30), OLD, "no copy of the child");
        }
    }
}

/// A resize the client never drew over ends with the mapping it belonged to,
/// and with the window: a remap, or a new window under the same ID, starts
/// from nothing, so its first draw presents only itself.
#[test]
fn an_undrawn_engine_resize_does_not_outlive_its_mapping_or_its_window() {
    for reuse in [false, true] {
        let mut test = EngineResize::new(9);
        let (ns, order) = (test.ns, test.f.order);
        test.resize(60, 50);
        if reuse {
            test.f.send(ns, 4, resource_request(order, 4, RESIZE_TOP));
            test.f.send(ns, 1, create_window_request(order, RESIZE_TOP, 0, 0, 60, 50));
            test.f.send(ns, 2, cwa_request(order, RESIZE_TOP, 1 << 1, BACKGROUND));
        } else {
            test.f.send(ns, 10, resource_request(order, 10, RESIZE_TOP));
        }
        // Resized again while nobody can see it: nothing is kept either.
        test.resize(70, 50);
        test.f.send(ns, 8, map_window_request(order, RESIZE_TOP));
        let drawn = test
            .f
            .send(ns, 70, poly_fill_rectangle_request(order, RESIZE_TOP, RESIZE_GC + 2, &[(30, 25, 2, 2)]));
        assert_eq!(
            drawn.response.unwrap().transactions[0].damage.rects,
            [Rect { x: 30, y: 25, width: 2, height: 2 }],
            "reuse {reuse}: no area left over from the old resize"
        );
        test.present(false, 70, 50);
        test.draw(5, 5);
        for (x, y) in [(1, 1), (21, 21), (69, 49)] {
            assert_eq!(test.screen(x, y), PRESENTED, "reuse {reuse}: the newer Present at ({x}, {y})");
        }
        assert_eq!(test.screen(5, 5), DRAWN);
    }
}

#[cfg(unix)]
mod engine_resize_socket {
    use super::pointer_queries::Fixture;
    use super::*;
    use std::io::Write;
    use std::time::Duration;

    /// The Expose rectangles and counts a ConfigureSurface to `geometry`
    /// sends. It must publish no transaction.
    fn configured(
        f: &mut Fixture,
        client: &mut super::pointer_queries::Client,
        surface: SurfaceId,
        geometry: Rect,
    ) -> Vec<[u16; 5]> {
        f.controls
            .send(AuthorityClientControlCommand {
                client: f.owners[&surface],
                command: AuthorityControlCommand::ConfigureSurface {
                    transaction: TransactionId::from_raw(700),
                    surface,
                    geometry,
                },
            })
            .unwrap();
        let ack = f.acks.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(ack.acknowledgement.outcome, AuthorityControlOutcome::Delivered);
        // GetInputFocus marks the end of what the control wrote.
        let mut barrier = vec![43, 0];
        push_u16(&mut barrier, client.order, 1);
        client.stream.write_all(&barrier).unwrap();
        let mut exposed = Vec::new();
        let mut configures = 0;
        loop {
            let record = read_x_record(&mut client.stream);
            match record[0] {
                1 => break,
                22 => {
                    assert!(exposed.is_empty(), "ConfigureNotify precedes the exposures");
                    configures += 1;
                }
                12 => exposed.push([8, 10, 12, 14, 16].map(|at| read_u16(client.order, &record[at..at + 2]))),
                other => panic!("unexpected record {other}: {record:?}"),
            }
        }
        assert_eq!(configures, 1);
        assert!(
            f.transactions.try_iter().all(|batch| batch.transactions.is_empty()),
            "only the client answers a resize"
        );
        exposed
    }

    #[test]
    fn an_engine_resize_exposes_what_the_old_contents_do_not_cover() {
        for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            for gravity in [1, 0] {
                let mut f = Fixture::new(false);
                let mut client = f.connect(order);
                let top = client.window(X_SETUP_DEFAULT_ROOT, (10, 10, 320, 240));
                let surface = f.surface(&mut client, top);
                client
                    .stream
                    .write_all(&cwa_request(order, top, 1 << 4, gravity))
                    .unwrap();
                client
                    .stream
                    .write_all(&change_window_event_mask_request(order, top, (1 << 15) | (1 << 17)))
                    .unwrap();
                client.barrier();
                while f.transactions.try_recv().is_ok() {}
                let at = |x, y, width, height| Rect { x, y, width, height };
                let grown = configured(&mut f, &mut client, surface, at(10, 10, 400, 300));
                let shrunk = configured(&mut f, &mut client, surface, at(10, 10, 200, 100));
                let moved = configured(&mut f, &mut client, surface, at(30, 40, 200, 100));
                if gravity == 1 {
                    assert_eq!(grown, [[320, 0, 80, 240, 1], [0, 240, 400, 60, 0]], "{order:?}");
                    assert!(shrunk.is_empty(), "everything left was already there: {shrunk:?}");
                } else {
                    assert_eq!(grown, [[0, 0, 400, 300, 0]], "{order:?}");
                    assert_eq!(shrunk, [[0, 0, 200, 100, 0]], "{order:?}");
                }
                assert!(moved.is_empty(), "a move exposes nothing: {moved:?}");
            }
        }
    }
}
