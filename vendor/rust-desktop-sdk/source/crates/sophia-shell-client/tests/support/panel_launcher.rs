use super::*;
use crate::ShellClientOptions;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits};
use sophia_shell_protocol::{shell_files::*, *};

#[allow(dead_code, clippy::duplicate_mod)]
#[path = "file_wire_peer.rs"]
mod file_wire_peer;
use file_wire_peer::{Peer, Profile, WAIT};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};
const TOPOLOGY: u64 = 5;

fn picture(id: u64, generation: u64) -> ContentResourceId {
    ContentResourceId { id, generation }
}

fn allocation(generation: u64, width: u32, height: u32) -> ContentAllocationResult {
    ContentAllocationResult {
        grant: GRANT,
        allocation_request_id: generation,
        status: 1,
        reason: 0,
        output: ContentOutputId {
            id: 2,
            generation: 7,
        },
        allocation: ContentAllocationId { id: 21, generation },
        parent: ContentAllocationId::default(),
        scale_generation: 1,
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        scale_numerator: 1,
        scale_denominator: 1,
        allowed_reservation_extent: 0,
        margins: ContentMargins::default(),
        acknowledged_anchor: ContentPixelRect::default(),
    }
}

/// A launcher bound to its first allocation, 4 by 2, with two granted ids.
/// Nothing is painted here, so there is no picture memory to lend.
fn bound(name: &str) -> crate::ShellConnection {
    let path = std::env::temp_dir().join(format!("shell-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let profile = Profile {
        role: "launcher",
        revision: 19,
        capabilities: LAUNCHER,
        limits_published: true,
    };
    let mut limits = ContentLimits::prototype(GRANT);
    limits.max_resource_ids = 2;
    limits.max_live_resources = 2;
    let granted = limits.clone();
    let peer = std::thread::spawn(move || Peer::handshake_with_limits(listener, profile, granted));
    let mut pipeline = Pipeline::connect(&path, PipelineLimits::default(), WAIT).unwrap();
    let (tag, root) = pipeline.attach(b"supplied", b"launcher").unwrap();
    pipeline.wait(tag, Instant::now() + WAIT).unwrap();
    let options = ShellClientOptions::launcher_pull(WAIT);
    let mut connection = crate::ShellConnection::from_attached(pipeline, root, options).unwrap();
    drop(peer.join().unwrap());
    std::fs::remove_file(path).unwrap();

    let a = allocation(5, 4, 2);
    connection.wire.pull = Some(Panel {
        pair: None,
        launcher: Some(Launcher {
            limits: Box::new(limits),
            scale: scale(&a),
            read: None,
            names: BTreeMap::new(),
            offered: None,
        }),
        fid: root,
        loans: PanelLoans::default(),
        binding: binding(&a),
        topology: TOPOLOGY,
        number: 0,
        write: None,
        phase: Phase::Free,
    });
    connection
}

fn refused(wire: &FileWire, id: u64, generation: u64) {
    let (_, launcher) = wire.launcher().unwrap();
    assert!(!launcher.available(picture(id, generation)));
}

/// Lend one picture through every receipt. Returns what may be registered.
fn lend(
    wire: &mut FileWire,
    id: u64,
    generation: u64,
    accepted: bool,
) -> Option<(ContentResourceId, u64)> {
    let resource = picture(id, generation);
    assert!(wire.launcher_free() && wire.launcher().unwrap().1.available(resource));
    wire.launcher_send(resource).unwrap();
    let panel = wire.pull.as_mut().unwrap();
    let Phase::Request(frame) = panel.phase else {
        panic!("not offered")
    };
    panel.phase.notice(100, &frame.request(101)).unwrap();
    panel.phase = Phase::Release(frame, !accepted);
    if accepted {
        panel.launcher.as_mut().unwrap().accepted().unwrap();
    }
    panel
        .phase
        .notice(102, &frame.return_loan(103, !accepted))
        .unwrap();
    // The write reply is still owed.
    assert!(wire.launcher_settle().is_none() && !wire.launcher_free());
    let panel = wire.pull.as_mut().unwrap();
    let tag = panel.write.unwrap();
    assert!(panel.reply(tag, &Reply::Write(128)).unwrap());
    let settled = wire.launcher_settle();
    assert!(wire.launcher_free());
    settled
}

fn give_back(wire: &mut FileWire, id: u64, generation: u64) {
    let released = ContentResourceReleased {
        grant: GRANT,
        resource: picture(id, generation),
        reason: 0,
    };
    let item = Inbound::Content(
        TransactionId::from_raw(9),
        ShellContentRecord::ResourceReleased(released),
    );
    wire.pull.as_mut().unwrap().observe(&item).unwrap();
}

#[test]
fn exact_launcher_offer_only() {
    let options = ShellClientOptions::launcher_pull(WAIT);
    let mut negotiated = ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision: 19,
            connection_epoch: 41,
            capabilities: 0x1000_09a0,
            max_descriptors: 1,
            max_label_bytes: 1,
            max_pending_activations: 1,
        },
        limits_published: true,
    };
    assert!(options.validate_role("launcher").is_ok());
    for role in ["bar", "dock", "edge"] {
        assert!(options.validate_role(role).is_err());
    }
    options.validate_welcome(false, true, &negotiated).unwrap();
    for bit in 0..64 {
        negotiated.welcome.capabilities ^= 1 << bit;
        assert!(options.validate_welcome(false, true, &negotiated).is_err());
        let mut other = options;
        other.required_capabilities = negotiated.welcome.capabilities;
        negotiated.welcome.capabilities ^= 1 << bit;
        assert!(other.validate_welcome(false, true, &negotiated).is_err());
    }
    for revision in [18, 20] {
        negotiated.welcome.selected_revision = revision;
        assert!(options.validate_welcome(false, true, &negotiated).is_err());
    }
    negotiated.welcome.selected_revision = 19;
    negotiated.limits_published = false;
    assert!(options.validate_welcome(false, true, &negotiated).is_err());
}

