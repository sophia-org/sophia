// Only the pure policy reducer is available. Process launch requires
// peer lifetime and confinement evidence that this host cannot supply.
use std::time::Duration;

#[path = "supervisor/policy.rs"]
mod policy;
pub use policy::*;
