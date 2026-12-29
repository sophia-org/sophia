// What the service copies for the worker, a slice at a time.

use super::*;

/// A pixmap of the X server's own, with pixels that differ everywhere.
fn painted_pixmap(world: &mut World, pixmap: crate::XResourceId) {
    world.runtime.create_pixmap(NS, pixmap, SIZE, 24, 1).unwrap();
    let ticket = world.ticket();
    let bytes = (0..BYTES).map(|at| (at / 4 * 7 + at / 7680) as u8).collect::<Vec<_>>();
    world.runtime.apply_put_image(ticket, NS, pixmap, Region::single(WHOLE), Some(&bytes), None);
}

/// Whoever draws in an image that somebody else holds copies all of it first,
/// under the lock. So the worker holds neither, from its start to the swap.
#[test]
fn a_draw_during_the_copy_finds_both_images_its_own() {
    for own in [false, true] {
        for areas in area_lists() {
            let mut world = World::new(1);
            let first = world.ready(None);
            world.execute(first, None);
            if own {
                world.runtime.free_pixmap(NS, PIXMAP).unwrap();
                painted_pixmap(&mut world, PIXMAP);
            }
            let id = world.ready(Some(areas));
            let mut visits = 0;
            loop {
                let step = world.step(id);
                visits += 1;
                let images = &world.runtime.software_buffers;
                let holders = [images.presentation_snapshot(WINDOW).unwrap(), &images.buffers[&PIXMAP]]
                    .map(|image| Arc::strong_count(&image.bytes));
                assert_eq!(holders, [1, 1], "visit {visits}, a pixmap of its own: {own}");
                match step {
                    XPresentCopyStep::Wait => std::thread::sleep(std::time::Duration::from_micros(200)),
                    XPresentCopyStep::Execute(images) => {
                        world.execute(id, images);
                        break;
                    }
                    XPresentCopyStep::GiveUp => panic!("given up"),
                }
            }
            assert!(visits > 1);
        }
    }
}

/// No file is read here: the pixels come from the pixmap's image, in slices.
#[test]
fn a_pixmap_without_a_file_is_presented_as_it_is_and_kept() {
    for areas in [vec![WHOLE], area_lists()[0].clone(), area_lists()[1].clone()] {
        let mut worlds = [(); 2].map(|()| {
            let mut world = World::new(1);
            let first = world.ready(None);
            world.execute(first, None);
            world.runtime.free_pixmap(NS, PIXMAP).unwrap();
            painted_pixmap(&mut world, PIXMAP);
            world
        });
        let [aside, locked] = &mut worlds;
        // Somebody still has the window's last image, so the copy is large.
        let reader = aside.shown().bytes.clone();
        let id = aside.ready(Some(areas.clone()));
        aside.start(id);
        drop(reader);
        aside.first_slice(id);
        let pixmap = aside.runtime.software_buffers.buffers[&PIXMAP].clone();
        // In rows that were copied, in one that was not, and in the pixmap.
        for world in [&mut *aside, &mut *locked] {
            put(world, WINDOW, part(1900, 3, 9, 2));
            put(world, WINDOW, part(1, 1090, 1900, 2));
        }
        let XPresentCopyStep::Execute(images @ Some(_)) = aside.next_answer(id) else { panic!() };
        aside.execute(id, images);
        let id = locked.ready(Some(areas));
        locked.execute(id, None);
        assert!(aside.shown().bytes == locked.shown().bytes);
        assert!(*aside.shown().bytes == aside.seen, "what a receiver shows");
        let kept = &aside.runtime.software_buffers.buffers[&PIXMAP];
        assert!(Arc::ptr_eq(&kept.bytes, &pixmap.bytes), "the pixmap is not replaced");
        assert_eq!(kept.generation, pixmap.generation);
        // Drawn in between slices, it is copied again.
        let id = aside.ready(Some(vec![WHOLE]));
        let reader = aside.shown().bytes.clone();
        aside.start(id);
        aside.first_slice(id);
        drop(reader);
        put(aside, PIXMAP, part(0, 0, 1, 1));
        assert!(matches!(aside.next_answer(id), XPresentCopyStep::Wait | XPresentCopyStep::Execute(None)));
        assert_eq!(aside.runtime.present_timing_statistics().copies_out_of_date, 1);
    }
}

