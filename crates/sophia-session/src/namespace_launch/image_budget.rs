//! The application limits are independent of the shell source accounts.
pub use sophia_runtime::image_budget::{ImageBudget, ImageCharge};

/// Approved by niltempus on 2026-12-26.
pub const ALL_APPLICATIONS_BYTES: u64 = 1024 * 1024 * 1024;
pub const LAUNCH_ACCOUNT_BYTES: u64 = 512 * 1024 * 1024;
