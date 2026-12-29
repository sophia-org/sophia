use sophia_engine::{
    CursorAsset, CursorAssetError, CursorShape, x11_core_hand2_cursor, x11_core_left_ptr_cursor,
};

#[test]
fn cursor_asset_validates_dimensions_hotspot_and_length() {
    assert_eq!(
        CursorAsset::new(0, 1, 0, 0, 1, Vec::new()),
        Err(CursorAssetError::InvalidDimensions)
    );
    assert_eq!(
        CursorAsset::new(1, 1, 1, 0, 1, vec![0; 4]),
        Err(CursorAssetError::InvalidHotspot)
    );
    assert_eq!(
        CursorAsset::new(1, 1, 0, 0, 1, vec![0; 3]),
        Err(CursorAssetError::InvalidPixelLength {
            expected: 4,
            actual: 3,
        })
    );
}

#[test]
fn x11_left_ptr_is_stable_and_uses_its_canonical_hotspot() {
    let first = x11_core_left_ptr_cursor(1);
    let next_generation = x11_core_left_ptr_cursor(2);

    assert_eq!((first.width(), first.height()), (10, 16));
    assert_eq!(first.hotspot(), (1, 1));
    assert_eq!(first.digest(), next_generation.digest());
    assert_eq!(first.pixels().len(), 10 * 16 * 4);
    assert!(first.pixels().as_chunks::<4>().0.contains(&[0, 0, 0, 0xff]));
    assert!(
        first
            .pixels()
            .as_chunks::<4>()
            .0
            .contains(&[0xff, 0xff, 0xff, 0xff])
    );
}

#[test]
fn cursor_shape_aliases_reduce_to_semantic_roles() {
    assert_eq!(CursorShape::parse("default"), Some(CursorShape::LeftPtr));
    assert_eq!(CursorShape::parse("xterm"), Some(CursorShape::Text));
    assert_eq!(CursorShape::parse("hand2"), Some(CursorShape::Pointer));
    assert_eq!(CursorShape::parse("private-renderer-role"), None);
}

/// The hand is the cursor font's own, and is not the arrow: where the arrow
/// has its tip the hand has nothing, and the two differ in size and hotspot.
#[test]
fn x11_hand2_is_the_cursor_fonts_hand_and_is_told_from_the_arrow() {
    let hand = x11_core_hand2_cursor(1);
    let arrow = x11_core_left_ptr_cursor(1);
    assert_eq!((hand.width(), hand.height()), (16, 16));
    assert_eq!(hand.hotspot(), (0, 1));
    assert_ne!(hand.digest(), arrow.digest());
    let pixel = |x: usize, y: usize| &hand.pixels()[(y * 16 + x) * 4..][..4];
    // Row 0 of the mask is `.########.......`: white from x = 1.
    assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(1, 0), [0xff, 0xff, 0xff, 0xff]);
    // Row 1 of the cursor is row 0 of the source, `.########......`.
    assert_eq!(pixel(0, 1), [0xff, 0xff, 0xff, 0xff]);
    assert_eq!(pixel(1, 1), [0, 0, 0, 0xff]);
    // The last row is the single mask bit under the wrist.
    assert_eq!(pixel(9, 15), [0xff, 0xff, 0xff, 0xff]);
    assert_eq!(pixel(8, 15), [0, 0, 0, 0]);
    let black = hand
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p == [0, 0, 0, 0xff])
        .count();
    let white = hand
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p == [0xff; 4])
        .count();
    assert_eq!((black, white), (48, 99));
}
