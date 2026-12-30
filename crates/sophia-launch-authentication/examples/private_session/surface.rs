//! Prove that the launcher can allocate against the current output and catalog.
//! This stops before pixels, presentation, focus or activation.
use super::launch::Owner;
use sophia_protocol::{
    ContentAllocationId, ContentGrant, ContentLogicalRect, ContentMargins, ContentOutputFactsEntry,
    ContentOutputId, ContentPixelRect, NativeLauncherOpening, ShellApplicationCatalog,
    ShellApplicationDescriptor, ShellPersistentCatalog, TransactionId,
};
use sophia_runtime::{
    ContentAllocationSnapshot, ContentCandidateContext, ContentEpochRegistry,
    NativeLauncherCandidateContext, ShellComponentTransport,
};
use std::time::Instant;

pub(super) fn check(
    owner: &mut Owner,
    shell: &mut ShellComponentTransport,
    epochs: &mut ContentEpochRegistry,
    grant: ContentGrant,
) {
    let epoch = grant.connection_epoch;
    // Change the selectable row and the dimensions on restart.
    let (width, height) = match epoch {
        1 => (640, 360),
        2 => (480, 320),
        _ => unreachable!("only two successful launches"),
    };
    let output = ContentOutputId {
        id: 1,
        generation: epoch,
    };
    let catalog = ShellPersistentCatalog {
        catalog: ShellApplicationCatalog {
            connection_epoch: epoch,
            generation: epoch + 10,
            entries: [(1, "Editor"), (2, "Viewer")]
                .into_iter()
                .map(|(slot, label)| ShellApplicationDescriptor {
                    slot,
                    available: u64::from(slot) == epoch,
                    label: label.into(),
                    keywords: String::new(),
                })
                .collect(),
        },
        identities: Default::default(),
    };
    let opening = NativeLauncherOpening {
        grant,
        opening: epoch,
        output,
        catalog_generation: catalog.catalog.generation,
        state_revision: 1,
    };
    let facts_generation = epoch + 20;
    shell
        .publish_content_output_facts(
            epochs,
            TransactionId::from_raw(1),
            facts_generation,
            vec![ContentOutputFactsEntry {
                output,
                local_width: width,
                local_height: height,
                scale_generation: epoch,
                scale_numerator: 1,
                scale_denominator: 1,
            }],
        )
        .unwrap();
    shell
        .publish_catalog(epochs, TransactionId::from_raw(2), &catalog)
        .unwrap();
    shell
        .publish_native_launcher_opening(epochs, TransactionId::from_raw(3), opening)
        .unwrap();

    let start = Instant::now();
    let (_, request) = owner.until("launcher allocation request", |_| {
        shell
            .service_native_launcher_content(
                epochs,
                ContentCandidateContext {
                    output,
                    facts_generation,
                    interaction_generation: 1,
                    allocations: &[],
                },
                NativeLauncherCandidateContext {
                    opening,
                    state_revision: 1,
                    catalog: &catalog.catalog,
                },
                start.elapsed().as_millis() as u64,
            )
            .unwrap();
        shell.next_content_allocation_request(epochs)
    });
    assert_eq!((request.grant, request.output), (grant, output));
    assert_eq!((request.operation, request.role, request.edge), (1, 3, 1));
    assert_eq!(request.parent, ContentAllocationId::default());
    let height = height / 2;
    assert_eq!(
        (request.desired_width, request.desired_height),
        (width, height)
    );
    let surface = ContentAllocationSnapshot {
        native_opening: Some(opening.opening),
        output,
        allocation: ContentAllocationId {
            id: 1,
            generation: 1,
        },
        scale_generation: epoch,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 3,
        edge: 1,
        margins: ContentMargins::default(),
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
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: 0,
    };
    shell
        .grant_content_allocation(epochs, request.allocation_request_id, surface, &[])
        .unwrap();
    owner.until("launcher allocation acknowledgement", |_| {
        shell.poll_io(epochs).unwrap();
        if shell.output_pending() {
            return None;
        }
        shell.private_launcher_receipt().unwrap()
    });
    println!("SHELL allocated {epoch} {width}x{height}");
}
