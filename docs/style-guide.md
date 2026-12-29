# Style Guide

This guide defines implementation discipline for Sophia. It is intentionally
small because the project is still a research prototype. The rules here defend
the data model in `dod.md`.

## Shell and WM independence (required)

Sophia MUST remain independent of particular shell and WM implementations.
This is a repository boundary, covering production code, tests, fixtures,
build tooling, artifact preparation and release automation.

- Sophia owns protocol contracts, server behavior and generic SDK/server
  interoperability tests. Conformance peers and reference fixtures must derive
  their expectations from the public contract, without depending on a specific
  desktop client's implementation.
- A client's repository owns its UI, renderer, adapter and policy tests.
- External desktop integration tooling owns tests that combine Sophia with
  named clients, along with their build recipes, executable artifacts, fonts,
  desktop composition and end-to-end expectations.

Do not add Bemenu-, Lom-, Provlita-, Hagia- or other client-specific harnesses
or artifact builders to Sophia. An ignored test or separately launched process
still crosses this boundary. Parameterizing its executable path does not make
a harness generic if its setup or assertions still depend on one client.
Access to Sophia's real owners is not an exception: provide a generic protocol
or test-support seam for an external integration harness instead.

When reviewing a test, ask whether another conforming shell or WM could replace
the peer without changing the contract expectations. Client-specific rendering,
interaction or policy expectations must live outside Sophia. Names alone do not
decide ownership; the behavior and dependencies do.

Existing violations are migration debt, not permission to add or extend them.
Relocate client-specific integration work to its owner, retaining generic
protocol regression coverage in Sophia. The tooling migration guidance below
does not exempt existing code from this requirement.

## Languages

Sophia user-space components are Rust by default.

- Rust: Sophia Engine, protocol authorities, portals, CLI tools, reference WM,
  and compatibility/prototype bridges.
- C: narrow XLibre prototype patches and protocol extensions.
- Nim: optional experimental WMs or policy prototypes.
- Zig: optional probes or small C-adjacent helpers, not the main architecture.

Do not mix languages inside one component without a concrete boundary reason.

### Repository tooling

Use Rust through the existing `xtask` for new maintained tooling: test harnesses,
isolation orchestration, protocol validation, evidence collection and release
automation. Keep typed identities, explicit errors and bounded subprocess work
in the owning modules rather than accumulating one-off scripts.

Use shell for short launchers and straightforward command sequences. Python is
appropriate for disposable analysis and experiments, not the default for new
reusable infrastructure. Prefer direct patches for source edits; use scripted
transformations only when their repetition warrants it, and inspect the diff.
Independent C or other language protocol checks retain their interoperability
purpose; do not replace them with a second call to the Rust codec.

Migrate recurring Python or complex shell tooling incrementally when its owner
is already being changed. Existing working tools remain supported; this policy
does not require a rewrite before shipping the dock. Preserve device-hidden
execution, fail-closed prerequisites, timeouts, evidence formats and negative
controls during migration. Prove equivalent behavior before replacing a gate;
changing its implementation language does not authorize GPU or live-session
access. Ordinary checks must not acquire hardware through autodetection.

## Rust Layout

Prefer subsystem directories over large files:

```text
src/
  types/
  state/
  protocol/
  systems/
  authority/
  bridge/
  portal/
  wm/
  engine/
```

The same data/logic split applies in Rust:

- `types` contains passive records, IDs, enums, and flags.
- `state` owns tables and lifetimes.
- `protocol` serializes packets and validates wire data.
- `systems` transforms data.
- `authority` terminates a client protocol and owns protocol resources.
- `bridge` talks to legacy or external prototype authorities such as XLibre.
- `portal` owns cross-namespace transfer policy.
- `engine` owns compositor state and hot-path scheduling.
- `wm` owns policy examples.

Avoid placing behavior on data records unless it is a pure helper such as
validation, conversion, or formatting.

Split production `src` files by domain ownership, not by strict line count. A
file should have one owner and one reason to change. Split when a file mixes
domains such as protocol parsing, runtime state, socket I/O, rendering, policy,
or tests.

