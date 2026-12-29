//! Emit the channel trial's Seatbelt profile before host path resolution.
//! This does not construct a cage, grant authority or launch a child.
#![forbid(unsafe_code)]

use procage::policy::{Base, Exec, LowerOptions, Plan, Policy, Target, lower};

fn main() {
    let mut policy = Policy::default();
    policy.base = Base::Runtime;
    policy.process.exec = Exec::Program;
    let Plan::Seatbelt(plan) = lower(&policy, Target::MacOs, &LowerOptions::default()).unwrap()
    else {
        panic!("expected a Seatbelt profile");
    };
    assert!(
        plan.params.is_empty(),
        "the compiler trial takes no parameters"
    );
    print!("{}", plan.profile);
}
