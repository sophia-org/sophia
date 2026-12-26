// After a resize a client can still fill at its old size. A real X server
// clips a fill that lands outside the drawable; it is never an error (t418).

#[test]
fn render_fill_outside_the_drawable_is_not_an_error() {
    let mut fixture = RenderFixture::with_argb_pixmap(4, 4);
    let red = [0xffff, 0, 0, 0xffff];
    let blue = [0, 0, 0xffff, 0xffff];
    let fill = |fixture: &mut RenderFixture, color, rects: &[Rect]| {
        let request = render_fill_rectangles_request(
            RenderFixture::ORDER,
            1,
            RenderFixture::PICTURE,
            color,
            rects,
        );
        RenderFixture::error_of(&fixture.send(&request))
    };
    let whole = Rect { x: 0, y: 0, width: 4, height: 4 };
    let outside = Rect { x: 10, y: 0, width: 4, height: 4 };
    let empty = Rect { x: 1, y: 1, width: 0, height: 3 };
    assert_eq!(fill(&mut fixture, red, &[whole]), None);

    assert_eq!(fill(&mut fixture, blue, &[outside]), None);
    assert_eq!(fill(&mut fixture, blue, &[empty]), None);
    assert_eq!(fixture.pixel(3, 3), [0, 0, 0xff, 0xff], "nothing was drawn");

    // A fill that is partly inside still paints its visible part.
    let partly = Rect { x: 2, y: 0, width: 10, height: 4 };
    assert_eq!(fill(&mut fixture, blue, &[outside, partly]), None);
    assert_eq!(fixture.pixel(3, 3), [0xff, 0, 0, 0xff]);
    assert_eq!(fixture.pixel(1, 3), [0, 0, 0xff, 0xff]);
}

#[test]
fn core_fill_and_clear_outside_a_shrunken_window_are_not_errors() {
    let mut f = InferiorsFixture::new();
    let ns = NamespaceId::from_raw(0x5404);
    let order = f.order;
    let (top, child, gc) = (0x700031, 0x700032, 0x700033);
    f.send(ns, 1, create_window_request(order, top, 0, 0, 80, 80));
    f.send(ns, 1, create_window_request_with_parent(order, child, top, 0, 0, 80, 80));
    f.send(ns, 8, map_window_request(order, child));
    f.send(ns, 8, map_window_request(order, top));
    f.gc(ns, gc, child, 0x00ff_ffff, false);
    f.fill(ns, child, gc, (0, 0, 80, 80));
    f.send(ns, 12, configure_window_request(order, child, 1 << 3, &[40]));
    f.fill(ns, child, gc, (0, 0, 80, 40));

    let before = f.updates.len();
    for (opcode, request) in [
        (70, poly_fill_rectangle_request(order, child, gc, &[(0, 60, 80, 10)])),
        (61, clear_area_request(order, false, child, 0, 60, 80, 10)),
    ] {
        let response = f.send(ns, opcode, request).response.unwrap();
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted, "opcode {opcode}");
        assert_eq!(f.updates.len(), before, "opcode {opcode}");
    }
}
