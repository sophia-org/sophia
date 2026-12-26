use crate::{Error, Result};
pub(super) enum Writer {}
pub(super) enum Frozen {}
pub(super) enum Reader {}
impl Writer {
    pub fn new(_: usize) -> Result<Self> {
        Err(Error::Unsupported)
    }
    pub fn ring(_: usize) -> Result<Self> {
        Err(Error::Unsupported)
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        match *self {}
    }
    pub fn freeze(self) -> Result<Frozen> {
        match self {}
    }
    pub fn reader(&self) -> Result<Reader> {
        match *self {}
    }
}
impl Frozen {
    pub fn bytes(&self) -> &[u8] {
        match *self {}
    }
}
impl Reader {
    pub fn read(&self, _: usize, _: &mut [u8]) -> Result<()> {
        match *self {}
    }
}
