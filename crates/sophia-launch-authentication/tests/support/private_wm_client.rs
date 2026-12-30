//! A single-window policy fixture on the SDK's already authenticated 9P root.
use sophia_9p_client::{
    pipeline::{Pipeline, Reply},
    records::{Fid, Tag},
};
use sophia_headless_wm_test::{CAPS, identity};
use sophia_protocol::{wm_files::*, *};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub(super) fn scene() -> PolicySceneSnapshot {
    let output = OutputId::from_raw(1);
    let bounds = Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    PolicySceneSnapshot {
        generation: 7,
        active_output: output,
        outputs: vec![PolicyOutputSnapshot {
            policy_key: None,
            output,
            generation: 1,
            focus: None,
            bounds,
            work_area: bounds,
        }],
        surfaces: vec![PolicySurfaceSnapshot {
            surface: SurfaceId::new(3, 1),
            generation: 8,
            current_output: Some(output),
            kind: PolicySurfaceKind::Dialog,
            capabilities: LayoutNodeCapabilities::STANDARD_TOPLEVEL,
            constraints: SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            exact_size: None,
            requested_state: PolicyPresentationState::default(),
            current_state: PolicyPresentationState::default(),
            transient_owner: None,
            geometry: bounds,
        }],
        session_operations: vec![],
    }
}

struct Files<'a> {
    pipe: &'a mut Pipeline,
    root: Fid,
    deadline: Instant,
}

impl Files<'_> {
    fn finish(&mut self, tag: Tag) -> Reply {
        self.pipe.wait(tag, self.deadline).unwrap()
    }

    fn open(&mut self, name: &[u8], flags: u32) -> Fid {
        let (tag, fid) = self.pipe.walk(self.root, &[name]).unwrap();
        assert!(matches!(self.finish(tag), Reply::Walk(qids) if qids.len() == 1));
        let tag = self.pipe.lopen(fid, flags).unwrap();
        assert!(matches!(self.finish(tag), Reply::Lopen { .. }));
        fid
    }

    fn close(&mut self, fid: Fid) {
        let tag = self.pipe.clunk(fid).unwrap();
        assert!(matches!(self.finish(tag), Reply::Clunk));
    }

    fn read(&mut self, fid: Fid, offset: u64) -> Vec<u8> {
        let tag = self.pipe.read(fid, offset, 4096).unwrap();
        let Reply::Read(bytes) = self.finish(tag) else {
            panic!("read refused")
        };
        assert!(!bytes.is_empty());
        bytes
    }

    fn object(&mut self, name: &[u8]) -> Vec<u8> {
        let fid = self.open(name, 0);
        let bytes = self.read(fid, 0);
        self.close(fid);
        bytes
    }

    fn write(&mut self, fid: Fid, bytes: &[u8]) {
        let tag = self.pipe.write(fid, 0, bytes).unwrap();
        assert!(matches!(self.finish(tag), Reply::Write(n) if n as usize == bytes.len()));
    }
}

struct Peer<'a> {
    files: Files<'a>,
    epoch: u64,
    events: Fid,
    submit: Fid,
    ack: Fid,
    offset: u64,
    queued: VecDeque<Vec<u8>>,
}

