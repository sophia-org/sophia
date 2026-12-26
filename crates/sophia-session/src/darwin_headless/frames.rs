//! Trusted, private witness. Only accepted private bytes reach the adapter.
//! The 9P status read is a barrier. No memory rights travel on the wire.
use super::*;
use sha2::{Digest, Sha256};
use sophia_9p::ConnectionId;
use sophia_engine::CompositorRgb8;
use sophia_linux_peer::{FRAME_BYTES, publish_snapshot};
use sophia_protocol::{Rect, Size};
use sophia_renderer_live::{
    LiveCpuCompositionElementRef as Element, compose_live_cpu_display_list_frame as compose,
};
use std::io::Write;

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
    let left = match sequence {
        1 => 42,
        3 => 184,
        _ => 110,
    };
    let elements = [
        solid(0, 0, 640, 360, 22, 43, 59),
        solid(65, 47, 331, 252, 38, 95, 112),
        solid(65, 47, 331, 23, 115, 165, 172),
        solid(left, 91, 374, 215, 62, 51, 90),
        solid(left, 91, 374, 25, 249, 173, 78),
        solid(left + 20, 136, 278, 8, 211, 231, 233),
        solid(left + 20, 159, 213, 8, 154, 168, 208),
        solid(left + 20, 182, 247, 8, 154, 168, 208),
    ];
    let pixels = compose(size, &elements, None).map_err(error)?.frame.bytes;
    require(pixels.len() == FRAME_BYTES, "unexpected BGRA extent")?;
    Ok(pixels)
}

pub(super) fn publish(sequence: i32) -> io::Result<()> {
    publish_snapshot(sequence, &render(sequence)?)
}

#[derive(Default)]
pub(super) struct Frames {
    images: Vec<Vec<u8>>,
    discarded: usize,
}

type Export = AuthenticatedFiles<files::Status>;

impl Frames {
    pub fn accept(
        &mut self,
        child: &ProcessSupervisor,
        export: &mut Export,
        id: ConnectionId,
    ) -> io::Result<()> {
        let index = self.images.len();
        require(
            index < 2 && export.files().reads == index && self.discarded == index,
            "out-of-order frame",
        )?;
        let sequence = if index == 0 { 1 } else { 3 };
        if index == 1 {
            // A previous sequence from this same, still-live peer is not fresh.
            require(
                matches!(child.receive_frame(sequence), Err(e) if e.kind() == io::ErrorKind::InvalidData),
                "accepted repeated frame sequence",
            )?;
            self.discarded += 1;
        }
        let offer = child.receive_frame(sequence)?;
        let admitted = export
            .check_side_channel(id, Instant::now())
            .map_err(error)?;
        let mut pixels = vec![0; FRAME_BYTES];
        offer.copy_into(&mut pixels)?;
        let current = export
            .check_side_channel(id, Instant::now())
            .map_err(error)?;
        require(current == admitted, "authority changed while reading")?;
        self.images.push(pixels);
        let status = export.files_mut();
        status.frame_wait = false;
        status.approved_frames = Some(self.images.len());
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
        drop(offer);
        self.discarded += 1;
        Ok(())
    }

    pub fn finish(self, raw: bool) -> io::Result<()> {
        require(
            self.images.len() == 2 && self.discarded == 3 && self.images[0] != self.images[1],
            "frame lifecycle",
        )?;
        // Re-render after child exit to check all retained bytes independently
        // of the producer's address space. Only approved snapshots may leave.
        for (image, sequence) in self.images.iter().zip([1, 3]) {
            require(image == render(sequence)?.as_ref(), "snapshot mismatch")?;
        }
        if raw {
            let mut out = io::stdout().lock();
            for image in self.images {
                out.write_all(&image)?;
            }
            return out.flush();
        }
        crate::report(format_args!(
            r#"{{"case":"frames","accepted":2,"discarded":3,"stale_denied":true,"bytes_per_frame":{FRAME_BYTES},"reset_denied":true,"revoked":true,"reaped":true,"sha256":["{:x}","{:x}"]}}"#,
            Sha256::digest(&self.images[0]),
            Sha256::digest(&self.images[1])
        ))
    }
}
