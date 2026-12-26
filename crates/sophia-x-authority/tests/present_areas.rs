//! What a Present of a shared-memory pixmap shows and costs, whatever its
//! list of areas looks like (t437).

use sophia_protocol::{
    AuthorityCpuBufferUpdate, NamespaceId, Rect, Region, Size, SurfaceConstraints, SurfaceId,
    TransactionId,
};
use sophia_x_authority::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

const NS: NamespaceId = NamespaceId::from_raw(437);
const WINDOW: XResourceId = XResourceId::new(0x500003, 1);
const PIXMAP: XResourceId = XResourceId::new(0x500010, 1);
const SEGMENT: XResourceId = XResourceId::new(0x500011, 1);

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Four bytes for each pixel, in rows, as a model to compare with.
#[derive(Clone, PartialEq)]
struct Image {
    size: Size,
    bytes: Vec<u8>,
}

impl Image {
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let inside = (0..self.size.width).contains(&x) && (0..self.size.height).contains(&y);
        inside.then(|| ((y * self.size.width + x) * 4) as usize)
    }

    /// One pixel at a time, each listed area in turn.
    fn copy_each(&mut self, source: &Image, areas: &[Rect], offset: (i32, i32)) {
        for area in areas {
            for y in area.y..area.y + area.height {
                for x in area.x..area.x + area.width {
                    if let (Some(from), Some(to)) =
                        (source.at(x, y), self.at(x + offset.0, y + offset.1))
                    {
                        self.bytes[to..to + 4].copy_from_slice(&source.bytes[from..from + 4]);
                    }
                }
            }
        }
    }

    /// What a receiver of the published updates holds.
    fn receive(&mut self, update: AuthorityCpuBufferUpdate) {
        let patches = match update {
            AuthorityCpuBufferUpdate::Replace(whole) => {
                self.size = whole.size;
                self.bytes = whole.bytes.to_vec();
                return;
            }
            AuthorityCpuBufferUpdate::Patch(patch) => vec![(patch.rect, patch.bytes)],
            AuthorityCpuBufferUpdate::PatchBatch(batch) => {
                assert!(batch.patches.len() <= 32);
                batch
                    .patches
                    .into_iter()
                    .map(|patch| (patch.rect, patch.bytes))
                    .collect()
            }
        };
        for (area, bytes) in patches {
            let patch = Image {
                size: Size {
                    width: area.width,
                    height: area.height,
                },
                bytes: bytes.to_vec(),
            };
            self.copy_each(
                &patch,
                &[rect(0, 0, area.width, area.height)],
                (area.x, area.y),
            );
        }
    }
}

struct Fixture {
    runtime: XAuthorityRuntime,
    mapping: Arc<sophia_sysv_shm::ClientMapping>,
    ticket: u64,
}

impl Fixture {
    fn new(window: Size, pixmap: Size) -> Self {
        let mut runtime = XAuthorityRuntime::new();
        let response = runtime.apply(XAuthorityRequestPacket {
            transaction: TransactionId::from_raw(1),
            namespace: NS,
            kind: XAuthorityRequestKind::CreateWindow {
                window: WINDOW,
                surface: SurfaceId::new(437, 1),
                geometry: rect(0, 0, window.width, window.height),
                constraints: SurfaceConstraints {
                    min_size: None,
                    max_size: None,
                },
                generation: 1,
            },
        });
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted);
        let bytes = u32::try_from(pixmap.width * pixmap.height * 4).unwrap();
        runtime
            .create_shm_descriptor_segment(NS, SEGMENT, bytes, false, 1)
            .unwrap();
        runtime
            .create_shm_pixmap(NS, PIXMAP, pixmap, 24, 1, SEGMENT, 0)
            .unwrap();
        let mapping = runtime.shm_segment_mapping(NS, SEGMENT).unwrap();
        Self {
            runtime,
            mapping,
            ticket: 1,
        }
    }

    fn present(
        &mut self,
        offset: (i32, i32),
        areas: Option<Vec<Rect>>,
    ) -> Vec<AuthorityCpuBufferUpdate> {
        self.ticket += 1;
        self.runtime.begin_dispatch();
        let response = self.runtime.present_standard_pixmap(
            TransactionId::from_raw(self.ticket),
            NS,
            WINDOW,
            PIXMAP,
            offset.0 as i16,
            offset.1 as i16,
            None,
            areas.map(|rects| Region { rects }),
        );
        assert_eq!(response.outcome, XAuthorityResponseOutcome::Accepted);
        self.runtime.take_cpu_buffer_updates()
    }
}

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: i32) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % limit as u64) as i32
    }
}

