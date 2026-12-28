// A clip list is prepared when it is set. What is drawn through it is, pixel
// by pixel, what a walk over the list as the client sent it says.

/// Whether any rectangle of a client's list covers a pixel. No list admits
/// every pixel and an empty one none.
fn walk_admits(clip: Option<&[Rect]>, origin: (i16, i16), x: i32, y: i32) -> bool {
    clip.is_none_or(|rects| {
        let (x, y) = (x - i32::from(origin.0), y - i32::from(origin.1));
        rects.iter().any(|rect| {
            x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height
        })
    })
}

const CLIP_SIDE: u16 = 12;
const CLIP_GC: u32 = 0x0020_0110;
const CLIP_IMAGE: u32 = 0x0020_0111;
const CLIP_SOURCE: u32 = 0x0020_0112;

fn whole_clip_pixmap() -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: CLIP_SIDE.into(),
        height: CLIP_SIDE.into(),
    }
}

/// Draw over the whole pixmap in one way, through the clip that is set.
fn draw_through_clip(fixture: &mut RenderFixture, way: usize) {
    let order = RenderFixture::ORDER;
    let (pixmap, picture) = (RenderFixture::PIXMAP, RenderFixture::PICTURE);
    let white = vec![0xff; usize::from(CLIP_SIDE) * usize::from(CLIP_SIDE) * 4];
    let points = |x: i16| [(x, 0, 1, CLIP_SIDE)];
    let requests = match way {
        0 => vec![poly_fill_rectangle_request(
            order,
            pixmap,
            CLIP_GC,
            &[(0, 0, CLIP_SIDE, CLIP_SIDE)],
        )],
        1 => vec![put_image_request_at_depth(
            order, 32, pixmap, CLIP_GC, CLIP_SIDE, CLIP_SIDE, &white,
        )],
        2 => vec![copy_area_request(
            order, CLIP_IMAGE, pixmap, CLIP_GC, 0, 0, 0, 0, CLIP_SIDE, CLIP_SIDE,
        )],
        // One column each, so that every pixel is a row of its own.
        3 => (0..CLIP_SIDE as i16)
            .map(|x| poly_fill_rectangle_request(order, pixmap, CLIP_GC, &points(x)))
            .collect(),
        4 => vec![render_fill_rectangles_request(
            order,
            1,
            picture,
            [0xffff; 4],
            &[whole_clip_pixmap()],
        )],
        _ => vec![render_composite_request(
            order,
            1,
            CLIP_SOURCE,
            0,
            picture,
            0,
            0,
            0,
            0,
            0,
            0,
            CLIP_SIDE,
            CLIP_SIDE,
        )],
    };
    for request in requests {
        assert_eq!(RenderFixture::error_of(&fixture.send(&request)), None);
    }
}

fn clip_fixture() -> RenderFixture {
    let order = RenderFixture::ORDER;
    let mut fixture = RenderFixture::with_argb_pixmap(CLIP_SIDE, CLIP_SIDE);
    let white = vec![0xff; usize::from(CLIP_SIDE) * usize::from(CLIP_SIDE) * 4];
    let gc = create_gc_request(order, CLIP_GC, RenderFixture::PIXMAP);
    for request in [
        gc,
        change_gc_request(order, CLIP_GC, 1 << 2, &[u32::MAX]),
        create_pixmap_request(
            order,
            32,
            CLIP_IMAGE,
            X_SETUP_DEFAULT_ROOT,
            CLIP_SIDE,
            CLIP_SIDE,
        ),
        put_image_request_at_depth(order, 32, CLIP_IMAGE, CLIP_GC, CLIP_SIDE, CLIP_SIDE, &white),
        render_create_picture_request(order, CLIP_SOURCE, CLIP_IMAGE, X_RENDER_FORMAT_ARGB32, &[]),
        // All pixels exist and are zero before the clip is set.
        render_fill_rectangles_request(order, 1, RenderFixture::PICTURE, [0; 4], &[whole_clip_pixmap()]),
    ] {
        assert_eq!(RenderFixture::error_of(&fixture.send(&request)), None);
    }
    fixture
}

/// Set the same clip on the graphics context and on the picture.
fn set_clip(fixture: &mut RenderFixture, clip: &[Rect], origin: (i16, i16)) {
    let order = RenderFixture::ORDER;
    let list: Vec<_> = clip
        .iter()
        .map(|r| (r.x as i16, r.y as i16, r.width as u16, r.height as u16))
        .collect();
    let mut core = set_clip_rectangles_request(order, CLIP_GC, &list);
    core[8..10].copy_from_slice(&origin.0.to_le_bytes());
    core[10..12].copy_from_slice(&origin.1.to_le_bytes());
    let picture = RenderFixture::PICTURE;
    let render =
        render_set_picture_clip_rectangles_request(order, picture, origin.0, origin.1, clip);
    for request in [core, render] {
        assert_eq!(RenderFixture::error_of(&fixture.send(&request)), None);
    }
}

fn assert_draws_what_the_walk_admits(clip: Option<&[Rect]>, origin: (i16, i16)) {
    for way in 0..6 {
        let mut fixture = clip_fixture();
        if let Some(clip) = clip {
            set_clip(&mut fixture, clip, origin);
        }
        draw_through_clip(&mut fixture, way);
        for y in 0..CLIP_SIDE.into() {
            for x in 0..CLIP_SIDE.into() {
                let expected = if walk_admits(clip, origin, x, y) {
                    [0xff; 4]
                } else {
                    [0; 4]
                };
                assert_eq!(
                    fixture.pixel(x, y),
                    expected,
                    "way {way} at {x},{y} through {clip:?} from {origin:?}"
                );
            }
        }
    }
}

#[test]
fn no_clip_list_draws_all_and_an_empty_one_nothing() {
    assert_draws_what_the_walk_admits(None, (0, 0));
    assert_draws_what_the_walk_admits(Some(&[]), (0, 0));
    let nothing = Rect {
        x: 2,
        y: 2,
        width: 0,
        height: 5,
    };
    assert_draws_what_the_walk_admits(Some(&[nothing]), (3, -2));
}

#[test]
fn drawing_through_a_prepared_clip_matches_the_list_as_sent() {
    let mut seed = 0x2545_f491_u32;
    let mut next = |below: u32| {
        // xorshift32: the same lists in every run.
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % below) as i32
    };
    for _ in 0..150 {
        let clip: Vec<Rect> = (0..1 + next(8))
            .map(|_| Rect {
                x: next(16) - 4,
                y: next(16) - 4,
                width: next(8),
                height: next(8),
            })
            .collect();
        let origin = (next(9) as i16 - 4, next(9) as i16 - 4);
        assert_draws_what_the_walk_admits(Some(&clip), origin);
    }
}

/// A graphics context that takes a new list, or none, forgets the old one.
#[test]
fn a_new_clip_list_replaces_the_prepared_one() {
    let mut fixture = clip_fixture();
    let corner = |x| Rect {
        x,
        y: 0,
        width: 1,
        height: 1,
    };
    set_clip(&mut fixture, &[corner(0)], (0, 0));
    set_clip(&mut fixture, &[corner(1)], (0, 0));
    for way in 0..6 {
        draw_through_clip(&mut fixture, way);
    }
    assert_eq!(fixture.pixel(0, 0), [0; 4]);
    assert_eq!(fixture.pixel(1, 0), [0xff; 4]);
}
