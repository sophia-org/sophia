---
id: x6z262h3
date: 2026-12-29
kind: plan
tags: [plan, portability, darwin, freebsd]
---
# Evaluate Procage for protected Sophia launches

Can Session launch a protected WM on macOS, PureDarwin and Linux with
the same authority and lifetime guarantees? Start with macOS. The
[host trials](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#procage-launch-trials)
explain why. This experiment belongs to [t256](../../../todo.md).
Bubblewrap remains the Linux default. A failed launch must never retry
with weaker protection.

## First integration

1. **Prove the macOS policy.** Extend the [resource check](#run-the-trial)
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

## Other hosts

**PureDarwin.** Track [issue 350](https://github.com/PureDarwin/PureDarwin/issues/350)
for the minimal ARM64 image's shared library. Work on macOS admission
can proceed independently. The [guest trial](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#loading-libsandbox-in-puredarwin)
found limits on grouped expressions, process information and
case-sensitive paths. [Compare the compilers](#compare-the-puredarwin-compilers)
before testing any change in a guest. Build the three minimal ARM64
images with the library and repeat the checks from a clean boot.
Test a native implementation in the
[development fork](https://github.com/greenm01/procage) only where it can
enforce the requested policy. Repeat the same positive and negative
controls on the pinned guest before enabling a role there.

**Linux.** Keep the existing protected launch as the control. Resolve the
file, socket and checkpoint policy gaps on the deployed kernel. Require
the same grants and revocations through both launchers. Test each
remaining role, the installed login, recovery and rollback before
retiring any Bubblewrap path. Success for a WM alone cannot qualify
device, lock, portal or application roles.

**FreeBSD.** Follow [Procage issue 6](https://github.com/hupe1980/procage/issues/6).
Start with the FreeBSD 15.2 VM and a small Capsicum feasibility test.
Check executable loading, access to the intended socket and files, and
child lifetime. Agree on scope before a pull request. If upstream declines,
we can carry a separate backend in the fork under the
[project license](https://github.com/hupe1980/procage/blob/v0.17.1/LICENSE-MIT),
retaining the notices. That choice makes us responsible for updates,
platform tests and security maintenance.

## Run the trial

The [standalone test](../../../tools/probes/procage/tests/launch.rs)
uses its own Cargo workspace and lockfile. Use a native C compiler and
the pinned Rust toolchain. Run from the Sophia root.

```sh
cd tools/probes/procage
cargo test --locked -- --include-ignored --nocapture --test-threads=1
```

The default tests cover one launch channel and a second run with a
separate, connected role stream. Include the opt-in WM test to check the
policy file, checkpoint and named socket. A rejected policy fails that
test. Record the backend, host release, toolchain and exact refusal.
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
