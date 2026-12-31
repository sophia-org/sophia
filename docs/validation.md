# Validation

**Role:** reproducible validation catalog.

The active product is native X11 with namespace admission, portals, external
WM policy, and Engine-owned CPU/DMA-BUF presentation. Retired compatibility
frontends are preserved under `research/` and are not validation gates.

Sophia's default validation path must not require native renderer libraries,
kernel devices, a display server, or network access. The default suite protects
the data model, protocol authorities, runtime reducers, renderer admission
records, and deterministic backend seams.
Default physical input validation uses `QueuedInputPoller`. Native libinput
coverage is feature-gated and opt-in; ordinary workspace validation must prove
physical input intake with deterministic queued packets and must not open
`/dev/input` devices.

Run before committing ordinary changes:

```sh
cargo fmt --check
tools/audit_source_layout.sh
cargo test --workspace --offline
```

The broader development gate, `cargo xtask check`, runs workspace tests with
`--all-features`, including the `sophia-session` library's `native-session`
controls and socket-directory tests. It therefore needs the native development
libraries at build time. Tests use an isolated configuration directory and
the gate clears the inherited destructive scanout-smoke opt-in. Explicitly
ignored hardware and component-acceptance tests remain separate; enabling
the feature is not permission to access live input or display devices.

The workspace test child receives `/dev/null` as standard input. The protected
GPU proof fixture also declares its own standard descriptors, so a socket
inherited from a terminal or agent launcher cannot change the test's result.
The production proof still refuses inherited sockets.

### When to run older proofs

Run physical `glxgears`, pc105 keyboard, exhaustive X11 reservation,
Chromium fixture and human-visible QEMU/RFB checks only when they cover a
promoted product change. Name the behavior each check will verify before
scheduling it. Keep guest observations separate from physical results.

### Profile-guided Session builds

Use one writable worktree, toolchain, Cargo lockfile and release configuration
for all three builds. The helper instruments the Session executable and the
five workspace libraries used in the t344 comparison. It prints the binary's
path and SHA-256. Record each build before starting the next one, since Cargo
uses the same output filename. Running the helper only builds the executable.

```sh
profile_dir=$(mktemp -d)
cargo-slot sophia tools/build_session_pgo.sh control
cargo-slot sophia tools/build_session_pgo.sh generate "$profile_dir"
```

Run the instrumented binary through representative workloads in a private
guest. Set `LLVM_PROFILE_FILE` there to a writable private directory and a
unique filename such as `/run/pgo/session-%m-%p.profraw`. Shut Session down
normally and collect the raw profiles. Keep evaluation boots separate from
training. Merge the collected files with a compatible LLVM profiler, then
build the optimized executable in the original worktree.

```sh
llvm-profdata merge -o "$profile_dir/session.profdata" "$profile_dir"/*.profraw
llvm-profdata show "$profile_dir/session.profdata"
cargo-slot sophia tools/build_session_pgo.sh use "$profile_dir/session.profdata"
```

The QEMU CPU scenario can build a training image and return the Session
profile over a private virtio channel after the workload exits. On a
Linux host with the QEMU harness prerequisites, run these commands in the
same worktree. A fresh output directory keeps the training boot and its
artifacts together.

```sh
training_dir=$(mktemp -d)
export SOPHIA_QEMU_OUT_DIR="$training_dir"
export SOPHIA_QEMU_EVIDENCE="$training_dir/serial.log"
export SOPHIA_QEMU_SCENARIO=cpu SOPHIA_QEMU_CPU_PGO=1
cargo-slot sophia tools/build_qemu_session_initramfs.sh
cargo-slot sophia tools/qemu_session_harness.sh
llvm-profdata merge -o "$training_dir/session.profdata" "$training_dir/session.profraw"
cargo-slot sophia tools/build_session_pgo.sh use "$training_dir/session.profdata"
unset SOPHIA_QEMU_CPU_PGO SOPHIA_QEMU_SCENARIO SOPHIA_QEMU_EVIDENCE SOPHIA_QEMU_OUT_DIR
```

The CLI reports completion after checking the workload result and the
profile digest from the guest. To train on both t344 workload families,
build one instrumented image with the CPU `gpu-bar-dma` peer and Hagia
from the comparison package and run it twice. The panel boot checks
the authenticated WM, mapped control ring and 360 presented generations.
The X boot uses the same instrumented executable. Use separate output
directories so both raw profiles survive.

```sh
training_dir=$(mktemp -d)
export SOPHIA_QEMU_PANEL_PEER=/absolute/path/to/gpu-bar-dma
export SOPHIA_QEMU_PANEL_WM=/absolute/path/to/hagia
export SOPHIA_QEMU_SCENARIO=cpu SOPHIA_QEMU_SINGLE_CARD=1
export SOPHIA_QEMU_OUT_DIR="$training_dir/image" SOPHIA_QEMU_CPU_PGO=panel
cargo-slot sophia tools/build_qemu_session_initramfs.sh
export SOPHIA_QEMU_INITRAMFS="$SOPHIA_QEMU_OUT_DIR/sophia-$(uname -r).img"
export SOPHIA_QEMU_OUT_DIR="$training_dir/panel"
export SOPHIA_QEMU_EVIDENCE="$SOPHIA_QEMU_OUT_DIR/serial.log"
tools/qemu_session_harness.sh
export SOPHIA_QEMU_OUT_DIR="$training_dir/x" SOPHIA_QEMU_CPU_PGO=1
export SOPHIA_QEMU_EVIDENCE="$SOPHIA_QEMU_OUT_DIR/serial.log"
export SOPHIA_QEMU_CPU_SECONDS=12 SOPHIA_QEMU_CPU_GRACE=5 SOPHIA_QEMU_CPU_RATE=30
export SOPHIA_QEMU_CPU_DAMAGE=full
tools/qemu_session_harness.sh
llvm-profdata merge -o "$training_dir/session.profdata" "$training_dir/panel/session.profraw" "$training_dir/x/session.profraw"
cargo-slot sophia tools/build_session_pgo.sh use "$training_dir/session.profdata"
unset SOPHIA_QEMU_CPU_PGO SOPHIA_QEMU_SINGLE_CARD SOPHIA_QEMU_INITRAMFS SOPHIA_QEMU_SCENARIO
unset SOPHIA_QEMU_OUT_DIR SOPHIA_QEMU_EVIDENCE SOPHIA_QEMU_PANEL_PEER SOPHIA_QEMU_PANEL_WM
unset SOPHIA_QEMU_CPU_SECONDS SOPHIA_QEMU_CPU_GRACE SOPHIA_QEMU_CPU_RATE SOPHIA_QEMU_CPU_DAMAGE
```