Files around 800-1000 lines need a cohesion check. They may remain large when
they are one dense parser, protocol table, or tightly coupled algorithm, but the
default should be to look for real seams before they grow further. Keep the old
public module as a facade when callers already depend on that path. Do not split
purely to satisfy a number if the result would obscure ownership or scatter one
tightly coupled algorithm across files.

Test files answer to a ceiling too, and it is looser than production's rather
than absent. A wire fixture or a table of refusals is one dense table with one
owner, which is the same cohesion argument this guide already makes for a
dense parser, so tests are rejected over 1500 lines rather than over 1000. A
test file is not exempt from having a subject: the 800-line report applies to
tests exactly as it does to production, and reaching it is the point at which
to look for the seam rather than the point at which to stop worrying.

Run `tools/audit_source_layout.sh` during local validation. It reports
production files at 800 lines and tests at 800 lines, and rejects unreviewed
production files over 1000 lines, unreviewed test files over 1500 lines,
inline production tests, and direct printing from libraries.
`docs/source-layout-exceptions.txt` is an exact-path migration ledger, not a
permanent allowlist; remove entries as each owning domain is extracted.

### Engine Crate Modules

`crates/sophia-engine/src/lib.rs` is the public facade for the engine crate. It
should declare domain modules and re-export the stable public API; it should not
grow into an implementation file again.

Engine implementation belongs in domain modules such as runtime driver, input,
frame scheduling, output discovery, rendering, visual state, chrome, session,
WM IPC, and the headless engine orchestrator. Keep shared helpers in exactly one
owning module and expose them as `pub(crate)` only when another engine module
needs them.

### Backend-Live Crate Modules

`crates/sophia-backend-live/src/lib.rs` is also a crate boundary, not an
implementation file. It should declare the backend domains and re-export the
public facade.

Keep kernel-facing code grouped by ownership:

- `drm` owns libdrm/KMS protocol facts, atomic requests, page-flip decoding,
  primary-plane resources, and native scanout submit/retire mechanics.
- `input` owns libinput polling and input packet reduction.
- `runtime` owns one-tick backend assembly and rendered primary-plane runtime
  adapters.
- `scanout` owns reduced scanout state, page-flip intake, rendered scanout
  tracking, and backend-neutral scanout reports.
- `hardware_validation` owns preflight probes, reduced validation gates, and
  real hardware smoke/session owners.
- `startup` owns backend discovery and renderer startup probes.

When a backend-live module starts mixing those ownership boundaries, split it
into a directory and keep the old module path as the facade.

## Test Placement

Rust tests live outside production source files.

Use crate-level integration tests:

```text
crates/<crate>/tests/
  behavior.rs
  support/
    mod.rs
```

Rules:

- Do not add `#[cfg(test)] mod tests` to files under `src/`.
- Do not add `#[test]` functions to files under `src/`.
- Put shared fixtures, builders, and mock data under `tests/support/` or inside
  the integration test module that uses them.
- Test through public APIs. Do not make private helpers public only so tests can
  reach them.
- If a private invariant truly cannot be tested through public behavior, record
  the exception in this guide before adding an inline test.

This keeps production modules readable and forces tests to exercise the same
crate boundary that downstream Sophia components use.

The private panel fixtures live under `tests/support/` and own their
test-only compilation guards there. The EGL sheet handoff has one additional
private test seam in `exchange/handoff.rs`. Its test-only socket variant
lets the fixture interrupt the debit and observe a failed send independently
of supervisor teardown. Only a supervised recipient can construct a production
endpoint. Keep the paired-recipient check alongside these controlled failures.
Remove this layout exception when the supervisor can schedule those transitions
deterministically through its normal interface.

The head-selection allocation fixture imports the private, passive iterator
helper by path. It supplies enabled/output facts to verify ordering, topology
changes and allocation behavior without constructing a native device owner.
The fixture exposes no production test API and does not prove physical scanout.

The renderer's private pixmap-allocation adoption handshake is an exception to
public-API testing. Its external `tests/support/shared_pixmap_adoption.rs` file
is mounted inside the service module to control cancellation between reply
enqueue and receipt. A GPU-backed public call cannot deterministically place
that race. The production API remains unchanged; all test bodies stay outside
`src`.
The session device coordinator similarly mounts external
`tests/support/render_device_coordinator.rs` inside its private owner module.
These tests control preparation and frontend acknowledgements independently to
exercise overtaken device generations without acquiring or removing real GPUs.
The mount is recorded in the layout exceptions; no test bodies enter `src`.


