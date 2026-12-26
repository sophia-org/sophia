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

fn render(sequence: i32) -> io::Result<Arc<Vec<u8>>> {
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

pub(super) fn publish(
    writer: &mut storage::Writer,
    phase: usize,
    step: usize,
    count: usize,
) -> io::Result<()> {
    let pixels = render(scene(phase, step, count))?;
    writer.publish(step, &pixels)?;
    if count > BATCH && step == 0 {
        require(
            matches!(writer.publish(step + 1, &pixels), Err(e) if e.kind() == io::ErrorKind::WouldBlock),
            "second publication before acknowledgment",
        )?;
    }
    Ok(())
}

pub(super) fn queue(writer: storage::Writer, phase: usize, count: usize) -> io::Result<()> {
    writer.queue(count, &render(2 * phase as i32 + 2)?)
}

#[derive(Default)]
pub(super) struct Frames {
    pub stream: Option<stream::Consumer>,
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
    pub fn new(plan: Option<stream::Plan>) -> Self {
        Self {
            stream: plan.map(stream::Consumer::new),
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
            .checked_sub(phase * BATCH)
            .ok_or(io::ErrorKind::InvalidData)?;
        let count = stream::count(export.files().plan, phase);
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
        let admitted = export
            .check_side_channel(id, Instant::now())
            .map_err(error)?;
        let pixels = self.reader.capture(child, phase, step)?;
        if phase == 1 && step == 0 {
            // Both adapters require the stale-offer refusal on reattach.
            self.discarded += 1;
        }
        if started.is_some() && step + 1 < count {
            probe(pixels.bytes(), scene(phase, step, count))?;
        } else if step + 1 < count {
            require(
                pixels.bytes() == render(scene(phase, step, count))?.as_slice(),
                "reused slot mismatch",
            )?;
        }
        let current = export
            .check_side_channel(id, Instant::now())
            .map_err(error)?;
        require(current == admitted, "authority changed while reading")?;
        if let (Some(start), Some(metrics)) = (started, &mut self.stream) {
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
            self.accepted == BATCH + stream::count(self.stream.as_ref().map(|s| s.plan), 1)
                && self.images.len() == 2
                && self.discarded == 3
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
            let mut out = io::stdout().lock();
            for image in self.images {
                out.write_all(image.bytes())?;
            }
            return out.flush();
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
