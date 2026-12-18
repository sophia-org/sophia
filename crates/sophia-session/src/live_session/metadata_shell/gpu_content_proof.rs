//! Isolated hardware proof for the production shell GPU and content seams.
//!
//! A shell client runs inside the protected domain with a direct render-node
//! grant. It must request the one edge-anchored surface the parameters name,
//! within the proof's content limits, and submit as many candidates as the
//! parameters list outcomes. The proof answers each candidate synthetically;
//! it never acquires DRM master or claims native presentation. The pixels are
//! checked only as far as the selected [`ShellGpuProofPixels`] pattern says,
//! and no pattern proves GPU origin: the proof records the protected device
//! grant, and whether the client actually rendered on that device is shown by
//! the client's own adapter and render evidence, read by its verifier.
//! Client-specific expectations -- what a particular shell prints, which
//! adapter it selects, how it reacts to a failed render -- belong to that
//! client's own verifier, which reads the records emitted here.

use super::gpu::ShellGpuLaunchPolicy;
use sophia_backend_live::LiveRenderDeviceIdentitySnapshot;
use sophia_config::ShellGpuMode;
use sophia_protocol::{
    ContentAllocationId, ContentLogicalRect, ContentMargins, ContentOutputFactsEntry,
    ContentOutputId, ContentPixelRect, TransactionId,
};
use sophia_runtime::{
    ContentAllocationSnapshot, ContentCandidateContext, ContentEpochRegistry, ContentRenderBundle,
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainEvidence, ProtectionDomainRole,
    ProtectionDomainSpec, ProtectionPath, ShellComponentTransport, ShellContentAdmissionPolicy,
    ShellTransportConnection, ShellTransportError, SupervisedProcessKind, SupervisorCommand,
    SupervisorEvent,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod domain;
mod parameters;
pub use domain::exec_client;
pub use parameters::{
    SHELL_GPU_PROOF_BYTES_PER_PIXEL, SHELL_GPU_PROOF_DEFAULT_TIMEOUT,
    SHELL_GPU_PROOF_MAX_OUTPUT_EXTENT, SHELL_GPU_PROOF_MAX_RENDERS, SHELL_GPU_PROOF_MAX_TIMEOUT,
    SHELL_GPU_PROOF_MIN_TIMEOUT, ShellGpuContentProof, ShellGpuProofEnd, ShellGpuProofError,
    ShellGpuProofExtent, ShellGpuProofOutcome, ShellGpuProofPixels, ShellGpuProofSurface,
    shell_gpu_proof_content_limits,
};

/// Candidate intake across the proof's visits to the transport.
///
/// Each visit services one batch, which the transport owner bounds by its
/// negotiated `max_frames_per_service_tick` and output-queue room. The proof
/// adds no cap across visits: a fragmented candidate's Begin, chunks and End
/// may arrive on any number of visits, and a lifetime cap would strand its End
/// until the deadline. The proof's deadline bounds the whole run.
#[derive(Debug, Default)]
struct CandidateIntake {
    serviced: usize,
}

impl CandidateIntake {
    /// Service one owner-bounded batch once a frame permit exists; a
    /// candidate cannot begin without one.
    fn visit<E>(
        &mut self,
        permits_sent: u64,
        service: impl FnOnce() -> Result<usize, E>,
    ) -> Result<usize, E> {
        if permits_sent == 0 {
            return Ok(0);
        }
        let serviced = service()?;
        self.serviced = self.serviced.saturating_add(serviced);
        Ok(serviced)
    }
}

type Inventory = Vec<LiveRenderDeviceIdentitySnapshot>;

/// The client's only endpoint: a `sophia_shell_fs_v1` export over 9P2000.L.
pub(super) const FILE_SOCKET_ENV: &str = "SOPHIA_SHELL_9P_SOCKET";
/// The retired socket wire's variable. The proof refuses it rather than
/// ignoring it, so an operator cannot believe that wire was exercised.
pub(super) const RETIRED_SOCKET_ENV: &str = "SOPHIA_SHELL_SOCKET";
/// The wire named in the completion record, which verifiers check.
const WIRE: &str = "9p2000.L";

/// Run the proof its parameters describe. Parameters are validated before the
/// render inventory is read or any device is touched.
///
/// Only a final RendererFailed render proves lease retention across the
/// client's disconnect. A final PresentedSynthetic end state has not been
/// exercised on hardware; it remains unclaimed until a manual gate runs it.
pub fn run(proof: &ShellGpuContentProof) -> Result<(), Box<dyn std::error::Error>> {
    proof.run_for_component(sophia_config::ShellComponentRole::Descriptor)
}

impl ShellGpuContentProof {
    /// Use the selected component's authenticated attach on this isolated endpoint.
    pub fn run_for_component(
        &self,
        role: sophia_config::ShellComponentRole,
    ) -> Result<(), Box<dyn std::error::Error>> {
        run_with_inventory(self, role, |seat| {
            Ok(sophia_backend_live::snapshot_seat_render_inventory(seat)?)
        })
    }
}

fn run_with_inventory(
    proof: &ShellGpuContentProof,
    role: sophia_config::ShellComponentRole,
    inventory: impl FnOnce(&str) -> Result<Inventory, Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    proof.validate()?;
    let (principal, aname) = match role {
        sophia_config::ShellComponentRole::Descriptor => (7, "descriptor"),
        sophia_config::ShellComponentRole::Bar => {
            super::component_session::component_launch_identity(role)
                .ok_or("missing bar launch identity")?
        }
        _ => return Err("shell GPU proof supports only descriptor or bar".into()),
    };
    refuse_retired_socket(std::env::var_os(RETIRED_SOCKET_ENV).is_some())?;
    validate_input(&proof.client, "shell client")?;
    if let Some(config) = &proof.config {
        validate_input(config, "shell config")?;
    }
    let devices = inventory(&proof.seat)?;
    let matching = devices
        .iter()
        .filter(|device| device.node == proof.render_node)
        .collect::<Vec<_>>();
    let [device] = matching.as_slice() else {
        return Err("proof requires exactly one admitted render-node identity".into());
    };

    let directory = proof_directory()?;
    let mut owner = ShellComponentTransport::bind_for_supervised_uid(
        &directory,
        rustix::process::geteuid().as_raw(),
    )?;
    let mut epochs =
        ContentEpochRegistry::new(64 * 1024 * 1024).map_err(ShellTransportError::from)?;
    let socket = owner.socket_path().to_path_buf();
    let mut observation = [0_u8; 16];
    if rustix::rand::getrandom(&mut observation, rustix::rand::GetRandomFlags::empty())?
        != observation.len()
    {
        return Err("GPU proof observation identity was incomplete".into());
    }
    let observation = observation
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mut domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::MetadataShell])?
        .path(ProtectionPath::read_only(
            socket.parent().ok_or("shell socket lacks a parent")?,
        ))?
        .path(ProtectionPath::read_only(&proof.client))?;
    if let Some(config) = &proof.config {
        domain = domain.path(ProtectionPath::read_only(config))?;
    }
    let mut base = ProcessLaunchSpec::new(std::env::current_exe()?)
        .arg("sophia-shell-gpu-proof-exec")
        .arg(prefixed("--client=", proof.client.as_os_str()));
    for argument in &proof.client_args {
        base = base.arg(prefixed("--client-arg=", argument));
    }
    base = base
        .env(domain::OBSERVATION_ENV, &observation)
        .env(domain::NODE_DEV_ENV, device.device.to_string())
        .env(domain::NODE_INO_ENV, device.inode.to_string())
        .env(FILE_SOCKET_ENV, &socket)
        .env(
            "SOPHIA_SHELL_BAR_THICKNESS",
            proof.surface.thickness().to_string(),
        );
    if let Some(config) = &proof.config {
        base = base.env("SOPHIA_SHELL_CONFIG", config);
    }
    let base = base.process_group().protection_domain(domain);
    let policy = ShellGpuLaunchPolicy::new(ShellGpuMode::Direct, Some((**device).clone()))?;
    let (spec, gpu) = policy.prepare(&base, 1)?;
    let gpu = gpu.ok_or("direct proof produced no GPU grant evidence")?;
    require_expected_device(&gpu, proof.expected_device.as_deref())?;
    use crate::launch_authentication::startup::{Recipe, Startup};
    use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, Phase};
    let wake = sophia_wake::Wake::new()?;
    let factotum = super::super::SessionFactotum {
        agent: proof.factotum_agent.clone(),
        pam_helper: proof.factotum_pam_helper.clone(),
        pam_service: "sophia-lock".into(),
        user: std::env::var("LOGNAME").or_else(|_| std::env::var("USER"))?,
    };
    let (_authenticator, service) = super::super::lock_authenticator::start_session_authenticator(
        Some(&factotum),
        wake.notifier(),
    );
    let mut registry = sophia_runtime::NamespaceRegistry::new(1)?;
    let namespace = registry
        .create_namespace(
            sophia_protocol::NamespaceProfile::Confined,
            sophia_protocol::NamespaceCapabilities::NONE,
        )
        .id
        .raw();
    let namespaces = std::sync::Arc::new(std::sync::Mutex::new(registry));
    let mut launches = LaunchCoordinator::new(service, namespaces);
    let mut startup = Startup::new(
        ProcessSupervisor::new(SupervisedProcessKind::Shell, spec),
        SupervisorCommand::StartProcess {
            process: SupervisedProcessKind::Shell,
            delay: Duration::ZERO,
        },
        launches.endpoint(),
        Recipe {
            policy: LaunchPolicy {
                principal,
                namespace,
                audience: principal,
                role: ProtectionDomainRole::MetadataShell,
            },
            uname: b"shell".to_vec(),
            aname: aname.as_bytes().to_vec(),
        },
        Instant::now(),
    )?;
    let started = loop {
        let now = Instant::now();
        if let Err(error) = launches.poll(now) {
            startup.cancel(&mut launches, now, format!("proof launch: {error:?}"));
        }
        if let Some(started) = startup.poll(&mut launches, wake.notifier(), now)? {
            break started;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    // Keep the spawn lease until the child is reaped on every return path.
    let _lease = started.lease;
    let mut supervisor = started.supervisor;
    let protection = supervisor
        .protection_evidence()
        .ok_or("shell process has no protection evidence")?
        .clone();
    owner.authorize_authenticated_peer(&protection, started.factory)?;
    let result = serve(
        proof,
        &mut owner,
        &mut epochs,
        &mut supervisor,
        &protection,
        &gpu,
        &observation,
        || {
            launches
                .poll(Instant::now())
                .map_err(|e| format!("proof authority: {e:?}"))?;
            if launches.phase(started.registration) != Some(Phase::Active) {
                return Err("proof launch authority retired".into());
            }
            Ok(())
        },
    );
    let _ = launches.revoke(started.registration, Instant::now());
    let cleanup = supervisor.terminate();
    result.and_then(|()| cleanup.map_err(Into::into))
}

/// Negotiate the protected, already launched client over the file export and
/// answer the renders the parameters name. The device grant was established
/// by the caller; nothing here reads or opens a device.
#[allow(clippy::too_many_arguments)]
fn serve(
    proof: &ShellGpuContentProof,
    owner: &mut ShellComponentTransport,
    epochs: &mut ContentEpochRegistry,
    supervisor: &mut ProcessSupervisor,
    protection: &ProtectionDomainEvidence,
    gpu: &super::gpu::ShellGpuLaunchEvidence,
    observation: &str,
    mut poll_auth: impl FnMut() -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let limits = sophia_protocol::ContentLimits::prototype(sophia_protocol::ContentGrant {
        connection_epoch: 1,
        content_grant_epoch: 1,
    });
    crate::shell_component_connections::images::configure_transport(owner, &limits)?;
    let mut images =
        sophia_runtime::ShellIsbImageOwner::new(limits.max_resource_bytes as usize, 65_536)?;
    owner.begin_file_negotiation(
        epochs,
        1,
        Duration::from_secs(5),
        proof_content_admission_policy(proof.discrete_input),
    )?;
    // The owner's negotiation deadline bounds this; each visit is 64 KiB.
    let welcome = loop {
        poll_auth()?;
        if let Some(welcome) = owner.poll_negotiation(epochs, 64 * 1024)? {
            break welcome;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let mut transport = owner.connection(epochs);
    let grant = transport.content_grant().ok_or("content was not granted")?;
    if grant != limits.grant || gpu.epoch != grant.connection_epoch {
        return Err("GPU proof negotiated a different grant".into());
    }
    // validate() checked the geometry against this profile; refuse if the
    // transport ever negotiates another one.
    let negotiated = transport
        .content_limits()
        .ok_or("content limits were not negotiated")?;
    if *negotiated != limits {
        return Err("negotiated content limits differ from the limits the proof validated".into());
    }
    // Environment fields correlate observations; only this protected-peer
    // authorization and completed negotiation establish the parent binding.
    crate::session_println!(
        "sophia_shell_gpu_domain_parent schema=1 status=bound protected=true observation_id={} grant_epoch={} device_major={} device_minor={} peer_pid={} supervisor_pid={}",
        observation,
        gpu.epoch,
        gpu.major,
        gpu.minor,
        protection.peer_pid,
        protection.supervisor_pid,
    );
    let output = ContentOutputId {
        id: 1,
        generation: 1,
    };
    transport.publish_content_output_facts(
        TransactionId::from_raw(1),
        1,
        vec![ContentOutputFactsEntry {
            output,
            local_width: proof.output.width,
            local_height: proof.output.height,
            scale_numerator: 1,
            scale_denominator: 1,
            scale_generation: 1,
        }],
    )?;

    let renders = proof.outcomes.len();
    let started = Instant::now();
    let deadline = started + proof.timeout;
    let mut allocation = None;
    let mut permits_sent = 0_u64;
    let mut intake = CandidateIntake::default();
    let mut presentations = 0_u64;
    let mut last_generation = 0_u64;
    let mut verified = 0_usize;
    let mut retained = None;
    let mut stopped = false;
    let mut ended = false;
    while Instant::now() < deadline {
        let now = elapsed_msec(started);
        let done = verified == renders;
        // A completed client may close its relay before its exit is reaped.
        // No further render may be admitted once all expected renders exist.
        if !done {
            poll_auth()?;
        }
        // Channel custody and worker completion share the epoch registry
        // with the role view borrowed below.
        images.service(owner, epochs, now, Instant::now())?;
        let mut transport = owner.connection(epochs);
        service_resources(&mut transport, now, done)
            .map_err(|error| format!("resource intake: {error}"))?;
        service_allocations(&mut transport, now, done)
            .map_err(|error| format!("allocation intake: {error}"))?;
        if allocation.is_none()
            && let Some((_, request)) = transport.next_content_allocation_request()
        {
            if request.output != output
                || request.operation != 1
                || request.role != 1
                || request.edge != proof.surface.edge.wire()
                || request.margins != ContentMargins::default()
                || request.desired_width != proof.surface.width
                || request.desired_height != proof.surface.height
            {
                return Err(
                    "client allocation request differs from the proof's surface parameters".into(),
                );
            }
            // validate() refused every geometry that does not place.
            let pixel = proof
                .surface
                .placement(proof.output)
                .ok_or("validated surface geometry did not place")?;
            let snapshot = ContentAllocationSnapshot {
                native_opening: None,
                output,
                allocation: ContentAllocationId {
                    id: 1,
                    generation: 1,
                },
                scale_generation: 1,
                scale_numerator: 1,
                scale_denominator: 1,
                role: 1,
                edge: request.edge,
                margins: ContentMargins::default(),
                logical: ContentLogicalRect {
                    x: pixel.x,
                    y: pixel.y,
                    width: pixel.width,
                    height: pixel.height,
                },
                pixel,
                parent: ContentAllocationId::default(),
                anchor_parent_rect: ContentPixelRect::default(),
                allowed_reservation_extent: proof.surface.thickness(),
            };
            transport
                .grant_content_allocation(request.allocation_request_id, snapshot, &[])
                .map_err(|error| format!("grant surface allocation: {error}"))?;
            allocation = Some(());
        }
        let allocations = transport.content_allocation_snapshots();
        service_demands(&mut transport, output, &allocations, done).map_err(|error| {
            format!("frame-demand intake after {permits_sent} permits: {error}")
        })?;
        while let Some((transaction, demand)) = transport.next_content_demand() {
            if demand.output != output {
                return Err("client demanded an unknown output".into());
            }
            permits_sent = permits_sent
                .checked_add(1)
                .ok_or("proof permit identity exhausted")?;
            transport
                .grant_content_demand(transaction, output, permits_sent, now)
                .map_err(|error| {
                    format!(
                        "grant frame permit {permits_sent} for demand {}: {error}",
                        demand.demand_id
                    )
                })?;
        }
        let serviced_before = intake.serviced;
        intake
            .visit(permits_sent, || {
                // As the other intakes: once every render is verified, the
                // client may already have gone; completion still requires its
                // exit, the verified count and the lease checks below.
                match transport.service_content_candidates(
                    &[ContentCandidateContext {
                        output,
                        facts_generation: 1,
                        interaction_generation: 1,
                        allocations: &allocations,
                    }],
                    now,
                ) {
                    Err(ShellTransportError::NotConnected) if done => Ok(0),
                    serviced => serviced,
                }
            })
            .map_err(|error| {
                format!(
                    "candidate intake after {serviced_before} records and {permits_sent} permits: {error}"
                )
            })?;
        while let Some((candidate_output, generation)) = transport.next_content_submission() {
            if candidate_output != output {
                return Err("client submitted a candidate for an unknown output".into());
            }
            if verified == renders {
                return Err(format!(
                    "client submitted a candidate after the proof's {renders} renders"
                )
                .into());
            }
            if generation <= last_generation {
                return Err("client candidate generations did not increase".into());
            }
            last_generation = generation;
            let index = verified + 1;
            let bundle = transport
                .begin_content_submission(output, generation, now)
                .map_err(|error| format!("candidate {index} submission: {error}"))?;
            let (bytes, checksum) = verify_bundle(&bundle, proof.surface, proof.pixels)?;
            let outcome = proof.outcomes[verified];
            match outcome {
                ShellGpuProofOutcome::PresentedSynthetic => {
                    drop(bundle);
                    presentations += 1;
                    transport
                        .content_prepared(grant, output, generation, 1, 1, now)
                        .map_err(|error| format!("candidate {index} prepared: {error}"))?;
                    transport
                        .content_presented(grant, output, generation, presentations, 1, 1)
                        .map_err(|error| format!("candidate {index} presented: {error}"))?;
                }
                ShellGpuProofOutcome::RendererFailed => {
                    transport
                        .content_renderer_failed(grant, output, generation)
                        .map_err(|error| format!("candidate {index} rejection: {error}"))?;
                    // The final failed render stays renderer-owned so the
                    // disconnect below must retain its lease.
                    if index == renders {
                        retained = Some((bundle, u64::try_from(bytes)?));
                    }
                }
            }
            // One record per verified render: the bytes and checksum of the
            // placed resources as they crossed the content path, and the
            // synthetic outcome. It says nothing about which processor drew
            // them.
            crate::session_println!(
                "sophia_shell_gpu_content_render schema=1 index={} generation={} bytes={} checksum={:016x} outcome={}",
                index,
                generation,
                bytes,
                checksum,
                outcome.record_name(),
            );
            verified = index;
        }
        if verified == renders && proof.end == ShellGpuProofEnd::StopClient && !stopped {
            supervisor.terminate()?;
            stopped = true;
        }
        if stopped || supervisor.poll()? == Some(SupervisorEvent::ProcessExited) {
            if verified != renders {
                return Err(format!(
                    "client exited after {verified} of {renders} verified renders"
                )
                .into());
            }
            ended = true;
            break;
        }
        std::thread::yield_now();
    }
    if !ended {
        return Err(format!(
            "shell GPU/content proof exceeded its {:?} deadline after {verified} of {renders} renders",
            proof.timeout
        )
        .into());
    }
    // Disconnect removes authority; collection settles owners whose last
    // consumer is gone. A renderer-held lease must survive both.
    owner.disconnect(epochs)?;
    // Service once even without pending jobs: the owner still holds the ring.
    let drain_deadline = Instant::now() + Duration::from_secs(5);
    loop {
        images.service(owner, epochs, elapsed_msec(started), Instant::now())?;
        if images.pending() == 0 {
            break;
        }
        if Instant::now() >= drain_deadline {
            return Err("shell image worker did not return proof custody".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    // Only this proof's final renderer can still hold resources. A source
    // reservation alone cannot stand in for its accepted pixel backing.
    let held = owner.collect_content_accounting(epochs).epochs;
    let expected = retained.as_ref().map_or(0, |(_, bytes)| *bytes);
    drop(retained);
    let settled = owner.collect_content_accounting(epochs);
    verify_retirement(grant, expected, held, settled)?;
    crate::session_println!(
        "sophia_shell_gpu_content_retirement schema=1 observation_id={} grant_epoch={} connection_epoch={} content_grant_epoch={} generation={} held_bytes={} held_backing_bytes={} quiescent=true native_presentation=false",
        observation,
        gpu.epoch,
        grant.connection_epoch,
        grant.content_grant_epoch,
        last_generation,
        held.reserved_bytes,
        held.reserved_backing_bytes,
    );
    // Completion: the protected grant, the geometry and the pixel
    // pattern checked. native_presentation stays false because every
    // outcome here is synthetic; GPU origin of the pixels is not
    // claimed and belongs to the client's external verifier.
    crate::session_println!(
        "sophia_shell_gpu_content_proof schema=1 status=complete protected=true wire={} revision={} capabilities=0x{:x} grant_epoch={} render_node={} device_major={} device_minor={} pci_bus_id={} output_width={} output_height={} edge={} width={} height={} renders={} pixels={} discrete_input={} end={} backing_bytes=0 native_presentation=false",
        WIRE,
        welcome.selected_revision,
        welcome.capabilities,
        gpu.epoch,
        gpu.render_node.display(),
        gpu.major,
        gpu.minor,
        gpu.pci_bus_id.as_deref().unwrap_or("none"),
        proof.output.width,
        proof.output.height,
        edge_name(proof.surface.edge),
        proof.surface.width,
        proof.surface.height,
        renders,
        proof.pixels.record_name(),
        proof.discrete_input,
        proof.end.record_name(),
    );
    Ok(())
}

fn verify_retirement(
    grant: sophia_protocol::ContentGrant,
    expected: u64,
    held: sophia_runtime::ContentEpochAccounting,
    settled: sophia_runtime::ShellContentAccounting,
) -> Result<(), Box<dyn std::error::Error>> {
    if held.grant != grant
        || held.active_epochs != 0
        || held.retired_epochs != usize::from(expected != 0)
        || held.source_bytes != 0
        || held.reserved_bytes != expected
        || held.reserved_backing_bytes != expected
        || held.memory.backing != expected
    {
        return Err(
            format!("GPU proof expected {expected} retained bytes, observed {held:?}").into(),
        );
    }
    if settled.epochs.grant != grant || !settled.quiescent() {
        return Err(format!("GPU proof failed to settle grant {grant:?}: {settled:?}").into());
    }
    Ok(())
}

/// A present retired-socket variable is an explicit selection of that wire.
fn refuse_retired_socket(present: bool) -> Result<(), Box<dyn std::error::Error>> {
    if present {
        return Err(format!(
            "{RETIRED_SOCKET_ENV} selects the retired shell socket wire; the proof serves only 9p2000.L"
        )
        .into());
    }
    Ok(())
}

fn prefixed(prefix: &str, value: &std::ffi::OsStr) -> OsString {
    let mut argument = OsString::from(prefix);
    argument.push(value);
    argument
}

fn edge_name(edge: sophia_config::ShellComponentEdge) -> &'static str {
    match edge {
        sophia_config::ShellComponentEdge::Top => "top",
        sophia_config::ShellComponentEdge::Bottom => "bottom",
        sophia_config::ShellComponentEdge::Left => "left",
        sophia_config::ShellComponentEdge::Right => "right",
    }
}

/// Discrete input is an explicit parameter: the proof emits no input, but a
/// client may refuse a negotiation that lacks the grant its profile expects.
fn proof_content_admission_policy(discrete_input: bool) -> ShellContentAdmissionPolicy {
    ShellContentAdmissionPolicy::Granted { discrete_input }
}

fn require_expected_device(
    evidence: &super::gpu::ShellGpuLaunchEvidence,
    expected: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let actual = format!(
        "{}:{}@{}",
        evidence.major,
        evidence.minor,
        evidence.pci_bus_id.as_deref().unwrap_or("none")
    );
    if expected.is_some_and(|expected| expected != actual) {
        return Err("GPU proof selected device differs from the pinned expectation".into());
    }
    Ok(())
}

fn validate_input(path: &Path, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !path.is_absolute() || !path.is_file() {
        return Err(format!("{name} must be an absolute file").into());
    }
    Ok(())
}

fn proof_directory() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(std::env::temp_dir().join(format!(
        "sophia-shell-gpu-content-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    )))
}

fn elapsed_msec(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn service_resources(
    transport: &mut ShellTransportConnection<'_>,
    now: u64,
    allow_disconnect: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match transport.service_content_resources(now) {
        Ok(_) => Ok(()),
        Err(ShellTransportError::NotConnected) if allow_disconnect => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn service_allocations(
    transport: &mut ShellTransportConnection<'_>,
    now: u64,
    allow_disconnect: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match transport.service_content_allocation_requests(&[], now) {
        Ok(_) => Ok(()),
        Err(ShellTransportError::NotConnected) if allow_disconnect => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn service_demands(
    transport: &mut ShellTransportConnection<'_>,
    output: ContentOutputId,
    allocations: &[ContentAllocationSnapshot],
    allow_disconnect: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match transport.service_content_demands(&[output], allocations) {
        Ok(_) => Ok(()),
        Err(ShellTransportError::NotConnected) if allow_disconnect => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Check one candidate against the proof's pixel pattern and summarise the
/// bytes of its placed resources, in placement order, for the render record.
fn verify_bundle(
    bundle: &ContentRenderBundle,
    surface: ShellGpuProofSurface,
    pixels: ShellGpuProofPixels,
) -> Result<(usize, u64), Box<dyn std::error::Error>> {
    if pixels == ShellGpuProofPixels::FullSurfaceRaster {
        if bundle.surfaces.len() != 1 {
            return Err("full-surface raster: client did not submit exactly one surface".into());
        }
        let first = bundle
            .placements
            .first()
            .ok_or("full-surface raster: the surface has no placement")?;
        let lease = bundle
            .resource(first.resource)
            .ok_or("candidate placement named no admitted resource")?;
        let description = lease.description();
        check_full_surface_raster(
            surface,
            description.width_px,
            description.height_px,
            lease
                .cpu_bytes()
                .ok_or("CPU pixel proof cannot read GPU-backed content")?,
        )?;
    }
    let mut seen = Vec::new();
    let mut total = 0_usize;
    let mut hash = FNV_OFFSET;
    for placement in &bundle.placements {
        if seen.contains(&placement.resource) {
            continue;
        }
        seen.push(placement.resource);
        let lease = bundle
            .resource(placement.resource)
            .ok_or("candidate placement named no admitted resource")?;
        let bytes = lease
            .cpu_bytes()
            .ok_or("CPU pixel proof cannot read GPU-backed content")?;
        total = total.saturating_add(bytes.len());
        hash = fnv(hash, bytes);
    }
    Ok((total, hash))
}

/// The full-surface raster peer requirement for one resource: the
/// allocation's exact size in the admitted format, with bytes that are
/// neither empty nor uniform.
fn check_full_surface_raster(
    surface: ShellGpuProofSurface,
    width_px: u32,
    height_px: u32,
    bytes: &[u8],
) -> Result<(), String> {
    if width_px != surface.width || height_px != surface.height {
        return Err("full-surface raster: resource does not match the allocation".into());
    }
    let expected = surface
        .bytes()
        .ok_or("full-surface raster: surface byte size overflows")?;
    let mut pixels = bytes.chunks_exact(SHELL_GPU_PROOF_BYTES_PER_PIXEL as usize);
    let Some(first) = pixels.next() else {
        return Err("full-surface raster: resource holds no complete pixel".into());
    };
    if u64::try_from(bytes.len()).ok() != Some(expected)
        || bytes.iter().all(|byte| *byte == 0)
        || pixels.all(|pixel| pixel == first)
    {
        return Err("full-surface raster: resource bytes are empty or uniform".into());
    }
    Ok(())
}

const FNV_OFFSET: u64 = 0xcbf29ce484222325;

fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

#[path = "../../../tests/support/metadata_shell_gpu_content_proof.rs"]
mod tests;
