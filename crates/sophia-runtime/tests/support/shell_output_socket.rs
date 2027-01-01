//! Real 9P submissions and journal reads, with role selection supplied.
//! No physical pixel source is needed to acquire a bar and open a stream.
use super::*;
use crate::shell_transport::outbox::tests::files::Peer;
use crate::{ContentAllocationSnapshot, ShellSessionTransport};
use sophia_protocol::{
    ContentAllocationId, ContentAllocationRequest, ContentLogicalRect, ContentPixelRect,
    ContentReason,
};
use wire::allocation::{BoundRecord, decode_result, encode_request};
use wire::frame::BoundFrame;

fn output(id: u64) -> ContentOutputId {
    ContentOutputId { id, generation: 1 }
}

fn facts(generation: u64, count: u64) -> ContentOutputFacts {
    ContentOutputFacts {
        grant: GRANT,
        facts_generation: generation,
        outputs: (1..=count)
            .map(|id| ContentOutputFactsEntry {
                output: output(id),
                local_width: 8192,
                local_height: 2160,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            })
            .collect(),
    }
}

fn bar(id: u64, width: u32, height: u32) -> ContentAllocationSnapshot {
    ContentAllocationSnapshot {
        native_opening: None,
        output: output(id),
        allocation: ContentAllocationId { id, generation: 1 },
        scale_generation: 1,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: Default::default(),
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
        parent: Default::default(),
        anchor_parent_rect: Default::default(),
        allowed_reservation_extent: height,
    }
}

fn request(id: u64, snapshot: &ContentAllocationSnapshot, binding_generation: u64) -> BoundRecord {
    BoundRecord {
        binding_generation,
        value: ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(100 + id),
            record: ShellContentRecord::AllocationRequest(ContentAllocationRequest {
                grant: GRANT,
                output: snapshot.output,
                allocation_request_id: id,
                operation: 1,
                role: 1,
                edge: 1,
                prior: Default::default(),
                parent: Default::default(),
                parent_presentation_epoch: 0,
                anchor_parent_rect: Default::default(),
                desired_width: snapshot.logical.width,
                desired_height: snapshot.logical.height,
                margins: Default::default(),
            }),
        },
    }
}

struct Wire {
    host: ShellSessionTransport,
    peer: Peer,
    path: std::path::PathBuf,
}
impl Drop for Wire {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.path);
    }
}

impl Wire {
    fn start(extensions: u64) -> Self {
        let (mut export, _) = selected(extensions);
        export.attached = false;
        let path =
            std::env::temp_dir().join(format!("sophia-r22-{}-{extensions}", std::process::id()));
        let mut host = ShellSessionTransport::bind_for_supervised_uid(
            &path,
            rustix::process::getuid().as_raw(),
        )
        .unwrap();
        let state = &mut host.state;
        state
            .reserve_output_bars(
                &mut host.content_epochs,
                export.content_limits.clone().unwrap(),
            )
            .unwrap();
        state.content_limits = state.reserved_limits.take();
        state.connection_epoch = GRANT.connection_epoch;
        state.content_grant = Some(GRANT);
        state.capabilities = export.capabilities;
        // As in production, r22 uses the retained SFT submission envelope.
        let peer = Peer::attach_export(state, export, SHELL_FRAME_REVISION);
        let mut wire = Self { host, peer, path };
        wire.publish(7, 2);
        wire.peer
            .drive(&mut wire.host.state, |raw| raw.open(8, b"pixel-pull-v1", 2));
        wire.discovery(&[]);
        wire
    }