Keep the source revision, Rust and LLVM versions, training workload, profile
hash, release hashes and compiler diagnostics with the timing receipts.
LLVM can emit a release even when its function profiles do not match. The
helper exits unsuccessfully and withholds the executable hash if LLVM
reports a missing function profile or a control-flow hash mismatch. If
either occurs, train again from the exact source in the same worktree.
Compare against the helper's `control` build to isolate profile use. Compare
separately against the ordinary release to measure the deployable change.

### Offscreen renderer tests on a selected GPU

Use `tools/run_render_node_test.py` for an already-built test that accepts
`SOPHIA_TEST_RENDER_NODE`. It selects one GPU by PCI identity and gives the
test only that render node. Primary DRM cards, physical input, VTs and live
session sockets are absent; home, runtime and temporary directories are private.
Both agents can run correctness tests on different GPUs. Performance results
still need a quiet host, and display/KMS tests need separate ownership.

```sh
cargo build --locked --release -p sophia-linux-peer --example namespace_check
python3 -B tools/run_render_node_test.py \
  --namespace-check "${CARGO_TARGET_DIR:-$PWD/target}/release/examples/namespace_check" \
  --pci 0000:16:00.0 --sha256 FROZEN_TEST_SHA256 \
  --output /absolute/new/receipt --timeout 60 \
  -- /absolute/frozen/test --ignored --nocapture --test-threads=1
```

The output directory must be new. It keeps the executable, its hash, command,
device and namespace admission, stdout/stderr and exit/timeout result. Runs on
one GPU serialize through a nonblocking lock. There is no unconfined fallback.
That lock coordinates these runners; it does not exclude the live desktop or
other programs that already use the device.
A zero exit only means the admitted executable finished; use a test that
asserts it exercised hardware and checked pixels, rather than silently skipping.
The runner deliberately strips ambient graphics/loader flags, so select a
frozen executable with the runtime libraries it needs available in `/usr` or
the Nix store. It does not build or install anything.

The receipt records the runner, helper and test hashes. Record the host
library versions when qualifying a recipe. The minimal `/etc` contains
only the loader cache. A signalled workload returns 128 plus the signal
number. The admission file is in the
test's writable artifacts directory, so it is evidence from a reviewed test,
not an immutable audit against a test that rewrites its own results.

The runner is trusted host tooling, not a defense against a hostile process
of the same host UID. Private namespaces and descriptor cleanup confine the
test and its children; the two agents also keep separate source/build owners.
See the [GPU development plan](notes/plans/b0yjm547-separate-gpu-development-from-the-live-desktop.md).

### Shader Sources

The renderer's GLSL lives in its own files under
`crates/sophia-renderer-native-egl/src/gl/shaders/`, embedded at compile time by
`include_str!`, so nothing is read at runtime and there is no asset to deploy.

The reason they are separate files is that a shader error is otherwise not
discoverable until a GPU refuses it, and that refusal is not fatal by design: the
pipeline records `status=unavailable`, falls back to the direct program, and the
session runs on with its filtering silently uncorrected. That is right at runtime
and a poor place to find a typo. A GLSL front end finds it first:

```sh
tools/check_shaders.sh          # or SOPHIA_GLSLANG=/path/to/glslangValidator
```

It refuses to run without a validator rather than passing, and refuses a run that
matched no shader sources rather than reporting success over nothing. It is a
front-end check only: it says the source is valid GLSL, not that a driver's
limits were respected or that a uniform was bound.

### Bounded Formal Transition Model

Milestone 12 adds unattended TLA+ gates for visual candidate preparation,
submission, output-scoped retirement, terminal settlement, resource release,
X11 admission recovery, and full-geometry feedback. They are not Milestone 11
installed-session requirements and add no physical operator steps.

The model and its action-to-Rust boundary map live under `validation/tla`.
Sophia pins the command-line TLA+ Tools v1.7.4 jar by SHA-256. Once that
artifact has been obtained, the check is entirely offline and leaves its TLC
state in a temporary directory:

```sh
SOPHIA_TLA2TOOLS_JAR=/absolute/path/to/tla2tools.jar tools/check_tla.sh
```

