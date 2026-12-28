// A changed input shape leaves the X service at once and alone: its region,
// no pixels, no transaction and no new generation (t404).

/// The one region a shape request sent, `None` when it sent nothing.
fn sent_input_region(result: &XDispatchResult) -> Option<Option<Vec<Rect>>> {
    let batch = observed_batch_from_dispatch_result(result)?;
    assert!(batch.transactions.is_empty(), "no drawing goes with it");
    assert!(batch.cpu_buffer_updates.is_empty());
    match batch.input_regions.as_slice() {
        [input] => Some(input.region.clone().map(|region| region.rects)),
        other => panic!("one request, one region: {other:?}"),
    }
}

const LEFT_HALF: Rect = Rect {
    x: 0,
    y: 0,
    width: 5,
    height: 10,
};

fn unset_input_shape(fixture: &mut ShapeFixture) -> XDispatchResult {
    fixture.send(&shape_mask_request(
        ShapeFixture::ORDER,
        X_SHAPE_OP_SET,
        X_SHAPE_KIND_INPUT,
        ShapeFixture::WINDOW,
        0,
        0,
        0,
    ))
}

#[test]
fn an_input_shape_is_sent_without_a_drawing() {
    // Neither kind of window is asked to draw: the one below has never drawn
    // at first, and has pixels afterwards.
    let mut fixture = ShapeFixture::new();
    for drawn in [false, true] {
        if drawn {
            let gc = 0x0020_0430;
            fixture.send(&create_gc_request(ShapeFixture::ORDER, gc, ShapeFixture::WINDOW));
            let fill = poly_fill_rectangle_request(
                ShapeFixture::ORDER,
                ShapeFixture::WINDOW,
                gc,
                &[(0, 0, 10, 10)],
            );
            assert!(fixture.send(&fill).response.is_some());
            fixture.runtime.take_cpu_buffer_updates();
        }
        let shaped = fixture.set(X_SHAPE_KIND_INPUT, &[LEFT_HALF]);
        assert_eq!(sent_input_region(&shaped), Some(Some(vec![LEFT_HALF])));
        let again = fixture.set(X_SHAPE_KIND_INPUT, &[LEFT_HALF]);
        assert_eq!(sent_input_region(&again), None, "an equal shape is no change");
        let empty = fixture.set(X_SHAPE_KIND_INPUT, &[]);
        assert_eq!(sent_input_region(&empty), Some(Some(Vec::new())));
        let unset = unset_input_shape(&mut fixture);
        assert_eq!(sent_input_region(&unset), Some(None));
        assert!(fixture.runtime.take_cpu_buffer_updates().is_empty());
    }
}

#[test]
fn a_bounding_or_clip_shape_sends_no_input_region() {
    let mut fixture = ShapeFixture::new();
    for kind in [X_SHAPE_KIND_BOUNDING, X_SHAPE_KIND_CLIP] {
        let result = fixture.set(kind, &[LEFT_HALF]);
        assert!(ShapeFixture::notify_of(&result).is_some());
        assert!(
            result
                .response
                .is_none_or(|response| response.input_regions.is_empty())
        );
    }
}

#[test]
fn a_sent_input_region_survives_the_response_codec() {
    let surface = SurfaceId::new(140, 1);
    for region in [None, Some(Region::empty()), Some(Region::single(LEFT_HALF))] {
        let mut response = XAuthorityResponsePacket::accepted(TransactionId::from_raw(141));
        response
            .input_regions
            .push(sophia_protocol::AuthoritySurfaceInputRegion { surface, region });
        let frame = encode_x_authority_response_frame(&response).unwrap();
        assert_eq!(decode_x_authority_response_frame(&frame).unwrap(), response);
    }
}

/// A window can have drawn its background through core X and present its own
/// GPU buffers since. That background is no longer what it shows, and neither a
/// new bounding shape nor a new border puts it back on the screen.
#[test]
fn the_background_behind_a_gpu_window_stays_there() {
    let mut fixture = ShapeFixture::new();
    let gc = 0x0020_0431;
    fixture.send(&create_gc_request(ShapeFixture::ORDER, gc, ShapeFixture::WINDOW));
    let fill =
        poly_fill_rectangle_request(ShapeFixture::ORDER, ShapeFixture::WINDOW, gc, &[(0, 0, 10, 10)]);
    assert!(fixture.send(&fill).response.is_some());
    let pixmap = XResourceId::new(0x0020_0432, 1);
    fixture
        .runtime
        .create_dri3_pixmap(ShapeFixture::NS, pixmap, 1, 400, 10, 10, 40, 24, 32)
        .unwrap();
    let presented = fixture.runtime.present_standard_pixmap(
        TransactionId::from_raw(1_700),
        ShapeFixture::NS,
        XResourceId::new(ShapeFixture::WINDOW.into(), 1),
        pixmap,
        0,
        0,
        None,
        None,
    );
    assert!(matches!(
        presented.transactions[0].target_buffer(),
        BufferSource::DmaBuf { .. }
    ));

    let border = configure_window_request(ShapeFixture::ORDER, ShapeFixture::WINDOW, 1 << 4, &[3]);
    let changed = [
        fixture.set(X_SHAPE_KIND_BOUNDING, &[LEFT_HALF]),
        fixture.send(&border),
    ];
    for result in changed {
        assert_eq!(ShapeFixture::error_of(&result), None);
        let published = result.response.map(|response| response.transactions);
        assert!(
            published
                .iter()
                .flatten()
                .all(|transaction| matches!(transaction.target_buffer(), BufferSource::DmaBuf { .. })),
            "the old background went out: {published:?}"
        );
    }
}
