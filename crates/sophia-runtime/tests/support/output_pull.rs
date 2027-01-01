//! Real helper and inherited file controls. No shell admission or scanout.
#![cfg(test)]

use super::*;
use sophia_protocol::Size;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::time::Duration;

const EXTENT: u64 = 4_198_400;

impl OutputPullPanels {
    /// An isolated file-owner fixture takes the prepared receivers directly.
    pub(crate) fn into_test_panels(self) -> [PullPanel; 2] {
        self.panels
    }
}

fn grant() -> Grant {
    Grant {
        scope: Scope {
            connection: 13,
            grant: 21,
            channel: 34,
            target: Target::Component(SurfaceId::new(0, 1)),
        },
        max_width: 3840,
        max_height: 2160,
        capacity: 4 << 20,
        queue_bytes: EXTENT,
    }
}

#[test]
fn two_output_pull_shortfall_never_starts_the_disposal_worker() {
    let budget = PanelBudget {
        bytes: ImageBudget::new(10 * EXTENT - 1),
        sources: ImageBudget::new(2),
    };
    assert_eq!(
        OutputPullPanels::prepare(grant(), &budget).err(),
        Some(Failure::Budget)
    );
    assert!(!budget.bytes.disposal_started());
    assert_eq!((budget.bytes.used(), budget.sources.used()), (0, 0));
}

fn begin(rx: &mut Receiver<Pull>, file: &File, frame: u64, colour: u8) -> Result<(), Failure> {
    let now = Instant::now();
    let offer = Offer {
        layout: WindowImageLayout {
            frame,
            size: Size {
                width: 1,
                height: 1,
            },
            stride: 4,
            format: 1,
        },
        damage: Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        },
        deadline: now + Duration::from_secs(2),
    };
    rx.begin(rx.grant.scope, offer, now)?;
    file.write_all_at(&[colour, 1, 2, 255], 0).unwrap();
    rx.dispatch_pull(rx.grant.scope)
}

fn finish(rx: &mut Receiver<Pull>, colour: u8) -> WindowImageRef {
    let scope = rx.grant.scope;
    while rx.turn(scope, Instant::now()).unwrap() == Step::Waiting {
        std::thread::yield_now();
    }
    rx.publish(scope).unwrap();
    let image = rx
        .reference(scope, EngineInstance::next().unwrap())
        .unwrap();
    assert_eq!(image.bytes(), [colour, 1, 2, 255]);
    image
}

#[test]
#[ignore = "requires the isolated Linux intake guest with 32 MiB of pinned destinations"]
fn two_output_pull_helpers_copy_independently_and_retain_unconfirmed_sources() {
    let _slot = crate::resident_slot::resident_test_slot();
    let budget = PanelBudget {
        bytes: ImageBudget::new(10 * EXTENT),
        sources: ImageBudget::new(2),
    };
    let (mut launch, exits) = OutputPullPanels::prepare(grant(), &budget).unwrap();
    assert_ne!(exits[0].pid(), exits[1].pid());
    let (_relay, _issuer, mut occupied) = crate::LaunchChannel::reserve_for_issuer(1).unwrap();
    assert!(launch.attach(&mut occupied).is_err());
    assert!(occupied.panel_sources.is_none());
    let (_relay, mut channel) = crate::LaunchChannel::reserve(2).unwrap();
    launch.attach(&mut channel).unwrap();
    assert!(launch.attach(&mut channel).is_err());
    let [left, right] = channel.panel_sources.take().unwrap().map(File::from);
    let [a, b] = &mut launch.panels;
    assert_ne!(
        a.receiver.pull_fd().as_raw_fd(),
        b.receiver.pull_fd().as_raw_fd()
    );
    // Let the second bar finish and its child draw before polling the first.
    begin(&mut a.receiver, &left, 1, 11).unwrap();
    begin(&mut b.receiver, &right, 1, 21).unwrap();
    drop(finish(&mut b.receiver, 21));
    let child = b.popout.as_mut().unwrap();
    begin(child, &right, 1, 31).unwrap();
    drop(finish(child, 31));
    let held = finish(&mut a.receiver, 11);
    begin(&mut a.receiver, &left, 2, 12).unwrap();
    drop(finish(&mut a.receiver, 12));
    assert_eq!(begin(&mut a.receiver, &left, 3, 13), Err(Failure::Busy));
    begin(&mut b.receiver, &right, 2, 22).unwrap();
    drop(finish(&mut b.receiver, 22));
    assert_eq!(held.bytes(), [11, 1, 2, 255]);
    drop(held);
    begin(&mut a.receiver, &left, 3, 13).unwrap();
    drop(finish(&mut a.receiver, 13));

    // No supervisor proved a live peer for these files.
    assert_eq!(
        launch.into_panels(std::process::id(), &budget).err(),
        Some(Failure::Stale)
    );
    drop((left, right));
    let deadline = Instant::now() + Duration::from_secs(5);
    while exits.iter().any(|exit| !exit.reaped()) || budget.bytes.used() != 2 * EXTENT {
        assert!(Instant::now() < deadline);
        budget.bytes.check_disposals();
        std::thread::yield_now();
    }
    assert_eq!(budget.sources.used(), 2);
    assert_eq!(budget.bytes.take_disposal_fault(), None);
}