The shell lifecycle controls also need private-owner access. Their external
`tests/support/lifecycle_tests.rs` and companion fixtures drive the production
intake, lowering, owned queue, reservation, installer and custody with simulated
copy/device completion. The production API requires native devices and cannot
place the deterministic refusal, lagging-head and retained-consumer states.
Test-only crate re-exports join these existing private owners without widening
the release API. The runtime retirement-authority fixture similarly mounts
externally to distinguish the persistent and transient custody paths.

The component reconnect join also uses the backend's opt-in `test-support`
feature from the Session dev-dependency. Its doc-hidden
`tests/support/session_content_fixture.rs` bridge reuses the extracted
`tests/support/composition_target.rs`; it does not expose the target trait or
construct a native device. Ordinary `sophia-cli --features native-session`
release dependencies must exclude this feature. Session's external
`component_reconnect` fixtures supply protected-peer evidence and the initial
pending-presentation record at the concrete-native submission boundary. They
then call the unchanged production component service, real transport and
revocation owners. Explicit fixture copy/flip completion is not physical
acceptance. The distinct legacy recovery join is tested separately.

External transport-budget and client outbox/candidate fixtures need to inspect
exact producer credits and partial-write ownership across refusal; this includes
`tests/support/shell_indicator_responses.rs`, which retains the exact completed
WM response while forcing FIFO admission refusal. The public
socket API cannot select those internal transfer points. Session's external
content-action fixtures join the real private socket, generic client and action
ledger, using the shared WM admission boundary. These mounts and test-only
re-exports are recorded individually in the layout exceptions. All fixture
bodies remain under `tests/support`; their scope does not imply hardware or
full owner-loop acceptance.

The typed shell outbox fixture, `tests/support/shell_outbox.rs` with its
`shell_typed_outbox_transport.rs` submodule, joins the same private owners
through the existing `outbox.rs` mount. It places exact neutral charges,
bulk saturation, whole-file record bounds, journal refusal and a neighbouring
owner that no public call can select. The transport-budget, indicator, catalog
and native-activation fixtures use the shared `shell_owner_files.rs` peer through
the existing test mount. Supplied negotiation lets requests traverse the real
9P server while the fixture controls when the production outbox transfers
records to its journal. This establishes credit custody, not authenticated
negotiation, independent codec interoperability or kernel backpressure.

The persistent catalog response fixture, `tests/support/shell_catalog_responses.rs`,
uses the same narrow exception: supplied negotiated state, exact private credit
accounting, forced returned refusal and whole-record journal handoff. It does not
enable dock negotiation or claim kernel backpressure. Its bodies remain outside `src`;
only its individual module mount is listed, with no checker or legacy-debt change.

The file export's `tests/support/shell_file_descriptor_export.rs` mount controls
the exact typed-inbound and journal capacity before a submit or publication.
It checks that a refusal consumes no qid, submission watermark or custody,
and that old object pins retain their bytes through replacement. Public owner
service also drains those queues and cannot hold those exact transfer points.
This fixture supplies negotiated state and calls the production export methods;
it does not establish role negotiation, owner semantics or independent-client
interoperability. Those require separate connection and conformance tests.

The shell file journal fixture, `tests/support/shell_file_journal.rs`, is
mounted inside the private journal owner for the same reason. Through the public
socket path the export's 64-record inbound bound is reached long before the
journal's 192 unsolicited records, so the terminal reserve, the byte reserve and
the refused-append-spends-nothing rule cannot be placed publicly. Its bodies
remain outside `src`; only the one mount is listed.

The output worker mounts `tests/support/output_file_worker.rs` beside its private
command and publication turns. This permits expiry between transport turns and
owner operations without a scheduler race. Test-only transport accessors expose
the export and substitute numeric credentials while retaining the real pidfd;
the fixture tests reuse refusal and endpoint custody through real Unix sockets.
`tests/support/output_peer_identity.rs` checks the supervisor's private child
relationship. Session's output service has a test-only bounded event wait adapter
for its external launch fixture. These exceptions permit fixture wiring, not
inline test bodies or physical-device access.

