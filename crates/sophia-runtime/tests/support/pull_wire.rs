//! The two authenticated roles must keep the same byte contract even when
//! the channel, connection and grant have unrelated identities.
use crate::private_transfer::Target;
use crate::private_transfer::{Request, Scope, wire::*};
use sophia_9p::Errno;
use sophia_protocol::{ContentGrant, ContentReason, Size};
use sophia_protocol::{SurfaceId, shell_files::*};

const BAR: &str = include_str!("../../../../protocol/golden/sophia-shell-pull-v1.tsv");
const WINDOW: &str = include_str!("../../../../protocol/golden/sophia-window-pull-v1.tsv");

fn records(text: &str) -> [Vec<u8>; 4] {
    let mut lines = text.lines();
    let rows = ["SP1D", "SP1O", "SP1Q", "SP1R"].map(|name| {
        let (label, hex) = lines.next().unwrap().split_once('\t').unwrap();
        assert_eq!(label, name);
        (0..hex.len())
            .step_by(2)
            .map(|n| u8::from_str_radix(&hex[n..n + 2], 16).unwrap())
            .collect()
    });
    assert!(lines.next().is_none());
    rows
}

#[test]
fn both_roles_use_one_offer_and_settlement_codec() {
    let id = SurfaceId::new(1, 1);
    for (text, target, epochs, site, route, height, serial, frame, seq) in [
        (
            BAR,
            Target::Component(id),
            [41, 41, 41],
            [1, 1],
            [1, 1],
            24,
            1,
            1,
            9,
        ),
        (
            WINDOW,
            Target::Window(id),
            [41, 42, 43],
            [7, 1],
            [43, 42],
            512,
            4,
            2,
            4,
        ),
    ] {
        let [d, o, q, r] = records(text);
        let scope = Scope {
            connection: epochs[0],
            grant: epochs[1],
            channel: epochs[2],
            target,
        };
        let size = Size {
            width: 1920,
            height,
        };
        let description = std::iter::once((site, route, size));
        assert_eq!(discovery(true, epochs, 1, description), d);
        let offer = Submission::decode(&o, true, epochs, serial).unwrap();
        assert_eq!((offer.allocation, offer.output), (site, route));
        let layout = offer.layout(frame, size).unwrap();
        assert_eq!((layout.frame, layout.size), (frame, size));
        assert_eq!((layout.stride, layout.format), (7680, 1));
        let bytes = match target {
            Target::Component(_) => 184_320,
            Target::Window(_) => 3_932_160,
        };
        let loan = offer.loan;
        assert_eq!(
            (loan.number, loan.resource.id, loan.resource.generation),
            (frame, 1, frame)
        );
        let request = Request {
            frame,
            area: offer.damage,
            bytes,
        };
        assert_eq!(loan.event(true, scope, seq, Ok(request)), q);
        let grant = ContentGrant {
            connection_epoch: scope.connection,
            content_grant_epoch: scope.grant,
        };
        let status = loan.status(grant, ContentReason::None, bytes as u64);
        let header = ShellFileHeader {
            kind: ShellFileKind::ResourceStatus,
            connection_epoch: scope.connection,
            submission_id: 0,
            sequence: seq + 1,
        };
        let body = encode_shell_file_resource_status(header, &status);
        let body = body.unwrap();
        assert_eq!(body.len(), 88);
        assert_eq!(decode_shell_file_resource_status(&body).unwrap(), status);
        assert_eq!(
            loan.event(true, scope, seq + 2, Err(ContentReason::None)),
            r
        );
    }
}

#[test]
fn stale_binding_or_legacy_stream_never_starts_intake() {
    let [_, window, _, _] = records(WINDOW);
    let epochs = [41, 42, 43];
    for changed in [[40, 42, 43], [41, 41, 43], [41, 42, 42], [41; 3]] {
        assert!(matches!(
            Submission::decode(&window, true, changed, 4),
            Err(Errno::ESTALE)
        ));
    }
    assert!(matches!(
        Submission::decode(&window, true, epochs, 3),
        Err(Errno::ESTALE)
    ));
    assert!(Submission::decode(&window, false, epochs, 4).is_err());
    for offset in [0, 4, 32, 40, 48, 104, 108] {
        let mut broken = window.clone();
        let width = if (32..56).contains(&offset) { 8 } else { 4 };
        broken[offset..offset + width].fill(0);
        assert!(Submission::decode(&broken, true, epochs, 4).is_err());
    }
    assert!(Submission::decode(&window[..127], true, epochs, 4).is_err());
    let offer = Submission::decode(&window, true, epochs, 4).unwrap();
    assert!(
        offer
            .layout(
                2,
                Size {
                    width: 1920,
                    height: 24
                }
            )
            .is_err()
    );
}

#[test]
fn popout_uses_a_second_binding_on_the_same_source() {
    let [d, o, q, r] = records(include_str!(
        "../../../../protocol/golden/sophia-shell-pull-popout-v1.tsv"
    ));
    let epochs = [41, 42, 43];
    let output = [8, 3];
    let bar = Size {
        width: 1920,
        height: 24,
    };
    let popout = Size {
        width: 340,
        height: 280,
    };
    let sites = [([1, 1], output, bar), ([2, 1], output, popout)];
    assert_eq!(discovery(true, epochs, 5, sites.into_iter()), d);
    let offer = Submission::decode(&o, true, epochs, 5).unwrap();
    assert_eq!((offer.allocation, offer.output), ([2, 1], output));
    assert!(offer.layout(1, bar).is_err());
    assert_eq!(offer.layout(1, popout).unwrap().stride, 1360);
    let scope = Scope {
        connection: 41,
        grant: 42,
        channel: 43,
        target: Target::Component(SurfaceId::new(1, 1)),
    };
    let loan = offer.loan;
    assert_eq!(
        (loan.number, loan.resource.id, loan.resource.generation),
        (2, 3, 1)
    );
    let request = Request {
        frame: 1,
        area: offer.damage,
        bytes: 380800,
    };
    assert_eq!(loan.event(true, scope, 12, Ok(request)), q);
    assert_eq!(loan.event(true, scope, 14, Err(ContentReason::None)), r);
}
