//! Trusted, private witness. Only accepted private bytes reach the adapter.
//! The 9P status read is a barrier. No memory rights travel on the wire.
use super::*;
use crate::storage::{self, BATCH};
use sha2::{Digest, Sha256};
use sophia_9p::ConnectionId;
use sophia_engine::CompositorRgb8;
use sophia_linux_peer::FRAME_BYTES;
use sophia_protocol::{Rect, Size};
use sophia_renderer_live::{
    LiveCpuCompositionElementRef as Element, compose_live_cpu_display_list_frame as compose,
    compose_opaque_solids_into,
};
use std::io::Write;

fn left(sequence: i32) -> i32 {
    match sequence {
        1 => 42,
        3 => 184,
        2 | 4 => 110,
        n => 54 + (n * 7) % 210,
    }
}

fn display_list(sequence: i32) -> (Size, [Element<'static>; 9]) {
    let size = Size {
        width: 640,
        height: 360,
    };
    let solid = |x, y, width, height, red, green, blue| Element::Solid {
        geometry: Rect {
            x,
            y,
            width,
            height,
        },
        color: CompositorRgb8 { red, green, blue },
        opacity: 255,
    };
    // Unequal margins and a moving title bar expose stride and channel errors.
    let left = left(sequence);
    let stamp = sequence.to_le_bytes();
    let elements = [
        solid(0, 0, 640, 360, 22, 43, 59),
        solid(65, 47, 331, 252, 38, 95, 112),
        solid(65, 47, 331, 23, 115, 165, 172),
        solid(left, 91, 374, 215, 62, 51, 90),
        solid(left, 91, 374, 25, 249, 173, 78),
        solid(left + 20, 136, 278, 8, 211, 231, 233),
        solid(left + 20, 159, 213, 8, 154, 168, 208),
        solid(left + 20, 182, 247, 8, 154, 168, 208),
        // A frame-specific BGRA probe in the moving workload. Preserve
        // the two original still images used as the final reference.
        if sequence > 20 {
            solid(2, 2, 4, 4, stamp[2], stamp[1], stamp[0])
        } else {
            solid(2, 2, 4, 4, 22, 43, 59)
        },
    ];
    (size, elements)
}

fn render(sequence: i32) -> io::Result<Arc<Vec<u8>>> {
    let (size, elements) = display_list(sequence);
    let pixels = compose(size, &elements, None).map_err(error)?.frame.bytes;
    require(pixels.len() == FRAME_BYTES, "unexpected BGRA extent")?;
    Ok(pixels)
}

fn scene(phase: usize, step: usize, count: usize) -> i32 {
    if step + 1 == count {
        2 * phase as i32 + 1
    } else {
        5 + (phase * BATCH + step) as i32
    }
}

pub(super) struct Source {
    path: stream::Path,
    profile: bool,
    scratch: Vec<u8>,
}

fn draw(sequence: i32, dst: &mut [u8]) -> io::Result<()> {
    let (size, elements) = display_list(sequence);
    compose_opaque_solids_into(size, &elements, dst).map_err(error)
}

impl Source {
    pub fn new(plan: Option<stream::Plan>) -> Self {
        let path = plan.map_or(stream::Path::Reference, |plan| plan.path);
        Self {
            path,
            profile: plan.is_some_and(|p| p.profile),
            scratch: if path == stream::Path::Staged {
                vec![0; FRAME_BYTES]
            } else {
                Vec::new()
            },
        }
    }

    pub fn publish(
        &mut self,
        writer: &mut storage::Writer,
        phase: usize,
        step: usize,
        count: usize,
        timer: Option<&mut stream::Producer>,
    ) -> io::Result<()> {
        let sequence = scene(phase, step, count);
        let profile = self.profile && timer.is_some();
        let start = profile.then(controls::cpu);
        let mut painted = None;
        let mut direct_start = None;
        match self.path {
            stream::Path::Reference => {
                let pixels = render(sequence)?;
                painted = profile.then(controls::cpu);
                writer.publish(step, &pixels)?;
            }
            stream::Path::Staged => {
                draw(sequence, &mut self.scratch)?;
                painted = profile.then(controls::cpu);
                writer.publish(step, &self.scratch)?;
            }
            stream::Path::Direct => {
                writer.publish_into(step, |dst| {
                    direct_start = profile.then(controls::cpu);
                    draw(sequence, dst)?;
                    painted = profile.then(controls::cpu);
                    Ok(())
                })?;
            }
        }
        if let (Some(timer), Some(start), Some(painted)) = (timer, start, painted) {
            let end = controls::cpu();
            let paint = painted - direct_start.unwrap_or(start);
            timer.draw_cpu += paint as u64;
            timer.publish_cpu += (end - start - paint) as u64;
        }
        if count > BATCH && step == 0 {
            require(
                matches!(writer.publish_into(step + 1, |_| Err(io::ErrorKind::InvalidData.into())),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock),
                "second publication before acknowledgment",
            )?;
        }
        Ok(())
    }
}

pub(super) fn queue(writer: storage::Writer, phase: usize, count: usize) -> io::Result<()> {
    writer.queue(count, &render(2 * phase as i32 + 2)?)
}

#[derive(Default)]
pub(super) struct Frames {
    pub stream: Option<stream::Consumer>,
    app: Option<app::Proof>,
    reader: storage::Reader,
    images: Vec<storage::Frame>,
    accepted: usize,
    discarded: usize,
}

type Export = AuthenticatedFiles<files::Status>;

fn probe(bytes: &[u8], sequence: i32) -> io::Result<()> {
    let background = (359 * 640 + 639) * 4;
    let title = (100 * 640 + left(sequence) as usize + 1) * 4;
    let stamp = (2 * 640 + 2) * 4;
    let [b, g, r, _] = sequence.to_le_bytes();
    require(
        bytes.len() == FRAME_BYTES
            && bytes[background..] == [59, 43, 22, 255]
            && bytes[title..title + 4] == [78, 173, 249, 255]
            && bytes[stamp..stamp + 4] == [b, g, r, 255],
        "stream pixel probe",
    )
}

impl Frames {
    pub fn new(plan: Option<stream::Plan>, input: Option<&app::Input>) -> Self {
        Self {
            stream: plan.map(stream::Consumer::new),
            app: input.map(app::Proof::new),
            ..Self::default()
        }
    }

    pub fn after_flush(&mut self) -> io::Result<()> {
        if let Some(metrics) = &mut self.stream {
            if self.accepted == BATCH + stream::WARM {
                metrics.warm()?;
            } else if self.accepted == BATCH + stream::WARM + metrics.plan.frames {
                metrics.stop()?;
            }
        }
        Ok(())
    }

    pub fn accept(
        &mut self,
        child: &ProcessSupervisor,
        export: &mut Export,
        id: ConnectionId,
    ) -> io::Result<()> {
        let phase = self.images.len();
        let step = self
            .accepted
            .checked_sub(phase * export.files().count(0))
            .ok_or(io::ErrorKind::InvalidData)?;
        let count = export.files().count(phase);
        require(
            phase < 2
                && step < count
                && export.files().reads == phase
                && export.files().approved_frames == Some(self.accepted),
            "out-of-order frame",
        )?;
        let measured = self
            .stream
            .as_mut()
            .filter(|_| phase == 1 && step >= stream::WARM);
        let started = measured.map(stream::Consumer::before);
        let profile = started.is_some()
            && self
                .stream
                .as_ref()
                .is_some_and(|metrics| metrics.plan.profile);
        let cpu = || if profile { controls::cpu() } else { 0 };
        let before = cpu();
        let admitted = export
            .check_side_channel(id, Instant::now())
            .map_err(error)?;
        let checked = cpu();
        let pixels = self.reader.capture(child, phase, step)?;
        let captured = cpu();
        if phase == 1 && step == 0 {
            // Both adapters require the stale-offer refusal on reattach.
            self.discarded += 1;
        }
        if started.is_some() && step + 1 < count {
            probe(pixels.bytes(), scene(phase, step, count))?;
        } else if self.app.is_none() && step + 1 < count {
            require(
                pixels.bytes() == render(scene(phase, step, count))?.as_slice(),
                "reused slot mismatch",
            )?;
        }
        let probed = cpu();
        let current = export
            .check_side_channel(id, Instant::now())
            .map_err(error)?;
        require(current == admitted, "authority changed while reading")?;
        if let Some(app) = &mut self.app {
            app.record(pixels.bytes(), step + 1 == count)?;
        }
        if let (Some(start), Some(metrics)) = (started, &mut self.stream) {
            if profile {
                let end = cpu();
                for (total, delta) in metrics.stages.iter_mut().zip([
                    checked - before,
                    captured - checked,
                    probed - captured,
                    end - probed,
                ]) {
                    *total += delta as u64;
                }
            }
            metrics.after(start);
        }
        if step + 1 == count {
            self.images.push(pixels);
        }
        self.accepted += 1;
        let status = export.files_mut();
        status.frame_wait = false;
        status.approved_frames = Some(self.accepted);
        Ok(())
    }

    /// Receive the queued right from the correct child even on a refusal.
    /// Dropping it unmapped must precede any later request on this channel.
    pub fn discard(
        &mut self,
        child: &ProcessSupervisor,
        export: &mut Export,
        id: ConnectionId,
        sequence: i32,
    ) -> io::Result<()> {
        let offer = child.receive_frame(sequence)?;
        require(
            export.check_side_channel(id, Instant::now()).is_err(),
            "frame survived withdrawal",
        )?;
        self.reader.retire();
        drop(offer);
        self.discarded += 1;
        Ok(())
    }

    pub fn finish(self, raw: bool) -> io::Result<()> {
        require(
            self.images.len() == 2 && self.discarded == 3,
            "frame lifecycle",
        )?;
        if let Some(app) = self.app {
            return app.finish(self.accepted, &self.images, raw);
        }
        require(
            self.accepted == BATCH + stream::count(self.stream.as_ref().map(|s| s.plan), 1)
                && self.images[0].bytes() != self.images[1].bytes(),
            "frame lifecycle",
        )?;
        // Re-render after child exit to check all retained bytes independently
        // of the producer's address space. Only approved snapshots may leave.
        for (image, sequence) in self.images.iter().zip([1, 3]) {
            require(
                image.bytes() == render(sequence)?.as_slice(),
                "snapshot mismatch",
            )?;
        }
        if let Some(metrics) = self.stream {
            return metrics.finish();
        }
        if raw {
            return write_images(&self.images);
        }
        crate::report(format_args!(
            r#"{{"case":"{}","accepted":{},"discarded":3,"stale_denied":true,"bytes_per_frame":{FRAME_BYTES},"reset_denied":true,"revoked":true,"reaped":true,"sha256":["{:x}","{:x}"]}}"#,
            storage::CASE,
            self.accepted,
            Sha256::digest(self.images[0].bytes()),
            Sha256::digest(self.images[1].bytes())
        ))
    }
}

pub(super) fn write_images(images: &[storage::Frame]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for image in images {
        out.write_all(image.bytes())?;
    }
    out.flush()
}