const WINDOW_SIZE: Size = Size {
    width: 40,
    height: 30,
};
const PIXMAP_SIZE: Size = Size {
    width: 48,
    height: 36,
};

/// Lists of every kind a client may send, among them areas outside the
/// pixmap, empty ones, the same one again, and many thin ones.
fn list(numbers: &mut Numbers, kind: i32) -> Vec<Rect> {
    let count = [0, 1, 3, 31, 33, 70][numbers.below(6) as usize];
    let mut areas = (0..count)
        .map(|index| match kind {
            0 => rect(
                numbers.below(60) - 8,
                numbers.below(50) - 8,
                numbers.below(20),
                numbers.below(20),
            ),
            1 => rect(index * 2 % 48, index % 9, 1, 24),
            2 => rect(index % 7, index * 2 % 36, 40, 1),
            3 => rect(numbers.below(48), numbers.below(36), 1, 1),
            _ => rect(-4, -4, 100, 100),
        })
        .collect::<Vec<_>>();
    if let Some(first) = areas.first().copied() {
        areas.push(first);
    }
    areas
}

#[test]
fn any_list_of_areas_shows_the_same_pixels_as_copying_each_in_turn() {
    let mut fixture = Fixture::new(WINDOW_SIZE, PIXMAP_SIZE);
    let mut file = Image {
        size: PIXMAP_SIZE,
        bytes: vec![0; 48 * 36 * 4],
    };
    let mut backing = file.clone();
    let mut received = Image {
        size: WINDOW_SIZE,
        bytes: Vec::new(),
    };
    for update in fixture.present((0, 0), None) {
        received.receive(update);
    }
    let mut window = Image {
        size: WINDOW_SIZE,
        bytes: vec![0; 40 * 30 * 4],
    };
    assert!(received == window);
    let mut numbers = Numbers(437);
    for round in 0..600 {
        for byte in &mut file.bytes {
            *byte = numbers.below(256) as u8;
        }
        fixture.mapping.write_bytes(0, &file.bytes).unwrap();
        let areas = list(&mut numbers, round % 5);
        let offset = (numbers.below(24) - 12, numbers.below(24) - 12);
        let shown = format!("round {round}, offset {offset:?}, areas {areas:?}");

        backing.copy_each(&file, &areas, (0, 0));
        window.copy_each(&backing, &areas, offset);
        for update in fixture.present(offset, Some(areas)) {
            received.receive(update);
        }
        assert!(received == window, "the window: {shown}");
        let held = fixture
            .runtime
            .drawable_image_region(NS, PIXMAP, rect(0, 0, 48, 36))
            .unwrap();
        assert!(held == backing.bytes, "the pixmap: {shown}");
    }
}

#[test]
fn an_empty_region_or_one_outside_the_pixmap_completes_and_shows_nothing() {
    let mut fixture = Fixture::new(WINDOW_SIZE, PIXMAP_SIZE);
    let mut received = Image {
        size: WINDOW_SIZE,
        bytes: Vec::new(),
    };
    for update in fixture.present((0, 0), None) {
        received.receive(update);
    }
    let before = received.clone();
    fixture.mapping.write_bytes(0, &[9; 48 * 36 * 4]).unwrap();
    for areas in [
        vec![],
        vec![rect(48, 0, 5, 5), rect(0, 36, 5, 5), rect(-9, -9, 9, 9)],
    ] {
        for update in fixture.present((0, 0), Some(areas)) {
            received.receive(update);
        }
        assert!(received == before);
    }
}

/// Naming every pixel 2,048 times used to cost 2,048 copies.
#[test]
fn naming_the_same_pixels_again_costs_no_further_copy() {
    let size = Size {
        width: 1024,
        height: 768,
    };
    let mut fixture = Fixture::new(size, size);
    let mut best = |count: usize| {
        (0..3)
            .map(|_| {
                let areas = vec![rect(0, 0, 1024, 768); count];
                let began = Instant::now();
                fixture.present((0, 0), Some(areas));
                began.elapsed()
            })
            .min()
            .unwrap()
    };
    let (once, often) = (best(1), best(2048));
    assert!(
        often < once * 20 + Duration::from_millis(20),
        "one area took {once:?}, the same area 2,048 times {often:?}"
    );
}
