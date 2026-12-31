//! Exact names granted to a Linux power-supply provider by either launcher.
pub const SUPPLIES: &str = "/sys/class/power_supply";
/// Far more than any laptop has.
pub const MAX_SUPPLIES: usize = 16;
pub const BATTERY: [&str; 14] = [
    "type",
    "scope",
    "present",
    "status",
    "capacity",
    "energy_now",
    "energy_full",
    "charge_now",
    "charge_full",
    "voltage_now",
    "time_to_empty_now",
    "time_to_empty_avg",
    "time_to_full_now",
    "time_to_full_avg",
];
pub const CHARGER: [&str; 3] = ["type", "scope", "online"];