The private input Session fixtures mount `tests/support/private_input_session.rs`
and `tests/support/private_input_generations.rs` to inspect exact retained custody,
poison ownership locks, and prepare a candidate before a competing Engine commit.
Those intervals are unavailable through the public controller. Their two mounts
are recorded individually; the public socket acceptance tests remain separate.
The private input service, lifetime constructor and fault carrier also contain
test-only wiring for that external fixture. It drops the real command sender or
installs a thread-local subscriber around the serving call; the subscriber body
lives in `tests/support/private_input_faults.rs`. The release carrier is empty
and no public configuration can request a fault. These exact wiring paths are
listed individually because the layout checker also flags `cfg(test)` glue.

## TEA Policy Style

Use TEA-style structure for policy components:

```text
model + event/snapshot -> update -> command
```

Good fits:

- Sophia WM layout, workspace, and focus policy.
- Portal transfer policy.
- Session or launcher policy hints.

Poor fits:

- compositor hit-testing
- frame scheduling
- damage aggregation
- renderer/backend execution
- protocol event mirroring

For TEA-style modules, keep update functions deterministic where practical.
They should consume passive packets and emit command packets. They should not
reach into compositor, XLibre, or portal-owned state through callbacks.

For compositor code, prefer explicit data-oriented systems over a global message
loop. The engine is a security boundary and a hot path; clarity of authority,
bounded allocation, and predictable control flow matter more than architectural
uniformity.

## Naming

Use ordinary Rust naming:

- Types and traits: `PascalCase`
- Functions and variables: `snake_case`
- Modules: `snake_case`
- Constants: `SCREAMING_SNAKE_CASE`

IDs should make ownership clear:

- `SurfaceId`, not `WindowId`
- `XWindowId`, not raw `u32`
- `NamespaceId`, not raw string in hot paths
- `TransactionId`, not `Serial` unless it is truly protocol-local

Raw protocol IDs should be wrapped at the boundary where they enter Sophia.

## Ownership

State has one owner. Other components receive snapshots, IDs, or handles.

Prefer:

- dense tables with typed IDs
- generation checks for long-lived references
- immutable snapshots across process boundaries
- explicit handle ownership

Avoid:

- global registries with mutable aliases
- shared object graphs
- callbacks that mutate state hidden behind another component
- stringly typed IDs in hot paths

## Errors

Errors should name the boundary that failed.

Good examples:

- `XBridgeError::BadWindow`
- `InputRouteError::StaleSurface`
- `PortalError::PolicyDenied`
- `TransactionError::TimedOut`

Policy denial is not an internal error. Treat it as an expected outcome with a
clear status.

## Logging

Sophia libraries use `tracing` for structured diagnostics. Binaries and runtime
entrypoints install subscribers; libraries do not.

The CLI forwards the backend's `sophia_scanout_evidence` target to the daily
recorder for the explicitly admitted atomic-test, layout-probe, shell-native,
renderer-worker and present-deferral records. Renderer-worker capture admits
stall transitions, validated late replies, failures and misroutes; ordinary
request traffic stays outside this channel. Present deferrals are sampled at
powers of two. Worker details are compiler-owned enum names, never arbitrary
error text, with numeric output/request identities and elapsed times.
This observation layer has its own filter, independent of console `RUST_LOG`.
It forwards no spans or auxiliary fields, bounds formatting before allocation,
and sends oversized records through existing discard accounting. Library module
moves must preserve this explicit target. Mixed child stdout/stderr remains
outside daily capture.

Default logs must not expose sandbox-sensitive identity or payload data:

- no raw XIDs, namespace IDs, window titles, app classes, PIDs, or icon pixels;
- no clipboard, drag-and-drop, file, URI, notification body, or pixel payloads;
- no raw portal payload handles unless the handle is explicitly opaque and
  already user-approved for that log context.

Prefer opaque Sophia IDs, generations, counts, enum outcomes, and durations.
Engine logs should describe compositor/session decisions, not user data.