The bounded configurations explore retirement and supersession ordering,
exact PresentedBuffer selection through proactive or timeout recovery,
ownership of a software Present by one native frame, move/resize geometry
feedback, exact cached workspace assignment, pixel-silent first-admission
retry, public policy negotiation and transfer assembly, and atomic
multi-output projection.
`TabDescriptorPresentation` checks tab candidate freshness and capture lifetime
across layout changes and shell loss. Its stale-candidate and lost-capture
negative controls must violate `CoherentPresentation` and `ExactActivation`,
respectively. Independent tab wire and protected client checks run through
`tools/check_shell_protocol.sh`; `tools/check_policy_protocol.sh` checks the
WM file export and independent C SDK peer. Hagia and
Narthex run their own `SOPHIA_ROOT=/path/to/sophia nimble test` gates.
These offline checks are separate from the [tabbed-layout operator gate](tabbed-layouts.md#verification-and-operator-acceptance).

`tools/check_control_protocol.sh` checks the
[administrative files](sophia-admin-files.md), the Rust and pinned Go clients,
real Unix endpoint, config opt-in, sequencing, dispatch recheck, cancellation,
deadlines, and bounded queue pressure. Add `--live-owner` to require the
cross-namespace denial proof and the live session owner fixture: policy
success waits for Engine settlement; restart waits for the intended
replacement's first commit. These tests use temporary sockets and supervised
test processes, not a graphical session. Installed input/render fairness is a
short optional operator smoke. Scripted reload remains deferred.

Run `cargo test --offline -p sophia-runtime --test scripting_clients` to
check the [Python and Go examples](../examples/scripting/README.md) with
private inspection and admin sockets. The Go dependency must already be
cached. A test owner publishes snapshots and settles requests. The test
checks recovery after lost events, revocation without replay, read-only
access and progress with a paused or disconnected client. It also rejects
clients that send a command twice or hide a gap. Session and WM
responsiveness require a separate run.

The Rust WM and shell socket codecs are retired. Protocol tests require their
former message numbers (WM 32–55; shell 96–122 and 160–202) to fail as unknown
kinds. WM row values retain their golden corpus through `policy_record_corpus`;
complete file envelopes, arrays and controls retain their own malformed-input
tests. The generator still checks file rows, output/control contracts and the
C SDK's pinned compatibility artifacts, but cannot regenerate the retired Rust
WM frame codec. C SDK artifacts retire with the coordinated SDK update.

`ShellWorkAreaCoordination` checks that a future ready shell reservation,
derived work area, and exact WM projection promote as one coherent generation;
normal shell or WM failure preserves the prior presented bundle. It is a target
pre-schema model and is not evidence of a production shell runtime.
`OutputTopologyLifecycle` checks the current native owner's rescan boundary:
replaceable hotplug hints, one routed-input epoch advance, old-scanout
retirement, complete multi-consumer publication, current policy settlement,
and presentation-before-input. No-output and bounded rebuild failure remain
recoverably quarantined.
The frame-ownership model permits an unrelated frame to submit and retire first
and proves that only the exact bound frame can emit feedback.
`GeometryFeedback` separates full rectangles from pixel readiness and proves
no-op silence plus convergence after late-target/FIFO rollback.
`PolicyConnection` requires the full client, connection-epoch, and transaction
identity for admitted work.
`PolicyProjection` requires proposals to answer an outstanding server-issued
request for the current scene generation. `PixelSilentAdmission` preserves the
owner and one bounded retry before withdrawal. They remain suitable for
routine validation. A TLC counterexample that changes implementation behavior must
become a deterministic Rust regression before the model or implementation is
corrected. The models are not refinement proofs and must not be weakened to
accept a known Rust shortcut.

Specula is an optional development audit, not part of the build or installed
session. Its commit pin, narrow runner, retained findings, and artifact policy
live under `validation/specula`.

### Complementary Architecture Models

The bounded Alloy and SMT-LIB2 gate complements TLA+ without translating or
duplicating the temporal models. Alloy checks finite authority,
protection-domain composition, action-capability, policy-operation binding,
and target topologies. Z3 checks target geometry/disclosure arithmetic,
policy presentation geometry, and consumes
schema-generated `sophia_wm_v1` widths and maxima for wire-bound proofs.
Every protected query is paired with a retained negative control that must
produce a counterexample or satisfiable witness.

The model inventory, scopes, correspondence, proof limits, official Alloy
archive hash, and optional Z3 5.x differential are documented under
`validation/architecture`. The stable unattended gate requires Alloy 6.2.0 and
Z3 4.16.0 and performs no network access:

```sh
SOPHIA_ALLOY_ARCHIVE=/absolute/path/to/alloy-6.2.0-linux-amd64.tar.gz \
  tools/check_architecture_models.sh
```

These models are bounded decision evidence, not Rust refinement proofs. The
target models remain pre-schema; their symbolic count, precision, and rate
budgets are not wire constants. Spin/Promela, dependency-policy automation,
and fuzzing remain candidates until they have retained models or corpora,
expected outcomes, and reproducible gates.

### Public WM file contract

The WM role uses 9P2000.L. Complete file records replace the retired WM IPC
begin/chunk/end framing. Run the independent C SDK peer against the production
file export and the generic owner controls with:

```sh
tools/check_policy_protocol.sh
```

This gate runs the WM file envelope, arrays, controls and admission tests;
capability selection; the profile reducer and bounded I/O; peer endpoint
admission; and the Engine projection reducer. Session's worker tests include
an independently compiled C SDK client that exchanges a profile, configuration,
a multi-read snapshot, a projection and a session operation through the real
export. Additional protected C peer tests exercise stale/timeout recovery and
control-driven replacement through Session's supervisor and settlement owner.
The protected recovery test supplies layout failure; it does not prove a
physical resize deadline or presentation. No graphical session is accessed.

The old IPC conformance host, archived revision-3 client runner and their
framing-specific transport tests are retired. Their prior results remain
historical evidence, not claims about this gate. The generic policy reducers
and file tests retain epoch, capability, complete-record, profile, settlement
and recovery checks. The assertion mapping is recorded in the
[IPC retirement investigation](notes/investigations/1lty2tzb-what-ipc-code-remains-after-the-desktop-moved-to-9p2000-l.md).

`tools/check_policy_client_matrix.sh` calls the same repository gate. It no
longer builds a sibling WM checkout. Client-specific policy, restart and
physical desktop acceptance runs belong in niltempus and the client
repositories, with their own exact source and artifact bindings.

For Sophia X Authority compatibility changes, also run the focused wire suite
and the real-client smoke that exercises the touched path. The
[X11 compatibility matrix](x11-compatibility-matrix.md) identifies each
probe's precise proven surface and next gate; do not treat this list as a full
X server conformance suite:

```sh
cargo test --offline -q -p sophia-protocol
cargo test --offline -q -p sophia-portal
cargo test --offline -q -p sophia-x-authority --test x11_wire
cargo test --offline -q -p sophia-x-authority --lib font::
cargo test --offline -q -p sophia-x-authority --test x11_wire x_server_frontend_routes_selection_notify_to_the_requestor_client -- --exact
cargo test --offline -q -p sophia-x-authority --test x11_wire cross_namespace_executor_installs_property_and_notifies_requestor -- --exact
cargo test --offline -q -p sophia-portal --test portal_files
cargo test --offline -q -p sophia-x-authority --test x11_wire clipboard_files::
cargo run --offline -q -p sophia-cli -- x-authority-xclock-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xeyes-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xwininfo-root-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xprop-root-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xsetroot-name-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xlogo-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xmessage-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xrandr-query-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xcalc-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xterm-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xterm-render-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xterm-input-smoke
cargo run --offline -q -p sophia-cli -- x-authority-xterm-two-client-smoke
cargo run --offline -q -p sophia-cli -- x-authority-kitty-input-smoke
dbus-run-session -- cargo run --offline -q -p sophia-cli -- x-authority-zenity-smoke
```

The Kitty input smoke is a strict promotion gate. It launches unconfigured
Kitty, waits for two DRI3/Present submissions, verifies the client-visible XKB
mapping, focuses the mapped surface, routes `ll` plus Return, and requires both
the exact shell result and a later Present. A failure is actionable evidence;
do not replace it with a wire-write-only assertion.

Whole-desktop QEMU acceptance and attended GTK/TTY recipes live in niltempus.
Sophia retains their generic evidence readers and protocol regression checks.

The real-client smokes are regression smokes, not full X server conformance
tests. Their reduced output must keep `first_error=none`, report the
proof-window outcome explicitly, and include request/opcode counters so future
client-driven regressions show which compatibility surface changed. The
external probe harness fails if it observes any client-visible X protocol
error, even after a drawing client has already produced authority transactions.
External probe binaries are resolved from `PATH`; set
`SOPHIA_XAUTHORITY_<LABEL>` to override a probe binary path for a local host.
`x-authority-xterm-smoke` is a setup/lifecycle regression, not a rendered
transaction proof; its reduced output is expected to report zero committed
runtime transactions. `x-authority-xterm-render-smoke` is the separate drawing
transaction and materialized CPU-pixel proof. The guarded session tools are the
separate Engine/KMS evidence.
`x-authority-zenity-smoke` is a GTK software-rendering regression. Prefer
running it under `dbus-run-session --` on TTY hosts so GTK reaches its DBus
startup path. It requires a committed surface, a copied nonzero `MIT-SHM`
buffer, and `first_error=none`. Pixel requirements are declarative probe policy;
the frontend does not branch on client names.
Parse-error details include a bounded request head so extension decode failures
show the concrete minor opcode that drove the next compatibility slice.

For live composition changes that connect X Authority transaction intake to
backend-live rendered scanout reporting, run the commands below. These validate
the backend-owned production runtime as well as the Engine, renderer, and
backend boundaries:

```sh
cargo run --offline -q -p sophia-cli --features native-session -- session run --display=:177 --max-runtime-ms=6000 --inject-text=sophia
# Operator TTY proof: add --input-devices=/dev/input/by-path/...-event-kbd,
# type into xterm, and require physical_keys_routed>0 plus changed pixels.
tools/live_session_content_hardware_proof.sh
tools/vrr_hardware_proof.sh
tools/build_qemu_session_initramfs.sh
tools/qemu_session_harness.sh
tools/run_sophia_input_latency_qemu.sh
SOPHIA_QEMU_SCENARIO=emergency-recovery tools/qemu_session_harness.sh
SOPHIA_QEMU_SCENARIO=gtk-classic tools/qemu_session_harness.sh
SOPHIA_QEMU_SCENARIO=gtk-confined tools/qemu_session_harness.sh
SOPHIA_QEMU_SCENARIO=session-lock tools/qemu_session_harness.sh
SOPHIA_QEMU_SCENARIO=xtest-selection tools/qemu_session_harness.sh
tools/audit_no_xlibre_runtime.sh
tools/audit_xcentric_runtime.sh
```

The Milestone 4 proof must pass both the software verifier and the strict
schema-14 GPU verifier. A DMA-BUF-only mixed-export diagnostic does not satisfy
the gate: the retained GPU run must include the CPU background layer, positive
acquire waiting, rejection recovery, Flip/Idle and idle-fence activity, and
zero live resources. On an AMDGPU command-stream rejection, capture
`sudo dmesg -T` immediately before another graphical session obscures the
kernel validator record.

After changing deferred admission or production transaction intake, run the
real-client ordering preflight on a host with an openable DRM render node:

```sh
cargo run --offline -q -p sophia-cli -- x-authority-vkcube-admission-smoke
```

It keeps policy-managed mapping deferred, delivers only the generic
`AdmitSurface` control, and requires continued DRI3 import plus two exact
Present Complete/Idle round trips. This is a transport/admission regression;
it does not replace visible native KMS proof.

## Desktop acceptance and benchmarks

The niltempus repository owns installation, desktop workflow acceptance,
standalone client recipes, hardware comparison and benchmark orchestration.
Those checks bind their selected WM, shell and applications to a Sophia revision.
Sophia retains the generic renderer, protocol and archive readers used by them.
Deterministic checks do not establish physical display or input acceptance.
Previous evidence keeps its original source and binary identities.

## Evidence reader compatibility

`tools/check_live_record_schema_readers.sh` checks current emitters against
reviewed readers during `cargo xtask check`. Message identity includes the record
name and status: WM readiness uses schema 4, while other WM records retain their
own schemas. Session completion uses schema 18 when startup proof was requested
and schema 19 when it was not; 16 and 17 were the same pair before the
high-water fields were added, and 17 is not reused. A live session admits XTEST only under `--admit-xtest`,
which is refused beside any input-proof flag, and reports what it injected in
`sophia_live_session_xtest schema=1`. A normal completion is not startup-proof evidence.
The guard checks literal selectors and the registered parsed schema conditions;
verifier fixtures retain authority over required fields and lifecycle assertions.
Run its mutation checks with `--self-test`. New reader purposes or emitter forms
must be reviewed explicitly rather than silently excluded from the guard.

The two-xterm and paired Milestone 3 hardware launchers are retired. They exit
before touching devices or services. Their evidence verifiers and the three-class
archive entry point retain the historical schema ranges and acceptance rules;
they do not certify a current live session. Use the native integration paths below
for current sessions. The Milestone 4 GPU diagnostic remains available: it reads
historical schema 14 and current proof schema 16, accounting for Copy and Flip
separately while retaining its mixed-export and controlled-rejection requirements.

## Installed desktop validation

Installed-session packaging, activation, rollback and physical evidence gates
live in niltempus. They must validate their chosen desktop independently of
Sophia's deterministic repository gate.

## Native-only Surface Audit

Run the architecture guard whenever launch, packaging, policy, or validation
surfaces change:

```sh
tools/check_no_legacy_wm_bridge.sh
tools/check_policy_client_matrix.sh
tools/check_atomic_scanout_local.sh
```

The first gate prevents the bridge crate, bridge runtime variables, legacy
profiles, and bridge launchers from returning. The policy matrix covers generic language-neutral peers. The broad local gate checks source
layout, generated protocol artifacts, launch safety, package behavior, shell
syntax, model inputs, and the self-contained verifier regressions.

Desktop comparisons live in niltempus and never give a foreign WM a Sophia policy socket.

## Client buffer negotiation and pixels

`cargo xtask check` runs the GLX and EGL first-frame proof when a writable DRM
render node is available. It reports the hardware gate as unavailable on a
host without one; a skipped test is not pixel evidence.

```sh
tools/check_client_first_frame.sh
SOPHIA_PIXMAP_TEST_DEVICE=/dev/dri/renderD128 SOPHIA_FIRST_FRAME_REQUIRE_AUX=1 \
    tools/check_client_first_frame.sh
```

The test starts a private X frontend with the production render-device and
pixmap providers and measured modifier capabilities. Separate Mesa GLX and EGL
clients draw known colors. Each accepted DRI3 import must reach a correlated
Present, native renderer capture and exact pixel readback; the retained pixels
must also survive client exit and frontend teardown. The optional auxiliary
requirement pins the compressed-plane regression on hardware that produces
such buffers. Ordinary runs report whether that layout was exercised.

This needs GL/EGL/Xlib development files and uses only a render node. It does
not acquire DRM master, drive KMS, or connect to the live desktop. Normal-login
and physical scanout acceptance remain separate gates.

## XTEST selection between real clients

```sh
cargo xtask check xtest-selection
cargo xtask check xtest-selection --self-test
```

A headless production session (`--no-input --admit-xtest`, a private display
in `:90`–`:99`, isolated configuration) runs
`crates/sophia-session/examples/xtest_selection_driver.rs` as its client. The
driver starts two real xterms, aims XTEST motion at a marker row in the first
and reads the pointer back before any button, drags across it, then
middle-clicks the second. The gate passes only on the driver's exact pass
line, `bounded_complete`, `sophia_live_selection owner_changes>=1
conversions>=2` (xterm A taking PRIMARY, then the driver's read-back and xterm
B's paste asking for it), and a completed `sophia_live_session_xtest` with
`admitted=true refused=0 injected_buttons>=4`. Logs are kept under
`.artifacts/xtest-selection/`.

`--self-test` must fail three mutations: a drag on a blank row, a session
without `--admit-xtest`, and no middle-click. This covers the headless, no-WM
path only. A physical drag, a window manager's session and scanout are
separate evidence. The driver's `--overshoot` argument releases past xterm's
right edge, and `cargo xtask check xtest-selection --overshoot` runs the pass
with it. It was red when filed (the frontend delivered an implicitly grabbed
release by position, to xterm's shell window rather than its text widget),
read green on master a50e393f before t158's frontend seam landed, and t158's
own red and green are its wire tests; the variant stands as the two-xterm
check of the window that took the press.

The same drag and paste under Hagia, with an operator's own configuration
copied into the isolated directory, is a normal session with the driver as
its only startup application; the exact command is in the t124 investigation
note.

The QEMU guest runs it on a scanned-out head with physical input devices
present and nothing typed:

```sh
tools/build_qemu_session_initramfs.sh   # the image carries the driver and DejaVu Sans Mono
SOPHIA_QEMU_SCENARIO=xtest-selection tools/qemu_session_harness.sh
SOPHIA_QEMU_XTEST_ROW=5 SOPHIA_QEMU_SCENARIO=xtest-selection tools/qemu_session_harness.sh  # must fail
```

`tools/verify_qemu_xtest_selection_evidence.sh` reads the same counters from
the guest's serial log, plus the session's application record with the
driver's stdout matched and one bounded completion. The guest runs xterm in
the C locale, so the driver asks for UTF8_STRING and falls back to STRING as
a pasting client does. Rebuild the image after any change to the session or the driver;
the harness runs whatever image is there.

## XTEST menu, dialog and drag

```sh
cargo xtask check xtest-menu
cargo xtask check xtest-menu --self-test
```

The [driver](../crates/sophia-session/examples/xtest_menu_driver.rs) runs a
small X11 application and drives it from a second connection. It opens two
menus and their submenus, dismisses them under a pointer grab, reopens the
same dialog and drags past the window edge. It checks window pixels, pointer
queries and event delivery. The self-test must reject a missing grab, an
unpainted menu, a misplaced menu and a session without XTEST admission.
Logs go to `.artifacts/xtest-menu/`.

This headless check uses core X11 events without a WM. It reads the X
drawables. It cannot verify composed pixels, GTK behavior, 9P input or a
physical pointer. See [t060](notes/plans/queue-11-parallel-production-readiness.md#t060)
for the limit on coordinates during dismissal.

## Private remote login in QEMU

Run `cargo-slot sophia tools/remote_login/check.sh` on a Linux development
host with KVM, the [Session guest](#session-lock-in-qemu) build dependencies,
elogind, Linux user namespaces, Python, OpenSSH, Go and offline dependencies for
the [relay](sophia-operator-security.md#private-remote-login). The output
attachment case uses `dbus-run-session`, `busctl` and QEMU's D-Bus display.
The image runs without a disk, network, host input or host display.
The guest creates its accounts, keys and PAM files in memory.

For human and delegated admission the guest starts
[`sophia-prompt`](../tools/probes/operator_ssh/cmd/sophia-prompt)
in the device account on a private terminal. Guest automation supplies
the public test password only after echo is off. It checks the prompt
result, the absence of the password from the terminal output and the
restored modes. Local takeover during verification must dismiss the
prompt without an answer. Only the subsequent stream and witness checks
show that admission succeeded.

The default check boots the same image four times. Require four
`guest complete` records and 16 clean tty8 logins and logouts. Before
enrollment a missing `remote.kdl` must refuse entry without input or
spending creation. After enrollment disable and re-enable the entry.
Each refused start must exit within three seconds with no pending login.

- **Drag and output attachment** runs enrollment and two human logins.
  Interrupt a C peer's held drag with local pointer motion. Require a
  press, two exact motions, then one release at the final point before
  unlock. Check the released color twice after unlock. In the next
  login, while the C peer holds X, connect a second virtual monitor
  over the private display bus. Require closure before the lease expires,
  two enabled heads, the owed release and 20 all-black samples of each
  head before unlock.
- **Human device** runs enrollment, interrupted verification, keyboard
  takeover, lease expiry, device loss and device revocation. The Rust peer
  exercises expiry. The other stream cases use the C peer. Each operates
  an X11 witness and reads its repaints over 9P. At the cut the peer holds
  X, which does not occur in the local password. Require exactly one
  release before completing local unlock and the released color twice
  afterwards. Any other application key except Super-L and Escape, the
  lock shortcut, makes the witness fail. Killing the device closes its
  own sockets. The witness and withdrawal of the notice are independent
  checks of Session's response.
- **Human and confined agent** requires two different enrollment reviews
  and two F12 holds. For each later login the human verifies and stays
  connected with null standard input and output. The supervised reader
  receives only frames. Repaint the witness in random order and return
  to its initial color. Require the reader to identify each new color
  in a newer frame on the same scene and output. Guest root checks the
  executable, UID and process name of both reader and witness. No image
  leaves the reader. End grants by keyboard takeover, device loss, agent
  loss, expiry and agent revocation.
- **Credential expiry** enrolls a short-lived key. Check the installed
  profile passes the manager's preflight while valid. Let its wall-clock
  expiry pass with the profile unchanged. The next login must be refused
  before local PAM. This case has no active grant.

For device loss, agent loss and revocation, require the host to see
`held` or `watching` and sample the activity line for at least 600 ms.
The guest waits at most two seconds for the case name on the private
serial console. This acknowledgement never passes through the desktop
input path. The guest rechecks the witness and live processes before
reporting `removing` and triggering the cut. Require `closed` within
one second of sending the acknowledgement and before possible expiry.
The forced VT case below uses the same exchange with 800 ms of samples
and `switching` as its marker.

A missing mode, black frame during active work, unexpected pixels,
premature closure or missing acknowledgement fails the case. Keep
the stage, sample count and elapsed time. Discard all screen dumps.
Run the serial and scanout controls without QEMU using
`python3 -ISB tools/tests/qemu_remote_observer_test.py`.

For both registrations, withdraw the last grant with the local revoke
command while the device is alive. Verify the protected record names
the expected key. Disable and restore the policy, then require another
start to fail. The isolated `tools/check_operator_relay.sh` also exercises
withdrawal during review, refusal on create and resume, and cross-role
key reuse.

For lease expiry, check closure in the six-second window bounded by lock
entry and the remote prompt, allowing half a second for teardown. This
is a timing observation. Only the separate disposable holder check sees
the expiry reason directly. For takeover require a quiet 300 ms before
the key, closure within one second and delivery of the first password
character to the locker. Require successful independent local unlock.

Sample scanout during each repaint. Below the top 40 rows every pixel
must be black. In the top rows require the activity line while active
and reject witness colors and stripes. Check the bare black cover after
withdrawal. At the held key, both peers check that the exact notice color
is absent from those rows in the offscreen view. Check every pixel
of the original pin. A header read pins the newest publication, which
may have advanced during the 300 ms sampling interval. If so, require
a newer serial on the same topology, scene, output and dimensions.
Check the final witness color and absence of the notice again. Require
a stable header across this second scan. Withdrawal fails either scan.

On failure the guest reports only fixed categories for the peer error,
process state, witness state and stream hangup. An open stream cannot
prove grant liveness. After a bad sample the host keeps the failure
and reads at most 8 KiB of serial diagnostics over half a second,
reporting only recognized markers. It sends no acknowledgement.

Run `cargo-slot sophia tools/remote_login/check.sh --vt` separately to
exercise a managed terminal switch. This guest adds polkitd and the
host's stock login1 actions. It enrolls the device and switches from
tty8 to tty1 with Ctrl+Alt+F1 while the peer holds X. Require closure
within one second and confirm that the witness has received the release
while tty1 is active. The guest blanks tty1 so every sample across the return to
tty8 must be black. Take 40 more black samples, then type the full local
password. Require the release color twice after unlock and clean logout.
The final login on this boot forces a switch to tty9 with `chvt`
while input is held. Require the witness release on tty9, closed
streams, manager exit 1 and an unfinished marker. The forced switch
bypasses the managed handoff. This checks interrupted login cleanup.
It does not exercise in-place recovery.

These are samples of virtual outputs. A loss just after the
quiet period could coincide with the key. The check cannot establish
continuous privacy between samples, physical takeover, an outstanding
request at the instant of takeover or the suitability of a real
account's PAM policy. Supplied-input tests cover pending work separately.

## Disposable input on a native guest seat

Run `cargo-slot sophia tools/remote_login/check.sh --seat` with the
same guest dependencies. The diskless image uses the tty8 PAM manager
and the package built by `tools/remote_login/seat-kit.sh`. The manager
pins the selected keyboard, checks the active local login, arms the
emergency guard and starts the supervisor. The package builds `sophia`
with `native-session`: without it the guard command does not exist, the
guard never arms and the manager stops after PAM. Session checks its root
parent and receives the pinned sysfs directory on their private socket.
The supervisor checks the exact enrollment and grant, including the
signed window and driver. Session also requires a fresh local F12 hold
and release at each presented review. Only the diskless guest automates
the gestures, through QMP.

Require both a held key and a held drag to reach the confined X witness.
Leave the next record pending. Check the exact grant journal and cause
for QMP pointer motion and Session lock entry. For each motion case
observe the held state and activity line together. For each lock case
require release before typing the guest unlock password. Sample the
released state twice. The no-motion control must reach the deadline and
fail the trial. Require five clean logouts, each with fresh state.
A missing startup case and an emergency chord during review must both
restore tty8, leave the unfinished marker and block reuse. Expect one
`guest complete` line. A login that stops early reports
`stopped-before-STAGE after-MARK`. The mark is the last fixed name
present in the state directory: `login` when PAM did not finish,
`unfinished` after PAM, `started` after the guard armed, `supervisor`
after its checks, `session` once Session sent its key, then the
approval stages. When the grant ends the supervisor records which line
Session sent as `saw-interrupted`, `saw-locked` or `saw-expired`, before
checking that it is the expected one. When a review ends without
approval the supervisor records Session's own reason as `why-hold-too-short`,
`why-hold-too-long`, `why-hold-stale`, `why-input-interrupted` or
`why-expired`. A `short` case holds F12 for 0.3 seconds and requires
the first of these. Marks are kept for the whole start, so `after-MARK`
names the last stage really reached. An expiry can therefore never be
read as an interruption. The run may last 90 seconds and each approval
keeps the ordinary 30 seconds, so a person can give both F12 holds. The
pending record still ends two seconds after the hold. No error text leaves the guest. Virtual devices cannot qualify physical input,
human consent, greeter fallback or the lock shortcut.

The grant needs exactly one presented head. On a machine with several
connected outputs, build the package with the output to use and every
output to switch off:
`seat-kit.sh ABSOLUTE_NEW_DIRECTORY ENABLED DISABLED...`. The names go
into the package's desktop profile with strict availability, so Session
refuses to start if a named connector is missing. Run
`cargo-slot sophia tools/remote_login/check.sh --heads` for the same
seven cases on a guest with two connected heads, `Virtual-1` enabled
and `Virtual-2` disabled. The guest first requires both connectors to
report connected. A pass shows one of two connected heads carrying the
grant. It does not show held input on two heads or on a mirror.

To inspect the inert package, run
`cargo-slot sophia tools/remote_login/seat-kit.sh ABSOLUTE_NEW_DIRECTORY`
as an ordinary user under a private directory. The package has no state,
account selection, service or activation step. The separate tty8 trial
expects root custody under `/opt/sophia-window-trial`, including a private
state directory with a fixed account, selected keyboard and one case.
A spent start must never be reset. The ordinary login has no entry to this
grant. Stop before installation and obtain separate approval for any visit.

[seat-install.py](../tools/remote_login/seat-install.py) is the only
supported way to place the package on a machine. It runs as root and
has four commands. `install` checks the ten files against a hash list,
refuses any existing destination and registers a stopped runit service
for tty8. It creates no state. `case` arms exactly one start for a
held key or drag, with motion or lock as the cause. It keeps the
previous state directory as `used.N`, and refuses to continue past a
start that did not finish unless told `--after-unfinished`. `report`
prints each start's case and the fixed marker names it reached.
`remove` withdraws the service link and renames the installation.
Nothing is deleted or reset, and tty7 is never touched.

Set `SOPHIA_XTASK` to the absolute path of the built `xtask` when
checking the four commands as namespace root in private directories.
For example, run both steps in the same Cargo slot.

```sh
cargo-slot sophia bash -ec '
  cargo build --locked --offline -p xtask
  SOPHIA_XTASK="$CARGO_TARGET_DIR/debug/xtask" tools/remote_login/seat-install-check.sh
'
```

The check starts no login and shows nothing about a real seat.

## Session lock in QEMU

The `session-lock` scenario exercises the native lock input path with
a virtual keyboard. The guest runs the GTK proof (zenity, classic
profile) with the Factotum agent, its PAM helper and real PAM. Guest init
writes a root-owned `sophia-lock` stack (`examples/pam.d/sophia-lock`) and a
test account whose password is `sophialock`. `--inject-session-lock`, a
proof-only option, locks once the input proof is armed. Before that
point the proof routes no keys and could miss a leak. The host types
a wrong password. After PAM rejects it, the injected lock shows a
neutral activity line on both virtual outputs. The host waits for
Session to confirm presentation on both before typing the right
password. The first input batch must withdraw the line and still
reach the lock. After unlocking, the host completes the GTK proof.

```sh
tools/build_qemu_session_initramfs.sh   # carries sophia-factotum, its PAM helper and pam_unix
SOPHIA_QEMU_SCENARIO=session-lock tools/qemu_session_harness.sh
```

With `SOPHIA_QEMU_TWO_LAYOUTS=1` the seat has a US and a German layout,
and the host switches to German before the lock. The password and
zenity's text both hold keys that differ, so the run passes only if the
lock and the X client got the switched layout.

zenity's stdout must be exactly the text typed after the unlock, so a key
that leaked past the lock fails the run. `tools/verify_qemu_session_lock_evidence.sh`
checks the record in order (the armed input proof, locking, locked, a
rejected first attempt, activity presented, watch closed, plain cover
on both outputs, an accepted second attempt, unlocking, unlocked) and
that neither password appears in the evidence. The
[activity check](../crates/sophia-session/src/live_session/lock_activity_proof.rs)
uses the same lock epoch throughout. It has no remote connection or
grant. The binding itself and the
attended checks (VT switch, hotplug, agent loss) are t297's.

The `session-lock-provider` scenario also configures a renderer. Only the
injected proof waits for Session to observe a negotiated provider connection
before starting the lock. Real lock requests can cover the seat immediately,
even if the renderer never connects. The verifier separately requires the
stand-in to report its first event before the lock reaches `locked`. Run
each of `baseline`, `flood` and `stall` via `SOPHIA_QEMU_LOCK_PROVIDER_MODE`
to check unlock with a serving, busy or unresponsive renderer.

## X11 conformance profiles and XTS5

```sh
cargo xtask check x11-profile --profile=all \
    --output=$PWD/.artifacts/x11-profile-$(git rev-parse --short=8 HEAD)-all \
    --target-dir=$PWD/.artifacts/x11-profile-target --timeout=1800
```

Both paths must be absolute and under the repository's `.artifacts`: the gate
refuses a relative one ("output and target must be disk-backed children") and a
directory that already exists.

The two independent conformance profiles, `xtest` and `native-input`, run
from a snapshot of the committed source against real private sockets and
must both read PASS. XTS5, the X.Org X Test Suite, runs through the same
gate against `x11_conformance_host` when a built checkout and a purpose
manifest are named; without them the report says `XTS5 BLOCKED`, which is a
statement about the run, never a pass:

```sh
cargo xtask check x11-profile --profile=all \
    --output=$PWD/.artifacts/x11-profile-$(git rev-parse --short=8 HEAD)-xts \
    --target-dir=$PWD/.artifacts/x11-profile-target --timeout=1800 \
    --xts-root=$HOME/src/xts \
    --xts-expected=tools/probes/x11_conformance/xts_expected_selected_core.json \
    --xts-scenario=selected-core --xts-timeout=900
```

`~/src/xts` is a checkout of `gitlab.freedesktop.org/xorg/test/xts`, built
with `./autogen.sh && make`, with `tools/probes/x11_conformance/xts_check.sh`
copied over its `check.sh`. Scenarios and their manifests are enumerated
from the built suite by `xts_select.py`, never typed, following the
preprocessor's inclusions (`>>INCLUDE` and the GC components an
`>>ASSERTION gc` names) so a manifest counts what TET runs:
`xts_expected_selected_core.json` is nine cases around windows, properties,
atoms, selections and focus; `xts_expected_xproto.json` is every core
request's wire test, 122 cases and all 389 purposes, the `TOO_LONG`
purposes among them since t165 let a flooding client be served and t174
framed the BIG-REQUESTS encoding they use; and `xts_expected_arcs.json`
is XDrawArc, XDrawArcs, XFillArc and XFillArcs, 304 purposes across every
GC component, which the mi arc ports (t176, t178, t179) and IncludeInferiors
(t181) pass wherever Xorg's own mi does -- its eight declared WARNINGs are
pixel checks Xvnc fails identically. The other Xlib drawing scenarios
follow it, each run on the host and on Xvnc through the same adapter:
`xts_expected_lines.json` (XDrawLine, XDrawLines, XDrawSegments),
`xts_expected_points.json` (XDrawPoint, XDrawPoints),
`xts_expected_fills.json` (XFillPolygon, XFillRectangle, XFillRectangles),
`xts_expected_rectangles.json` (XDrawRectangle, XDrawRectangles) and
`xts_expected_images.json` (XPutImage, XGetImage, XGetSubImage). On all
five the host passes exactly the purposes Xvnc passes, except two
XGetImage and XGetSubImage purposes that read a window's border: Sophia
draws no window borders, so they are declared by that decision. A text
scenario (the XDrawString and XDrawText cases) does not run yet: its
purposes need the suite's own test fonts on a font path, and every one is
UNINITIATED on Xvnc as on the host. `xts_expected_colors.json` (the Xlib7
colour and colormap cases and Xlib10's install and list cases) and
`xts_expected_gc.json` (the Xlib8 GC cases) followed the same way. Their
declarations are the suite's omissions, the colour classes a TrueColor-only
screen cannot offer, purposes Xvnc fails identically, and t210 and t212.
Some cases are left out: XAllocNamedColor and XLookupColor stop before
their last purposes on Xvnc as on the host, XInstallColormap's fourth purpose is unstable until t210 gives it the ColormapNotify it waits for, and XChangeGC, XCreateGC,
XGetGCValues and XSetFont wait on t201's font path.
`xts_expected_windows.json` is the Xlib4 and Xlib5 window cases (304
purposes, run without XTEST): the host passes 241 where Xvnc passes 277
on the same cases, and the declarations are the suite's omissions,
backing store (not offered), one screen, the no-borders decision for
border pixels, purposes Xvnc answers the same, and t214 to t218 and t227
for the rest; XChangeWindowAttributes, XCreateWindow, XDefineCursor and
XUndefineCursor wait on t201's font path. The event section (`Xlib11`, every
event type, 195 purposes) is `xts_expected_events.json`: it runs with
`--xts-admit-xtest=yes` (the adapter's `--admit-xtest`), which starts the
host with XTEST admitted so the suite's extended purposes inject their
input; the host passes 123 where Xvnc passes 121, and every declared row
that is the authority's names its task (t199, t211, t220). A
manifest is the suite's account of itself: every purpose is
listed, and one the suite or the authority cannot pass today is declared
with its disposition and a reason (`xts_declare.py`, from a real journal and
the reviewed `xts_reasons_*.json`), never removed. The gate reads PASS only
when every manifested purpose starts and meets its declaration, a declared
purpose that starts passing fails it as a stale manifest, and the verdict
line carries the count: `XTS5 PASS (339 passed, 50 declared)` is 50
purposes of debt, each naming its row.

x11bench, an independent Xlib/XRender/Xft drawing suite, runs through the
same gate as a pixel oracle for the fixture host's CPU raster:

```sh
cargo xtask check x11-profile --profile=xtest \
    --output=$PWD/.artifacts/x11-profile-$(git rev-parse --short=8 HEAD)-x11bench \
    --target-dir=$PWD/.artifacts/x11-profile-target --timeout=1800 \
    --x11bench-bin=$HOME/src/x11bench/build/x11bench \
    --x11bench-expected=$PWD/tools/probes/x11_conformance/x11bench_expected.json
```

`~/src/x11bench` is a checkout of `github.com/KarpelesLab/x11bench`, built
with `cmake -B build && make -C build`; its committed references are not
used. The gate re-enters itself through `xtask namespace` with a private `/tmp`, no
network or System V IPC and a cleared environment, starts the host and
TigerVNC's Xvnc there at the host's own screen size in pixels and
millimetres (read from each setup reply and required to match, because Xft
derives its DPI from the millimetres), generates the references on Xvnc,
requires Xvnc to pass every test against them, and then runs the host
against the same references. Without the binary, Linux namespaces or Xvnc the
report says `x11bench BLOCKED`. `x11bench_expected.json` names every test
the suite lists; one the host does not pass is declared `FAIL` with a
reason, a declaration that starts passing fails the run as stale, and the
verdict line carries the count, as XTS5's does.

## xterm as a pointer oracle

```sh
cargo xtask check xterm-pointer-oracle
cargo xtask check xterm-pointer-oracle --self-test
```

The same headless session and isolation as the selection gate, with
`crates/sophia-session/examples/xterm_pointer_oracle.rs` as the client. It
starts a real xterm whose command turns on SGR button-event mouse tracking
and copies the pty's input to a file, injects XTEST motion, press, drag and
release at chosen cells, and reads xterm's own reports back: `CSI < 0;col;row
M` for the press, `32;col;row M` for each drag cell, `0;col;row m` for the
release, `1` and `2` for buttons 2 and 3. What is in the file is what the
frontend delivered to the text widget, on which window, at which cell, with
which button state. Button-event tracking is the mode that matters: xterm
then relies on its `<Btn1Motion>` translation for drag motion, as an
ordinary xterm does when selecting, so a frontend that delivers motion only
to PointerMotion selectors (t162) fails it on `no_drag_report`; any-event
tracking (`--any-event`) makes xterm select all motion itself and cannot see
that defect. `--self-test` must fail a session without `--admit-xtest` and an
xterm with tracking off. The driver's `--overshoot` releases past the widget's
right edge and is red until t158 lands.

## Atomic Scanout Evidence

The production-shaped scanout preflight and evidence verifiers require atomic
capability, exact request scope, steady-state page-flip delivery, explicit
resource retirement, and the reduced evidence schema. Native DRM object
identities are rejected from retained public records.

Check their deterministic fixtures without taking hardware ownership:

```sh
tools/check_atomic_scanout_verifiers.sh
```

## Keyboard independence on hardware

Sophia's headless tests cover per-device identity, arrival/departure and release
of held state. The attended two-keyboard and ordinary-session acceptance recipes
live in niltempus. Only physical observations establish unplug/replug behavior;
virtual input and deterministic tests are not hardware acceptance.

## Retiring `DEFAULT_DISPLAY`

The `DEFAULT_DISPLAY` EGL smoke is temporary, but it is not removable merely
because the GBM-backed path exists. It can be retired only after the opt-in real
render-node validation is repeatably green and the reduced public boundary is
unchanged.

Current decision: keep `DEFAULT_DISPLAY` for now as a host compatibility smoke.
The real GBM/EGL path has passed repeated local validation on the current
machine, but one host is not enough evidence to remove a broad compatibility
check. `DEFAULT_DISPLAY` remains non-production-shaped; it must not be used as
the compositor platform boundary.

Before removing it, record evidence that:

- `SOPHIA_RUN_REAL_GBM_SMOKE=1` passes after a clean build;
- the same command passes in repeated local runs on the target development
  machine;
- the GBM-backed draw smoke reaches `ClearColorReady`;
- the offscreen presentation smoke reaches `Ready`;
- the reduced frame-target allocation smoke reaches `Ready`;
- `LiveRealGbmSmokeEvidence` records `Passed` without exposing native identity;
- driver crashes remain isolated to child-process validation failures;
- no public report exposes render-node paths, file descriptors, GBM/EGL objects,
  native errors, pixels, KMS framebuffer IDs, connector IDs, CRTC IDs, or plane
  IDs.

If any condition fails, keep `DEFAULT_DISPLAY` as a host compatibility smoke and
continue treating GBM-backed EGL as the production-shaped path under
development.

Minimum host/device matrix before retirement:

- one Intel integrated GPU machine;
- one AMD integrated or discrete GPU machine;
- one machine where `/dev/dri/renderD*` exists but GBM/EGL degrades cleanly;
- one headless or restricted environment where the real smoke is skipped or
  unavailable without failing default validation;
- repeated clean-build runs on the primary development machine.

Each matrix entry must record only reduced evidence: command, pass/fail status,
draw status, presentation status, and whether a child-process crash was
contained. Do not record render-node paths, fd numbers, GBM/EGL handles, driver
error strings, pixels, or KMS object identity.
