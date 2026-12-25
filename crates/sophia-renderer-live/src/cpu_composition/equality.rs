use super::{LiveCpuBufferSource, LiveCpuBufferSourceRef};

impl PartialEq for LiveCpuBufferSource {
    fn eq(&self, other: &Self) -> bool {
        (
            self.handle,
            self.size,
            self.stride,
            self.format,
            self.generation,
            &self.bytes,
        ) == (
            other.handle,
            other.size,
            other.stride,
            other.format,
            other.generation,
            &other.bytes,
        )
    }
}
impl Eq for LiveCpuBufferSource {}

impl PartialEq for LiveCpuBufferSourceRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        (
            self.handle,
            self.size,
            self.stride,
            self.format,
            self.generation,
            &self.bytes,
        ) == (
            other.handle,
            other.size,
            other.stride,
            other.format,
            other.generation,
            &other.bytes,
        )
    }
}
impl Eq for LiveCpuBufferSourceRef<'_> {}
