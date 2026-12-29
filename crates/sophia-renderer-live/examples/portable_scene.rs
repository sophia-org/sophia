//! Deterministic CPU scene for hosts without native scanout.
//! Only synthetic, locally owned buffers enter this example.
use sophia_engine::{
    CompositorRgb8, InputFocusDecision, InputFocusState, LayoutEpochCoordinator,
    hit_test_scene_for_input,
};
use sophia_protocol::{
    BufferSource, CommittedSurfaceState, DeviceId, InputEventKind, InputEventPacket, LayerSnapshot,
    LayoutTransaction, Point, Rect, Region, ResizeSyncCapability, SeatId, Size, SurfaceContentSet,
    SurfaceId, SurfacePlacement, SurfaceSizeRequest, TransactionId, Transform,
};
use sophia_renderer_live::{
    LiveCpuCompositionElementRef as Element, LiveCpuFrameMetricsMode,
    compose_live_cpu_display_list_frame_with_metrics_reusing_damage as compose,
};
use std::io::{self, BufRead, Write};
use std::sync::Arc;

const SIZE: Size = Size {
    width: 640,
    height: 360,
};
const BOUNDS: Rect = Rect {
    x: 0,
    y: 0,
    width: SIZE.width,
    height: SIZE.height,
};
const SEAT: SeatId = SeatId::from_raw(1);

#[derive(Default)]
struct Output {
    pixels: Option<Arc<Vec<u8>>>,
    previous: Vec<Rect>,
    layout: LayoutEpochCoordinator,
    focus: InputFocusState,
    layers: Vec<LayerSnapshot>,
    selected: Option<SurfaceId>,
}

fn color(value: u32) -> CompositorRgb8 {
    let [_, red, green, blue] = value.to_be_bytes();
    CompositorRgb8 { red, green, blue }
}

fn hit(layers: &[LayerSnapshot], point: Point) -> Option<SurfaceId> {
    let event = InputEventPacket {
        serial: 1,
        seat: SEAT,
        device: DeviceId::from_raw(1),
        time_msec: 1,
        kind: InputEventKind::PointerMotion,
        global_position: Some(point),
        local_position: None,
        target_surface: None,
    };
    hit_test_scene_for_input(&event, layers).target_surface
}

