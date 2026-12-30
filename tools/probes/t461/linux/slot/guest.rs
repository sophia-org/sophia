//! Linked only into the test binary in the diskless x86-64 guest.
//! The payload travels only through the driver. The private harness
//! coordinates turns independently from the authenticated 9P connection.
mod abi;
pub use abi::*;
pub mod groups;
