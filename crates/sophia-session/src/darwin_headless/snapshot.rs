//! One fresh Mach copy per publication. The existing snapshot control.
use sophia_linux_peer::{FRAME_BYTES, publish_snapshot};
use sophia_runtime::ProcessSupervisor;
use std::io;

pub const CASE: &str = "frames";
pub const BATCH: usize = 1;

pub fn offset(_: usize, _: usize) -> u64 {
    0
}

pub struct Writer(i32);

impl Writer {
    pub fn new(phase: usize) -> io::Result<Self> {
        Ok(Self(phase as i32 * 2 + 1))
    }
    pub fn publish(&mut self, _: usize, pixels: &[u8]) -> io::Result<()> {
        if self.0 == 3 {
            publish_snapshot(1, pixels)?;
        }
        publish_snapshot(self.0, pixels)
    }
    // No writable slots exist in the immutable snapshot control.
    pub fn publish_into(
        &mut self,
        _: usize,
        _: impl FnOnce(&mut [u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub fn release(&mut self, _: usize) -> io::Result<()> {
        Ok(())
    }
    pub fn queue(self, _: usize, pixels: &[u8]) -> io::Result<()> {
        publish_snapshot(self.0 + 1, pixels)
    }
}

#[derive(Default)]
pub struct Reader;
pub struct Frame(Vec<u8>);
impl Frame {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}
impl Reader {
    pub fn capture(
        &mut self,
        child: &ProcessSupervisor,
        phase: usize,
        _: usize,
    ) -> io::Result<Frame> {
        let sequence = phase as i32 * 2 + 1;
        if phase == 1
            && !matches!(child.receive_frame(sequence), Err(e) if e.kind() == io::ErrorKind::InvalidData)
        {
            return Err(io::Error::other("accepted repeated frame sequence"));
        }
        let offer = child.receive_frame(sequence)?;
        let mut pixels = vec![0; FRAME_BYTES];
        offer.copy_into(&mut pixels)?;
        Ok(Frame(pixels))
    }
    pub fn retire(&mut self) {}
}
