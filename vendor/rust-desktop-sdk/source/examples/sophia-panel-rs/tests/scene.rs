//! The square that is drawn must be the square that a click is matched against.
#![allow(dead_code)]
#[path = "../src/scene.rs"]
mod scene;

#[test]
fn drawn_square_matches_the_click_target() {
    for (width, height, popout) in [
        (1280, 24, false),
        (240, 160, true),
        (1, 1, false),
        (3, 9, true),
    ] {
        let mut pixels = vec![0; (width * height * 4) as usize];
        scene::paint(&mut pixels, width, height, popout, true);
        let at = scene::button(width, height);
        assert!(at.width > 0 && at.x as u32 + at.width <= width);
        assert!(at.height > 0 && at.y as u32 + at.height <= height);
        let corner = (at.y as u32 * width + at.x as u32) as usize * 4;
        let square = pixels[corner..corner + 4].to_vec();
        let drawn = pixels.chunks_exact(4).filter(|p| *p == square).count();
        assert_eq!(drawn as u32, at.width * at.height);
        assert!(pixels.chunks_exact(4).all(|p| p[3] == 0xff));
    }
}