/// One hold of the lock copies one slice, and the next has to be a while off.
#[test]
fn the_lock_is_let_go_between_slices() {
    let mut world = World::new(1);
    let first = world.ready(None);
    world.execute(first, None);
    // Every second column is left of both images, and those between them are
    // copied along.
    let id = world.ready(Some(area_lists()[1].clone()));
    assert_eq!(world.runtime.next_present_slice_usec(5), None);
    world.start(id);
    let (mut slices, mut judged) = (0, 0);
    let mut last = None;
    while !matches!(world.step(id), XPresentCopyStep::Execute(_)) {
        let next = world.runtime.present_copy.as_ref().and_then(|copy| Some(copy.slices.as_ref()?.1));
        let now = std::time::Instant::now();
        if let Some(next) = next.filter(|next| last.is_none_or(|last| *next > last) && *next > now) {
            slices += 1;
            last = Some(next);
            let due = world.runtime.next_present_slice_usec(5).unwrap();
            let deadline = world.runtime.prepared_present_service_deadline_usec(5, true);
            let unwaited = world.runtime.prepared_present_service_deadline_usec(5, false);
            let early = world.step(id);
            let again = world.runtime.present_copy.as_ref().and_then(|copy| Some(copy.slices.as_ref()?.1));
            // On a busy machine the pause may be over by now. Then none of
            // this was asked too early.
            if std::time::Instant::now() < next {
                judged += 1;
                assert!(due > 5 && due <= 5 + PRESENT_COPY_SLICE_PAUSE.as_micros() as u64, "due {due}");
                assert!(deadline.is_some_and(|deadline| deadline <= due), "{deadline:?}, due {due}");
                assert_eq!(unwaited, None);
                // Too early, so nothing is copied.
                assert!(matches!(early, XPresentCopyStep::Wait));
                assert_eq!(again, Some(next));
            } else if matches!(early, XPresentCopyStep::Execute(_)) {
                break;
            }
        }
    }
    assert!(judged > 0, "no pause was seen before its end");
    // Twice 8.5 MB: four slices with more to come, and the last.
    assert_eq!(slices, 4);
}

/// Nobody waits, so the copy goes on at once, in as many holds as before.
#[test]
fn a_copy_nobody_waits_for_makes_no_pause() {
    let mut world = World::new(1);
    let first = world.ready(None);
    world.execute(first, None);
    world.waited_for = false;
    let id = world.ready(Some(area_lists()[1].clone()));
    world.start(id);
    let mut slices = 0;
    while !matches!(world.step(id), XPresentCopyStep::Execute(_)) {
        let copy = world.runtime.present_copy.as_ref().unwrap();
        if let Some((_, next)) = &copy.slices {
            slices += 1;
            assert!(*next <= std::time::Instant::now());
            assert_eq!(world.runtime.next_present_slice_usec(5), Some(5));
            assert_eq!(world.runtime.prepared_present_service_deadline_usec(5, true), Some(5));
        }
    }
    // One visit takes the images from the worker, and four copy with more to
    // come.
    assert!((4..=5).contains(&slices), "{slices} visits");
}

/// The slices add up to what the Present leaves, and no pass copies more than
/// its part.
#[test]
fn a_slice_copies_no_more_than_it_may() {
    let mut world = World::new(1);
    for n in 0..60 {
        paint(&mut world, WINDOW, part((n * 331) % 1800, n * 17, 97, 29), n as u8 + 20);
    }
    let before = world.shown().clone();
    for (areas, passes) in [
        (vec![part(0, 160, 1920, 1000)], 2),
        (vec![part(30, 50, 700, 600), part(400, 300, 900, 500)], 6),
        ((0..200).map(|n| part(n * 9, n, 5, 700)).collect(), 9),
        (vec![WHOLE], 0),
    ] {
        let images = &mut world.runtime.software_buffers;
        let mut aside = images.images_for_present(PIXMAP, WINDOW);
        let copied = |aside: &crate::software::XPresentAside| {
            let kept = aside.images.presentation_snapshot(WINDOW).unwrap();
            let same = kept.bytes.as_chunks::<4>().0.iter().zip(before.bytes.as_chunks::<4>().0);
            same.filter(|(kept, _)| **kept != [0; 4]).inspect(|(kept, old)| assert_eq!(kept, old)).count() * 4
        };
        let mut count = 0;
        if aside.prepare(true, &areas, &areas, &[]) {
            let mut had = 0;
            loop {
                count += 1;
                let done = images.copy_present_slice(&mut aside, PIXMAP, 1 << 20);
                let has = copied(&aside);
                assert!(has - had <= (1 << 20) + 1920 * 4, "{} bytes in one pass", has - had);
                had = has;
                if done {
                    break;
                }
            }
        }
        assert_eq!(count, passes, "{} areas", areas.len());
        let kept = aside.images.presentation_snapshot(WINDOW).unwrap();
        for (at, (kept, old)) in kept.bytes.as_chunks::<4>().0.iter().zip(before.bytes.as_chunks::<4>().0).enumerate() {
            let (x, y) = (at as i32 % SIZE.width, at as i32 / SIZE.width);
            let filled = areas.iter().any(|area| {
                (area.x..area.x + area.width).contains(&x) && (area.y..area.y + area.height).contains(&y)
            });
            assert!(filled || kept == old, "lost {x},{y}");
        }
    }
}