impl Output {
    fn update(&mut self, step: u32) {
        let phase = step % 64;
        let offset = i32::try_from(phase).unwrap();
        let mut proposal = LayoutTransaction {
            transaction: TransactionId::from_raw(u64::from(step) + 1),
            requested_sizes: vec![],
            render_positions: vec![],
            focus: None,
            timeout_msec: 500,
        };
        // Swap to an empty workspace, retire the old generation, then reopen.
        if phase < 60 {
            for (index, geometry) in [
                Rect {
                    x: 36,
                    y: 34,
                    width: 306,
                    height: 210,
                },
                Rect {
                    x: 138 + offset * 4,
                    y: 104,
                    width: 214 + offset,
                    height: 192,
                },
            ]
            .into_iter()
            .enumerate()
            {
                let surface = SurfaceId::new(1 + index as u32, 1 + step / 64);
                let size = Size {
                    width: geometry.width,
                    height: geometry.height,
                };
                proposal
                    .requested_sizes
                    .push(SurfaceSizeRequest { surface, size });
                proposal.render_positions.push(SurfacePlacement {
                    surface,
                    geometry,
                    z_index: index as _,
                    crop: None,
                    transform: Transform::IDENTITY,
                });
            }
        }
        let tx = self
            .layout
            .reconcile_transaction(&proposal, BOUNDS)
            .unwrap()
            .transaction;
        let mut committed = Vec::new();
        self.layers.clear();
        let mut elements = vec![Element::Solid {
            geometry: BOUNDS,
            color: color(0x142635),
            opacity: 255,
        }];
        for (i, p) in tx.render_positions.iter().enumerate() {
            let g = p.geometry;
            let size = Size {
                width: g.width,
                height: g.height,
            };
            let source = BufferSource::CpuBuffer {
                handle: u64::from(p.surface.index()),
            };
            committed.push(CommittedSurfaceState {
                surface: p.surface,
                committed_generation: u64::from(step) + 1,
                geometry: g,
                content: SurfaceContentSet::singleton(source, size),
                damage: Region { rects: vec![g] },
            });
            self.layers.push(LayerSnapshot {
                input_region: None,
                translation: None,
                output: None,
                surface: p.surface,
                authority_local_id: None,
                namespace: None,
                stack_rank: i as u32,
                geometry: g,
                source,
                source_size: size,
                damage: Region::empty(),
                opacity: 1.0,
                crop: None,
                transform: Transform::IDENTITY,
                generation: 1,
                resize_sync: ResizeSyncCapability::ImplicitOnly,
            });
        }
        if let Some(id) = self.focus.focused_surface(SEAT)
            && !self.layers.iter().any(|layer| layer.surface == id)
        {
            assert_eq!(self.focus.clear_surface(id), 1);
            assert_eq!(
                self.focus.focus_surface(SEAT, id, &committed),
                InputFocusDecision::UnknownSurface
            );
        }
        if let Some(first) = self.layers.first() {
            let point = if phase % 16 < 8 {
                Point { x: 60., y: 64. }
            } else {
                Point {
                    x: 350. + f64::from(offset) * 4.,
                    y: 144.,
                }
            };
            let target = hit(&self.layers, point).unwrap();
            assert_eq!(
                target,
                if phase % 16 < 8 {
                    first.surface
                } else {
                    self.layers[1].surface
                }
            );
            let focus = self
                .selected
                .filter(|id| self.layers.iter().any(|layer| layer.surface == *id))
                .unwrap_or(target);
            self.focus.focus_surface(SEAT, focus, &committed);
            assert_eq!(self.focus.focused_surface(SEAT), Some(focus));
        } else {
            assert_eq!(hit(&self.layers, Point { x: 60., y: 64. }), None);
            self.selected = None;
        }
        let mut current = Vec::new();
        for (i, layer) in self.layers.iter().enumerate() {
            let g = layer.geometry;
            current.push(g);
            elements.push(Element::Solid {
                geometry: g,
                color: color(if i == 0 { 0x35788b } else { 0x704b93 }),
                opacity: 255,
            });
            let selected = self.focus.focused_surface(SEAT) == Some(layer.surface);
            elements.push(Element::Solid {
                geometry: Rect { height: 19, ..g },
                color: color(if selected { 0xffbf60 } else { 0x97acc4 }),
                opacity: 255,
            });
            for row in 0..6 {
                elements.push(Element::Solid {
                    geometry: Rect {
                        x: g.x + 20,
                        y: g.y + 43 + 20 * row,
                        width: g.width - 52 - (row % 3) * 34,
                        height: 6,
                    },
                    color: color(0xd9eeee),
                    opacity: 160,
                });
            }
        }
        let mut damage = Region {
            rects: std::mem::replace(&mut self.previous, current),
        };
        damage.rects.extend_from_slice(&self.previous);
        let mode = LiveCpuFrameMetricsMode::DamageScopedEvidence;
        let frame = compose(
            SIZE,
            &elements,
            None,
            mode,
            self.pixels.take(),
            Some(&damage),
        )
        .unwrap()
        .frame;
        self.pixels = Some(frame.bytes);
    }
}

// Private stdin/stdout of the test window. Each request returns one BGRA image.
fn main() -> io::Result<()> {
    let mut output = Output::default();
    let mut step = 0;
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        match line.as_str() {
            "next" => step += 1,
            "reset" => {
                step = 0;
                output = Output::default();
            }
            _ => {
                let (x, y) = line.split_once(' ').ok_or(io::ErrorKind::InvalidInput)?;
                let point = Point {
                    x: x.parse().map_err(|_| io::ErrorKind::InvalidInput)?,
                    y: y.parse().map_err(|_| io::ErrorKind::InvalidInput)?,
                };
                output.selected = hit(&output.layers, point);
            }
        }
        output.update(step);
        stdout.write_all(output.pixels.as_ref().unwrap())?;
        stdout.flush()?;
    }
    Ok(())
}
