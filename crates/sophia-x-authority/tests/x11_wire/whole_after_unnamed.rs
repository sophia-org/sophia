// Session keeps a window's buffer only while committed content names it. Once
// a transaction leaves a buffer out, the next one that names it must carry it
// whole, whatever that transaction showed instead (t018).

struct UnnamedFixture {
    runtime: XAuthorityRuntime,
    atoms: XAtomTable,
    properties: XPropertyTable,
    namespace: NamespaceId,
    window: u32,
    canonical: u64,
    variant: u64,
}

impl UnnamedFixture {
    /// A window Session holds in two buffers: canonical and 0.75. The last
    /// ticket used is 5.
    fn new(window: u32) -> Self {
        let (mut runtime, mut atoms, mut properties) = (
            XAuthorityRuntime::new(),
            XAtomTable::new(),
            XPropertyTable::new(),
        );
        let namespace = NamespaceId::from_raw(u64::from(window));
        let variant = line_then_variant(
            namespace,
            window,
            4,
            &mut runtime,
            &mut atoms,
            &mut properties,
        );
        let mut fixture = Self {
            runtime,
            atoms,
            properties,
            namespace,
            window,
            canonical: 0,
            variant,
        };
        let updates = fixture.draw(5);
        fixture.canonical = updates
            .iter()
            .map(AuthorityCpuBufferUpdate::handle)
            .find(|handle| *handle != variant)
            .unwrap();
        assert!(!whole(&updates, fixture.canonical), "both are held already");
        assert!(!whole(&updates, variant), "both are held already");
        fixture
    }

    fn draw(&mut self, ticket: u16) -> Vec<AuthorityCpuBufferUpdate> {
        draw_line(
            self.namespace,
            self.window,
            ticket,
            20,
            &mut self.runtime,
            &mut self.atoms,
            &mut self.properties,
        )
    }

    fn present_dma_buf(&mut self, ticket: u64) {
        let pixmap = XResourceId::new(u64::from(self.window + 2), 1);
        self.runtime
            .create_dri3_pixmap(self.namespace, pixmap, 1, 80 * 40 * 4, 80, 40, 320, 24, 32)
            .unwrap();
        let response = self.runtime.present_standard_pixmap(
            TransactionId::from_raw(ticket),
            self.namespace,
            XResourceId::new(u64::from(self.window), 1),
            pixmap,
            0,
            0,
            None,
            None,
        );
        assert!(matches!(
            response.transactions[0].target_buffer(),
            BufferSource::DmaBuf { .. }
        ));
    }

    /// SOPHIA-PRESENT, opcode 130. `generation` is the window's current one.
    fn present_private(&mut self, ticket: u64, generation: u64) {
        let response = self.runtime.apply(XAuthorityRequestPacket {
            transaction: TransactionId::from_raw(ticket),
            namespace: self.namespace,
            kind: XAuthorityRequestKind::PresentPixmap {
                window: XResourceId::new(u64::from(self.window), 1),
                pixmap: 0x900,
                damage: Region::single(Rect {
                    x: 0,
                    y: 0,
                    width: 80,
                    height: 40,
                }),
                previous_committed_generation: generation,
                timeout_msec: 250,
            },
        });
        assert_eq!(
            response.transactions[0].target_buffer(),
            BufferSource::XPixmap { pixmap: 0x900 }
        );
    }
}

/// One update for the buffer, and it is the whole buffer.
fn only_whole(updates: &[AuthorityCpuBufferUpdate], handle: u64) -> bool {
    whole(updates, handle)
        && updates
            .iter()
            .filter(|update| update.handle() == handle)
            .count()
            == 1
}

fn only_patched(updates: &[AuthorityCpuBufferUpdate], handle: u64) -> bool {
    !whole(updates, handle) && updates.iter().any(|update| update.handle() == handle)
}

#[test]
fn a_draw_after_a_dma_buf_present_carries_the_window_whole_once() {
    let mut fixture = UnnamedFixture::new(0x241001);
    fixture.present_dma_buf(6);
    let next = fixture.draw(7);
    assert!(only_whole(&next, fixture.canonical), "{next:?}");
    let later = fixture.draw(8);
    assert!(only_patched(&later, fixture.canonical), "{later:?}");
}

#[test]
fn a_draw_after_a_private_present_carries_every_named_buffer_whole_once() {
    let mut fixture = UnnamedFixture::new(0x242001);
    fixture.present_private(6, 4);
    let next = fixture.draw(7);
    assert!(only_whole(&next, fixture.canonical), "{next:?}");
    assert!(only_whole(&next, fixture.variant), "{next:?}");
    let later = fixture.draw(8);
    assert!(only_patched(&later, fixture.canonical), "{later:?}");
    assert!(only_patched(&later, fixture.variant), "{later:?}");
}

#[test]
fn a_requirement_after_a_private_present_carries_every_named_buffer_whole() {
    let mut fixture = UnnamedFixture::new(0x243001);
    fixture.present_private(6, 4);
    let response = expect_satisfied_raster(
        fixture
            .runtime
            .apply_surface_raster_requirements(
                TransactionId::from_raw(7),
                &density_requirement(SurfaceId::new(fixture.window, 1), 5, &[750]),
            )
            .unwrap(),
        "the 0.75 class is still replayable",
    );
    let updates = response.cpu_buffer_updates;
    assert!(only_whole(&updates, fixture.canonical), "{updates:?}");
    assert!(only_whole(&updates, fixture.variant), "{updates:?}");
    let next = fixture.draw(8);
    assert!(only_patched(&next, fixture.canonical), "{next:?}");
}

/// The Present ran first under 10. Session applies draw 9 before it and draw
/// 11 after it, so what draw 9 sent does not help draw 11.
#[test]
fn draws_on_both_sides_of_a_present_ticket_each_carry_the_window_whole() {
    let mut fixture = UnnamedFixture::new(0x244001);
    fixture.present_dma_buf(10);
    for ticket in [9, 11] {
        let updates = fixture.draw(ticket);
        assert!(
            only_whole(&updates, fixture.canonical),
            "draw {ticket}: {updates:?}"
        );
    }
    let later = fixture.draw(12);
    assert!(only_patched(&later, fixture.canonical), "{later:?}");
}
