//! What a Present to a child window may change in its toplevel: the child's
//! visible part, and nothing else.

use sophia_protocol::{
    AuthorityCpuBufferUpdate, NamespaceId, Rect, Region, Size, SurfaceConstraints, SurfaceId,
    TransactionId,
};
use sophia_x_authority::*;

const NS: NamespaceId = NamespaceId::from_raw(437);
const TOP: XResourceId = XResourceId::new(0x500001, 1);
const CHILD: XResourceId = XResourceId::new(0x500002, 1);
const OTHER: XResourceId = XResourceId::new(0x500003, 1);
const PIXMAP: XResourceId = XResourceId::new(0x500010, 1);
const SEGMENT: XResourceId = XResourceId::new(0x500011, 1);
const SHOWN: Size = Size {
    width: 60,
    height: 40,
};
const PIXELS: Size = Size {
    width: 50,
    height: 36,
};
/// What the pixmap holds.
const PRESENTED: u8 = 9;

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

struct World {
    runtime: XAuthorityRuntime,
    ticket: u64,
    /// The toplevel as a receiver of the updates sees it.
    seen: Vec<u8>,
}

impl World {
    /// A toplevel full of 1, and a segment full of what is presented.
    fn new() -> Self {
        let mut world = Self {
            runtime: XAuthorityRuntime::new(),
            ticket: 0,
            seen: Vec::new(),
        };
        world.window(TOP, None, rect(0, 0, SHOWN.width, SHOWN.height));
        world.fill(TOP, SHOWN, 1);
        let bytes = (PIXELS.width * PIXELS.height * 4) as u32;
        world
            .runtime
            .create_shm_descriptor_segment(NS, SEGMENT, bytes, false, 1)
            .unwrap();
        world
            .runtime
            .create_shm_pixmap(NS, PIXMAP, PIXELS, 24, 1, SEGMENT, 0)
            .unwrap();
        let mapping = world.runtime.shm_segment_mapping(NS, SEGMENT).unwrap();
        mapping
            .write_bytes(0, &vec![PRESENTED; bytes as usize])
            .unwrap();
        world
    }

    fn ticket(&mut self) -> TransactionId {
        self.ticket += 1;
        self.runtime.begin_dispatch();
        TransactionId::from_raw(self.ticket)
    }

    fn apply(&mut self, kind: XAuthorityRequestKind) {
        let transaction = self.ticket();
        let response = self.runtime.apply(XAuthorityRequestPacket {
            transaction,
            namespace: NS,
            kind,
        });
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted);
        self.receive();
    }

    fn window(&mut self, window: XResourceId, parent: Option<XResourceId>, geometry: Rect) {
        self.apply(XAuthorityRequestKind::CreateWindow {
            window,
            surface: SurfaceId::new(window.local.raw() as u32, 1),
            geometry,
            constraints: SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            generation: 1,
        });
        if let Some(parent) = parent {
            self.runtime.set_window_parent(NS, window, parent).unwrap();
        }
        self.map(window);
    }

    fn map(&mut self, window: XResourceId) {
        self.apply(XAuthorityRequestKind::MapWindow {
            window,
            generation: 2,
        });
    }

    fn fill(&mut self, window: XResourceId, size: Size, value: u8) {
        let ticket = self.ticket();
        let bytes = vec![value; (size.width * size.height * 4) as usize];
        let area = Region::single(rect(0, 0, size.width, size.height));
        let response = self
            .runtime
            .apply_put_image(ticket, NS, window, area, Some(&bytes), None);
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted);
        self.receive();
    }

    fn receive(&mut self) {
        for update in self.runtime.take_cpu_buffer_updates() {
            let patches = match update {
                AuthorityCpuBufferUpdate::Replace(image) => {
                    if image.drawable == TOP.local {
                        assert_eq!(image.size, SHOWN);
                        self.seen = image.bytes.to_vec();
                    }
                    continue;
                }
                AuthorityCpuBufferUpdate::Patch(patch) => {
                    vec![(patch.drawable, patch.rect, patch.bytes)]
                }
                AuthorityCpuBufferUpdate::PatchBatch(batch) => {
                    let drawable = batch.drawable;
                    batch
                        .patches
                        .into_iter()
                        .map(|patch| (drawable, patch.rect, patch.bytes))
                        .collect()
                }
            };
            for (drawable, place, bytes) in patches {
                assert_eq!(drawable, TOP.local);
                for (row, line) in bytes.chunks_exact(place.width as usize * 4).enumerate() {
                    let at =
                        ((place.y as usize + row) * SHOWN.width as usize + place.x as usize) * 4;
                    self.seen[at..at + line.len()].copy_from_slice(line);
                }
            }
        }
    }

    /// Presents the whole pixmap to the child, and compares: inside `visible`
    /// its pixels, everywhere else what was there.
    fn present(&mut self, offset: (i16, i16), visible: Rect) {
        self.present_to(CHILD, offset, visible);
    }

    fn present_to(&mut self, window: XResourceId, offset: (i16, i16), visible: Rect) {
        let before = self.seen.clone();
        assert_eq!(before.len(), (SHOWN.width * SHOWN.height * 4) as usize);
        let ticket = self.ticket();
        let response = self
            .runtime
            .present_standard_pixmap(ticket, NS, window, PIXMAP, offset.0, offset.1, None, None);
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted);
        self.receive();
        let (mut outside, mut missing) = (0, 0);
        for (at, (now, old)) in self
            .seen
            .as_chunks::<4>()
            .0
            .iter()
            .zip(before.as_chunks::<4>().0)
            .enumerate()
        {
            let (x, y) = (at as i32 % SHOWN.width, at as i32 / SHOWN.width);
            let inside = (visible.x..visible.x + visible.width).contains(&x)
                && (visible.y..visible.y + visible.height).contains(&y);
            if inside {
                missing += u32::from(now[0] != PRESENTED);
            } else {
                outside += u32::from(now[0] != old[0]);
            }
        }
        assert_eq!(
            (outside, missing),
            (0, 0),
            "pixels changed outside, pixels missing inside"
        );
    }
}