/// As a page that draws many small things beside a video does, or a grid.
#[test]
fn what_others_draw_costs_a_frame_no_more_than_its_pixels() {
    let mut world = World::new(1);
    let first = world.ready(None);
    world.execute(first, None);
    let mut seed = 437u64;
    let mut below = |limit: i32| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % limit as u64) as i32
    };
    let mut dots = |count: u32| (0..count).map(|_| part(below(1920), below(1100), 1, 1)).collect::<Vec<_>>();
    let across = |apart: usize| (0..1100).step_by(apart).map(|y| part(0, y, 1920, 1)).collect::<Vec<_>>();
    let down = |apart: usize| (0..1920).step_by(apart).map(|x| part(x, 0, 1, 1100)).collect::<Vec<_>>();
    for (what, draws) in [
        ("dots", dots(48)),
        ("more dots", dots(1000)),
        ("lines across", across(9)),
        ("lines down", down(9)),
        ("a grid", [across(16), down(16)].concat()),
    ] {
        // Every second column, so there is something of the window to keep.
        let id = world.ready(Some(area_lists()[1].clone()));
        world.start(id);
        world.first_slice(id);
        for draw in &draws {
            put(&mut world, WINDOW, *draw);
        }
        let carried = world.runtime.software_buffers.changed_meanwhile();
        let drawn: i32 = draws.iter().map(|draw| draw.width * draw.height).sum();
        assert!(carried > 0 && carried <= drawn as u64 * 28, "{what}: {drawn} pixels are {carried} bytes");
        let XPresentCopyStep::Execute(images @ Some(_)) = world.next_answer(id) else {
            panic!("{what} cost a try");
        };
        world.execute(id, images);
        assert!(*world.shown().bytes == world.seen, "{what}");
    }
    assert_eq!(world.runtime.present_timing_statistics().copies_out_of_date, 0);
}

/// A page the host has not given yet costs the service more than the copy into
/// it. In a build without optimization this shows only that somebody writes;
/// the compiler can drop the writes in the others.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn the_worker_has_every_page_the_service_copies_into() {
    use std::os::unix::fs::FileExt;
    // The allocator gets memory of this size anew from the host.
    let size = Size { width: 4096, height: 2100 };
    let mut images = crate::software::XSoftwareBufferStore::default();
    images.paint_window_background(PIXMAP, size, 0x55aa55, None).unwrap();
    let mut aside = images.images_for_present(PIXMAP, WINDOW);
    // Without a file, half of the pixmap is for the service to copy.
    assert!(aside.prepare(false, &[part(0, 0, 4096, 1050)], &[], &[]));
    let bytes = &aside.images.buffers[&PIXMAP].bytes;
    let (first, pages) = (bytes.as_ptr() as usize / 4096, bytes.len() / 4096);
    let mut entries = vec![0; pages * 8];
    let map = std::fs::File::open("/proc/self/pagemap").unwrap();
    map.read_exact_at(&mut entries, first as u64 * 8).unwrap();
    // Bit 63: in memory. Bit 62: was, and is swapped out.
    let missing = entries.as_chunks::<8>().0.iter().filter(|entry| entry[7] & 0xc0 == 0).count();
    assert_eq!(missing, 0, "of {pages} pages");
}

#[test]
fn a_part_of_an_image_is_read_in_small_pieces_and_each_row_once() {
    let size = Size { width: 1024, height: 300 };
    let mut images = crate::software::XSoftwareBufferStore::default();
    images.paint_window_background(PIXMAP, size, 0x55aa55, None).unwrap();
    let before = images.images_for_present(PIXMAP, WINDOW).images.buffers[&PIXMAP].bytes.clone();
    let mut asked = Vec::new();
    images
        .update_image_backing(PIXMAP, size, &[part(1, 10, 1000, 280)], |rows, columns| {
            let packed = rows.clone().flat_map(|row| vec![row as u8; columns.len() * 4]).collect();
            asked.push((rows, columns));
            Some(packed)
        })
        .unwrap();
    assert!(asked.iter().all(|(rows, columns)| rows.len() * columns.len() * 4 <= 256 << 10));
    let rows: Vec<_> = asked.into_iter().flat_map(|(rows, _)| rows).collect();
    assert_eq!(rows, (10..290).collect::<Vec<_>>());
    let after = images.images_for_present(PIXMAP, WINDOW).images.buffers[&PIXMAP].bytes.clone();
    for (at, (old, new)) in before.as_chunks::<4>().0.iter().zip(after.as_chunks::<4>().0).enumerate() {
        let (x, y) = (at % 1024, at / 1024);
        let read = (1..1001).contains(&x) && (10..290).contains(&y);
        let row = [y as u8; 4];
        assert_eq!(new, if read { &row[..] } else { old }, "{x}, {y}");
    }
}

#[test]
fn areas_are_hidden_only_when_every_one_of_them_is() {
    let size = Size { width: 100, height: 100 };
    let covers = [part(0, 0, 50, 100)];
    let hidden = |areas: &[Rect]| {
        crate::software::XSoftwareBufferStore::hides_all(size, areas, &covers)
    };
    let (under, beside, outside) = (part(10, 10, 20, 20), part(60, 10, 20, 20), part(200, 0, 9, 9));
    assert!(hidden(&[under, outside]));
    assert!(!hidden(&[beside, under]));
    assert!(!hidden(&[under, beside]));
}