    /// A late commit from a retired stream. Routing can reject the stale
    /// binding without looking up the picture or starting a transfer.
    fn refuse_retired_commit(
        &mut self,
        bar: &ContentAllocationSnapshot,
        old: ShellFrameStreamKey,
        binding_generation: u64,
        now_msec: u64,
    ) {
        use sophia_protocol::{
            ContentCandidate, ContentPlacement, ContentResourceId, ContentSurface,
        };
        let transaction = TransactionId::from_raw(401);
        let late = wire::frame::BoundCommit {
            binding_generation,
            commit: ShellFrameCommit {
                transaction,
                candidate: ContentCandidate {
                    grant: old.grant,
                    candidate_generation: 1,
                    output: old.output,
                    facts_generation: 0,
                    pacing_permit: old.stream_id,
                    interaction_generation: 1,
                    surfaces: vec![ContentSurface {
                        allocation: old.allocation,
                        scale_generation: bar.scale_generation,
                        role: bar.role,
                        edge: bar.edge,
                        margins: bar.margins,
                        reservation_extent: bar.allowed_reservation_extent,
                        parent_surface_index: u16::MAX,
                        anchor_parent_rect: bar.anchor_parent_rect,
                    }],
                    placements: vec![ContentPlacement {
                        resource: ContentResourceId {
                            id: 1,
                            generation: 1,
                        },
                        surface_index: 0,
                        destination_x_px: 0,
                        destination_y_px: 0,
                    }],
                    targets: vec![],
                },
                image: None,
                retire: None,
            },
            targets: vec![],
        };
        let limits = crate::panel_r20::r20_limits(
            self.host.connection().content_limits().unwrap(),
            Default::default(),
        );
        self.peer
            .submit(&mut self.host.state, ShellFileKind::FrameCommit, |h| {
                wire::frame::encode_commit(h, &limits, &late).unwrap()
            });
        assert_eq!(
            self.host.service_content_candidates(&[], now_msec).unwrap(),
            1
        );
        let result = decode_panel_frame_record(
            &self.event(),
            ShellFileClass::Event,
            SHELL_FRAME_REVISION,
            SHELL_FILE_MAX_CANDIDATE_BYTES,
        )
        .unwrap();
        assert_eq!(
            result,
            ShellFrameRecord::Refused {
                transaction,
                grant: GRANT,
                output: old.output,
                stream_id: old.stream_id,
                candidate_generation: 1,
                request_kind: ShellFileKind::FrameCommit,
                reason: ContentReason::Stale as u16,
            }
        );
    }

    fn event(&mut self) -> Vec<u8> {
        assert!(Peer::drain(&mut self.host.state));
        let event = self.peer.read(&mut self.host.state, 1).pop().unwrap();
        self.peer.ack(&mut self.host.state, &event);
        event
    }

    fn publish(&mut self, generation: u64, count: u64) {
        self.host
            .connection()
            .publish_content_output_bindings(
                TransactionId::from_raw(generation),
                &facts(generation, count),
                |_| OutputEligibility::Eligible,
            )
            .unwrap();
        for object in [ShellFileKind::Outputs, ShellFileKind::OutputBindings] {
            let event =
                decode_shell_file_object_published_at_revision(&self.event(), REVISION).unwrap();
            assert_eq!((event.object, event.generation), (object, generation));
        }
    }

    fn discovery(&mut self, bindings: &[u64]) {
        let count = bindings.len();
        let data = self.peer.drive(&mut self.host.state, |raw| raw.read(8, 0));
        assert_eq!(data.len(), 40 + count * 64);
        let found = wire::discovery::decode(&data, false).unwrap();
        assert_eq!(found.grant, GRANT);
        assert_eq!(found.targets.len(), count);
        for (i, target) in found.targets.iter().enumerate() {
            assert_eq!(target.output, output(i as u64 + 1));
            assert_eq!(target.binding_generation, bindings[i]);
        }
    }

    fn acquire(
        &mut self,
        id: u64,
        snapshot: &ContentAllocationSnapshot,
        binding: u64,
        expect_budget: bool,
    ) {
        let req = request(id, snapshot, binding);
        self.peer.submit(
            &mut self.host.state,
            ShellFileKind::AllocationRequest,
            |h| encode_request(h, &req).unwrap(),
        );
        assert_eq!(
            self.host
                .service_content_allocation_requests(&[], 1)
                .unwrap(),
            1
        );
        self.host
            .grant_content_allocation(id, snapshot.clone(), &[])
            .unwrap();
        let reply = decode_result(&self.event()).unwrap();
        assert_eq!(reply.binding_generation, req.binding_generation);
        assert_eq!(reply.value.transaction, req.value.transaction);
        let ShellContentRecord::AllocationResult(result) = reply.value.record else {
            panic!()
        };
        assert_eq!(result.output, snapshot.output);
        assert_eq!(result.allocation_request_id, id);
        if expect_budget {
            assert_eq!(
                (result.status, result.reason),
                (2, ContentReason::Budget as u16)
            );
        } else {
            assert_eq!((result.status, result.reason), (1, 0));
            assert_eq!(result.allocation, snapshot.allocation);
        }
    }

