---
id: x6z262h3
date: 2026-12-29
kind: plan
tags: [plan, portability, darwin, freebsd]
---
# Evaluate Procage for protected Sophia launches

## Native resources and containment

The [containment decision](../decisions/avnxhod5-give-components-a-9p-namespace-and-enforce-isolation-on-the-host.md) sets the direction
for [t256](../../../todo.md). The Procage trials below remain controls.
A port can advance without an upstream change or a new system service.
An unsupported protected launch stays unavailable.

1. **Read one policy.** Use the existing protected WM connection in a
   private pair. Serve only the selected authority's immutable fragment.
   Match the staged bytes, require the established activation identity
   and deny writes. Launch twice without a candidate file, checkpoint
   directory or named socket. Verify both frames, input and retirement
   on the [full guest](../../puredarwin-vm.md#full-arm64-image).
2. **Recover committed state.** Design a bounded Session-owned checkpoint.
   Stage a complete replacement for the admitted principal, profile and
   launch. Publish it atomically only after the corresponding projection
   commits. Keep the previous value on cancellation, overflow, rejection
   or partial writes. Pin a reader to one complete version. Reject retired
   writers and revoke old fids. A newly admitted successor can restore
   only compatible state for the same principal. Verify exact placement,
   focus and workspace recovery. Coordinate this with the SDK owner of
   the live connection so two consumers never drain the same replies.
   The [private pair](../../puredarwin-vm.md#private-wm-checkpoint-recovery)
   passed [both recovery scenarios](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#private-wm-checkpoint-over-9p)
   on the full development guest. Keep that pair as the control for
   host qualification. Stock kernel enforcement remains open.
3. **Qualify a host.** Compare a Sophia backend against the current
   launcher for the same role and grants. Exercise dynamic loading,
   unrelated files, sockets, network, inherited descriptors, subprocess
   lifetime, cancellation and retirement. Require positive checks and
   observable denials on an unmodified host before counting a port.
4. **Publish deliberately.** Any public file needs an agreed contract,
   matching layout and fixtures where applicable, and C and Rust SDK
   coverage together. Repeat the trials on real Session startup before
   changing a default. Keep the existing path for legacy programs until
   it has equivalent coverage, including rollback.

## Target order

**PureDarwin first, FreeBSD second.** Use macOS for host regressions
and keep Linux comparisons running throughout. Keep the guest trial
separate from the physical desktop and the platform application adapter.

1. **PureDarwin.** Use the full ARM64 guest under QEMU. Preserve the
   stock refusal and development-kernel positive case. Investigate
   enforceable stock launch options separately. Keep the desktop profile
   in its own repository.
2. **FreeBSD.** Test a descriptor-based Capsicum launch in the disposable
   VM on Crunch. Keep the physical installation detached during that
   trial. Native development on Crunch follows the [Linux 0.1 handoff
   to the x13](queue-01-critical-path.md#handoff-to-freebsd-development).
3. **Linux.** Follow the [Bubblewrap retirement plan](#retire-bubblewrap-on-linux)
   alongside the ports. Verify recovery and rollback on the installed system.
4. **macOS.** Defer AppKit until after the two native ports. Run Sophia
   as an application in the existing session.

## Shared launch requirements

1. **Check each host.** Use the [resource check](#run-the-trial)
   to cover checkpoint replacement by rename and access refusals for
   unrelated files and endpoints. Check that the child cannot write the
   policy. Compare the result with the actual [WM launch spec](../../../crates/sophia-session/src/live_session/wm/public_policy.rs).
   A Procage receipt only describes the policy it received.
2. **Isolate the launcher in Runtime.** Keep launch generations, reservations,
   role selection, child supervision and authority in Sophia. Start with
   an explicitly selected, single-role backend. Retain the Procage child
   until teardown. Distinguish the supervisor from the program it runs.
   Refuse unrepresented path remapping, device grants, extra descriptors,
   policy approximations and missing lifetime evidence. Procage 0.17.1
   requires Rust 1.98 or newer. Sophia pins Rust 1.101.0. Keep the
   dependency optional for builds that use the 1.96 workspace minimum.
3. **Prove a real Session launch.** Separate the headless owner from
   physical login, the X server and seat dependencies. Implement the
   missing Darwin role admission and exit checks. Verify the exact child
   and reservation through [Factotum](../../factotum-launch-authentication.md#protected-channel-handoff).
   Require rejection without authority, a successful [WM attach](../../sophia-wm-files.md),
   policy activation and one committed layout. Kill and restart the WM,
   reject stale access, and verify fresh authority and complete cleanup.
   Leave the public wire and both SDKs unchanged unless separately reviewed.

## Host checks

### Contributing to PureDarwin

On 31 December 2026 niltempus approved keeping the fork small. Prefer a
stock interface when it enforces the required policy. Keep Sophia's role
definitions, profile choices and launch conventions in Sophia. Preserve
the refusal on a host that cannot enforce them.

Consider one change at a time. Show what another PureDarwin application
gains and how to test it without Sophia. The first candidate is
[restricting process information queries](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#isolating-the-pidinfo-change).
Keep the executable grant and signal semantics separate for design review.

Follow [PureDarwin's contribution guide](https://github.com/PureDarwin/PureDarwin/blob/7d1df4d5c816a27a134705f5d4652578a153f25d/CONTRIBUTING.md).
Check the tracker and discuss the use case and compatibility with a
maintainer willing to own it before further kernel or library work.
For shared code, build and boot x86_64 as well as checking ARM64. Keep
the stock control and test the proposed change on its own.

### Platform checks

**PureDarwin.** [Issue 350](https://github.com/PureDarwin/PureDarwin/issues/350)
is closed. Use the [full ARM64 image](../../puredarwin-vm.md#full-arm64-image)
to check the shipped shared library. Keep the minimal disk as a control. The
[native sandbox check](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#native-sandbox-on-puredarwin)
covers case-sensitive fixtures and grouped expressions. Procage still
rejects the volume. The [channel profile test](#test-the-channel-profile-in-puredarwin)
installs the unmodified strict policy in the development guest and
requires the kernel to deny execution without a grant.

The [program grant test](#test-a-program-grant-in-puredarwin)
binds one executable when the guest launcher installs the profile.
The [Rust launcher](#test-the-rust-launcher-in-puredarwin) exercises
a separate single-process grant with both private streams. The fork's
compatibility handles still confer no authority.

The [protected WM check](../../puredarwin-vm.md#protected-wm-check)
now stages a read-only policy file and a writable checkpoint directory,
authenticates both launches and drives two surfaces on the virtual head.
It uses the single-process probe under Sophia's supervisor. Keep the
macOS token path separate. Check case and normalization variants, unrelated
files, public socket refusal and unplanned child loss before considering a
general backend. Keep rejecting paths whose identity the backend cannot verify.

[Compare the compilers](#compare-the-puredarwin-compilers)
after each change. Preserve every denial. Require the full image's stock
kernel to refuse the unsupported launch before running the protected
session with the development kernel.
Test a native implementation in the
[development fork](https://github.com/greenm01/procage) only where it can
enforce the requested policy. Repeat the same positive and negative
controls on the pinned guest before enabling a role there.

**Linux.** Compare direct single-process clients against the standard
namespace launch. Use the same 9P authority, executable and workload
for both. The earlier external-launcher measurements remain historical
evidence. Keep installed login, recovery and rollback as separate gates.

**FreeBSD.** The [upstream discussion](https://github.com/hupe1980/procage/issues/6#issuecomment-8212762647)
informs the trial. Test executable loading and the two inherited streams
first. Check access denials and child lifetime before considering an adapter.
The trial does not depend on a Procage port.

## Retire Bubblewrap on Linux

At `7021d8126` the dependency is a host executable, often named by
absolute path. Removing a package entry would leave those calls in place.
The [containment decision](../decisions/avnxhod5-give-components-a-9p-namespace-and-enforce-isolation-on-the-host.md)
lets this work proceed independently of the Darwin and BSD ports.
Session grants resources over 9P. Sophia's Linux launcher enforces the
host restrictions on a stock kernel. Linux needs no Procage step.

For ordinary Linux launches, Session
uses [Runtime's role policy](../../../crates/sophia-runtime/src/supervisor/protection/namespace.rs)
and the [Linux namespace launcher](../../../crates/sophia-linux-peer/src/namespace.rs)
by default. This change keeps the named endpoints, read-only
system tree and selected grants. It does not enable the narrower
single-process experiments by default. The tests below compare those
experiments with the ordinary launcher. Installed releases carry their
own Sophia pins and require separate qualification.

Keep one policy for each role. A failure must stop that attempt.
Preserve retry limits, launch identity, cancellation and reaping.
Never retry under a different backend or silently start a host process.

1. **Qualify the shared launcher.** Run the [WM](#compare-the-direct-linux-wm)
   and [provider](#compare-linux-service-providers) comparisons on the
   same build. Check the four providers together, an empty provider
   list and a failed launch. Run the full checks on the merged candidate
   before publishing. Keep both choices explicit and the default intact.
2. **Start a WM without Bubblewrap.** Even a native WM triggers
   [broker startup](../../../crates/sophia-session/src/live_session/run.rs).
   The [direct broker trial](#compare-the-linux-metadata-broker)
   covers this path for one private pair. Preserve kernel UID and PID
   admission and the dedicated socket when qualifying packaged images.
   Pin the loader and required libraries. Grant no whole store.
   Cover the ordinary WM policy, checkpoint and live reload before defaulting
   to the new launcher.
3. **Complete the login.** Qualify the [output authority](#compare-the-linux-output-authority)
   and the [lock renderer](#compare-the-linux-lock-renderer), then [shell components](#check-the-direct-linux-shell-launch)
   and their readers.
   Preserve Factotum, the PAM boundary, lock coverage, GPU grants and
   pixel lifetime. Reject mixed companion
   descriptors before consuming the channel and again at spawn. Run the
   packaged panel and launcher together. Check restart, wrong and right
   passwords, logout and recovery with no surviving child.
4. **Confine application trees.** Start this work alongside the broker.
   The single-process launcher forbids fork. Applications need helpers.
   Cover [Session launch](../../../crates/sophia-session/src/namespace_launch/selection.rs)
   and the [caller-owned command](../../../crates/sophia-runtime/src/supervisor/confined_x_application.rs).
   Account for every descendant through parent exit, cancellation and
   logout. Test X credentials and group sockets, files, fonts, portal
   and network grants, and denials across namespaces. Keep explicit
   host launch a separate choice.
5. **Remove the other callers.** Cover operator enrollment and admission,
   assistant and remote login, including their hard-coded executable
   checks. Migrate the disposable development seat, conformance tests,
   performance tools and CI. Check release inputs in the desktop
   repository separately.
6. **Prove removal on a clean image.** The [image builder](../../../tools/build_qemu_session_initramfs.sh)
   hashes the fixed `namespace_check` guest helper. The [guest](../../../tools/qemu_guest_init.sh)
   must run that helper before the [lock check](../../../tools/verify_qemu_session_lock_provider.py).
   Check the image and its runtime closure for any external launcher.
   Run the packaged login, services, applications, lock, logout and a second
   login. Repeat on the installed desktop and rehearse rollback to the
   previous matched release.

Run `cargo test` and `cargo xtask check` from a clean checkout. Run the
dedicated launch checks too. No test may quietly skip a missing external
launcher. Preserve prior evidence. Do not count a source check or a
synthetic desktop as installed acceptance.

### t547

**Installed Linux login and recovery.** Use one signed desktop with the
native namespace launcher. Identify the release, Sophia binary, SDK
pins, root profile and previous working release. Check the guest image
and runtime closure for an external launcher. The
[guest and first login](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#first-native-login-on-crunch)
cover different parts of this test. The
[rollback and teardown record](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#rollback-and-guest-teardown-on-crunch)
separates the installed results from the corrected guest check.
The [Void guest with a separate guard](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#void-login-with-a-separate-input-guard)
records first login under a new account and the separate logout result.

Exit requires the packaged login on hardware. Confirm the window manager,
bar, launcher and granted providers start. Check an application and its
helper, isolation after a denied launch, bar restart, lock and unlock.
Log out cleanly, check that no children or resource charges remain, and
log in a second time with fresh grants. Rehearse rollback to the previous
matched release. Record any differences from the guest and repeat the
affected checks when a release changes. Do this at the operator's chosen
login window.

### Check the Linux namespace launcher

Set `umask 022` before cloning into a private directory. A group-writable
checkout or ancestor can cause program or configuration admission to fail.
Use an unprivileged account on Linux with user namespaces enabled. Start
the lock comparison outside any test user namespace so the loader and
library checks can see their actual owners.

```sh
cargo-slot sophia tools/probes/t256/check-lock.sh
cargo-slot sophia cargo test --locked --offline -p sophia-linux-peer --test namespace -- --include-ignored
SOPHIA_RUN_PROTECTION_DOMAIN_SMOKE=1 cargo-slot sophia cargo test --locked --offline -p sophia-runtime --test supervisor -- --test-threads=1
cargo-slot sophia cargo test --locked --offline -p sophia-runtime --test broker_protection protected_broker_is_admitted_from_real_supervisor_evidence -- --ignored --exact
cargo-slot sophia cargo test --locked --offline -p sophia-runtime --test confined_x_application
cargo-slot sophia cargo test --locked --offline -p sophia-launch-authentication --test service_connection
```

Check the [guest evidence](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#linux-namespace-launch-without-an-external-launcher)
against the program inventory. A wrapper installed on the build host
must never be needed in the guest.

## Linux WM control

Use a disposable checkout and a trusted private test executable. Supply a
desktop profile with its absolute path in the window manager entry. The
executable must accept a launch channel and private role stream as in the
[guest checkpoint test](../../puredarwin-vm.md#private-wm-checkpoint-recovery).
Choose a registered WM action that visibly changes the synthetic scene
after a third surface appears.

```sh
export SOPHIA_PRIVATE_PROFILE=/absolute/path/to/desktop.kdl
export SOPHIA_PRIVATE_ACTION=focus-column-next
cargo-slot sophia cargo test --locked --offline -p sophia-session --lib \
    --all-features a_private_wm_recovers_in_a_namespace -- --ignored --nocapture
```

Session reads the profile. The test supervisor grants the WM its executable
read-only and supplies the two streams. Its only extra descriptor beside
the launch channel is the role endpoint. The issuer, caller-supplied
environment, arguments and additional bindings are refused. The client
authenticates afresh after replacement. Both launches use one principal
and the same profile digest. Check that the action changes the frame,
that the replacement restores it byte for byte and that the old launch
loses authority before the next one starts.

The [Bubblewrap control](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#linux-wm-control-over-9p)
uses a synthetic scene. The opt-in Session build below uses the same
private handoff.

## Compare the direct Linux WM

Use the same profile, action and trusted executable as the control.
The direct path requires an ordinary user on x86-64 Linux, unprivileged
user, mount and network namespaces, procfs, detached file mounts, pidfds,
Landlock ABI 6 or later and seccomp filters. It resolves the glibc
interpreter at `/lib64/ld-linux-x86-64.so.2` and expects root-owned
`libc.so.6` and `libm.so.6` beside the resolved file. It supports no
other dependencies. Use a root-owned installed WM or build it as the
session user in a private directory with `umask 077`. Both paths reject
set-ID bits, file capabilities and group or world write access. Keep the
test profile private. The launcher always runs as an ordinary user.

The first check needs a C compiler. The second needs unprivileged Linux user namespaces.

```sh
cargo-slot sophia cargo test --locked --offline -p sophia-runtime \
    --features experimental-linux-wm --test linux_wm -- --include-ignored
cargo-slot sophia cargo test --locked --offline -p sophia-session --lib \
    --all-features direct_linux_matches_namespace -- --ignored --nocapture
```

Require the child to fail when it tries to open an unrelated file, make
a socket or fork. Check the inherited descriptors, cancellation, normal
exit and loss of the launching thread. Run the same WM directly and
under the namespace launcher. Compare the frames before and after the action across
launchers. Require each replacement to restore its predecessor's frame
with fresh authority.

The [direct launch results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#direct-linux-wm-over-9p)
cover one private role. A host file that exists and a missing file
must both give `ENOENT` outside the child's four files. Check effective
and permitted capabilities are empty.

## Check Linux application lifetime

Run as an ordinary user on x86-64 Linux with user, PID, IPC, mount and
network namespaces, procfs, pidfds and `close_range`. No display,
application installation or elevated privileges are needed.

```sh
cargo-slot sophia cargo test --locked --offline -p sophia-linux-peer \
    --test application_tree -- --ignored --skip fixture --test-threads=1
```

The parent launches the skipped fixture itself in a private namespace.
Require eight passes. A detached helper must have a different session
ID. Both the main process and the helper must be gone after retirement.
Check ordinary exits separately from signals, and require a surviving
sibling after cancellation. A missing kernel facility fails the trial.

The [first run](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#linux-application-descendants)
covers process lifetime only. Keep the single-process profiles unchanged.
No application may run through the trial in place of its admitted domain.

### Check a direct X client and a helper

On x86-64 Void with glibc, `dash`, `xprop` and their shared libraries
installed, run the [private X cases](../../../crates/sophia-linux-peer/tests/support/application_x.rs)
as an ordinary user. The monitor needs `open_tree` and `move_mount`.
No X server is required. Both listeners and all Xauthority data belong
to the test. Use one thread and an executable, private temporary directory.

```sh
cargo-slot sophia cargo test --locked --offline -p sophia-linux-peer \
    --features experimental-linux-direct --test application_root
cargo-slot sophia cargo test --locked --offline -p sophia-linux-peer \
    --features experimental-linux-direct --test application_tree \
    -- --ignored --skip fixture --test-threads=1
```

Require one root check and twelve tree checks. The direct and helper
connections must carry different group cookies on the same display number
in separate roots. Require both processes in the cancelled tree to go
away while the other group remains usable. An X setup refusal is intentional.
The [two runs](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#a-direct-x-client-and-a-helper)
cover the setup request and retirement. Successful X setup, a window and
Session policy admission remain separate checks.

## Compare the Linux metadata broker

Build both binaries with `sophia-cli/experimental-linux-broker`.
Keep `sophia-metadata-broker` next to `sophia`. Only this build with
`--wm-launch=native` selects the direct broker. A missing helper or
failed launch ends startup. Ordinary and private namespace launches
still run the broker command inside the Session executable. The
provider choice remains independent.

The helper runs the same [broker loop](../../../crates/sophia-cli/src/commands/runtime/brokers/files.rs).
It needs the [direct WM host](#compare-the-direct-linux-wm) with
`libgcc_s.so.1` in place of `libm.so.6`. Session grants one private
socket, mounted read-only at `/broker.sock`. It checks the socket
identity at launch and the child connects from its own PID. Keep
[admission and disclosure](../../sophia-broker-files.md#endpoint-and-authority)
unchanged. No launch channel or extra descriptor accompanies this role.

Use a disposable directory with execution allowed. Build the paired
images and the Session test executable on the same revision.

```sh
cargo-slot sophia cargo build --locked --offline -p sophia-cli \
    --features experimental-linux-broker --bins
cargo-slot sophia cargo test --locked --offline -p sophia-runtime \
    --features experimental-linux-broker --test broker_service
cargo-slot sophia cargo test --locked --offline -p sophia-session --lib \
    --features native-session,experimental-linux-broker --no-run
```

Copy both binaries and the test executable printed by Cargo into the
disposable directory. Name the test executable `session`. Supply the
[private profile and action](#linux-wm-control) and run there.

```sh
export SOPHIA_TEST_EXECUTABLE="$PWD/sophia"
export SOPHIA_TEST_NATIVE_BROKER="$PWD/sophia-metadata-broker"
./session live_broker_files:: --ignored --test-threads=1
./session direct_linux_matches_namespace --ignored --test-threads=1
```

Require both WM launches to recover the same frame. The native pair
must keep the same broker through WM replacement, then admit a surface,
apply its metadata and retire its grants. Check that supervisor shutdown,
driver closure and owner drop all reap the child. The [x13 comparison](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#native-linux-metadata-broker)
uses a synthetic scene. Test installed startup, packaged loading and
live policy reload separately before changing the default.

## Compare the Linux output authority

On a [direct WM host](#compare-the-direct-linux-wm), build both CLI
binaries with `experimental-linux-output`. This enables the private
broker build too. With `--wm-launch=native`, a configured output
authority runs as a direct child. The selection does not add an output
authority to a profile that lacks one. Both namespace modes keep the
ordinary output launcher.

The [output protocol](../../sophia-output-files.md) stays the same.
The client receives the layout arguments, one launch relay and the
name of a private socket at `/output.sock`. The client must connect
from its own PID and complete Factotum authentication. Its image must
use the x86-64 glibc loader and libc alone. No GPU or display device
enters the root. Session retains authority over physical changes.

Prepare the generic C client with the [output proof](../../testing/output-file-native-proof.md#qualification-boundary)
in a new private directory. Set `SOPHIA_OUTPUT_NATIVE_PROOF_PEER` to
the absolute path of its `peer`. In a checkout with the offline
dependencies, run both Session cases and the refusal checks.

```sh
cargo-slot sophia cargo test --locked --offline -p sophia-runtime \
    --features experimental-linux-output --test linux_output --test broker_service
cargo-slot sophia cargo test --locked --offline -p sophia-session --lib \
    --features native-session,experimental-linux-output \
    native_proof_peer_uses_ -- --ignored --test-threads=1
```

Require two passing Session tests. Each validates a layout, refuses
a bad request, applies and restores a change, then loses its peer
during an apply. Verify rollback leaves no pending transaction.
The direct child must be the admitted peer. A changed socket, a second descriptor
or an extra file grant must prevent launch.

The [x13 comparison](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#native-linux-output-authority)
supplied the observations from the display. Repeat with the matched
package and attended display before relying on physical restoration.

## Compare the Linux lock renderer

On a [direct WM host](#compare-the-direct-linux-wm), build the CLI with
`experimental-linux-lock`. This also enables the output and broker trials.
`--wm-launch=native` selects the direct launcher for the configured lock
renderer. Other modes use the namespace launcher. The direct
trial accepts a CPU renderer linked only to x86-64 glibc. A requested
render node fails the launch. Session keeps Engine's lock fill when the
renderer is unavailable.

Use the same C SDK peer for both launches. The renderer must open
its configuration for reading and fail to open it for writing. The
direct launcher mounts this file at `/lock.kdl`. Session creates the
socket for sealed image offers beside the 9P listener after negotiation.
The renderer uses its own `/proc/self/fd` to reach the image socket.
It receives no password.

Run the [comparison](../../../tools/probes/t256/check-lock.sh) from the
repository root as an ordinary user on x86-64 Linux with the pinned SDK,
offline dependencies, user namespaces and an executable `/tmp`.

```sh
cargo-slot sophia tools/probes/t256/check-lock.sh
```

Run this step before entering any outer sandbox for `cargo xtask check`.
The direct launcher requires the glibc loader, libc and libm to have UID
0. An outer user namespace can show UID 65534 for the same files. In that
case the comparison stops before compiling the peer. Keep the workspace
gate in its usual sandbox. Each launcher still confines its own child.

Require three Linux lock tests and both packaged role list checks in
Runtime, then three Session tests. The other two packaged role tests
need the [separate guest](#check-packaged-linux-roles).
Check both launchers for
authenticated delivery, source release, a permitted frame, revocation
without owner polling, a new registration and intact retained pixels.
Reject a changed listener or config, extra grants and GPU substitution.
The [x13 trial](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#native-linux-lock-renderer)
uses a supplied lock object. Repeat with packaged Kleis, its libraries
and fonts, and an attended lock and unlock before changing the default.

### Check the CPU lock worker

Run the [worker test](../../../crates/sophia-session/tests/support/lock_provider_direct.rs)
separately in a disposable guest. Supply a renderer that uses a worker
thread and a config that selects a solid, opaque `#13579b` frame on the
CPU. Use absolute paths and put the Session test binary in the current
directory. For a store build include the [role list](#check-packaged-linux-roles).

```sh
SOPHIA_TEST_LOCK_RENDERER=/usr/bin/cpu-lock \
SOPHIA_TEST_LOCK_RENDERER_CONFIG=/etc/renderer.kdl \
./session --ignored --nocapture --test-threads=1 \
    direct_cpu_renderer_replaces_its_worker_and_preserves_the_frame
```

Require one pass. Both authenticated processes must have a worker and
deliver the expected 128 by 96 pixels. Confirm the original is alive
before revocation and exits without owner polling. Only after this
deliberate disconnect may the renderer report connection loss with
exit code 1. Require a new registration and PID, then compare both
frames with the original bytes. Keep the C peer's exit checks intact.

## Check packaged Linux roles

Use a disposable x86-64 guest without Bubblewrap. Give the WM, metadata
broker, output authority and CPU lock provider separate lists named
`<executable>.sophia-elf`. Follow the [shell list format](#check-the-packaged-linux-shell)
for root ownership, program and loader digests, library paths and size
limits. Omit fonts. Supply a nonempty subset of the names in the role's
row, or the complete CPU lock alternative below. Each basename may
appear only once, even across different store outputs.

| Role | Permitted library names |
| --- | --- |
| WM or CPU lock | `libc.so.6`, `libm.so.6` |
| Broker | `libc.so.6`, `libgcc_s.so.1` |
| Output | `libc.so.6` |

A packaged CPU lock renderer can link graphics libraries even when
drawing on the CPU. For that case supply both names in the CPU lock row
and all nine of `librt.so.1`, `libgbm.so.1`, `libEGL.so.1`, `libGLESv2.so.2`,
`libdl.so.2`, `libpthread.so.0`, `libdrm.so.2`, `libgcc_s.so.1` and
`libGLdispatch.so.0`. Reject a partial extension, duplicate or extra
library. This alternative grants no device access. Exercise the actual
renderer in the [worker check](#check-the-cpu-lock-worker).

Set the ELF interpreter and runpath to the reviewed store paths at link
time. Only the program and its loader may execute. A standalone program
outside the store with no list keeps the fixed glibc profile. A malformed
list must end the attempt. See the [provider checks](#check-packaged-linux-providers)
for the four service profiles. Application trees have separate rules.

Build the [test peer](../../../crates/sophia-runtime/tests/support/linux_role_peer.c)
with `-pthread` and `LIBDIR` defined as the quoted absolute directory
of the store libc. Use glibc 2.34 or later with pthreads in libc.
Install it as `/usr/bin/role-test` with a list for that loader and libc.
Place readable files at `/etc/hidden` and `$LIBDIR/unlisted` outside the
child. Give copies of the program separate lists in the same guest.

| Copy | Change from the valid list |
| --- | --- |
| `bad-loader` | Set only the loader digest to 64 zeros. |
| `bad-font` | Add a real font entry with its correct digest. |
| `bad-library` | Add `libpthread.so.0` with its correct digest. |

Build the [Runtime test](../../../crates/sophia-runtime/tests/linux_packaged_roles.rs)
with `cargo test --locked --offline -p sophia-runtime --features experimental-linux-lock --test linux_packaged_roles --no-run`.
Run its executable as an ordinary user in the guest with
`--include-ignored --test-threads=1`. Require four passes. The two
list checks cover the original subsets and the complete lock alternative.
The peer checks its files and channels. Only the lock peer may start a thread
and signal it through an initially empty, nonblocking, close-on-exec
eventfd. Its worker must fail to fork or open an IPv4 socket. The
peer also checks that a socket pair and other counter modes fail.
It does not speak 9P.

For the [Session run](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#packaged-linux-roles),
build the Session library tests with `native-session,experimental-linux-lock`.
Give the broker and both C peers separate lists. For a WM outside the
store, match the profile to its actual ELF interpreter.
Use the [WM profile and action](#linux-wm-control), paired broker beside
the test executable, [output client](#compare-the-linux-output-authority)
and [lock client](#compare-the-linux-lock-renderer). Supply their test
variables, a private `XDG_RUNTIME_DIR`, an ordinary `USER` and an executable
`/usr/bin/false` for the refusal controls. Run these four tests together.

```sh
./session --ignored --test-threads=1 --nocapture \
    native_broker_proves_identity_disclosure_and_reaping \
    native_wm_recovers_with_the_session_broker_connected \
    native_proof_peer_uses_direct_output_and_owner_settlement \
    direct_lock_replaces_the_revoked_renderer_and_retains_its_sealed_frame
```

Require four passes and empty guest cgroups on exit. Check for omitted
tests by name. Keep the installed login and physical display checks open.

## Check the direct Linux shell launch

The private x86-64 comparison requires `experimental-linux-shell` and
`--wm-launch=native`. Other builds and the ordinary selection retain
their existing launch path. It covers CPU pull components. A launcher
gets its own 9P listener, the inherited launch relay and one pixel source.
A top bar also gets its resolved config, thickness and any selected
service reader. No endpoint directory, host library tree or GPU is granted.
A refused launch uses the ordinary retry policy without changing backend.

Run these on a stock x86-64 glibc host with unprivileged user namespaces,
Landlock ABI 6 and the socket controls for byte-only 9P. Use a short
private runtime directory. The first test actually installs the file
and syscall restrictions. The other two check refusal and selection.

```sh
cargo-slot sophia cargo test --offline --locked -p sophia-linux-peer \
    --features experimental-linux-direct --test direct_shell -- \
    --exact producer_and_final_mount_checks --ignored --test-threads=1
cargo-slot sophia cargo test --offline --locked -p sophia-runtime \
    --features experimental-linux-shell --test linux_shell
SOPHIA_T533_REQUIRE_PASSRIGHTS=1 cargo-slot sophia cargo test --offline --locked \
    -p sophia-session --features experimental-linux-shell --lib linux_shell_request
```

For the positive launch use a fresh disposable guest. Keep the
[cgroup setup](../../../tools/probes/t461/linux/pull/launcher_init.c)
and the stock kernel from the [launcher fixture](../../../tools/probes/t461/linux/pull/launcher.sh).
In a new image directory `$image`, build these three programs from the
repository root with Bash on Linux.

```sh
p=tools/probes/t461/linux/pull
mkdir -p "$image/usr/bin"
cc -O2 -static -DSOPHIA_DIRECT_SHELL_TEST "$p/launcher_init.c" -o "$image/init"
cc -O2 -static "$p/intake.c" -o "$image/usr/bin/sophia-intake"
sdk=$(mktemp -d)
make -C vendor/c-desktop-sdk/source BUILD="$sdk/build" PREFIX="$sdk" install
cc -O2 -Wall -Wextra -Werror crates/sophia-session/tests/support/linux_shell_peer.c \
    $(PKG_CONFIG_PATH="$sdk/lib/pkgconfig" pkg-config --cflags --libs sophia-desktop) \
    -o "$image/usr/bin/shell-test"
```

Install the Session library test executable as `/owner` from
`cargo-slot sophia cargo test --locked --offline -p sophia-session --lib --features experimental-linux-shell,native-pixel-popout,experimental-linux-services --no-run`.
Include the loader and shared libraries, the usual library links and
the empty mount points. Omit the wrapper, reroot helper and all desktop
clients. Check the archive listing. Boot with the same kernel command
line, no network, no drives and no host shares. Require one passed test,
zero failures, intake use and empty leaves at shutdown. A successful boot
with no matching test is a failure.

The [guest record](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#direct-pull-launch-in-a-disposable-guest)
covers launch and custody. Packaged images, fonts, actual presentation,
a live reader and the complete login remain separate checks.

### Check the packaged Linux shell

Use a fresh copy of the direct shell guest for each run. Preserve the
ordinary wrapped guest. The package experiment uses unmodified x86-64
ELF programs and their reviewed files. Never run a supplied program to
infer its dependencies. Never grant a library directory or the Nix store.

Install each executable and its sibling `<executable>.sophia-runtime`
as root in the image. Require root ownership of the containing directories
and refuse group or world writes. Only the sticky store directory may
allow its build group to add entries. Keep the store paths used by the
loader, including aliases and their resolved files. Grant the aliases as
individual files inside the child. The list belongs to the private
launcher. It adds no public file or protocol value.

```text
program SHA256
loader SHA256 /nix/store/OUTPUT/lib/ld-linux-x86-64.so.2
library SHA256 /nix/store/OUTPUT/lib/libc.so.6
font SHA256 /nix/store/OUTPUT/sans/Regular.ttf
```

Use one space between fields, lowercase SHA-256 of the final bytes,
real store names and a final newline. The program comes first. List one
interpreter, 1 to 96 libraries and at most 16 individual TrueType fonts.
Omit the font lines for a producer that needs none. The list has a 64 KiB
limit, each file a 128 MiB limit and all files together a 256 MiB limit.
Only the producer and its interpreter may execute. A supplied list that
fails validation ends the attempt. A program inside the store must have
a list. Outside the store, a standalone program without one retains the
fixed glibc profile. The private root contains no host library directory.

Build `launcher_init.c` with one of these definitions in place of
`SOPHIA_DIRECT_SHELL_TEST`. Use the same `/owner` and intake helper.

| Definition | Supply in the image | Require |
| --- | --- | --- |
| `SOPHIA_DIRECT_SHELL_PAIR_TEST` | `/usr/bin/bar-test`, `/usr/bin/shell-test` and `/etc/panel.kdl` for a CPU panel with a 24-pixel top edge | Both clients connected on revision 19 with different direct PIDs in `p1` and `p2`, two successful logouts and empty groups |
| `SOPHIA_DIRECT_MENU_TEST` | `/usr/bin/bemenu-sophia` with its own list and fonts | Two openings, then one more after replacement. Text must change after input. The initial and edited images must each repeat. Check the retained image after exit and both leaves after retirement. |
| `SOPHIA_DIRECT_BAR_TEST` | Pair inputs with the system module and a seconds clock in the panel configuration | Two different panel images with a negotiated system reader. Its count returns to zero on logout. |
| `SOPHIA_DIRECT_PAIRED_MENU_TEST` | The same panel and `/usr/bin/bemenu-sophia` with its list and fonts | Type in the active menu. Require a new panel image while the edited menu image remains held. Menu logout leaves the panel reader connected. |

For the [list refusal test](../../../crates/sophia-runtime/tests/support/linux_package.rs),
copy the packaged menu with its list to `/usr/bin/shell-test` and to
three more names in the same image. In `bad-program.sophia-runtime`
replace the program digest with 64 zeros. In `bad-font.sophia-runtime`
replace only one font digest. Give `bad-mode.sophia-runtime` mode `0666`.
As the unprivileged test user run the `sophia-runtime` library test binary
built with `experimental-linux-shell` and arguments
`linux::package::tests:: --include-ignored --test-threads=1`. Require
three passes, including acceptance of the intact package. A cancellation
seen only from Session does not establish which check failed.

## Compare Linux service providers

Use the same four trusted x86-64 glibc programs from
[sophia-services](https://github.com/sophia-org/sophia-services)
in each run. Keep the [WM host requirements](#compare-the-direct-linux-wm).
Providers need the interpreter, `libc.so.6` and `libgcc_s.so.1`.
The loader must find these in the private root. Use the
[package check](#check-packaged-linux-providers) for a Nix store
interpreter. A program with another dependency needs separate qualification.

Build `sophia-cli` with `experimental-linux-services` to try
`session run --service-launch=native` in a disposable Session. The
choice covers all configured providers. Omitting the option or choosing
`--service-launch=namespace` selects the named endpoint. The WM choice
is independent. A profile without providers needs no provider launcher.
A failed launch uses the usual three retry delays and stays on the
selected backend. Restore the ordinary choice by restarting Session
without the option.

Session gives each native provider a launch channel and a connected
9P stream. The service, supervisor and live reservation must match
before the export accepts the stream. Factotum still authenticates it.
The child gets a private network namespace. Only Network also gets a
host socket, opened afresh with its stream. One provider handoff takes
the entire companion slot. A WM stream, pixel source, issuer or separate
host socket cannot share it.

| Provider | Extra access inside the private root |
| --- | --- |
| System | Read `/proc/stat` and `/proc/meminfo`. |
| Battery | List a synthetic `/sys/class/power_supply` and read the same individual files Session selected for the ordinary provider. The directory exists even when empty. |
| Network | Query the host through the inherited route socket. It can reveal addresses and routes. Never log them. |
| Volume | Connect through the sound server directory at `/pulse`. The host socket carries more authority than a volume slider. Grant it only to the trusted provider. |

Set `SOPHIA_TEST_PROVIDERS` to an absolute directory containing
`sophia-system`, `sophia-battery`, `sophia-network` and `sophia-volume`.
Use a fresh runtime directory so that no test reaches a live sound server.
Run the child probe and the real providers as an ordinary user.

```sh
(
    set -eu
    : "${SOPHIA_TEST_PROVIDERS:?select the provider directory}"
    export SOPHIA_TEST_PROVIDERS
    XDG_RUNTIME_DIR=$(mktemp -d)
    export XDG_RUNTIME_DIR
    trap 'rmdir "$XDG_RUNTIME_DIR"' EXIT
    cargo-slot sophia cargo test --locked --offline -p sophia-runtime \
        --features experimental-linux-services,experimental-linux-wm \
        --test linux_providers -- --include-ignored --test-threads=1
    cargo-slot sophia cargo test --locked --offline -p sophia-session --lib \
        --features native-session,experimental-linux-services \
        service_provider::tests:: -- --test-threads=1
    cargo-slot sophia cargo test --locked --offline -p sophia-session --lib \
        --features native-session,experimental-linux-services \
        service_provider::tests::native -- --ignored --test-threads=1
)
```

Require the same publication, lock withdrawal, restart and recovery
on both launchers. The sound fixture accepts a connection and leaves
the request unanswered. Check for `Waiting`. Repeat with a disposable
audio server before accepting actions. A host without a battery only
tests the empty view. Repeat with a battery and charger before accepting
physical readings. Keep the installed login on its existing settings.

### Test all four providers and volume actions

Use a machine with a system battery and the matched
`sophia-services` checkout. Set `SOPHIA_SERVICES` to its absolute path
and `SOPHIA_TEST_PROVIDERS` as above. Run each check with its own
simulated sound server. The four-provider check uses an in-process
reader. The two action
checks use the same SDK reader in its namespace and vary the provider.

```sh
(
    set -eu
    sound="${SOPHIA_SERVICES:?select the checkout}/checks/with-simulated-sound"
    export SOPHIA_VOLUME_PROVIDER="${SOPHIA_TEST_PROVIDERS:?select the binaries}/sophia-volume"
    export SOPHIA_TEST_PROVIDERS GIO_USE_VFS=local
    unset SIMULATED_SOUND SIMULATED_SOUND_DIR
    cargo-slot sophia "$sound" cargo test --locked --offline \
        -p sophia-session --lib --features native-session,experimental-linux-services \
        service_provider::tests::joined:: -- --ignored --test-threads=1
    for action in the_volume_provider the_native_volume_provider; do
        cargo-slot sophia "$sound" cargo test --locked --offline \
            -p sophia-launch-authentication --test service_connection \
            --features experimental-linux-services -- --ignored --exact \
            "${action}_obeys_a_reader_from_its_sandbox"
    done
)
```

Require one parent test per invocation. Check withdrawal before the
first poll after lock, continued withdrawal under traffic, and recovery
under the same four launch generations. Stop Network and require a fresh
launch for that provider alone. Verify level, mute and default device
by readback. The [x13 results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#battery-and-simulated-sound-on-the-x13)
cover the provider owner and the two action paths.

### Check packaged Linux providers

Use `experimental-linux-services` alone on x86-64 Linux. Each program in
the Nix store requires a sibling `<executable>.sophia-elf` in the
[role list format](#check-packaged-linux-roles). Outside the store, a
program without a list uses the fixed glibc layout. Link the interpreter
and library search paths into the program.

Root must own the list. Mode `0644` is allowed. Session refuses empty or
invalid lists and any list that the group or others can write. List one
or both of `libc.so.6` and `libgcc_s.so.1`, once per name. Omit fonts.
The service profile still selects the files, sockets and descriptors.
No profile setting changes.

Use two disposable images without Bubblewrap. Run as an ordinary user
with an empty private `XDG_RUNTIME_DIR`. Build the tests separately.

```sh
cargo test --offline --locked -p sophia-runtime --features experimental-linux-services \
    --test linux_packaged_providers --no-run
cargo test --offline --locked -p sophia-session --lib \
    --features native-session,experimental-linux-services --no-run
```

1. Compile [the probe](../../../crates/sophia-runtime/tests/support/provider_process.c)
   with `LIBDIR` set to the quoted absolute store directory of libc.
   Install it as `/usr/bin/provider-test` with its loader and libc list.
   Supply `/etc/hidden` and `$LIBDIR/unlisted` outside the child.
   Make the three bad copies from the role check, plus `empty-list`
   with an empty list, `bad-program` with a zero program digest and
   `bad-mode` with list mode `0666`. Put a copy without a list at
   `/nix/store/00000000000000000000000000000000-fixture/bin/provider`.
   Run [the Runtime tests](../../../crates/sophia-runtime/tests/linux_packaged_providers.rs)
   with `--include-ignored --test-threads=1`. Require three passes.
2. Install the four reviewed `sophia-services` programs with their lists
   under `/usr/bin`. Set `SOPHIA_TEST_PROVIDERS=/usr/bin`. Run the
   Session test binary with `--ignored --nocapture --test-threads=1`
   and both filters below. Require two passes, an individual success
   for every provider and empty groups on exit. The guest supplies
   a private sound socket. No real audio service is needed.

```text
service_provider::tests::packaged_native_providers
service_provider::tests::native::a_wider_environment_prevents_an_otherwise_working_provider_from_starting
```

Keep the [results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#packaged-linux-providers)
separate from the comparison with both launchers and the four-provider
test with a battery and simulated sound.

## Try the private WM in a normal Linux Session

Build a separate binary. Keep the installed desktop and its profile.

```sh
cargo-slot sophia cargo build --locked --offline -p sophia-cli \
    -p sophia-factotum --features sophia-cli/experimental-linux-wm
```

Use a disposable normal Session with Factotum, a profile naming a paired
WM, no input and a fresh X display. Choose the launcher once at startup.

| `session run` option | WM client | Resource handoff |
| --- | --- | --- |
| `--wm-launch=native` | Private | Direct child, launch stream and one private 9P stream |
| `--wm-launch=private-namespace` | Same private build | Namespace monitor, same two streams |
| `--wm-launch=namespace` or omit the option | Ordinary | Installed named endpoint and file grants |

Name the private executable by its absolute path. Omit WM arguments,
extra grants and proof controls. Both private launchers
reject profile reload. Restart Session to change profiles or launchers.
For rollback with the paired binary, choose
`private-namespace`. For the installed desktop restore the ordinary
client and omit the flag. A failure never changes launchers.

Map and paint two X windows. Record geometry and X focus. Ask Session
to restart the WM. Require a second profile activation, reconciliation
of both surfaces, unchanged positions and focus, and clean logout.
Repeat with each private launcher. Confirm a group-writable executable
fails before readiness. See [three Linux runs](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#normal-session-on-three-linux-systems).

### Verify an installed login

The [x13 comparison](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#physical-wm-comparison-on-the-x13)
started on a text terminal. The [packaged logins](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#packaged-wm-logins-through-greetd)
used a virtual seat. An attended run must cover the installed entry
and the physical seat together.

1. Build the [three matched desktop packages](https://github.com/sophia-org/niltempus/blob/d9dbea183acf86005ff27f6bbe55612d308c24fa/docs/install.md#compare-the-private-linux-wm-launchers).
   Run the isolated installer and rollback check. Confirm that the
   release includes the TTY helper and the root-owned PAM helper, and
   that the launch environment matches its lock service. Keep the
   existing release available for rollback.
2. Start through greetd on a spare host. Verify automatic guard
   arming before graphics takeover, a ready panel, launcher input,
   two windows, WM restart, keyboard focus, lock, rejected unlock,
   successful unlock and ordinary logout. Verify the recorded display
   manager handoff and a second login.
3. Repeat with the paired namespace launcher. Test emergency recovery
   and watchdog recovery separately. Restore the ordinary release,
   omit the launcher flag and check the fallback session.

For the [verified watchdog path](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#verified-watchdog-recovery-in-the-guest),
use the release's dedicated recovery entry. Require one launch,
a matching profile, a visible frame on every output and a verified
archive after handoff. Keep the ordinary login free of deadlines.

### Integrate the pixel source separately

The trial merge with `t461/integration` at `831bc8ecc` found overlaps in
the feature lists and two launch paths. At `take_channel` in
`launch_authentication/startup.rs`, reject simultaneous WM and pixel
requests before either can consume a stream or create a gate. In the
supervisor, check the reserved environment first, including
`SOPHIA_PIXEL_SOURCE_FD`. Reject mixed companions again before dispatch
to the direct launcher or the namespace launcher. Exercise both roles
alone and the mixed refusal with both features enabled. The independent
Linux tests do not qualify that combination.

## Run the trial

On an Apple silicon Mac, run `tools/darwin/run sandbox-check` from the
Sophia root. The command builds two C fixtures with Clang and boots
the pinned QEMU guest with a temporary disk and networking disabled.
The guest applies the [test profile](../../../tools/darwin/wm-check.sb)
with its own `sandbox-exec`. This check runs independently of Procage.

The [standalone test](../../../tools/probes/procage/tests/launch.rs)
uses its own Cargo workspace and lockfile. Use a native C compiler and
the pinned Rust toolchain. Run from the Sophia root.

```sh
cd tools/probes/procage
cargo test --locked -- --include-ignored --nocapture --test-threads=1
```

The default tests cover one launch channel and a second run with a
separate, connected role stream. Both opt-in WM tests check the same
policy file and checkpoint. One requests a named socket and the other
uses a private stream. A rejected policy fails the corresponding test.
Record the backend, host release, toolchain and exact refusal.
The binary includes the C fixture so the ARM64 build can also run in
a disposable guest without a compiler.

## Test the supervisor

On macOS, run the [protected login test](../../../crates/sophia-launch-authentication/tests/support/procage_wm.rs)
from the Sophia root. Procage requires both the feature and an explicit
`ProtectionDomainSpec::procage_wm()` selection.

```sh
cargo test --locked -p sophia-launch-authentication --lib \
  --features experimental-procage-wm login_run -- --test-threads=1
```

The empty test root exercises Factotum and 9P attach, forced termination,
normal exit and restart. The child replaces its checkpoint and checks
three access refusals. For the pinned PureDarwin guest, copy the same
test binary as `/launch` and run this separate negative control.

```sh
/launch procage_wm::missing_sandbox --ignored --nocapture --test-threads=1
```

To include the [headless WM test](../../../crates/sophia-session/tests/headless-wm/lib.rs),
use the private stream feature. Engine links libxkbcommon. On a Mac
with Homebrew and libxkbcommon installed, run this from the Sophia root.

```sh
LIBRARY_PATH="$(brew --prefix libxkbcommon)/lib${LIBRARY_PATH:+:$LIBRARY_PATH}" \
  cargo test --locked -p sophia-launch-authentication --lib \
  --features experimental-private-wm-test login_run -- --test-threads=1
```

The supervisor makes a fresh pair for each launch. The child receives
one end without a named socket grant. The test checks that the child
cannot connect to the original socket. A descriptor can change hands.
Keep the Factotum check and revoke access when the supervised child
exits. Review any public launch change with both SDKs.

The [private test](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#headless-wm-layout-on-macos)
serves Session's WM files and commits a synthetic window layout with
Engine. The named socket still serves an empty control root.

Next, have the Session owner drive startup, configuration admission
and retirement. Test rejection of a mismatched profile before the first
cycle. Then run a separately built policy client and present one frame.
Keep the test descriptor out of the installed launcher until the public
handoff and both SDKs have been reviewed.

## Compare the PureDarwin compilers

From `tools/probes/procage` on macOS, set `PD` to a PureDarwin checkout.
The [example](../../../tools/probes/procage/examples/profile.rs) emits
Procage's channel policy before host path resolution. The
[comparison](../../../tools/probes/procage/compare_sbpl.c) links the
selected compiler directly and never installs a profile.

```sh
src="$PD/src/Libraries/libsandbox"
out=$(mktemp -d)
cargo run --locked --example profile > "$out/probe.sb"
cc -I"$src" "$src/sbpl.c" compare_sbpl.c -o "$out/compare"
"$out/compare" "$out/probe.sb"
```

Exit 1 means at least one compiler refused the grouped deny rule or
the policy. Exit 2 means the input could not be read or was missing.
Keep the first refusal for each mode. A successful compile still needs
separate enforcement tests.

## Test process information in PureDarwin

Use the local `sandbox/strict-pidinfo` branch of the PureDarwin fork.
The [investigation](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#process-information-in-puredarwin)
records the revisions. On a Linux build host, from a full PureDarwin
checkout with its submodule initialized, build the debug kernel
collection for ARM64 virt.

```sh
nix build .#kc.arm64.virt.debug --out-link result-kc
```

Copy the uncompressed `result-kc/kernel` to the Mac. Set `PD` to a local
checkout of the matching PureDarwin sources and `KC` to the copied file.
Run both checks from the Sophia root on Apple silicon.

```sh
tools/darwin/run pidinfo-check "$PD"
tools/darwin/run pidinfo-check "$PD" "$KC"
```

The [runner](../../../tools/darwin/sandbox_profiles.py) builds a separate
`sandbox-exec` and two tests from the fork. Both boots use a fresh
copy of the pinned disk and repeat the Sophia file and stream checks.
The first requires the pinned kernel to accept version 6 and refuse
version 7 with exit 71. The second prints the local kernel's SHA-256,
checks the copy on the guest disk and requires the guest to enforce
the process rules. Record the two results separately. Neither test
authorizes a protected Sophia launch.

## Test sysctl reads in PureDarwin

Use the local `sandbox/strict-sysctl` branch of PureDarwin at `4e46c1d`.
Follow the [same build steps](#test-process-information-in-puredarwin)
for the ARM64 debug kernel collection. Set `PD` and `KC` as above.

```sh
tools/darwin/run sysctl-check "$PD"
tools/darwin/run sysctl-check "$PD" "$KC"
```

The first boot requires version 6 to run and version 8 to fail at
installation with exit 71. The second requires the kernel to enforce
both PIDINFO and sysctl rules. Both boots exercise the compiler's
hexadecimal ioctl handling, the file grants and the two streams.
Keep the [observations](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#sysctl-reads-in-puredarwin)
separate from the full Procage trial. The test launcher compiles
profiles in strict mode. The ordinary shared library still uses its
existing compiler settings.

## Test Mach rules in PureDarwin

Use the local `sandbox/strict-task-ports` branch at `0463f82`. Follow
the [ARM64 build steps](#test-process-information-in-puredarwin) above.
Set `PD` to that checkout and `KC` to the uncompressed debug kernel
collection. Run the following on the Mini from the Sophia root.

```sh
tools/darwin/run mach-check "$PD"
tools/darwin/run mach-check "$PD" "$KC"
tools/darwin/run ports-check "$PD"
tools/darwin/run ports-check "$PD" "$KC"
```

Without a kernel argument, the pinned guest must run the version 6
control and reject the new profile before starting the child. With
the kernel argument, `mach-check` requires version 9 support for global
service prefixes. The guest queries its own sandbox using fictional
service names. The `ports-check` run adds version 10 denials of task
port acquisition by PID. Each child lives only for the test. The
runner also checks earlier versions on the same boot.

For a negative control, supply a version 8 kernel to `mach-check` or a
version 9 kernel to `ports-check`. Require rejection of the new profile
at installation. An earlier failure in the test setup is inconclusive.
Keep the [guest results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#mach-service-prefixes-and-task-ports)
separate from testing the full Procage policy.

## Test execution rules in PureDarwin

Use the local PureDarwin branch `sandbox/strict-exec-mode` at `0f3866f`.
Follow the [ARM64 build steps](#test-process-information-in-puredarwin)
and set `PD` and `KC` as above. Run both commands from the Sophia root.

```sh
tools/darwin/run modes-check "$PD"
tools/darwin/run modes-check "$PD" "$KC"
```

The first run requires the pinned kernel to accept version 6 and
reject version 11 before the child starts. The second runs the earlier
checks, then tests four profiles against four script modes on each of
two filesystems. The runner creates a 32 MiB ext4 disk in its temporary
directory. QEMU attaches it in snapshot mode. The guest mounts it
with `nosuid` over its own `/private/tmp` for the second set of trials.

Require both sets to pass. On the root filesystem the kernel's existing
guard denies every set-ID script. On the second filesystem each rule
must deny only its own bit. For the previous kernel control, pass a
version 10 collection and verify that installation fails after the
task port trials. See the [guest results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#set-id-execution-in-puredarwin).

## Test the channel profile in PureDarwin

Use the local `sandbox/strict-signal-others` branch at `09b34e7` and
follow the [ARM64 build steps](#test-process-information-in-puredarwin).
Set `PD` and `KC` as above. Run from the Sophia root on Apple silicon.

```sh
tools/darwin/run info-check "$PD"
tools/darwin/run info-check "$PD" "$KC"
tools/darwin/run signal-check "$PD"
tools/darwin/run signal-check "$PD" "$KC"
```

Each pinned boot must run the version 6 control and refuse the new
profile. The development boots repeat the earlier kernel checks.
The process information trials compare the caller, an inherited
sandbox and the outside parent. The signal trials check permission
without delivering a signal. For the previous kernel controls, supply
version 11 to `info-check` and version 12 to `signal-check`. Check that
the prior suite finishes before installation of the new profile fails.

With a development kernel, `signal-check` also runs the locked Procage
example offline. Cache its dependencies first using the
[compiler comparison](#compare-the-puredarwin-compilers). The runner
prints the source digest and copies the resulting profile unchanged
into the guest. Require strict compilation, a kernel denial for
`/signal-guest` and launcher exit 126. Exit 71 means the launcher
could not install the profile. A protected launch still needs the
[positive grant test](#test-a-program-grant-in-puredarwin). See the
[guest results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#strict-channel-profile-in-puredarwin).

## Test a program grant in PureDarwin

Use PureDarwin `sandbox/native-grant` at `b6c30b34`. Follow the [ARM64 build steps](#test-process-information-in-puredarwin)
and set `PD` and `KC` as above. Cache the
[Procage profile example](#compare-the-puredarwin-compilers) on the
Mini. From the Sophia root run both commands.

```sh
tools/darwin/run program-check "$PD"
tools/darwin/run program-check "$PD" "$KC"
```

The first boot must accept version 6, refuse version 14 and decline
to run the command when the kernel ignores a native grant request.
The second boot repeats the earlier suites, compiles the native channel
policy and checks its default refusal. The guest launches
a private copy of the test with `sandbox-exec -G`. Require the grant
to follow the installed profile across a fork. Verify isolation from
a second installation, case and normalization variants, a replacement
at the same path, the moved file, an explicit path denial and
retirement by an inheriting process.

For the previous kernel control use the version 13 collection. The
signal trials should finish before the kernel rejects the version 14
channel profile. Keep the [native results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#native-program-grants-in-puredarwin)
separate from Procage launcher admission.

## Test the Rust launcher in PureDarwin

On the Mini, set `PD` to [PureDarwin](https://github.com/greenm01/PureDarwin/tree/b6c30b345ae1c0e70d6a59aa2a13de04e3d4dd74)
branch `sandbox/native-grant` at `b6c30b34` and `PROCAGE` to
[Procage](https://github.com/greenm01/procage/tree/95702b79db470d9f5daeb49ca46cb712ced1c9d3)
branch `darwin/native-grant` at `95702b79`. Keep the two revisions
together. See the [review branches](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#native-program-filter-and-review-branches)
for the reason. Use the [ARM64 build steps](#test-process-information-in-puredarwin)
to build the kernel collection and set `KC` to its path. From the Sophia
root, cache the dependencies once and run all three checks.

```sh
export CARGO_SLOTS=1
(cd tools/probes/procage && cargo-slot sophia-procage cargo build --locked --example profile)
cargo-slot sophia-procage cargo build --release --locked --manifest-path "$PROCAGE/Cargo.toml" \
    -p procage --lib --no-default-features --features puredarwin-probe
tools/darwin/run rust-check "$PD" "$PROCAGE"
tools/darwin/run rust-check "$PD" "$PROCAGE" "$KC"
tools/darwin/run program-check "$PD" "$KC"
```

The runner builds offline, links the strict compiler from `PD` and
compares the guest policy byte for byte against a reference built
from the released Procage example. Only two lines change. The guest
uses `(program-file)` for the executable and decimal `2147578994` for
the ioctl request. Require exactly one of each reference rule.
The pinned kernel must refuse the launch and both streams must
close. The development kernel must enforce two separate launches.
Each child checks its descriptors and uses both streams. Require
`fork` and `posix_spawn` to fail before and after grant retirement.
The last boot checks the original inheritable grant independently.

The [guest results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#rust-launcher-in-puredarwin)
cover a disposable child. Keep the feature off in ordinary builds.

## Test the private shell

The `private_shell_session` example supervises one metadata shell at
a time. Build two trusted headless clients that take no arguments.
Each must use the role stream in `PROBE_ROLE_FD` and the separate launch
relay in `SOPHIA_LAUNCH_AUTH_FD`. Authenticate as `shell` for the
`launcher` tree, read `api` and submit one negotiation.

Set `R7` and `R10` to the absolute canonical paths of the clients.
The first requests revision 7 with capabilities `0x9a0`. Have it check
the welcome and read the matching limits before acknowledging the
journal. It must then read the output and application catalog, match
the selected slot to the current opening, request a parentless surface
and check the grant before acknowledging it. Keep it alive until the
supervisor withdraws custody. The second client requests revision 10
with `0x89a0`, including the owned ring. It must never retry at a lower
revision.

Build the guest owner separately with the [development kernel and
compiler and matching Procage fork](#test-the-rust-launcher-in-puredarwin). Set `OUT` to an absolute temporary directory.

```sh
export LIBRARY_PATH="$(brew --prefix libxkbcommon)/lib"
cargo-slot sophia-procage cargo run --locked --offline -p sophia-launch-authentication \
  --features experimental-private-wm-test --example private_shell_session -- "$R7" "$R10"
cargo-slot sophia-procage bash tools/darwin/build-private-session "$PD" "$PROCAGE" "$OUT" shell
```

Use the full guest's control hook with `development_control=True`.
Stage `$OUT/session` as `rust-launch` and the two ARM64 clients as
`channel-probe` and `probe.sb`, respectively. The hook copies both
files to the guest root. The second slot is available because the
development owner compiles the fixed private-stream policy itself.
The stock kernel cannot enforce it.

Require two successful revision 7 launches with distinct registrations,
the expected Factotum principal and generation, and loss of authority at
termination. Check that the first reservation and file factory are stale
during the second launch. Change the output and selectable slot between
launches. Each catalog contains Editor in slot 1 and Viewer in slot 2.
Only the slot matching the connection epoch is available. Request the
full width and half the height of the output at unit scale. Expect
640 × 180 on the first opening and 480 × 160 on the second.

Without an image channel, require the third negotiation to fail with
`MissingCapability`. Check for leaked content reservations, reap each
child and verify retirement before proceeding.
See the [results](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#protected-launcher-allocation).

## Test the headless provider

This checks stages 2 and 3 of the [services plan](1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t113).
The [headless owner](../../../crates/sophia-launch-authentication/src/headless.rs)
creates a provider export for each launch through the
[Darwin launcher](../../../crates/sophia-runtime/src/supervisor/procage_darwin.rs).
The caller supplies the system service, the program and its launch policy.
It drives the Factotum queue and polls the owner even on idle turns.
Keep polling after an error. The owner withdraws the value and waits for
the child and its registration to retire before scheduling a retry. At
logout call `stop()` and poll until `stopped()`.

On the Mini, use the same `PD`, `PROCAGE` and `KC` as the
[Rust launcher check](#test-the-rust-launcher-in-puredarwin).
Set `BUNDLE` to the verified
[full ARM64 bundle](../../puredarwin-vm.md#full-arm64-image).
Use a fresh absolute directory for `OUT`. Run from the Sophia root.

```sh
export CARGO_SLOTS=1
cargo-slot sophia-procage bash tools/darwin/build-private-session "$PD" "$PROCAGE" "$OUT" provider
python3 -B tools/darwin/provider.py "$OUT/session" "$KC" "$BUNDLE"
cargo-slot sophia-procage cargo test --locked --offline -p sophia-launch-authentication \
  --features procage-headless --test procage_provider
cargo-slot sophia-procage cargo run --locked --offline -p sophia-launch-authentication \
  --features procage-headless --example headless_provider
```

The guest uses a private build of Procage and the development kernel.
The Mac commands use released Procage. Check the normal dependency graph
with `cargo tree --locked --offline -p sophia-launch-authentication --features procage-headless -e normal,build,features`.
It must exclude the experimental features, test support, DRM, libinput,
libseat and libudev.

After one cancellation, require an authenticated walk and complete
retirement for generations 2 and 3. See the
[results and limits](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#headless-provider-on-darwin).