#[test]
fn picture_names_only_go_forward() {
    let mut connection = bound("launcher-names");
    let wire = &mut connection.wire;
    refused(wire, 0, 1);
    refused(wire, 4, 0);
    refused(wire, 4, 2);
    assert_eq!(lend(wire, 4, 1, true), Some((picture(4, 1), 1)));
    // Held, then given back.
    refused(wire, 4, 2);
    give_back(wire, 4, 9);
    refused(wire, 4, 2);
    give_back(wire, 4, 1);
    refused(wire, 4, 1);
    refused(wire, 4, 3);
    // A cancelled picture is never registered, but its generation is spent.
    assert_eq!(lend(wire, 4, 2, false), None);
    refused(wire, 4, 2);
    assert_eq!(lend(wire, 4, 3, true), Some((picture(4, 3), 3)));
    refused(wire, 3, 1);
    assert_eq!(lend(wire, 5, 1, true), Some((picture(5, 1), 4)));
    give_back(wire, 4, 3);
    // Session granted two ids.
    refused(wire, 6, 1);
}

#[test]
fn the_source_follows_only_the_same_place() {
    let mut connection = bound("launcher-place");
    let wire = &mut connection.wire;
    lend(wire, 1, 1, true).unwrap();
    let next = allocation(6, 2, 4);
    assert!(wire.launcher_same_place(&next, TOPOLOGY));
    assert!(!wire.launcher_same_place(&next, TOPOLOGY + 1));
    let changes: [fn(&mut ContentAllocationResult); 5] = [
        |a| a.output.id = 3,
        |a| a.output.generation = 8,
        |a| a.scale_generation = 2,
        |a| a.scale_numerator = 2,
        |a| a.scale_denominator = 2,
    ];
    for change in changes {
        let mut a = next.clone();
        change(&mut a);
        assert!(!wire.launcher_same_place(&a, TOPOLOGY));
    }
    assert!(wire.launcher_shows(picture(1, 1), allocation(5, 4, 2).allocation));
    for right in [false, true] {
        wire.launcher_rebind(&next).unwrap();
        assert!(!wire.launcher_free());
        let panel = wire.pull.as_mut().unwrap();
        let tag = panel.launcher.as_ref().unwrap().read.unwrap();
        let mut discovery = binding(&next).discovery(TOPOLOGY);
        discovery[87] ^= u8::from(!right);
        assert_eq!(panel.reply(tag, &Reply::Read(discovery)).is_ok(), right);
        if !right {
            panel.launcher.as_mut().unwrap().read = None;
        }
    }
    // Numbers go on. The old picture belongs to the old allocation.
    assert!(!wire.launcher_shows(picture(1, 1), next.allocation));
    assert_eq!(lend(wire, 2, 1, true), Some((picture(2, 1), 2)));
    assert!(wire.launcher_shows(picture(2, 1), next.allocation));
}

/// No request can be queued. Nothing may change.
#[test]
fn a_full_pipeline_refuses_without_a_trace() {
    let mut connection = bound("launcher-full");
    let wire = &mut connection.wire;
    let fid = wire.pull.as_ref().unwrap().fid;
    while wire.pipeline.lopen(fid, 0).is_ok() {}
    assert!(wire.launcher_send(picture(1, 1)).is_err());
    assert!(wire.launcher_rebind(&allocation(6, 2, 4)).is_err());
    let (panel, launcher) = wire.launcher().unwrap();
    assert!(panel.number == 0 && panel.write.is_none() && launcher.names.is_empty());
    assert!(wire.launcher_free());
    assert_eq!(
        wire.launcher_allocation(),
        Some(allocation(5, 4, 2).allocation)
    );
}

/// ResourceReleased arrives before the write reply: the picture is gone.
#[test]
fn a_release_can_overtake_the_write_reply() {
    let mut connection = bound("launcher-overtaken");
    let wire = &mut connection.wire;
    wire.launcher_send(picture(1, 1)).unwrap();
    let panel = wire.pull.as_mut().unwrap();
    panel.launcher.as_mut().unwrap().accepted().unwrap();
    panel.phase = Phase::Released;
    give_back(wire, 1, 1);
    let panel = wire.pull.as_mut().unwrap();
    let tag = panel.write.unwrap();
    assert!(panel.reply(tag, &Reply::Write(128)).unwrap());
    assert_eq!(wire.launcher_settle(), None);
    assert!(wire.launcher_free());
    assert_eq!(lend(wire, 1, 2, true), Some((picture(1, 2), 2)));
}