Levels:

- `trace`: per-layer, per-command, or hot-path counters.
- `debug`: normal state transitions and accepted reducer outcomes.
- `warn`: rejected, stale, invalid, timed-out, or fallback outcomes that are
  expected but security-relevant.
- `error`: only when a library cannot return the failure to its caller. Most
  engine failures should be returned as typed errors instead.

### Telemetry Schemas

A diagnostic record's fields are its schema, and gate scripts and log readers
depend on them. Name fields for what they measure rather than where they were
emitted, keep a field's meaning stable once published, and add fields rather
than repurposing them. A count of what was lost is not optional on a degraded
outcome: `discarded = 0` must mean nothing was dropped, never that nobody
counted. Report at `warn` with a cumulative total rather than per occurrence, so
a resource under sustained pressure does not saturate the log as well.

Saturation telemetry uses the shared vocabulary in
`crates/sophia-protocol/src/capacity/` rather than a per-site record, so the
dedup rule and the field names cannot drift between resources.

## Allocation

The compositor hot path should not allocate casually. It may resize capacity at
controlled boundaries, but input processing and frame planning should reuse
buffers where practical.

Allowed edge allocations:

- connecting to a protocol authority or prototype server
- discovering outputs
- creating or destroying surfaces
- resizing dense tables
- capturing test snapshots
- portal transfer setup

Suspicious allocations:

- every input event
- every damage region merge
- every frame for stable surface lists
- every hit-test walk

## Protocol Authorities

Protocol authorities are compatibility boundaries. They own protocol parsing,
client resource tables, protocol-local IDs, focus/grab/selection semantics,
configure/commit state, and namespace enforcement for their clients.

Authority code must not own:

- physical input devices;
- compositor scene graph or scanout;
- workspace/layout policy;
- compositor chrome;
- cross-namespace portal policy;
- metadata sanitization or disclosure policy.

Authorities emit bounded surface transactions, metadata candidates, portal
requests, and lifecycle facts. Sophia Engine decides whether a visual transaction
is committed, delayed, rejected, or timed out.

Raw titles, classes, icons, PIDs, and paths are authority-private. They never
reach the WM, which must stay blind, and they never reach Engine, which receives
only reduced descriptors. They do not reach the metadata broker either.

An authority reduces its own metadata under a disclosure rule the broker
publishes, and emits the result. The split is deliberate: reduction belongs where
the data already is, because moving raw identity across a process boundary buys
nothing and costs a copy, a serialization surface, and a component that would hold
every client's identity across every authority. Policy belongs where it can be
consistent, so the broker still owns disclosure rules, trust assignment, icon
tokens, and aggregation — the facts an authority cannot decide alone without two
authorities disagreeing about what a user is looking at.

The reduced label is bounded and validated the same way by every authority, so the
only thing distributed is truncate-and-validate, not policy.

## XLibre Prototype Patches

XLibre changes are C and should stay narrow. They are prototype and research
work, not the long-term center of the architecture.

Patch goals:

- add explicit protocol seams;
- preserve X11 semantics;
- keep access control auditable;
- make changes upstreamable.

Avoid server patches that make Sophia the only possible compositor. XLibre
should gain a useful extension, not a private dependency.

## Verification

Docs-only changes need inspection, not a build.

For code, each component needs a concrete check:

- Rust units for packet validation and table invariants.
- Integration tests for XLibre bridge behavior.
- Headless compositor tests for frame plans.
- Portal tests for allow, deny, revoke, and stale-transfer cases.
- XLibre protocol tests for new extension behavior.

When a test cannot exist yet, document the missing harness in the research log
instead of pretending manual testing is enough.

## Warnings

`cargo xtask check` must finish with no compiler or clippy warnings, and a
change that adds one is not finished. Fix it in the change that introduced it.

Warnings accumulate faster than anyone reads them. A hundred standing warnings
is not a hundred small debts; it is a filter that hides the next real one,
because nobody scans a wall of expected output for the line that is new. The
cost is paid at the moment it becomes hard to see, which is long after the
moment it was cheap to fix.

Three resolutions, in order of preference:

1. **Fix the code.** Most warnings name something worth changing: a borrow
   that reads as a release, a type that wants a name, an assertion that
   belongs at compile time.
2. **State the exception at the site** with `#[expect(lint, reason = "...")]`.
   The reason says why the lint is wrong *here*, not that it is inconvenient.
   `#[allow]` without a reason is not acceptable; `#[expect]` also fails when
   the situation it describes goes away, which is the point.
3. **Record a threshold in `clippy.toml`** when a default is tuned for a
   different kind of code and the same argument applies across many sites.
   Every entry carries a comment saying what the code is doing deliberately
   and what would still be a smell past it.

Silencing a lint to make the gate quiet is the one resolution that is never
available. If a warning is wrong often enough to be annoying, say so in the
config with a reason; if it is wrong once, say so at the site.

The metadata-shell `launch.rs` test mount exercises private preparation and
post-negotiation state with real local socket handshakes. Its test body lives in
`tests/support/shell_startup.rs`; supplied protection evidence is not a native
supervisor proof. The exception permits that exact external fixture mount only.

The `seat.rs` mount exercises the private broker disable boundary with supplied
backend effects. It verifies pending leases never invoke disable, without opening
libseat or exporting test-only production APIs. Tests remain outside `src`.

The `native_owner_retirement.rs` mount exercises the private production retirement
owner with simulated worker/disposition effects. Its external fixture checks
held bytes, exact successor identity, and terminal error custody without exposing
a public completion constructor. It does not construct a native scanout, exercise
KMS, or establish device cleanup. The exception permits this mount only.

The external `presented_projection.rs` fixture retains the existing private
projection and geometry controls relocated from the production module. Its mount
does not expose projection internals publicly or change the tested transitions.

The external image-snapshot ownership fixture mounts beside private plane fields
so ordinary socket descriptors can check duplicate ownership and retained-source
lifetime without constructing an EGL context or exposing a public fake-image
constructor. It proves descriptor custody only, not DMA-BUF import or rendering.

The window-allocation publisher mounts an external shutdown fixture beside its
private pending acknowledgement and applied metadata. It drives the same passive
publisher and quiescence entry as production through real channels, without a
native scanout constructor. The exception permits that test mount only; it is
not a device, frontend-worker or full owner-loop execution.

The native launcher activation owner mounts an external fixture beside its
private pending reply and FIFO. It checks reservation before intake, exact
outcome retention through returned refusal/close, and charges retained until
the file journal accepts custody. Connection facts are supplied; requests and
event reads cross the real 9P server. This is not kernel backpressure or launch
execution. The Session queue tests use the public native service with actual
private sockets and need no private production test mount.

### Private custody and capture fixtures

The t331 custody-dispatch and t339 capture tests mount external files from
`tests/support` inside their owning modules. They inject observer failures,
supplied GPU completion, epoch invalidation, snapshot-budget exhaustion, and
endpoint replacement without devices. Public injection APIs would let callers
fabricate custody or completion, so the mounts and test-only inspection hooks
are exact-path exceptions in `source-layout-exceptions.txt`. The backend also
reuses the runtime sealed-image fixture under `cfg(test)`; it adds no production
acceptance path. All assertions remain outside `src`, including the native
capture lifecycle tests. These exceptions authorize private test access only,
not inline test bodies, production hooks, or larger source files.

The D4 owned-ring export and persistent owner mount external fixtures beside
their private state. They exercise reservation refunds, exact retry identities,
status-before-slot-release ordering and retired worker custody without exposing
production mutation hooks. Test bodies stay in `tests/support/owned_ring_export.rs`
`tests/support/shell_owned_copy_owner.rs` and `tests/support/owned_ring_transport.rs`; their source-layout exceptions
cover only those fixture declarations.

The combined-frame research credit fixture mounts
`tests/support/combined_frame_credit.rs` inside the existing validation worker.
Its `cfg(test)` fields and dispatch glue tag the real pending rows and route real
validated pixels without introducing a second allocator. Assertions live under
`tests/support/combined_frame_credit/`; ordinary completion behavior is unchanged.
The two exact layout exceptions cover that test wiring and the ordinary ring Job
initializer, not production APIs or a renderer retirement proof.