    fn open(
        &mut self,
        snapshot: &ContentAllocationSnapshot,
        binding: u64,
        now_msec: u64,
    ) -> ShellFrameStreamKey {
        let key = ShellFrameStreamKey {
            grant: GRANT,
            output: snapshot.output,
            allocation: snapshot.allocation,
            facts_generation: 0,
            stream_id: binding,
        };
        let tx = TransactionId::from_raw(200 + binding);
        let open = BoundFrame {
            record: ShellFrameRecord::Open {
                transaction: tx,
                key,
            },
            binding_generation: binding,
        };
        self.peer
            .submit(&mut self.host.state, ShellFileKind::FrameStreamOpen, |h| {
                wire::frame::encode(h, &open).unwrap()
            });
        assert_eq!(
            self.host.service_content_candidates(&[], now_msec).unwrap(),
            1
        );
        let opened = wire::frame::decode(&self.event(), ShellFileClass::Event).unwrap();
        assert_eq!(opened.binding_generation, binding);
        assert!(
            matches!(opened.record,ShellFrameRecord::Opened{transaction,key:got,..} if transaction==tx && got==key)
        );
        key
    }
}

#[test]
fn two_grants_and_streams_cross_the_socket_then_only_the_departing_bar_ends() {
    let mut w = Wire::start(0);
    // A full 2 MiB picture is admissible. The same width with one more row is not.
    w.acquire(1, &bar(1, 8192, 65), 1, true);
    w.discovery(&[]);
    let first = bar(1, 8192, 64);
    let second = bar(2, 5120, 24);
    w.acquire(2, &first, 1, false);
    w.acquire(3, &second, 2, false);
    w.discovery(&[1, 2]);
    w.open(&first, 1, 1);
    let old = w.open(&second, 2, 2);
    w.publish(8, 1);
    let key = w
        .host
        .connection()
        .content_output_bindings()
        .unwrap()
        .rows
        .iter()
        .find_map(|r| match r {
            OutputBindingRow::Retiring(key) => Some(*key),
            _ => None,
        })
        .unwrap();
    assert_eq!(key.output, output(2));
    let tx = TransactionId::from_raw(300);
    assert!(
        !w.host
            .connection()
            .settle_content_output_binding(tx, key, 3)
            .unwrap()
    );
    let end = decode_result(&w.event()).unwrap();
    assert_eq!(end.binding_generation, 2);
    let ShellContentRecord::AllocationResult(result) = end.value.record else {
        panic!()
    };
    assert_eq!(
        (result.allocation_request_id, result.status, result.reason),
        (0, 4, ContentReason::OutputLost as u16)
    );
    let closed = wire::frame::decode(&w.event(), ShellFileClass::Event).unwrap();
    assert_eq!(closed.binding_generation, 2);
    assert!(matches!(closed.record,ShellFrameRecord::Closed{ key,.. } if key.stream_id==2));
    assert!(
        w.host
            .connection()
            .settle_content_output_binding(tx, key, 4)
            .unwrap()
    );
    let fresh = decode_shell_file_object_published_at_revision(&w.event(), REVISION).unwrap();
    assert_eq!(
        (fresh.object, fresh.generation),
        (ShellFileKind::OutputBindings, 8)
    );
    w.discovery(&[1]);
    w.peer.quiet(&mut w.host.state);

    // m14. The same output returns to the same connection. Its new bar has
    // a fresh allocation and stream, even though its geometry is unchanged.
    w.publish(9, 2);
    let mut replacement = second.clone();
    replacement.allocation.id = 3;
    w.acquire(4, &replacement, 3, false);
    let live = w.open(&replacement, 3, 5);
    w.discovery(&[1, 3]);
    w.refuse_retired_commit(&second, old, key.binding_generation, 6);
    w.discovery(&[1, 3]);

    // A request on the new stream must still work after the refusal.
    let close = BoundFrame {
        binding_generation: 3,
        record: ShellFrameRecord::Close {
            transaction: TransactionId::from_raw(402),
            key: live,
        },
    };
    w.peer
        .submit(&mut w.host.state, ShellFileKind::FrameStreamClose, |h| {
            wire::frame::encode(h, &close).unwrap()
        });
    assert_eq!(w.host.service_content_candidates(&[], 7).unwrap(), 1);
    let closed = wire::frame::decode(&w.event(), ShellFileClass::Event).unwrap();
    assert_eq!(closed.binding_generation, 3);
    assert!(matches!(closed.record, ShellFrameRecord::Closed{key, ..} if key == live));
    w.peer.quiet(&mut w.host.state);
}

#[path = "shell_output_rollback.rs"]
mod rollback;
