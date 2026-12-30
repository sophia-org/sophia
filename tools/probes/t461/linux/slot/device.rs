//! Synchronous owner half of the disposable x86-64 fixture.
#[path = "abi.rs"]
mod abi;
pub use abi::*;
use sophia_runtime::private_transfer::Input;
use std::{
    cell::Cell,
    io::{self, IoSliceMut},
    rc::Rc,
};

#[derive(Clone, Default)]
pub struct Cursor(Rc<Cell<Option<(u64, u64)>>>);
impl Cursor {
    pub fn set(&self, frame: u64, offset: u64) {
        self.0.set(Some((frame, offset)))
    }
    pub fn offset(&self) -> u64 {
        self.0.get().unwrap().1
    }
}

pub struct Slot(pub Key, pub Cursor);
impl Input for Slot {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        let (frame, offset) = self.1.0.get().unwrap();
        let n = self.0.take(frame, offset, to)?;
        self.1.set(frame, offset + n as u64);
        Ok(n)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        if self.1.0.take().is_some() {
            assert_eq!(self.0.control(REVOKE), 0);
        }
    }
}