impl Peer<'_> {
    fn next(&mut self, kind: WmFileKind) -> Vec<u8> {
        if self.queued.is_empty() {
            let bytes = self.files.read(self.events, self.offset);
            self.offset += bytes.len() as u64;
            let mut rest = bytes.as_slice();
            while !rest.is_empty() {
                let n = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
                assert!(n >= WM_FILE_HEADER_BYTES);
                self.queued.push_back(rest[..n].to_vec());
                rest = &rest[n..];
            }
        }
        let bytes = self.queued.pop_front().unwrap();
        let header = decode_wm_file_record(&bytes, WmFileClass::Event)
            .unwrap()
            .header;
        assert_eq!(header.kind, kind);
        assert_eq!(header.connection_epoch, self.epoch);
        bytes
    }

    fn acknowledge(&mut self, bytes: &[u8]) {
        let header = decode_wm_file_record(bytes, WmFileClass::Event)
            .unwrap()
            .header;
        let mut ack = self.epoch.to_le_bytes().to_vec();
        ack.extend(header.sequence.to_le_bytes());
        self.files.write(self.ack, &ack);
    }

    fn send(&mut self, bytes: Vec<u8>) {
        let header = decode_wm_file_record(&bytes, WmFileClass::Candidate)
            .unwrap()
            .header;
        let fid = self.files.open(b"transaction", 2);
        self.files.write(fid, &bytes);
        let mut submit = self.epoch.to_le_bytes().to_vec();
        submit.extend(header.submission_id.to_le_bytes());
        submit.extend((bytes.len() as u32).to_le_bytes());
        submit.extend(0u32.to_le_bytes());
        self.files.write(self.submit, &submit);
        let receipt = self.next(WmFileKind::Submitted);
        let accepted = decode_wm_file_submitted(&receipt).unwrap();
        assert_eq!(accepted.submission_id, header.submission_id);
        assert_eq!(accepted.candidate_kind, header.kind);
        self.acknowledge(&receipt);
        self.files.close(fid);
    }
}

