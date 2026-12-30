//! Build the same owners and controls without Runtime's Linux-only
//! development dependencies. Use check-portable.sh.
#[path = "../../../crates/sophia-runtime/src/image_budget.rs"]
mod image_budget;
use image_budget::{ImageBudget, ImageCharge};

#[path = "../../../crates/sophia-runtime/src/private_transfer/queue.rs"]
mod queue;

#[path = "../../../crates/sophia-runtime/tests/support/private_transfer.rs"]
mod receiver;

// The private pixel records are portable even when the host has no
// native intake implementation.
use sophia_runtime::private_transfer;
#[path = "../../../crates/sophia-runtime/tests/support/pull_wire.rs"]
mod pull_wire;