/// The control: this much works.
#[test]
fn a_pixmap_inside_the_child_shows_there() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(0, 0, PIXELS.width, PIXELS.height));
    world.present((0, 0), rect(0, 0, PIXELS.width, PIXELS.height));
}

#[test]
fn a_pixmap_larger_than_the_child_does_not_leave_it() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(10, 10, 20, 10));
    world.present((0, 0), rect(10, 10, 20, 10));
}

#[test]
fn an_offset_does_not_move_a_pixmap_out_of_the_child() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(20, 20, 20, 10));
    world.present((-8, -8), rect(20, 20, 20, 10));
}

#[test]
fn a_child_shows_no_more_than_its_own_parent_does() {
    let mut world = World::new();
    world.window(OTHER, Some(TOP), rect(5, 5, 12, 12));
    world.window(CHILD, Some(OTHER), rect(0, 0, PIXELS.width, PIXELS.height));
    world.present((0, 0), rect(5, 5, 12, 12));
}

/// The right half of the child is covered by a window over it.
#[test]
fn a_sibling_above_the_child_stays_above() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(0, 0, PIXELS.width, PIXELS.height));
    world.window(OTHER, Some(TOP), rect(25, 0, 35, SHOWN.height));
    world.fill(
        OTHER,
        Size {
            width: 35,
            height: SHOWN.height,
        },
        3,
    );
    world.present((0, 0), rect(0, 0, 25, PIXELS.height));
}

#[test]
fn a_window_that_is_not_mapped_shows_nothing() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(0, 0, PIXELS.width, PIXELS.height));
    world.runtime.unmap_window(NS, CHILD).unwrap();
    world.receive();
    world.present((0, 0), rect(0, 0, 0, 0));
}

/// X.Org copies a Present with ClipByChildren.
#[test]
fn a_mapped_child_of_the_window_stays_on_top() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(0, 0, PIXELS.width, PIXELS.height));
    let size = Size {
        width: 40,
        height: PIXELS.height,
    };
    world.window(OTHER, Some(CHILD), rect(10, 0, size.width, size.height));
    world.fill(OTHER, size, 3);
    world.present((0, 0), rect(0, 0, 10, PIXELS.height));
    // The same in the toplevel itself.
    world.runtime.set_window_parent(NS, OTHER, TOP).unwrap();
    world.map(OTHER);
    world.runtime.unmap_window(NS, CHILD).unwrap();
    world.fill(OTHER, size, 4);
    world.present_to(TOP, (0, 0), rect(0, 0, 10, PIXELS.height));
}

#[test]
fn a_window_that_takes_input_only_hides_nothing() {
    let mut world = World::new();
    world.window(CHILD, Some(TOP), rect(0, 0, PIXELS.width, PIXELS.height));
    world.window(OTHER, Some(TOP), rect(0, 0, SHOWN.width, SHOWN.height));
    world.runtime.set_window_input_only(OTHER, true);
    world.present((0, 0), rect(0, 0, PIXELS.width, PIXELS.height));
}

/// The toplevel shows its own pixels, and a buffer nobody can see would
/// replace all of them.
#[test]
fn a_gpu_buffer_for_a_window_that_is_not_visible_replaces_nothing() {
    let dri3 = XResourceId::new(0x500012, 1);
    for (parent, geometry, mapped) in [
        (TOP, rect(0, 0, PIXELS.width, PIXELS.height), false),
        (TOP, rect(SHOWN.width, 0, PIXELS.width, PIXELS.height), true),
    ] {
        let mut world = World::new();
        world.window(CHILD, Some(parent), geometry);
        if !mapped {
            world.runtime.unmap_window(NS, CHILD).unwrap();
        }
        let (width, height) = (PIXELS.width as u16, PIXELS.height as u16);
        world
            .runtime
            .create_dri3_pixmap(NS, dri3, 1, 50 * 36 * 4, width, height, 200, 24, 32)
            .unwrap();
        let ticket = world.ticket();
        let response = world
            .runtime
            .present_standard_pixmap(ticket, NS, CHILD, dri3, 0, 0, None, None);
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted);
        assert!(response.transactions.is_empty(), "mapped {mapped}");
    }
}