pub(super) fn layout(connection: &mut sophia_launch_client::Authenticated, policy: &[u8]) {
    use WmFileKind as Kind;
    let mut files = Files {
        pipe: &mut connection.role,
        root: connection.root,
        deadline: Instant::now() + Duration::from_secs(8),
    };
    assert_eq!(
        files.object(b"api"),
        b"sophia-wm-files version=1 output_transport=9p2000.L\n"
    );
    let (tag, fid) = files.pipe.walk(files.root, &[b"policy"]).unwrap();
    assert!(matches!(files.finish(tag), Reply::Walk(qids) if qids.len() == 1));
    let tag = files.pipe.lopen(fid, 1).unwrap();
    assert!(matches!(files.finish(tag), Reply::Error(_)));
    files.close(fid);
    let fid = files.open(b"policy", 0);
    assert_eq!(files.read(fid, 0), policy);
    let tag = files.pipe.read(fid, policy.len() as u64, 1).unwrap();
    assert!(matches!(files.finish(tag), Reply::Read(bytes) if bytes.is_empty()));
    files.close(fid);
    let limits = files.object(b"limits");
    let epoch = decode_wm_file_record(&limits, WmFileClass::Object)
        .unwrap()
        .header
        .connection_epoch;
    assert_eq!(
        decode_wm_file_limits(&limits).unwrap(),
        WmFileLimits {
            capability_ceiling: CAPS,
            profile_required: true,
        }
    );
    let mut peer = Peer {
        epoch,
        events: files.open(b"events", 0),
        submit: files.open(b"submit", 1),
        ack: files.open(b"ack", 1),
        files,
        offset: 0,
        queued: VecDeque::new(),
    };
    let header = |kind, submission_id| WmFileHeader {
        kind,
        submission_id,
        connection_epoch: epoch,
        sequence: 0,
    };
    peer.send(
        encode_wm_file_negotiate(
            header(Kind::Negotiate, 1),
            WmFileNegotiationOffer {
                required_capabilities: CAPS,
                optional_capabilities: 0,
            },
        )
        .unwrap(),
    );
    let selected = peer.next(Kind::Negotiated);
    assert_eq!(decode_wm_file_negotiated(&selected).unwrap(), CAPS);
    peer.acknowledge(&selected);
    // This fixture's entire policy is a width divisor. Only a matching
    // activation can promote the prepared candidate to layout input.
    let mut prepared = None;
    let mut active = None;
    for (id, request, answer) in [
        (2, Kind::ProfilePrepare, Kind::ProfilePrepared),
        (3, Kind::ProfileActivate, Kind::ProfileActive),
    ] {
        let bytes = peer.next(request);
        let command = decode_wm_file_profile_command(&bytes, request, CAPS).unwrap();
        assert_eq!(command.identity, identity(epoch, policy));
        if request == Kind::ProfilePrepare {
            let divisor = std::str::from_utf8(policy).unwrap().parse::<i32>().unwrap();
            assert!(divisor > 0);
            prepared = Some((command.identity, divisor));
        } else {
            let (candidate, divisor) = prepared.take().unwrap();
            assert_eq!(candidate, command.identity);
            active = Some(divisor);
        }
        peer.acknowledge(&bytes);
        peer.send(
            encode_wm_file_profile_completion(
                header(answer, id),
                PolicyProfileCompletion {
                    transaction: command.transaction,
                    identity: command.identity,
                    outcome: PolicyProfileOutcome::Accepted,
                },
                CAPS,
            )
            .unwrap(),
        );
    }
    let config = WmFileConfiguration {
        transaction: TransactionId::from_raw(10),
        configuration: PolicyConfiguration {
            action_lifecycles: vec![],
            connection_epoch: epoch,
            generation: epoch + 1,
            actions: vec![],
            chrome: WmChromePolicy::default(),
        },
    };
    peer.send(encode_wm_file_configuration(header(Kind::Configuration, 4), &config, CAPS).unwrap());
    let bytes = peer.next(Kind::ConfigurationOutcome);
    let configured = decode_wm_file_configuration_outcome(&bytes, CAPS).unwrap();
    assert_eq!(configured.transaction, config.transaction);
    assert_eq!(configured.generation, config.configuration.generation);
    assert_eq!(configured.outcome, PolicyProjectionOutcome::Committed);
    peer.acknowledge(&bytes);

    let bytes = peer.next(Kind::Cycle);
    let cycle = decode_wm_file_cycle(&bytes, CAPS).unwrap();
    let snapshot = decode_wm_file_snapshot(&peer.files.object(b"snapshot"), CAPS).unwrap();
    assert_eq!(snapshot.transaction, cycle.snapshot_transaction);
    let scene = snapshot.snapshot.scene;
    assert_eq!(scene.generation, cycle.request.scene_generation);
    assert_eq!(
        cycle.request.policy_generation,
        config.configuration.generation
    );
    peer.acknowledge(&bytes);
    let surface = &scene.surfaces[0];
    let mut geometry = surface.geometry;
    geometry.width /= active.expect("profile activation before projection");
    let proposal = PolicyProjectionProposal {
        transaction: TransactionId::from_raw(20),
        connection_epoch: epoch,
        request_id: cycle.request.request_id,
        base_generation: scene.generation,
        active_output: scene.active_output,
        outputs: vec![PolicyOutputProjection {
            output: scene.active_output,
            focus: Some(surface.surface),
            placements: vec![PolicySurfacePlacement {
                surface: surface.surface,
                surface_generation: surface.generation,
                geometry,
                requested_size: None,
                crop: None,
                transform: PolicyTransform::Identity,
                presentation: PolicyPresentationState::default(),
            }],
        }],
        presentation: None,
        output_launch_contexts: vec![],
        launch_contexts: vec![],
        translation_groups: vec![],
        tab_groups: vec![],
        indicators: vec![],
        indicator_steps: vec![],
        output_statuses: vec![],
    };
    peer.send(encode_wm_file_projection(header(Kind::Projection, 5), &proposal, CAPS).unwrap());
    let bytes = peer.next(Kind::ProjectionOutcome);
    let outcome = decode_wm_file_projection_outcome(&bytes, CAPS).unwrap();
    assert_eq!(outcome.request_id, proposal.request_id);
    assert_eq!(outcome.transaction, proposal.transaction);
    assert_eq!(outcome.scene_generation, scene.generation);
    assert_eq!(outcome.outcome, PolicyProjectionOutcome::Committed);
    peer.acknowledge(&bytes);
}
