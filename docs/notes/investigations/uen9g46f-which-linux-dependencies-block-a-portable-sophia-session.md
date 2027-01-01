---
id: uen9g46f
date: 2026-12-29
kind: investigation
status: investigating
tags: [investigation, portability, darwin, freebsd]
---
# Which Linux dependencies block a portable Sophia Session?

## Scope and evidence

Local master `702c971ff`, Apple silicon macOS and the pinned PureDarwin
25.5.0 ARM64 minimal guest. This is an inventory for [t256](../../../todo.md)
and the [portable interface direction](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md).
It changes no role contract or platform support claim.

The CPU scene passed `tools/darwin/run desktop-check`. The two
`sophia-launch-authentication` library tests filtered by `login_run`
passed on the host and in the guest. They use an ordinary application
and real Factotum. The ignored application helper runs as a child.
[Earlier evidence](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t379)
also covers FreeBSD 15.2. This run did not repeat the FreeBSD login test.

On both Darwin systems, a fresh launch channel for a WindowManager with
no protection domain returned `ProtectedLaunchRequired`. With the
SpatialPolicy domain the supervisor returned `InvalidBubblewrap` for
`/usr/bin/bwrap`. Both attempts left no child or protection evidence
and the owner read EOF. This tests the supervisor before authentication.
No protected WM attached.

## What needs a host implementation?

| Area | Current dependency | Portable boundary |
| --- | --- | --- |
| [Launch](../../../crates/sophia-runtime/src/supervisor/protection.rs) | Bubblewrap creates the restricted process and its view of paths and devices. [Process supervision](../../../crates/sophia-runtime/src/supervisor/process.rs) verifies the inner child with pidfds and Linux procfs. | Restrict a fresh child before client code runs. Preserve only approved descriptors and verify the identity, lifetime and termination of the actual role process. Keep Linux as one implementation. |
| [Role admission](../../../crates/sophia-runtime/src/lib.rs) | RoleEndpoint, policy socket and profile I/O, output transport, control, inspection and parts of shell transport are Linux-gated. The WM path checks Linux peer credentials. | Retain Factotum, the exact launch reservation, epoch and grant checks. Peer metadata can refuse a connection. A PID or matching user alone cannot authorize it. Darwin deliberately [refuses connector identity](../../../crates/sophia-linux-peer/src/unsupported.rs). |
| [Session composition](../../../crates/sophia-session/Cargo.toml) | The WM service is inside native Session. Even a library build without defaults pulls in X authority and the PAM helper library. | Separate headless Session ownership and WM service from physical seat, X server and login dependencies. Retain one shared 9P core and one Engine. |
| [Login](../../../crates/sophia-session/src/live_session/login.rs) | login1, active seat and VT assumptions. The [locked page](../../../crates/sophia-factotum-pam/src/locked_page.rs) uses `MADV_DONTDUMP`. The PAM executable uses `prctl`. | Provide local session and lock integration plus tested secret protection per host. Preserve the required protections on Linux. PAM itself is a separate choice. |
| [X11](../../../crates/sophia-x-authority/src/connection_wait.rs) and [reload](../../../crates/sophia-config/src/watch.rs) | Direct eventfd use, RDHUP, NOSIGNAL and CMSG_CLOEXEC fail to compile on the Mac. Automatic reload requires inotify. | Evaluate the existing [wake abstraction](../../../crates/sophia-wake/src/lib.rs), preserving counting and ordering where required. Test hangup, signal handling, descriptor ownership and change notifications independently. |
| [Shared images](../../../crates/sophia-linux-peer/src/pixel_source.rs) | Linux memfd and seals, descriptor transfer, fence admission and optional rings. Some FreeBSD operations exist. Darwin refuses unsealable fences. | Prove fixed size, lifetime, synchronization, revocation and safe failure before enabling images. See [descriptor transfer evidence](xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md). |
| [Physical devices](../../../crates/sophia-backend-live/Cargo.toml) | libseat, udev, libinput, sysfs, DRM/KMS and page flips. [Rendering](../../../crates/sophia-renderer-live/Cargo.toml) adds GBM, EGL, DMA-BUF and fences. | Supply seat, device discovery, input, presentation and completion per backend. Reuse available libraries where their semantics match. Keep CPU composition independently testable. |

The Mac exposed these build failures with `cargo check --locked --workspace
--lib --keep-going` (libseat, locked page and seven X authority errors)
and `cargo check --locked -p sophia-session --lib --features native-session`
(libseat and libudev). Passing a default library check does not cover
Linux-gated modules. The 9P2000.L wire dialect can operate directly on a
stream without mounting Linux v9fs.

The Mac also failed `cargo test` in the SDK's `sophia-isb` (memfd,
file seals, LinuxDontFork) and native EGL (device identifier types).
`cargo xtask check` failed in the same SDK dependency and the seat and
device builds. Address SDK issues upstream and update reviewed pins.

## Rust launcher search

No candidate examined establishes the whole [launch contract](../../factotum-launch-authentication.md)
across Linux, Darwin and the BSDs.

- [Procage 0.17.1](https://docs.rs/crate/procage/0.17.1/source/src/options.rs)
  can pass an explicit descriptor to an external child. Its [macOS backend](https://docs.rs/crate/procage/0.17.1/source/src/macos/sys.rs)
  uses private compilation and extension APIs. It supports Linux and macOS.
- [Birdcage 0.8.1](https://docs.rs/crate/birdcage/0.8.1/source/src/macos.rs)
  calls `sandbox_init` on the caller before spawn. Evaluate only in a dedicated
  helper. Its [stated scope](https://github.com/phylum-dev/birdcage#about)
  is filesystem and network restrictions. [Nono](https://docs.rs/nono/0.84.0/nono/)
  also targets Linux and macOS.
- [ai-sandbox 0.2.1](https://docs.rs/crate/ai-sandbox/0.2.1)
  lists FreeBSD and OpenBSD, but still requires Bubblewrap on Linux and
  selects sandbox-exec on macOS. [Capsicum](https://docs.rs/capsicum/)
  and [pledge](https://docs.rs/pledge/) are host-specific building blocks.
  Evaluate each BSD independently, including how clients acquire their
  endpoint after exec. NetBSD remains open.

Read-only inspection of the pinned minimal image found
`/usr/bin/sandbox-exec`, Sandbox.kext and `sandbox_init` in
`/usr/lib/system/libsystem_sandbox.dylib`. The image lacked
`/usr/lib/libsandbox.1.dylib`. The system sandbox library did not export
`sandbox_compile_string`. A later [guest check](#loading-libsandbox-in-puredarwin)
found the extension functions in `libsystem_c.dylib`. The
[upstream build recipe](https://github.com/PureDarwin/PureDarwin/blob/v2026.12.1/nix/pkgs/apple/libsandbox.nix)
is distinct from what the image ships. The runtime results follow below.

## First portable test

Use a disposable headless Session with a generic child and a real protected
WM role. Verify resource restrictions, exact launch channel inheritance,
authenticated attach, rejection without authority, exit and revocation,
then restart with a fresh epoch. Also prove cleanup if the launcher exits
first. Require the same observations on Linux and each new backend. Keep
unsupported roles unavailable. Defer physical display and login acceptance
to their own checks.

## FreeBSD feasibility

On 29 December 2026 a checksum-verified FreeBSD 15.2-RELEASE amd64
cloud image booted under QEMU/KVM on Crunch with a disposable qcow2
overlay. The test account logged in and found the system C compiler.
The physical FreeBSD disk stayed detached. Procage 0.17.1 at
`e41ed2e` exposes its [runtime API](https://github.com/hupe1980/procage/blob/e41ed2e2fdcdd5ae541d416b4490452f2dbd426b/crates/procage/src/lib.rs#L244-L270)
only on Linux and macOS. No Procage test has run in the guest yet.

We asked about scope in [Procage issue 6](https://github.com/hupe1980/procage/issues/6). A first experiment
could test whether a child can start under Capsicum, receive an approved
descriptor across exec and end with its supervisor. Check unsupported
policies explicitly. A successful policy build alone would leave every
runtime guarantee unproved. The [maintainer's guidance](https://github.com/hupe1980/procage/pull/3#issuecomment-8004614607)
favours one issue per capability.

## Procage launch trials

On 29 December 2026 the [standalone trial](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#run-the-trial)
used upstream Procage 0.17.1 with default features off. Sophia's existing
C handoff fixture ran as a single process with no procfs requirement.
The parent supplied a connected Unix stream and kept an unrelated
inheritable descriptor. The child checked its descriptors, set close on
exec and replied on the stream. A second launch exercised forced stop.
Both paths required reaping, EOF and a receipt with no relaxation.
This variant checks the close-on-exec flag. The original Bubblewrap
fixture also forks and executes itself to check the result.

| Host | Launch channel | WM resources |
| --- | --- | --- |
| macOS 27.3.1 arm64, Rust 1.99.1 | Passed, same child and program PID | Passed reading the candidate, writing the checkpoint and connecting to a private Unix socket |
| Void Linux 6.18.71_1 amd64, Rust 1.100.1 | Passed on T1, Landlock ABI 7. The program and supervisor had distinct PIDs | Refused before spawn. Literal file access, Unix socket access and trust-handoff protections required approximations |
| PureDarwin 25.5.0 arm64 | Procage refused at cage creation. The guest lacked `sandbox_compile_string` | Unrun |

An earlier Linux trial used an executable directory rule with the
runtime base. A static fixture ran and a dynamically linked fixture got
EACCES. The final test uses `Exec::Never` on Linux for the initial
program and its ELF interpreter, and `Exec::Program` on macOS, which
allows re-executing the same program. Neither requests fork permission.
The original tests used ordinary fixture bytes. They do not run Session, issue a
grant, authenticate a client or exercise checkpoint replacement.

The Mini retained logs in
`~/.local/state/sophia-mini/puredarwin/history/` under `host-final.log`,
`linux3.log` and `guest-final.serial`. The same macOS test executable
ran in the guest, SHA-256
`4e9010ee88792f6f222d0a765be120287de0d2ede089f62508ac4c65e8e21495`.
The [fork](https://github.com/greenm01/procage) started at upstream
`e41ed2e`. No fork changes were needed for these observations.

## Protected login on macOS

On 29 December 2026 the Mini ran the [supervisor test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-supervisor)
with Rust 1.101.0 and Procage 0.17.1. Runtime selected the experimental
macOS backend for one spatial policy client. The program and supervised
child had the same PID. The client used the inherited channel, the SDK
login client, the shared Factotum owner and an empty authenticated root
on the 9P core. It read the policy, replaced a checkpoint by rename and
could neither write the policy, read an unrelated file nor connect to
an unrelated Unix socket.

A bare attach from the right child with the right names returned
`EACCES`. After a fresh Tversion the same client logged in with Factotum.
A different reservation with the same generation failed the custody
check. The old authentication factory returned `ESTALE` on the
replacement connection. A termination request withdrew access immediately. The replacement
authenticated with a fresh reservation. Its normal exit ended access
before reap. Both registrations retired on the same Factotum connection.
An early version of the test dropped the authentication owner with
cleanup pending, which invalidated that connection. The test now sends
the owner through Session's retirement queue.

The same executable in the pinned PureDarwin guest failed at cage creation
because `sandbox_compile_string` was missing. The supervisor returned
no protection evidence, closed the launch channel and made no endpoint
connection. On Crunch the standalone channel still passed and the three
Linux policy gaps still prevented a WM resource launch. The existing
Bubblewrap path remained the default.

The Mini retained `auth-bare.log`, `guest-auth-1798559662.serial`,
`probe101.log` and `linux4.log` in the directory above. The guest test
binary had SHA-256
`f2b1cce6e567cf9dbfc82060177739164a84bb25b6b30142af3c20d2c38c1c55`.
The empty root did not check the connecting PID, serve WM files,
activate a policy or commit a layout. Session still needs those checks.

The Mini passed 12 consecutive runs of the protected tests. The
[handover test](../../../crates/sophia-linux-peer/tests/peer_handover.rs)
also confirmed that Darwin's `LOCAL_PEERPID` and `LOCAL_PEERTOKEN` can
change when another process writes to the same socket. Runtime still
returns `Unsupported` for the original connector. The protected login
test checks that refusal. The launch reservation identifies the supervised
child and says nothing about who originally opened a separate socket.

## A private role stream

On the Mini, Rust 1.101.0 passed all three standalone tests. The new
test passes one connected stream for the launch relay and another for
role traffic. It checks separate replies, close-on-exec flags, exclusion
of an unrelated descriptor and EOF on both streams after normal exit
and forced termination.

The supervisor repeated the named and private login tests 12 times.
The private client authenticated with Factotum and replaced its
checkpoint. The named socket stayed open as a control. The client got
`PermissionDenied` trying to connect to it. The supervisor refused
both transports together, neither transport, a caller-supplied
`PROBE_ROLE_FD` and a private launch through Bubblewrap. The extra
descriptor exists only in the macOS experiment. Both SDKs and the
installed launch path are unchanged.

The test binds a fresh pair to a launch. It does not identify every
subsequent writer. The empty 9P root still leaves actual WM files,
activation and layout to test. See `private.log`, `private-loop12.log`
and `fd-test.log` in the Mini's trial directory.

On Crunch, the same standalone one-stream and two-stream tests passed
on Linux 6.18.71_1 with Rust 1.101.0 and Landlock ABI 7. The opt-in
resource test still failed before launch. Procage could only approximate
the literal file, named socket and trust-handoff rules. Passing a private
stream removes the need for a socket grant. The other two limits remain.

The Linux workspace check passed at `55f345dbd`, including all six
promoted archives and the render-node pixel checks. It still emitted a
deprecation warning in the pinned Rust portal client. At `9cc4278b9`,
16 launch-channel tests and two login tests passed on Linux. These use
Sophia's existing launcher. The Procage supervisor trial runs on macOS
only. See `linux5.log`, `linux5-resources.log`, `gate101e-linux.log` and
`private-linux-check.log` in the Mini's trial directory.

## Headless WM layout on macOS

On 29 December 2026 the [protected test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-supervisor)
ran Session's WM file worker and Engine's projection reducer on the Mini.
The [client](../../../crates/sophia-launch-authentication/tests/support/private_wm_client.rs)
ran under Procage. A bare attach failed. The client logged in through
Factotum, read `api` and `limits` on the authenticated root and negotiated
configuration, chrome and profile activation.

The test policy contains one width divisor. The client verified the
candidate digest and epoch on prepare and applied the matching profile
on activation. It read the published snapshot, proposed a focused window
and received the commit outcome. Engine committed exactly once and
rejected a repeated proposal as stale. The first launch changed the
window width from 800 to 400 pixels. After forced termination the
replacement received a fresh stream and changed it from 400 to 200.
Both launches used the same reducer and qid allocator. The second client
exited normally. Each exit revoked the worker's authority.

The harness supplies the synthetic scene and accepts the test
configuration. It drives the launch coordinator and Factotum itself.
We have yet to exercise installed Session startup, an independent WM
or frame presentation. The public 9P contract and SDKs are unchanged.

The three macOS Procage tests passed 20 consecutive runs. On Crunch,
98 Session worker and wake tests and two login tests passed. The macOS
workspace tests and `cargo xtask check` still stop in `sophia-isb` on
Linux memory-file seals and `LinuxDontFork`. See `private-files.log`,
`wm-repeat20.log` and `wm-linux-test.log` in the Mini's trial directory.

We also booted the pinned guest with temporary copies of libxkbcommon
and the release sandbox library. Procage refused the case-sensitive
policy path before spawning the private WM client. The guest never
reached file admission. See `guest-wm-files-1798562963.serial`.

## Loading libsandbox in PureDarwin

On 29 December 2026 we tested a copy of the
[minimal ARM64 virt image](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1)
with the matching kernel fix in QEMU with HVF on the Mini. The guest
reported Darwin 25.5.0. We built the release's
[compiled_profile.c](https://github.com/PureDarwin/PureDarwin/blob/v2026.12.1/src/Libraries/libsandbox/compiled_profile.c)
and [sbpl.c](https://github.com/PureDarwin/PureDarwin/blob/v2026.12.1/src/Libraries/libsandbox/sbpl.c)
with Apple Clang for ARM64 and put the resulting library at
`/usr/lib/libsandbox.1.dylib` in a temporary guest root. The test used
the host SDK. We have yet to build an image with PureDarwin's Nix package.

The guest already resolved `sandbox_extension_issue_file` and
`sandbox_extension_consume` from `libsystem_c.dylib`. Loading the shared
library supplied the five missing profile and parameter functions.
A small test compiled and freed a deny-by-default profile. Symbol
resolution and successful compilation alone say nothing about enforcement.

Two separate refusals remain.

- The Procage channel test reached profile compilation. The compiler
  rejected a grouped regular expression. A smaller deny rule compiled
  with `^/tmp/red$` and failed with `^/tmp/(red|blue)$`. The
  [compiler](https://github.com/PureDarwin/PureDarwin/blob/v2026.12.1/src/Libraries/libsandbox/sbpl.c#L2134-L2141)
  omits unsupported allow patterns and refuses unsupported deny patterns.
- The protected WM test refused the policy path on the guest's
  case-sensitive volume. Procage could not limit the grant to one spelling.
  The test stopped before launch. We kept both restrictions in force.

The Mini retained the guest transcripts `guest-symbols-1798560625.serial`,
`guest-deny-1798560862.serial` and `guest-library-1798560575.serial` under
`~/.local/state/sophia-mini/puredarwin/history/`. The library had SHA-256
`645364740376bf4364c7ec449ea3c10d6e989a0c2b5e4161b3b09a6c3734b551`.

## PureDarwin packaging and strict compilation

Local commit `9e7ffb8` on `arm64/include-libsandbox` in the
[PureDarwin fork](https://github.com/greenm01/PureDarwin) adds the existing
library to the minimal ARM64 virt debug, release and netboot images.
Crunch parsed both Nix files and evaluated the three package lists
with stand-in derivations. We have yet to build or boot these images.

We [compared the compilers](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-puredarwin-compilers)
from `v2026.12.1` and the fork at `9e7ffb8`. Both ran on the Mini and in
the pinned ARM64 guest. Each gave the same first refusal in each mode.

| Profile | Ordinary compilation | Strict compilation |
| --- | --- | --- |
| Deny reads matching `^/tmp/(red\|blue)$` | Unsupported regular expression | Compiled |
| Procage runtime base with `Exec::Program` | Grouped expression on line 19 | Cannot enforce the denial of `process-info-pidinfo` on line 5 |

Strict mode expands the simple group. It still cannot compile the
channel policy. The profile came from Procage's policy library before
any host-specific additions. The test never applied the result or
started a protected child. We kept the original deny rules.

The Mini retained `package-check2.log` and `guest-compare-1798561695.serial`
in the trial directory. The input profile had SHA-256
`8c2a5d01fba4638205fe2ba713ece057a2d90c843cfc38f04a176792860782be`.

## Native sandbox on PureDarwin

On 29 December 2026, `tools/darwin/run sandbox-check` passed in the
pinned PureDarwin 25.5.0 ARM64 guest. The guest's own `sandbox-exec`
ran the [profile](../../../tools/darwin/wm-check.sb) without adding
a shared library to the image. The parent checked that the volume was
case sensitive and created distinct files for each spelling.

The child could read `policy`. It could neither write it nor read
`Policy`. It replaced `state/current` by rename and could neither read
nor write `State/current`. Grouped expressions allowed reads of `red`
and `blue` while excluding `green`, and denied writes to `state/red`
and `state/blue` within the writable directory. The parent checked
both private streams, reaped the child and saw EOF on both.

Removing the read grant for `policy` from a temporary copy made the
child fail on that read. The guest emitted no success marker. The
separate desktop check matched all ten frames and exited on Return.
See `path2.log`, `path-negative.log` and `priority-desktop.log` in the
Mini's trial directory.

These observations cover the ASCII fixtures in this profile. Procage
still rejects the case-sensitive volume. The guest has yet to enforce
the full channel policy, authenticate a protected WM with Factotum or
commit a Session layout.

## WM resources over a private stream

On 29 December 2026 we repeated the [standalone tests](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#run-the-trial)
with Rust 1.101.0 and Procage 0.17.1. Both WM variants request the same
read-only candidate and writable checkpoint directory. Only the named
variant asks for a socket grant. All four tests passed on macOS.

On Crunch, Linux 6.18.71_1 with Landlock ABI 7 passed both channel
tests. Procage refused both WM policies before starting a child.

| WM transport | Rules Procage could only approximate on Linux T1 |
| --- | --- |
| Named socket | `fs-literal`, `ipc-unix-sockets`, `hd-trust-handoff` |
| Private stream | `fs-literal`, `hd-trust-handoff` |

The private stream eliminated the socket grant. The literal file rule
remains approximate and the trust handoff reflects the filesystem at
spawn. Neither test accepted those limits. Checkpoint replacement
therefore remains untested under Procage on Crunch. See
`priority-probe.log` and `priority-linux.log` in the Mini's trial directory.

## Process information in PureDarwin

PureDarwin's XNU already calls `mac_proc_check_proc_info` for
`PROC_INFO_CALL_PIDINFO`. At `b2385bf` the Sandbox extension has no
handler for it. The strict compiler refuses the denial and the ordinary
compiler treats process information as unenforced.

Local commit `b188d64` on `sandbox/strict-pidinfo` in the
[PureDarwin fork](https://github.com/greenm01/PureDarwin) adds the hook
and a strict profile format for explicit PIDINFO rules. The hook compares
the referenced target with the caller for `self` and compares the actual
profile objects for `same-sandbox`. It leaves other calls alone. Strict
profiles without this operation still use version 6.

On 29 December 2026 all 13 policy cases passed on the Mini and in
the pinned ARM64 guest. They exercise the compiler and the kernel's
rule selection function in user space. In the
[stock kernel control](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-process-information-in-puredarwin)
the new launcher ran a version 6 child. The kernel refused version 7
and the launcher exited with status 71 before starting that child.

Crunch built the ARM64 Sandbox extension and the debug virt kernel
collection from the fork's sandbox sources on top of `b2385bf`. The
build checkout exposed the individual extension as an extra Nix
target. The five compiler and kernel source files matched the local
commit byte for byte. The kernel collection had SHA-256
`b583f6974fa65b2a4029d4e68ecad17ab0e8a90f61f2397e9190a4e1d175941c`.

The Mini booted the collection twice on fresh copies of the release
disk under QEMU/HVF. Both runs reported Darwin 25.5.0 ARM64 virt
debug and passed the file grants, private streams and PIDINFO checks.
The tests call `proc_pidinfo` with `PROC_PIDT_SHORTBSDINFO`. Each denial
required `EPERM`. The inherited child queried its sandboxed parent.
The outside target was the unsandboxed launcher.

| Profile | Self | Inherited child querying parent | Outside |
| --- | --- | --- | --- |
| Version 6 control | Allowed | Allowed | Allowed |
| Deny PIDINFO | Denied | Denied | Denied |
| Except self | Allowed | Denied | Denied |
| Except same sandbox | Allowed | Allowed | Denied |

Substituting the stock kernel for the development kernel failed the
enforcement test as expected. The separate desktop regression on the
stock kernel matched all ten frames, including the idle interval.

The unchanged Procage input now stops at line 6 in strict mode, on
the `sysctl-read` denial for `kern.bootargs`. Ordinary compilation still
stops at line 19. These tests leave `process-info*`, the case-sensitive
volume check and full protected Session admission unresolved. The
Mini retained the collection as `pidinfo/kernel` and the logs as
`pidinfo/stock-check.log`, `pidinfo/wrong-kernel.log`,
`pidinfo/dev-check.log` and `pidinfo/guest-kc-1798564844.serial`
under `~/.local/state/sophia-mini/puredarwin/history/`.

## Sysctl reads in PureDarwin

On 29 December 2026 the local PureDarwin branch `sandbox/strict-sysctl`
added the XNU `mpo_system_check_sysctlbyname` hook in `b7ad4d4`. A strict
profile that explicitly names `sysctl-read` requires version 8. XNU
supplies a textual name for numeric and named requests. The matcher
uses exact strings or literal prefixes, applies the default and respects
the compiler's rule order. Size queries go through the same check as
value reads. Denials of `sysctl-write` still fail strict compilation.

Crunch built Sandbox.kext and the ARM64 virt debug kernel collection.
The collection had SHA-256
`e466f015b11abf76f28aadf7b3b1b32d60f6d7e5c11efa38984329ada506442c`.
On the Mini the [guest test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-sysctl-reads-in-puredarwin)
ran these profiles against three keys on fresh copies of the pinned disk.

| Profile | kern.ostype | kern.osrelease | kern.version |
| --- | --- | --- | --- |
| Version 6 control | Allowed | Allowed | Allowed |
| Deny exact kern.ostype | Denied | Allowed | Allowed |
| Deny prefix kern.os | Denied | Denied | Allowed |
| Deny reads, allow the group, then deny exact kern.ostype | Denied | Allowed | Allowed |
| Deny PIDINFO and prefix kern.os | Denied | Denied | Allowed |

All 60 calls matched. Each cell covers named and numeric requests
for both size and value. A denial had to return `EPERM`. The group
combined a `kern.os` prefix with the exact `kern.version` name. Another
15 tests in user space covered compilation, defaults, precedence and
refusals. They included the `kern.bootargs` rule without reading that
value from the host. The pinned and version 7 kernels both refused
version 8. The version 7 PIDINFO regression passed, as did PIDINFO,
the file grants and both streams on version 8.

The unchanged Procage profile first stopped on line 18 at the
hexadecimal ioctl command. Commit `4e46c1d` compiled `#x80017472`
to the same bytes as decimal `2147578994`. The test checked the
operation, deny action and command, and rejected malformed and
oversized numbers. The strict compiler now stops on line 28 at
`global-name-prefix` in a Mach lookup denial. Ordinary compilation
still stops at the grouped expression on line 19. No Procage policy
was installed.

The Mini retained the kernel, `stock.log`, `older.log`, `dev.log`,
`version7.log` and `guest-kc-1798565239.serial` under
`~/.local/state/sophia-mini/puredarwin/history/sysctl/`.

## Mach service prefixes and task ports

On 29 December 2026 Crunch built two ARM64 virt debug kernel collections
from the local PureDarwin fork. The Mini booted each under QEMU/HVF
with a fresh copy of the pinned disk. Both used Darwin 25.5.0.
The [guest checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-mach-rules-in-puredarwin)
used a separate launcher compiled with each revision's strict compiler.

| Profile | Commit | Kernel collection SHA-256 |
| --- | --- | --- |
| 9 | `639ba66` | `049a8e8ac56ea98e3511da721eb7a37e816afb7aa0a5fe3073df8c6b8ef28fe1` |
| 10 | `0463f82` | `e2df7b26ea7f852fc37faf0504d294aa8dca6191bb22b91bcb39a57c07605a1b` |

Version 9 passed ten compiler cases and 66 kernel decisions across
six profiles. Global prefixes matched literal bytes, including dots
and case. The tests covered the prefix itself, longer names, shorter
names, a later exact exception, registration and local and XPC names.
They queried the calling process's own kernel sandbox. They did not
contact launchd or register a service.

Version 10 passed eleven compiler cases and 24 task port requests.
The existing kernel checks allowed a target sharing the caller's
profile. The new rule denies the named types even within that profile.
The strict compiler accepts unconditional denials and rejects explicit
grants and filtered task port rules. The guest requested control, name,
inspect and read rights for a disposable child. It checked the control,
the combined denial and each denial separately. It released returned
rights immediately. The minimal guest lacked the inspect wrapper in
libSystem, so the test used the BSD system calls for inspect and read.
This exercised requests by PID. Token conversion and task exposure
remain untested.

The pinned kernel refused both new formats. Version 8 refused version 9
and version 9 refused version 10. The version 10 guest also passed the
earlier PIDINFO, sysctl, hexadecimal ioctl, file and stream checks.

The same Procage input stopped at line 30 on `mach-priv-task-port`
after the prefix change. It now stops at line 32 on a `file-mode`
filter. The next two execution rules name modes `#o2000` and `#o4000`.
PureDarwin already refuses set-ID execution on mounts that honor the
bits. Its current `sb_vnode_setid` skips that check on `MNT_NOSUID`
mounts. This does not establish the requested mode filters. Ordinary
compilation still stops on line 19. The full profile was never installed.

The Mini retained `mach/guest-kc-1798566070.serial` and
`ports/guest-kc-1798566290.serial` under
`~/.local/state/sophia-mini/puredarwin/history/`. Each directory contains
the kernel collection and the `stock.log`, `dev.log` and `previous.log`
results for that revision.

## Set-ID execution in PureDarwin

The Mini booted an ARM64 debug kernel collection built on Crunch from
the local PureDarwin fork at `0f3866f`. Its SHA-256 was
`4ac6768a47a2d27a0bff307def6417303a9622901ee386f9612eaabeb346b933`.
The [execution tests](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-execution-rules-in-puredarwin)
checked profile version 11 in a disposable QEMU guest.

The strict compiler accepts separate `process-exec*` denials for
`#o2000` and `#o4000`. It rejects unsupported mode masks, grants and
negated mode filters. The guest checked the owner, group and mode
of a private script before each group of trials. The interpreter
only recorded success through its exit status. Each denial had to
return `EPERM`.

| Profile | Executions allowed on the root filesystem | Executions allowed on the `nosuid` disk |
| --- | --- | --- |
| Version 6 control | Plain | All four |
| Deny set-group-ID | Plain | Plain and set-user-ID only |
| Deny set-user-ID | Plain | Plain and set-group-ID only |
| Deny both | Plain | Plain |

All 32 decisions matched. The fourth script mode had both bits set.
The pinned kernel ran the version 6 control and refused version 11.
The version 10 kernel passed the task port trials and then refused
the first version 11 profile. The new kernel also passed the PIDINFO,
sysctl, hexadecimal ioctl, Mach, file grant and private stream checks.

The unchanged Procage input now stops on line 34 at `process-info*`.
The fork's `sb_proc_check_proc_info` handles only
`PROC_INFO_CALL_PIDINFO`. The ordinary compiler still stops on the
grouped expression on line 19. The full profile never installed and
Procage still rejects the case-sensitive volume.

The Mini retained `guest-kc-1798566863.serial`, `stock.log`, `dev.log`
and `previous.log` in `~/.local/state/sophia-mini/puredarwin/history/modes/`.

## Strict channel profile in PureDarwin

The Mini booted both ARM64 debug kernel collections built on Crunch.
The [runner](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-channel-profile-in-puredarwin)
checked the kernel bytes after copying them to each disposable disk.

| Version | Local PureDarwin commit | Kernel SHA-256 |
| --- | --- | --- |
| 12 | `16617e5` | `2cc9f3ffa0dbfc3e9530c65eda8bc3f6ec10950e244910608319254457da4fb7` |
| 13 | `09b34e7` | `684b31ce6ac438450965a598d2e33b82a059a895e1684fa24001932573f22e7e` |

Version 12 confines process queries to the installed sandbox. The
six operations in Procage's Seatbelt vocabulary map to the following
checks in this XNU tree.

| Operation | Guest check |
| --- | --- |
| `listpids` | A size request has no single target. The wildcard denies it. |
| `pidinfo` | A short BSD record follows the existing PIDINFO rules inside the sandbox. |
| `pidfdinfo` | The test inspects its own private pipe. |
| `rusage` | The test requests resource usage for its own processes. |
| `codesignature` | A status read exercises the separate code signature hook. |
| `setcontrol` | XNU accepts only self. The test names its own thread. |

All six test profiles passed, including a deny default with a
same-sandbox PIDINFO exception. The restriction applies to queries
routed through `mpo_proc_check_proc_info` and `mpo_proc_check_get_cs_info`.
It does not cover arbitrary XNU interfaces. Coalition enumeration and
foreground hardware eligibility follow separate paths. The strict
compiler then reached line 35 of the channel policy.

Version 13 interprets `(deny signal (target others))` conservatively.
It denies non-self targets, including another process in the same
sandbox. Four profiles passed twelve permission checks using signal
zero. In a separate macOS control, the isolated rule under an allow
default still permitted the test's parent checks. Do not assume
identical signal behavior on the two systems.

The pinned guest refused versions 12 and 13 after the version 6 control.
Version 11 refused version 12 and version 12 refused version 13.
The version 13 guest also passed the earlier kernel checks, including
the two set-ID filesystems and Sophia's two private streams.

The input from Procage 0.17.1 before host path resolution had SHA-256
`8c2a5d01fba4638205fe2ba713ece057a2d90c843cfc38f04a176792860782be`.
The ordinary compiler still refused line 19. The strict compiler
accepted all 38 lines. The guest launcher installed the policy.
The kernel logged a `process-exec` denial for `/signal-guest` and
the launcher exited 126. The same executable ran in the controls.

No executable grant was issued. The strict compiler currently treats
extension filters as matching nothing. The kernel's compatibility
handles confer no file access. A real Procage launch also still faces
the case-sensitive volume check and the missing library in the
pinned image. The Mini retained `signal/guest-kc-1798567406.serial`
and the runner logs under `~/.local/state/sophia-mini/puredarwin/history/`.

## Native program grants in PureDarwin

On 29 December 2026, the Mini ran the
[program grant test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-a-program-grant-in-puredarwin)
against the local PureDarwin fork. Commit `f75862b` implements strict
version 14. Commit `7b8e8df` adds the case and Unicode fixtures.
Crunch built the ARM64 kernel collection with SHA-256
`af8b97fabe7cbd1f8bfb7e51dc032096fd1c34a29b471985bcd1baff7f143e90`.
The Procage channel input had the same digest as in the
[version 13 trial](#strict-channel-profile-in-puredarwin).

The guest's development `sandbox-exec -G` opened the absolute command
before installing the profile. The kernel bound its descriptor to
the `procage.exec.program` rule. The launcher required a written
acknowledgement and a sandboxed credential before execution. The
descriptor closed on exec. The profile stores no transferable grant.
The kernel compares the live vnode, its generation and the path on
a case-sensitive mount. It releases the grant storage with the last
profile reference. The release check now uses the count after the
decrement. XNU's `OSDecrementAtomic` returned the old count.

| Guest trial | Result |
| --- | --- |
| Designated binary and a fork that inherited the grant | Read and execution succeeded. |
| Different binary or the same policy installed without a grant | Execution failed. |
| Separate grant retired in a second sandbox | The first sandbox could still launch its program. |
| Identical bytes with a capitalized initial or a decomposed accent | Reads and execution failed for both names. |
| Original file moved and a copy put at its old name | Both executions failed. Restoring the original file and name allowed execution. |
| Explicit path denial after the grant rule | The launcher exited 126 and the kernel logged the denial. |
| No program rule with `-G` | The launcher refused installation. |
| Retirement by an inheriting process | Subsequent execution failed in both processes. A new open in the parent failed. A second retirement returned `ENOENT`. |

The pinned kernel accepted the version 6 control, refused version 14
and supplied no acknowledgement for the new call. Version 13 passed
the signal checks before refusing the new channel profile. The longer
suite exceeded the guest's serial input line on one boot. The runner
now checks the script bytes on the temporary guest disk and sends a
short command. It accepts only a complete numeric exit status.

This exercised the native guest launcher under the policy emitted by
Procage 0.17.1 before host path resolution. The Rust Procage launcher
still uses macOS extension tokens and rejects this volume. The tests
cover a regular file on the guest's ext4 root. They do not establish
content immutability, separate executable mapping controls or revocation
of already open descriptors. Retirement affects future matches and
leaves running code alone. No protected Sophia Session ran.

The Mini retained `guest-kc-1798568114.serial`, `verified.log`,
`stock.log`, `signal.log` and `desktop.log` in
`~/.local/state/sophia-mini/puredarwin/history/program/`.

## Rust launcher in PureDarwin

On December 29, 2026, the Mini ran the [Rust launcher checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-rust-launcher-in-puredarwin)
in disposable ARM64 guests under QEMU. The Procage fork at `87fee2f`
produced the same profile as the released 0.17.1 example. Its SHA256 was
`8c2a5d01fba4638205fe2ba713ece057a2d90c843cfc38f04a176792860782be`.

Sophia's supervisor expects one process. The first native grant
allows inheritance, so PureDarwin `5fce239` adds a separate installation
call. The restriction stays with the profile when the child retires
the executable grant. The development kernel collection had SHA256
`d7ce119b2aeacff9343980a99fde51184618819c8c5e964a4f22d1eadc01b676`.

| Guest | Observation |
| --- | --- |
| Pinned kernel | The launcher reported an unsupported grant. Both parent streams reached EOF without a message. |
| Earlier version 14 kernel | The kernel logged the unknown call and left the acknowledgement untouched. The launcher stopped before execution. |
| Single-process kernel | Two children passed independently. The kernel denied both attempts to open `/private/var/empty` after installation. Each child saw only the two expected descriptors above standard I/O, set close-on-exec, exchanged messages on both and exited successfully. |
| Grant retirement | Each child could open its program before retirement. Afterwards a new open failed with `EPERM`. Both `fork` and `posix_spawn` returned `EPERM` before and after retirement. |
| Original installation call | The cumulative `program-check` suite passed, including inheritance and retirement by another process. |

The opt-in launcher links the strict compiler directly and returns a
standard Rust child. It exercises Sophia's descriptor fixture. WM file
grants, Procage child supervision, Factotum admission and a protected
headless Session remain unverified together in this guest.

The Mini retained `runner-pinned.log`, `runner-dev.log`, `program.log`,
`development-1798568641.serial` and `development-1798568646.serial` under
`~/.local/state/sophia-mini/puredarwin/rust/`.

## Protected WM on the PureDarwin virtual display

On December 29, 2026, the [private Session check](../../puredarwin-vm.md#protected-wm-check)
ran on the Mini with the ARM64 image above, kernel `5fce239` and Procage
`2c8188c`. The runner linked the strict compiler and selected a single
program with one policy input and one writable checkpoint directory.
Sophia supervised the direct child. The pinned kernel still refused the
grant in `rust-check`.

The WM authenticated through the shared Factotum launch owner and the
private 9P worker. It negotiated the required capabilities, activated the
profile and committed two columns on a 640 × 360 output. Engine placed
the surfaces at (8, 8) and (324, 8), each 308 × 344. The fixture painted
only committed placements. QEMU returned six exact 1280 × 800 matches.

| Action | Focus |
| --- | --- |
| First commit | Left |
| Wait 47 seconds and press Super+l | Right |
| Super+h | Left |
| Click the right column | Right |
| R, new launch and checkpoint refresh | Right |
| Super+h in the new epoch | Left |

The first trial missed the client's dirty request after restoration.
The check now requires that request for the current epoch and output,
admits its policy generation and commits the refresh before taking input.
Both processes encountered the sandbox canary denial. Session withdrew
each launch, reaped each child and verified retirement. Return exited
successfully. A separate Cocoa run kept focus on the right through two
restarts and exited on Escape. All inputs came from QEMU's virtual devices.

This establishes a single-process fixture with a real WM client. The
guest uses the private probe and Sophia's supervisor. General Procage
lifetime handling, unexpected exits, public socket admission, a login
session and physical devices remain separate work. The Mini retained
`verified.log`, `cocoa.log` and the two display captures under
`~/.local/state/sophia-mini/puredarwin/session/`.

## Preparing the full ARM64 guest

On December 29, 2026, the Mini rebuilt the protected guest after
`7dbc52380`. The 21 compiler warnings came from helpers whose callers
only build on Linux. The guest build emitted no warnings. The minimal
control still matched all six frames, including the first key after
47 seconds idle and the restored state after restarting the WM.

For a separate test of the [full disk tools](../../puredarwin-vm.md#full-arm64-image),
Crunch staged the Argon job and a locally built sandbox library on a
read-only copy of the minimal image. The preparer found both partitions
and QEMU compared the resulting disk with the modified raw copy byte
for byte. Both test boots loaded the staged library and compiled a
parameterized profile. The pinned kernel refused the grant. The
development kernel ran the protected session with all six frames
matching. These results cover the preparation and boot code only.
They do not establish which library the full image ships or that the
full desktop image boots.

## Full ARM64 guest results

Crunch built `image-arm64-virt-full` from upstream PureDarwin
`b2385bf56d37946682209cd46994c95c7c43cc72` on December 29, 2026. The
original image was 8,659,140,608 bytes. The [full guest check](../../puredarwin-vm.md#full-arm64-image)
used Sophia `4093122e0`, Procage `2c8188c` and development kernel
`5fce239`. QEMU compared the compressed development disk with the edited
raw copy byte for byte before transfer.

| Artifact | SHA-256 |
| --- | --- |
| Original full image | `67f3f9b1b1917edbee2c2f128deb056e1be10e83b5de6bdf0722f2ea0288f6e6` |
| Packaged sandbox library | `978d65abaaebfe6772dfa0a3365ebc0675ca6b027e461d6e61a874619a34a3c5` |
| Upstream kernel | `64b6ca05875f73db3cc36a546a5a00ecda9d63a56aa7143492c0f0d375964196` |
| Development kernel | `d7ce119b2aeacff9343980a99fde51184618819c8c5e964a4f22d1eadc01b676` |

The Mini booted both kernels against the same full userland with 6 GiB
of guest memory. On both boots, the packaged library resolved the five
profile and parameter functions and compiled and freed a profile.
The upstream kernel refused the required program grant. The protected
session still needs the development compiler and kernel.

One repeat with the stock console login enabled reached the automatic
login prompt without the test startup marker. The preparer now removes
both the console login and Argon jobs from the disposable disk. Three
consecutive stock boots and the stock half of the combined check then
reported the library success, grant refusal and exit status zero.

On the development boot, all six 1280 × 800 frames matched after one
readback each. The test covered 47 seconds idle, both keyboard directions,
a tablet click, restart, checkpoint recovery and another key. The
supervisor observed two distinct sandbox denials and two retirements.
Return exited successfully. In the Cocoa window, the right column kept
focus through two restarts and Escape exited. This covers virtual devices
and two synthetic surfaces. The guest build emitted no warnings.

On Crunch, four Session tests failed during a parallel workspace run.
All four passed when run serially with the same all-features binary.
`RUST_TEST_THREADS=1 cargo xtask check` then passed, including all 1,876
active Session library tests. The vendored SDK still reported the
deprecated `fetch_update` call and missing manifest lint inheritance.

The Mac passed the four disk-tool tests, formatting, five selected
login tests and Clippy on the configuration and runtime libraries. The
complete Mac workspace still fails to compile under `cargo test` and
`cargo xtask check`. The failures include Linux memory seals, the
Linux-only memory advice in ISB and GBM scanout type mismatches.

## Three surfaces and startup order

On December 29, 2026, the Mini saw another stock boot reach the account
daemons without `SOPHIA_FULL_BOOT`. Console login was already disabled.
The earlier passes did not isolate the cause. The disposable copy now
uses the [launchctl startup hook](https://github.com/PureDarwin/PureDarwin/blob/b2385bf56d37946682209cd46994c95c7c43cc72/src/Libraries/XPC/launchctl/launchctl.c#L2421-L2424)
to start the test once and return before the other daemons load. Three
stock boots and both combined checks then reached the expected refusal.
The original full image, sandbox library and both kernels stayed the same.

The virtual keyboard's 3 key adds one opaque surface to the existing
scene. The WM still chooses geometry and focus. The host compares
visible pixels against the committed output and reports the original
signed coordinates, including positions outside the virtual head.
On the full and minimal disks the external three-surface check matched
ten frames, including two clicks, a restart with an offscreen surface,
and navigation after recovery. The two-surface control matched six
frames on each disk. Each run required one sandbox denial and one
retirement per launch. The visible full guest also restored the exact
pre-restart frame. No physical devices or application windows were tested.

## Restore a workspace after restarting the WM

On December 29, 2026, the Mini tested Super+1, Super+2 and Super+3
using the guest keyboard and the staged shortcut profile. Two empty workspaces
produced identical pixels. The host distinguished them by checking the
complete set of committed indicators for each cycle. An explicit end
marker lets the host check a cycle with no rectangles.

In the first visible run the WM restored the scroll offset but selected
a column at x = −308. Its right edge was at x = 0, leaving no visible
focus. The client now restores its remembered focus before layout.
On both full and minimal ARM64 guests, the external desktop check
matched twelve frames. It switched to two empty workspaces, returned
to the scrolled scene, restarted the WM on an empty workspace, then
verified focus and placement after returning again. Both launches
retired after the expected sandbox denial.

The visible full guest produced identical captures before leaving the
scrolled workspace, after returning and after restarting elsewhere and
returning. The Mini keeps the traces under
`~/.local/state/sophia-mini/puredarwin/workspaces/`. These are virtual
input and synthetic surfaces. No shell or login session ran.

## Reject one proposal and keep the last frame

The Session test in `tests/support/policy_rejected_cycle.rs` already
covers rejection and retry without presenting a frame. On December 29,
2026, a separate protected test peer sent a valid record naming a
surface state generation newer than the scene. The ordinary guest
reducer returned `RejectedInvalid` without advancing its commit serial.
The peer observed the refusal. The host required that outcome and
compared the whole display against the preceding layout.

The full and minimal ARM64 runs each matched six frames. A second
key on the same connection committed the movement. The replacement
WM recovered that layout and responded to a click. The initial trial
omitted the profile's pointer focus capability and stopped at admission.
The peer now reads the staged policy settings before negotiating.
The Mini keeps the logs in `~/.local/state/sophia-mini/puredarwin/rejection/`.

## Protected shell attach

On December 29, 2026, the [private shell test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-private-shell)
passed on macOS and the development overlay of the full ARM64 image.
PureDarwin used the kernel and strict compiler from `5fce239` and
Procage `2c8188c`. An external headless client used the C SDK at
`331c4aa5`. Both runs recorded the following sequence.

```text
SHELL admitted 1 api
SHELL retired 1
SHELL admitted 2 api
SHELL retired 2
```

The owner used the shared 9P server and Factotum launch coordinator.
Each child held only the metadata shell role. The owner verified the
namespace, principal and generation after the client's first walk.
The first registration could no longer authorize access on restart.
The empty root returned no shell data. No seat, image transport,
catalog, user login or physical display was involved.

The Mac supervisor tests also rejected a missing private stream, a WM
launch, extra arguments, a supplied socket or descriptor, a path grant
and a missing process group. Two other coordinator tests failed on the
Mac at both the baseline `15cc49b7f` and the trial revision. One needs
the Linux issuer transport. The other starts `/usr/bin/sleep` with
Bubblewrap. Both passed on Crunch.

The full Mac workspace gates stopped during compilation. The immutable
shared buffer crate uses Linux memory seals and `LinuxDontFork`. The
live backend still needs libseat and libudev, and the native EGL
renderer has type errors on Darwin. The focused login tests, Darwin
example builds, workspace formatting and source layout check passed.

## Protected shell negotiation

On December 29, 2026, the [private shell test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-private-shell)
passed on macOS and the full ARM64 development guest with the same
kernel, compiler, Procage fork and C SDK as the attach test. The owner
now serves the runtime shell export on the inherited stream. Darwin
still refuses named peer admission and image channel setup.

```text
SHELL acknowledged 1 r7 limits
SHELL retired 1
SHELL acknowledged 2 r7 limits
SHELL retired 2
SHELL refused 3 owned-ring
SHELL retired 3
```

Each revision 7 client read the welcome and limits before acknowledging
the journal. The owner checked the live Factotum principal, namespace
and generation, then withdrew custody. The first launch could no longer
authorize the replacement. The revision 10 request required an owned
ring. With no image channel the owner returned `MissingCapability`.
All three registrations retired and the reserved byte count returned
to zero after each launch. The check is headless. It supplies no pixels,
catalog or seat.

## Protected launcher allocation

On December 29, 2026, the [private shell test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-private-shell)
continued beyond the limits acknowledgement on macOS and the full
ARM64 development guest. The kernel, compiler, Procage fork and C SDK
matched the negotiation run. The owner supplied two synthetic outputs
in succession and published one selectable row in each two-entry
catalog. The client checked the selected label, slot, connection epoch
and catalog generation before requesting an allocation.

| Launch | Output | Available slot | Acknowledged surface |
| --- | --- | --- | --- |
| 1 | 640 × 360 | 1 | 640 × 180 |
| 2 | 480 × 320 | 2 | 480 × 160 |

The second connection has a fresh store. Its first allocation starts
at generation 1. Using the connection epoch instead produced
`ContentAllocation(Malformed)` on the Mac. Two other Mac controls
changed the expected label or height in a disposable client build.
Neither reached the first allocation acknowledgement.

The third launch still required an owned ring and received no grant.
The check ends before pixel transfer. An allocation grants neither
focus nor permission to execute an application.

## Headless provider on Darwin

On December 29, 2026, the [headless provider check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-headless-provider)
passed in the full ARM64 development guest and on the Mac. The guest
used PureDarwin `5fce239` and Procage `245069a`. The fork now allows a
digit after the first character of a descriptor name, as required by
`SOPHIA_SERVICE_9P_FD`. The stock kernel still refused the program grant
in the WM control.

The Mac ran released Procage 0.17.1 with Sophia's `procage-headless`
feature. The normal build graph contained no experimental or test
features, DRM, libinput, libseat or libudev. The example provided the
Factotum connection and an empty export. The owner used the production
registration, supervisor, launch relay and authenticated 9P server.

The first registration was cancelled before launch. The next two
children each received a private role stream and a separate launch
channel. Each confirmed that opening an ungranted directory and
attaching without an afid failed. After login the child checked the
9P error reply for a missing file before walking `api`. The owner
checked the namespace, principal and launch generation. It withdrew
access immediately on stop and refused a replacement until it had
reaped the child and retired the registration.

```text
PROVIDER admitted 2
PROVIDER retired 2
PROVIDER admitted 3
PROVIDER retired 3
```

Mac controls covered missing streams, extra grants, a stale handoff,
a failed spawn and a registration timeout. The shell allocation and
WM restart checks still passed. On Linux, 277 library and launch
channel tests passed and six were ignored. The Mac workspace gates
still fail on Linux memory and socket APIs, the seat and device
libraries, native EGL and panel transfers.

That first check covered one headless slot. It did not serve system facts, choose
a restart policy, authenticate a second audience or run a desktop.
The guest still requires the development compiler and kernel.

## Native program filter and review branches

On December 29, 2026, PureDarwin upstream
[`7994837c`](https://github.com/PureDarwin/PureDarwin/tree/7994837cbef3cdc4bede955d87bfede56094e73b)
had no changes since `b2385bf` in the Sandbox extension, libsandbox,
sandbox-exec or sandbox tests. The full image already provides
libsandbox. The new branch omits the minimal image packaging patch.

The [PureDarwin fork](https://github.com/greenm01/PureDarwin/branches)
has one compiler-only branch and a series of eight commits. Review
each row against its parent. Only the first two rows start directly
at upstream. The signal semantics and the grant interface need design
review before submission.

| Branch under `sandbox/` | Commit | Parent | Scope |
| --- | --- | --- | --- |
| `review-ioctl` | `17e83680` | upstream | Optional hexadecimal ioctl syntax and compiler test |
| `review-pidinfo` | `4d50852a` | upstream | PID information rules |
| `review-sysctl` | `dca3d3d3` | pidinfo | Named and numeric sysctl reads |
| `review-mach` | `b5664954` | sysctl | Global Mach service prefixes |
| `review-ports` | `79a09508` | mach | Explicit task port denials |
| `review-modes` | `ac36f984` | ports | Explicit set-ID execution denials |
| `review-info` | `64a27d6d` | modes | Process information across profiles |
| `review-signal` | `1def9568` | info | Deny signals to all non-self targets |
| `native-grant` | `b6c30b34` | signal | Bind and retire a program, optionally prevent child creation |

The compiler-only check produced the same rule for hexadecimal and
decimal input. The guest now needs only the existing decimal parser.
The remaining restrictions depend on what the kernel observes when
the process makes a request. Procage cannot provide them by filtering
the launch arguments. The [signal results](#strict-channel-profile-in-puredarwin)
also show a difference from macOS. The guest denies signals to other
members of the same sandbox under the rule for others.

The [strict compiler](https://github.com/greenm01/PureDarwin/blob/b6c30b345ae1c0e70d6a59aa2a13de04e3d4dd74/src/Libraries/libsandbox/sbpl.c)
recognizes `(program-file)` in one read and execution rule. It accepts
no argument. The launcher supplies the opened file at installation.
The guest test carries its own policy and runs without Procage.
The rule binds file identity, leaves file contents mutable and does
not implement a separate mapping policy.

[Procage `95702b79`](https://github.com/greenm01/procage/tree/95702b79db470d9f5daeb49ca46cb712ced1c9d3)
renders the native filter and decimal ioctl from typed rules under
`puredarwin-probe`. The macOS renderer keeps the extension token and
hexadecimal number. Tests compared both plans with and without file
grants, including paths containing the strings used in these rules.

The [runner](../../../tools/darwin/sandbox_profiles.py) builds its own
reference from released Procage 0.17.1. It checks each expected rule
occurs exactly once before changing the two lines. The old compiler
at `5fce239` with the original profile and the new compiler with the
native profile produced identical 68,689-byte strict profiles. Both
had SHA-256 `5777d37e86083c5452c596a85b24d51a8aa6d73544a3ef8038d62b53aeeff161`.

The [launcher checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-rust-launcher-in-puredarwin)
used the existing ARM64 development kernel from `5fce239`, SHA-256
`d7ce119b2aeacff9343980a99fde51184618819c8c5e964a4f22d1eadc01b676`.
The Sandbox kernel implementation is unchanged apart from header
comments. The unused class name left the shared header. No new kernel
was built. Both compiler generations passed the eight guest suites.
The stock kernel refused the unsupported grant. On the full development
guest, provider replacement, launcher allocation, WM restart, input
and workspace restoration passed. This is VM evidence only.

[PureDarwin's contribution guide](https://github.com/PureDarwin/PureDarwin/blob/7994837cbef3cdc4bede955d87bfede56094e73b/CONTRIBUTING.md)
asks new contributors to discuss kernel and library changes first,
find a maintainer to own the change and write their own issue and PR
text. These branches contain AI-generated implementation and tests.
They are for evaluation. No upstream submission has been made.

### Isolating the PIDINFO change

A search on 31 December 2026 found no matching PIDINFO proposal in the
[tracker](https://puredarwin.org/tracker/),
[proposals](https://puredarwin.org/tracker/proposals.html) or public issues.
[Issue 350](https://github.com/PureDarwin/PureDarwin/issues/350)
concerned image packaging. The full image already ships libsandbox.
The launcher can use decimal ioctl values. This test needs neither a
packaging change nor a hexadecimal parser.

The [first patch](https://github.com/greenm01/PureDarwin/commit/4d50852a8027aa4a4fd78aeda87e4bced30e732e)
lets a sandboxed program query its own process information while denying
queries about other processes. Its compiler and guest tests need no Sophia
role or Procage library. The trial applied that patch alone to the relevant sources
from [upstream](https://github.com/PureDarwin/PureDarwin/tree/7d1df4d5c816a27a134705f5d4652578a153f25d).
All eight files matched the review commit. The other seven patches were absent.

On the ARM64 Mac all 13 policy cases passed. A separate comparison ran
eight profiles through the stock and patched compilers in both strict
and ordinary mode. The controls covered default allow and deny, two
signal targets, literal read and write rules, a grouped expression and
[the WM fixture](../../../tools/darwin/wm-check.sb).
All 14 successful compilations produced identical bytes. Both ordinary
compilers refused the grouped expression and the WM fixture with matching
diagnostics.

The [PIDINFO check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-process-information-in-puredarwin)
from Sophia `d7aec6cc7` ran in two fresh ARM64 guests. The pinned stock kernel
ran the version 6 control and refused version 7 before launching the child.
The [earlier development kernel](#process-information-in-puredarwin) enforced
the self, inherited and outside process cases. Both guests passed the file
and stream controls. In the sandbox directories the review
commit differs from the earlier `b188d649` only in copyright comments. No kernel was built from the new
upstream revision.

On 31 December, Apple Clang 21 on the ARM64 Mac compiled the same isolated
sources for x86_64. The policy test, guest probe and sandbox command each
linked against macOS libSystem. The Mach-O headers confirmed the architecture.
None of those executables ran. The x86_64 PureDarwin image build, boot and
enforcement tests remain open.

The earlier Linux build checkout at `b2385bf5` had the same flake lock and
corecrypto submodule revision as upstream `7d1df4d5`. A read-only check
found the pinned nixpkgs paths and cached trees and hashes for iig-tools,
kc-tools and xnu-loader. It did not establish that an offline image build
would complete. The Mini holds the compiler commands, hashes and preflight
results under `~/.local/state/sophia-mini/puredarwin/upstream-review.LGFiYqgK/intel`.

## System provider on Darwin

On December 29, 2026, the [provider check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-headless-provider)
passed with the service export from Sophia `9ef2d3775`. The full ARM64
development guest used the kernel from `5fce239`, the compiler from
`b6c30b34` and Procage `95702b79`. The Mac used released Procage 0.17.1.
The normal Mac dependency graph still excluded the experimental features,
test support, DRM, libinput, libseat and libudev.

Both runs used a real Factotum conversation, two private streams and a
confined child. The example supplied the reader count, lock transitions
and memory values. The provider could neither attach without proof nor
walk the reader's `system` file. It received `ESTALE` on inactive demand
and again after unlock when it tried the old demand generation.

Lock cleared the first value. After unlock the child published another
value and exited. The owner cleared it, reaped the child and waited a
second before the next launch. The replacement used the same principal,
a fresh launch generation and a fresh connection epoch. Three seconds
of silence cleared its value. The check advanced the owner clock to the
30-second deadline and cancelled the pending retry at logout.

The five Mac launch tests covered missing streams, excess grants, wrong
role, cancellation, timeout and four failed spawns. With a supplied clock,
the owner waited 1, 5 and 30 seconds and stopped after the fourth failure.
The desktop, a second audience and host measurements remain outside this
check. The Mac workspace gates still encounter the Linux dependencies
listed above.

## Private WM policy over 9P

2026-12-30, Apple silicon host, two disposable QEMU boots from the
[full ARM64 bundle](../../puredarwin-vm.md#full-arm64-image). The stock
control compiled a profile with the shipped library and refused the
unsupported program grant. The positive case used the existing development
kernel, strict compiler and Procage fork from the
[launcher trial](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-rust-launcher-in-puredarwin).
No operating system or Procage edits were needed for this experiment.

The private owner encoded just the policy authority in memory. The
child received the launch and role streams, no candidate pathname,
checkpoint directory or named endpoint. The paired client read the
bounded fragment on the authenticated root, closed its temporary fid,
then used the ordinary WM SDK for activation and settlement.

All four committed frames matched the virtual display. The two 308 by
344 columns had an eight-pixel gap. Super+l moved focus to the right.
On replacement the scene kept focus on the right, but both columns
started eight pixels farther left. Super+h moved focus back to the left
and restored the original positions. Both launches produced the expected
sandbox denial and retired. An initial test that assumed replacement
would reset focus failed. The corrected test checks the retained focus,
column dimensions, gap and in-bounds placement on every frame.

This proves a private read without path grants for these resources.
It does not prove checkpoint continuity, a stock protected launch,
production WM support on Darwin or physical display acceptance.

The original file-based control also passed on the full bundle, including
47 seconds idle, keyboard and tablet input, checkpoint refresh and exact
recovery of both rectangles and focus in the replacement launch.

## Private WM checkpoint over 9P

2026-12-30. The [paired test](../../puredarwin-vm.md#private-wm-checkpoint-recovery)
ran on the full ARM64 bundle with the same development kernel, strict
compiler and Procage fork as the policy experiment. The stock control
compiled and freed a profile but refused the unsupported launch. The
experiment required no additional host changes.

The private client read the policy and previous checkpoint on the
authenticated root. The attached WM dispatcher then saved the committed
payload on the same stream. Neither launch had a candidate path or
checkpoint directory. The test used the uninstalled C SDK fixture at
`c31a9a00a694d00931cedbebb89ea5d5c170d129`.

All 12 display comparisons passed. The replacement started on an empty
workspace. Returning to the original workspace restored three columns at
x = −308, 8 and 324, with focus on the right. Subsequent input moved focus
and scrolled back. A separate peer submitted an invalid scroll. Session
rejected it, issued no checkpoint receipt for it and restored the three
columns at x = 8, 324 and 640 with focus in the middle. Only a new request
moved them. All five comparisons passed in that run.

The Linux worker tests covered pinned readers, malformed and incomplete
writes, retirement and changes of principal or digest. The C dispatcher
test covered a concurrent event, a refusal, a short write and a deadline.
The policy-only guest control also passed. The experiment covers a WM
restart within one Session. It does not establish durable recovery,
a public SDK contract, stock kernel confinement or physical acceptance.

## Linux WM control over 9P

2026-12-30. The [Linux control](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#linux-wm-control)
ran on Crunch with the physical input and rendering devices hidden.
Bubblewrap started the actual WM. The sole explicit file grant was
the executable. Session supplied a launch relay and a connected WM
stream. The WM authenticated through Factotum on each launch. The
supervisor refused caller-supplied descriptors, a socket name, an extra
file grant and an issuer.

The client needed a C binding fix. GCC rejected a mutable vector of names
where the SDK expected a vector of const names. A one-name C helper now
builds that vector without casting. The full ARM64 recovery test passed
again with the same client sources.

Twelve runs each committed five projections, saved five checkpoints and
retired two launches. The scrolled columns at x = −308, 8 and 324 had
focus on the right. After replacement, reconciliation and a new projection
the committed CPU frame matched byte for byte. The synthetic scene was
640 by 360. There was no display or keyboard in this test.

The launcher checked live custody and worker authority immediately before
each retirement, revoked both, reaped the process and waited for the old
registration to disappear. In the final twelve runs 20 of the 24 retiring
clients logged a pending SDK read ending with remote error 116 (`ESTALE`).
All 20 followed the retirement marker. A pending read can see revocation
before the child handles the termination signal. A disconnect before
retirement still fails the check.

This gives a control for changing host enforcement. It proves neither
a launch without Bubblewrap nor isolation of arbitrary applications.

## Direct Linux WM over 9P

2026-12-30. The [paired test](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-direct-linux-wm)
passed on Crunch with Sophia `9d997ce04`, Linux `6.18.71_1` x86-64,
Landlock ABI 7 and Bubblewrap 0.13.1. The direct launch used no wrapper,
mounted 9P tree or kernel changes. Production still uses Bubblewrap.

Session gave the child two streams and no other open descriptors beyond
stdio on `/dev/null`. The supervisor pinned the direct child with a pidfd
at spawn. Both launchers used the same Factotum admission, principal,
profile and checkpoint rules. The direct path used
[Landlock](https://docs.kernel.org/userspace-api/landlock.html) for the
four file grants and [seccomp](https://docs.kernel.org/userspace-api/seccomp_filter.html)
for the syscall list. The first run stopped at `FIOCLEX`. Allowing this
one close-on-exec request let the client start.

Twelve pairs each ran two launches per backend in a 640 by 360 CPU
scene. Each backend committed 60 checkpoints and retired 24 launches.
The frames matched across launchers before and after the action. Every
replacement restored the scrolled frame with focus on the right.
Twenty pending reads on the control reported `ESTALE` after retirement
began. The direct child had no diagnostic stream. Both paths checked
worker authority and custody before and after revocation.

The [separate process test](../../../crates/sophia-runtime/tests/linux_wm.rs)
read its own executable. It could neither read nor truncate an unrelated
file. The kernel also refused to open `/proc/self/status` and `/usr/lib`,
create Unix, IPv4 or IPv6 sockets, or fork. An unrelated descriptor
without `CLOEXEC` did not survive exec. The supervisor cancelled one launch before attach,
rejected its spent generation and reaped a normal exit. A third child
died by `SIGKILL` when its launching thread ended even though the test
retained the supervisor and both streams.

### Second Linux host

Bean-void ran the comparison on WSL2 `6.18.33.2-microsoft-standard-WSL2`
with Landlock ABI 7. Its default umask of `0002` made a new C executable
and profile group-writable. The launcher and profile reader each refused
the unsafe mode. The test now checks refusal at mode `0770` and runs the
child at `0700`, independent of the umask.

Twelve pairs passed with the Crunch binaries. A fresh build of Sophia
`a44283666` with Rust 1.101.0 on Bean-void passed the denial and exit
checks and twelve more pairs. The latter had four stale control reads
after retirement began. These were headless tests inside WSL2.

### Normal Session on three Linux systems

2026-12-30. Sophia `63c36c81f` passed the [private WM checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#try-the-private-wm-in-a-normal-linux-session)
on three x86-64 kernels. The x13 ran Void directly and hosted two
disposable QEMU guests with KVM. Bean-void built the same binaries for
all three runs. The guest disks used overlays of the
[Debian generic image](https://cloud.debian.org/images/cloud/trixie/latest/)
and [Arch cloud image](https://geo.mirror.pkgbuild.com/images/latest/).
The downloads matched the published SHA-512 and SHA-256 sums respectively.
Arch was updated and rebooted in its overlay. No installed desktop,
kernel policy or WSL distribution changed.

| System | Kernel | glibc | Landlock ABI | Bubblewrap |
| --- | --- | --- | --- | --- |
| Void | `6.18.71_1` | 2.41 | 7 | 0.13.1 |
| Debian 13.8 | `6.12.122+deb13-amd64` | 2.41 | 6 | 0.12.0 |
| Arch | `7.3.11-arch1-2` | 2.44 | 11 | 0.13.1 |

The [direct launcher](../../../crates/sophia-runtime/src/supervisor/protection/linux.rs)
resolved the interpreter under `/usr/lib` on Void and Arch, and under
`/usr/lib/x86_64-linux-gnu` on Debian. The original Bubblewrap command
hid Debian's interpreter symlink. It now uses `usr/lib64` when the
host's `/lib64` points there. Both allowed targets stay under the
existing read-only `/usr` grant.

A first Session build used the default Bubblewrap for the private
control. The workspace test caught the second launcher selection.
The ordinary and paired WM now use the same trusted choice. A separate
run on each host counted exactly two WM starts through an explicitly
selected wrapper, both in the control Session.

A file descriptor opened before changing mount namespaces could not
supply a bind mount in the child. The [private root](../../../crates/sophia-linux-peer/src/single_process/root.rs)
now clones each file mount in the child and checks its device and
inode against the file pinned for Landlock before attaching it. The
child sees `/wm`, the interpreter, libc and libm. Every file is read-only.
The launcher drops its namespace capabilities before exec. The C peer
saw `ENOENT` for both `/etc/passwd` and an absent name. The descriptor,
socket, fork, cancellation and lifetime checks passed on all three
systems and on Bean-void. Each normal Session refused a WM with mode
`0770` before readiness.

Each system passed the synthetic frame comparison and recovery check.
Pending Bubblewrap reads sometimes reported `ESTALE` after revocation.
The direct child's stderr went to `/dev/null`. A normal Session then
admitted the same WM through Factotum on both launchers, managed two
painted X windows, replaced the WM by request and logged out cleanly.
The replacement activated the same profile at epoch 2. Both windows
retained their bounds and the second retained focus. The live checkpoint
slot belongs to one WM and profile. Its epoch fences late completions.
A new Session starts empty.

### Physical WM comparison on the x13

2026-12-30. A local login on tty3 ran a private build of the WM
branch at `5042cabc2` with Hagia `8f648b5`, revision 10 shell
components, the host's `login` PAM service and a root-owned Factotum
helper. The first attempt stopped before graphics takeover. The
trial bundle lacked [the TTY helper](../../../tools/sophia_tty_mode.py).
After restoring it we checked the display and keyboard modes, then
started the session on eDP-1 at 1920 × 1200 and 60 Hz.

Both runs used the same profile. Lom updated the panel, Bemenu
opened and launched a program, and Kleis covered the display.
The user unlocked the session. In the Bubblewrap run the display
remained locked through a rejected attempt before unlock.

| Hagia launch | Open terminals | Last focus transaction before restart | First after restart |
| --- | ---: | ---: | ---: |
| `native` | 2 | 18 | 2 |
| `private-bubblewrap` | 3 | 15 | 2 |

In each run the last and first `focus_reconciled` records named
the same surface and generation with outcome `AlreadyFocused`.
The replacement activated at epoch 2, preserved the layout and
moved no surfaces. This checks Session's focus decision. The
headless comparison also queried X focus from the client.

Both runs reached `logout_complete` with zero protocol errors.
Session left no application groups or frontend workers. The wrapper
returned zero and restored the display mode, keyboard mode and
terminal settings without emergency recovery.

### Provider shutdown on Linux

Both physical runs logged an unexpected EOF from the service
providers at logout. Session dropped each provider's transport
while the process could still dispatch. [The owner](../../../crates/sophia-session/src/live_session/service_provider.rs)
now withdraws all providers' facts and settles outstanding actions
before waiting for any process. Each supervisor reaps its child
before the transport closes. An ordinary failure still revokes
the connection immediately and follows the retry schedule.

On Crunch a disposable Session with the real system and battery
providers reproduced two disconnects per logout on each launcher.
With `3a131b6f4`, three runs per launcher produced none. Both
providers negotiated on every run. The two painted windows kept
their bounds and the second kept X focus after WM replacement.
We have not repeated the physical login with this fix.

The shell follows a separate shutdown path. [Session revokes each
connection before signalling its process](../../../crates/sophia-session/src/shell_component_processes.rs).
The physical runs recorded signal exits after quiescence. Neither
proves that a client exited voluntarily.

### Packaged WM logins through greetd

2026-12-30. The native launcher rejected the installed WM because
root owned it. Sophia `153c5e9f0` accepts the caller or root as the
owner of the <a href="../../../crates/sophia-runtime/src/supervisor/protection/linux.rs">WM image</a>.
The caller still runs unprivileged. The interpreter and libraries
must belong to root. The file type, mode, capability and inode
checks still apply. A regression test reproduced the refusal with
root's `/usr/bin/true` under an ordinary account.

[Niltempus `1079272`](https://github.com/sophia-org/niltempus/tree/1079272ebed65c3cb905a30b24f9dc0a4d9b72ed)
built three x86-64 releases with Hagia `8f648b5`. The private builds
use C SDK `aef70c9` for checkpoint files. Their executables were
identical. In an isolated installation, the desktop installer
selected the fallback, native and control in order. Rollback restored
native, then reinstalling the fallback restored the ordinary entry.

| Release | WM launch | Logins returning zero |
| --- | --- | ---: |
| `niltempus-c4a57adbc67433189250` | Native | 2 |
| `niltempus-ca1607f263dac3e5dbe0` | Private Bubblewrap | 2 |
| `niltempus-23e10ea5a1ae03eaefdc` | Ordinary Bubblewrap, flag omitted | 2 |

Each release booted in a fresh QEMU guest on Crunch. The guest
checked the release hashes under the root-owned installation prefix.
On tty7, greetd and agreety ran the packaged entry twice with the
same home directory. The first login displayed Lom and Bemenu, opened
two Kitty terminals and restarted the WM. The replacement reached
epoch 2. Every pixel below the 24-pixel panel matched across the
restart on the 1280 × 800 display. Kleis covered the display, rejected
the first attempt and unlocked on the second. Only the cursor in the
second terminal changed after unlock. Both logouts restored terminal
settings and returned to the greeter. A separate disposable X client
checked geometry and focus with the release binaries. Both private
launchers kept focus on the second window across replacement.

The guest used virtual input, software rendering, the noop seat
backend and guest PAM credentials. Kitty needed its `kitten` helper.
The browser shortcut pointed to an inert executable. The test covers
neither browser launch nor physical seat switching or GPU behavior.

### Recovery and the installed evidence gap

Two further boots of the native release exercised recovery. With
automatic arming, the emergency chord returned 130 after graceful
shutdown. With manual arming and a 45-second deadline, the watchdog
terminated the process group and returned 124. Both runs restored
the display mode, keyboard mode and terminal settings. The greeter
returned. The packaged lifecycle verifier accepted both handoffs.

The watchdog run failed two additional checks. The desktop entry
selected the Hagia recorder, which requires a single unprefixed
profile line in `session.log`. There was none. The
<a href="../../../crates/sophia-session/src/diagnostics/capture.rs">diagnostic capture</a>
wrote a timestamped profile record in `identity.log` without the
source count. The full watchdog verifier separately refused the
missing visible startup record in `session.log`. It also expects a
recovery label of `hagia`, while the adapter supplies `managed`.
The fixture suite passed. The live run cannot count as a verified
watchdog archive.

### Verified watchdog recovery in the guest

2026-12-30. Sophia `ae2f4fd75` retains the one startup-ready
measurement in the bounded identity journal alongside the loaded
desktop profile. The reducer keeps the numeric source count, the
visual detail flag, output progress and the recovery count on the
records that produce them. It still drops arbitrary detail text.

[Niltempus `d9dbea1`](https://github.com/sophia-org/niltempus/blob/d9dbea183acf86005ff27f6bbe55612d308c24fa/docs/install.md#verify-watchdog-recovery)
gives each proof its own diagnostic directory. The ordinary profile
has an empty startup list. The recovery entry requests a terminal
and an eight-second startup check, then lets the independent
45-second watchdog expire. The archive reader matches the profile
and readiness records to the launch, checks the guard and recovery,
and accepts the managed handoff only with complete output coverage.
Schema 4 keeps its historical verifier.

In a fresh guest `niltempus-1d8cf31a1169207de2b7` presented the
terminal in 1,589 ms on one of one outputs. The watchdog returned
124 and the greeter reappeared. The installed verifier accepted all
nine files of the schema 5 archive and refused a copy with altered
output coverage. Thirteen negative fixtures also exercised the
verifier independently of file checksums.

The same release then passed two ordinary logins in a separate
guest with the proposed laptop configuration. The first ran two
terminals through WM replacement and rejected one unlock before
accepting the next. Both returned zero. Neither had a deadline.
The guest substituted an inert browser and used virtual input and
software rendering.

### Matched releases for the x13

The [isolated installer check](https://github.com/sophia-org/niltempus/blob/d9dbea183acf86005ff27f6bbe55612d308c24fa/tools/check_wm_releases.sh)
passed on the three builds of Niltempus `d9dbea1` with Sophia
`ae2f4fd75`. The native and paired builds had identical copies of
both Hagia programs, Sophia, Factotum, the PAM helper, Lom, Bemenu
and Kleis. The fallback omitted both the private executable and
the launcher flag.

| Release | Launcher |
| --- | --- |
| `niltempus-1d8cf31a1169207de2b7` | Native |
| `niltempus-9fb456da61b3921692f8` | Paired Bubblewrap |
| `niltempus-e95d6faa09b67ca20eb0` | Ordinary Bubblewrap |

The installer selected fallback, native and paired in order.
Rollback restored native. Reinstalling fallback selected the
ordinary release again. A separate rehearsal installed two
comparison entries beside the native entry. It refused a duplicate
install and stopped removal when an entry had changed. With the
original entry restored, removal preserved the native release
and its login entry. Both checks used private directories on
Crunch. They exercised no physical login.

### Installed native WM on the x13

The x13 imported the 101 store paths for the same release. The
desktop installer copied the release under the root-owned prefix
and added a separate greetd entry. The installation matched the
store output. The PAM service, release hashes, GC root and entry
matched the staged files. With River still active on tty7, the
installed Session accepted the policy, the user's configuration
and the launch arguments in its prepared environment. These checks
opened no display and exercised no physical login.

### Physical login through greetd on the x13

2026-12-30. The user logged into `niltempus-1d8cf31a1169207de2b7`
through greetd on tty7 and reported from the new desktop. The
guard armed before graphics takeover. Session committed
one output, the built-in eDP-1. The live process arguments selected
`--wm-launch=native` and `--wm-transport=9p2000.L`. Session was the
WM's direct parent. The recorded process digest matched the packaged
private executable. Lom and Bemenu negotiated revision 10. Kleis and
the authenticator were ready. All three shell processes still ran
under Bubblewrap.

Bemenu presented two openings. The first WM replacement reached
epoch 2 with the same executable and profile. The journal reported
`preserved_layout=true` with one surface on both sides of the restart.
A second Kitty then started. The last transaction before the next
replacement counted two surfaces, as did the first after it.
Hagia reached epoch 3 and again reported a preserved layout. Both
Kitty processes kept their original PIDs, and the user reported
that the layout and typing looked right.

Kleis covered the sole active output. The user unlocked on the first
attempt and both terminals remained open. At logout all three
applications exited with status zero. Session drained the frontend,
recorded no protocol errors and returned to greetd with status zero.
The installed lifecycle verifier accepted the normal handoff. The TTY
recovery record confirmed that the keyboard mode and terminal settings
were restored.

The user logged in again through greetd on tty7. A new session armed
the guard and started Hagia at epoch 1 with the same executable digest,
native launcher and 9P transport. Both shell components negotiated
revision 10. The authenticator became ready and Kitty opened. Kleis
covered the screen. Session rejected attempt 1, then accepted attempt 2
and unlocked in the same lock epoch. Kitty, Hagia, Kleis, Lom and
Bemenu were still running. The second logout also passed the lifecycle
verifier with no protocol errors.

Two hardware issues surfaced during this login. Pointer drags sometimes
ended with `reason=device` when the user tried to select text with the
touchpad (t482). The dock appeared as `DVI-I-1` on `platform-evdi.0`.
The installed profile names two outputs on another GPU. The adaptive
policy kept the laptop panel on each of three topology changes.
Between logins the user tried a temporary profile twice from tty3 with
the lid open. It preferred the dock and kept the installed launcher and
45-second recovery timer. Both attempts returned status 1 before the
deadline and restored the console. The second recorded
`X11 render device is unavailable`. Only the AMD GPU had a render node.
Neither trial established that the dock could display a frame.

### Paired and stock logins through greetd on the x13

The operator installed two additional entries. Verification matched the
release trees and their manifests, checked both menu entries and found
the original native release still selected by the `current` link.

On the paired login Session passed `--wm-launch=private-bubblewrap`.
Bubblewrap ran the same private Hagia as the native launcher. On the
stock login Session omitted the override and Bubblewrap ran ordinary
Hagia. Both selected 9P2000.L. In each login Bemenu opened, two Kitty
processes survived a policy restart, and the last transaction before
the restart and the first after it counted three surfaces. Both
replacements reported `preserved_layout=true`. Kleis covered the
display, rejected the first attempt and unlocked on the second.

The paired login returned to greetd with status zero. Its lifecycle
passed verification. The final X11 tally contained two compatibility
refusals, one each for `major/minor/code` of `2/0/3` and `135/3/160`.
The tally alone does not identify the client or the cause.

Both Bubblewrap launches exposed a race in the diagnostic record. The
first WM digest matched the selected Hagia. At epoch 2 it matched
`/usr/bin/bwrap`. Hashing the running peer through `/proc` confirmed
that its executable matched the selected Hagia and its parent's
executable matched Bubblewrap. A supervisor can supply the child PID
before that child executes Hagia. Take the replacement digest after
the policy negotiation, as at first launch. The installed builds
predate this correction.

### Current resumption

The `--wm-launch` switch affects the WM only. Other roles still use
their existing launchers. The user and build must remain trusted.
The [installed login checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#verify-an-installed-login)
now include all three launchers through greetd on the x13. Both private
launchers refuse live profile reload.
WSL's read-only X socket directory blocked the
whole-Session test there. An outer sandbox hid the root ownership of
PAM configuration, so the check moved to native Void without relaxing
Factotum. Keep Bubblewrap as the default and preserve the stock
PureDarwin refusal. Coordinate the inherited descriptor with the pixel
source owner before integration. Never combine the two handoffs.

## Linux application descendants

On 2026-12-30 the [lifetime trial](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-linux-application-lifetime)
at `3571a7185` passed all eight cases on Crunch, x86-64 Linux
`6.18.71_1`, as UID 1000. The Mini built the test with Rust 1.96.1.
The executable had SHA-256
`10248610fc98dbff29444da0bb1e1981c20b3d6684d17c337f8d2a10e0f9d6cf`
on both machines. No display or login was involved.

The owner cloned a monitor with a pidfd and a new PID namespace. The
monitor became PID 1. It installed a private procfs, dropped its
capabilities and forked the fixed workload. The child stopped at a
gate before exec. From the host the owner found the monitor's only
child, opened its pidfd and checked that it was still the only child.
Every workload saw itself as PID 2. That number would be ambiguous
outside its namespace.

The workload forked a helper. The helper started a new session,
forked again and exited. The survivor ignored TERM and was adopted
by PID 1. Host observations confirmed two different session IDs.
The monitor could reap that helper while the workload was still
alive. When the workload exited first, leaving the monitor ended
the namespace and took the detached helper with it.

| Operation | Observation |
| --- | --- |
| Close the gate without release | The fork child exited 125 before exec. No workload greeting arrived. |
| Cancel the held launch | The monitor died on signal 9. The owner observed the child exit through its pidfd. |
| Exit the workload with 0, 17 or 137 | The monitor returned the exact wait status over a private socket and exited successfully. |
| Request logout | The cooperative workload exited 0. The other stayed alive through a 25 ms observation, then died on signal 9. Its wait status differed from exit 137. |
| Cancel one of two launches | Both of its descendants disappeared. The other workload remained responsive and returned 24. |
| End the creating thread or drop the owner | The monitor and both descendants disappeared in each case. |

The monitor closed its copy of the workload rendezvous before waiting.
The report socket was close-on-exec. The owner waited for the monitor
before accepting the reported status. It checked exit readiness and
`ESRCH` on the held process descriptors. A lost monitor cannot stand
in for a successful application exit.

### What an application launcher still needs

The test starts only its own executable. Its private user, mount, IPC,
network and PID namespaces do not furnish an application filesystem.
It does not authorize a program, confer a portal grant, authenticate a
peer or prove resource limits. No production path selects this monitor.

- [Session selection](../../../crates/sophia-session/src/namespace_launch/selection.rs)
  owns the recipe and distinguishes shared X, confined X, observer and
  native clients. A confined application needs its admitted group and
  cookie. The monitor identity can account for a launch but cannot
  authenticate the application's 9P connection.
- [The caller-owned X command](../../../crates/sophia-runtime/src/supervisor/confined_x_application.rs)
  validates the grant and returns an unspawned command. Its caller owns
  reaping. A replacement needs an owner for the entire tree even when
  the parent starts helpers in another session.
- Before either can change, prove the selected executable and loader,
  group socket and cookie, font files, private writable paths, portal
  and network policy with the actual program and its helpers. Check
  cross-group refusal, resource accounting and revocation separately.
  Preserve the existing host launch as an explicit choice.

### A direct X client and a helper

On 2026-12-31 two sequential headless runs on x13 (x86-64 Void,
Linux 6.18.71_1) each passed one root test, eight lifetime controls and
four X tests at `095af262d`. The Mini cross-compiled the Linux tests with
Rust 1.96.1. SHA-256 on both machines matched for
`application_root` (`1401d3bde279bd7969c369e9fd9d8f3f7576f46b197a0e03ee2d2a818e355bfc`)
and `application_tree` (`1b89db669b05069eb6ee77aa83f35de48a1b0b8b9843a93ac703946d559ad9f5`).

Before dropping capabilities, PID 1 installed the root from `40b4fd7d3`.
The monitor kept the files pinned through installation. The parent
rechecked each name and pinned descriptor before releasing PID 2.
The first two runs failed to reach the X socket. The loader searched
`/usr/lib64`, while the root contained the selected libraries at `/lib`.
The fixed `LD_LIBRARY_PATH=/lib` used for single processes resolved this.

Two groups used display 235 with different private sockets and synthetic
cookies. A direct `xprop -root` connected with the leader PID. In the
other group, the peer was a child of `dash`. Both clients sent the
expected X11 setup request to their own listener. Neither contacted the
unselected listener. The helper path also checked for a writable private
scratch file, read-only data and cookie, and absence of selected host and
sibling paths.

Cancelling the second group ended its leader and helper. The first
remained connected and exited 1 when its listener refused X setup.
In another run the leader mapped its helper's refusal to exit 29, which
the monitor reported unchanged. Replacing the socket, cookie or data
file before mounting or while held prevented launch. Making the held
cookie world-readable also prevented launch.

Only the test selects these fixed commands. It deliberately refuses X
setup after reading the request. It does not exercise a live display,
Session admission, an application syscall policy, process limits,
fonts, portal or network grants. The default launcher is unchanged.

## Linux service providers on inherited streams

2026-12-30. The [provider comparison](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-linux-service-providers)
passed on Bean with the private Sophia build `6f4b469c5` on
`d003aa549`. The host ran x86-64 Void under WSL2,
`6.18.33.2-microsoft-standard-WSL2`, glibc 2.41 and Bubblewrap 0.13.1.
Each pair used one stripped debug image built from
[sophia-services at 8ae67d6](https://github.com/sophia-org/sophia-services/tree/8ae67d66485089f6367241c9dcbb119f4b95aa06).
The test used Session's provider owner and Factotum. It did not start
a graphical desktop.

| Provider | Result with each launcher |
| --- | --- |
| System | Waited for demand, supplied processor count and memory, withdrew the reading at lock, resumed on unlock and published on a fresh launch after termination. Logout withdrew the grant before stream closure. |
| Battery | Reported `Unsupported` for an empty power supply directory. This host had no battery to read. |
| Network | Published a reading with the host route socket and withdrew it when the last reader left. |
| Volume | Connected to a disposable Unix listener and reported `Waiting` when the listener gave no reply. No audio settings changed. |

The first direct run passed the process probes. Only Volume negotiated
with the real client. The 9P client clears the read and write timeouts
before polling. The second run allowed just those two socket options
for all providers. All four negotiated. The child probe checked that
`SO_PASSCRED` was still denied.

Each direct child had a different network namespace from its parent,
three standard descriptors, a launch stream and a 9P stream. Only
Network had a sixth descriptor, a route socket. The probe checked the
files and directory it could open, refused Internet sockets and fork,
and checked refusal of a stream from a different reservation even when
the generation and service matched. It also checked the wrong service
and an ended launch.

Bean left battery and sound checks to the x13. Installed Session
startup and rollback remain open. These results cover neither a Nix
closure nor another distribution's provider images.

### Battery and simulated sound on the x13

2026-12-30. The [four-provider and action checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-all-four-providers-and-volume-actions)
passed on the x13 at `12a0a8375` with the same provider sources
(`8ae67d6`). The Mini cross-built the Linux test binaries with Rust
1.96.1. The x13 ran them as an ordinary user on x86-64 Void,
`6.18.71_1`, with Bubblewrap 0.13.1 installed. All 22 parent tests passed.
They covered nine Session provider cases, five service connections,
four individual comparisons, one launch refusal with a working image,
one run of all four providers and two volume action checks.

One Session provider owner, one Factotum and one in-process reader
ran all four native providers. The configured Bubblewrap executable
and named endpoint were absent. Each child had the expected Linux
backend and a distinct launch generation. System reported memory,
Battery reported charge from the laptop, Network published a reading
and Volume found a default device. Lock withdrew all four immediately.
Demand stayed inactive and the readings stayed absent through sixteen
more turns. Unlock restored all four readings under their original
generations. Stopping Network withdrew its grant. Its replacement
published under a fresh generation. The other three kept theirs.
Dropping the owner retired all four grants.

The System image signed in normally. Adding one unapproved environment
entry to its launch prevented sign-in. The private transport stayed
selected through the 1, 5 and 30 second retry delays. The fourth
failure stopped the provider. The fixture advanced its clock to check
the delays. A missing program followed the same schedule.

Each volume action test had a fresh private PipeWire server with
simulated devices. The SDK reader ran under Bubblewrap in both tests.
With each provider launcher it set the level to 33 percent, muted the
output and changed the default device. The reader saw both the receipts
and the new values. The runs used no physical audio device. They did
not start a desktop, test a packaged closure or establish that the
system can do without Bubblewrap.

### Packaged Linux providers

2026-12-31. The Mini ran the [package checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-packaged-linux-providers)
on Linux `6.18.71_1` under QEMU without Bubblewrap, drives or a network
device. The provider feature worked independently of the WM feature.

At `7fc49cfb4` all three Runtime tests passed. Each of the four private
roots exposed its own inputs. Only Network inherited a route socket.
The probe could read the listed libc but neither its unlisted neighbour
nor the ordinary host library tree. Seven bad packages stopped before
child creation. The guest recorded five successful executions including
the test owner.

At `8975bb13d` two fresh boots used `sophia-services` at `8ae67d664`
linked to the reviewed store loader, libc and libgcc. Both passed the
two Session tests. System withdrew readings at lock, resumed after
unlock and recovered after replacement. Battery saw an empty view.
Network reported through the inherited socket. Volume reached the
private sound socket and reported `Waiting`. An extra environment
entry stopped an otherwise working launch through all three retries.
Each boot recorded seven successful executions. All three guests
detected both deliberate missing-program controls, then recorded no
failed executions or lost events. All groups drained.

| Image | SHA-256 |
| --- | --- |
| Runtime | `90632152ac371884a66ffc5da75a5e8b6353d9f2d8ee34459f561d67ffa9161e` |
| Session | `b6211b5f2f4b7e111bc4b77452439cbe7ab198cdac56a75a14075a78d15c9635` |

These runs exercised providers individually. A real battery, audio
actions, a packaged login and physical acceptance remain separate.

## Linux launch requests for the protected panel and menu

2026-12-30. The [Linux migration](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#retire-bubblewrap-on-linux)
needs a shell profile of its own. The private [request adapter](../../../crates/sophia-session/src/live_session/metadata_shell/component_launch/linux.rs)
uses the selected plan and a reserved attempt. It runs only in Linux
x86-64 tests with `native-pixel-pull`. The installed launcher is unchanged.

| Resource | Lom panel | Bemenu launcher | Refusal |
| --- | --- | --- | --- |
| Identity | Shell principal and audience 4, role name `bar` | Shell principal and audience 6, role name `launcher` | Wrong role, slot, ID, epoch, unavailable presentation or retained attempt |
| 9P | Its own `t533.9p` | Its own `t533.9p` | Ordinary `shell.sock`, neighboring endpoint, replaced or nonprivate socket |
| Services | One distinct `service-reader.sock` only for selected services | None in this profile | Missing or extra reader, action outside the read grant |
| Configuration | One regular file, top bar, positive thickness | None | Missing panel file, directory, changed symlink, launcher reservation or configuration |
| Content | CPU, discrete input, one source, four destinations with popouts | CPU, discrete input, one source, two destinations | Direct GPU, unavailable content or denied input |

Session records the filesystem device and inode immediately after the
listener binds. A test substituted another mode-0600 socket of the same
UID before the first request. The old path and mode checks accepted it.
The new check refused the substitution on either endpoint and left the
neighbor available. The reader belongs to the authenticated slot. Its
9P export still decides which facts and actions the client receives.

The [tests](../../../crates/sophia-session/tests/support/linux_shell_request.rs)
also exercise a fresh reservation after revocation. Run the Session
library tests filtered by `linux_shell_request` with
`SOPHIA_T533_REQUIRE_PASSRIGHTS=1` to require the real byte-only listener.
Without kernel support the fixture checks refusal before reservation.
The comparison ends before taking the authentication channel.

On Crunch with Linux 6.18.71_1, all nine request tests and six existing
selection and retry tests passed on `b79f1dd68` with the kernel option
required. The Mini cross-built with Rust 1.96.1. One build used
`native-session,native-pixel-pull`. The other enabled
`native-session,native-pixel-popout,experimental-linux-broker,experimental-linux-services`.
The existing Bubblewrap source inventory check passed separately on
the second build with the corresponding Session sources mounted at
their build path.

### Packaged input inventory

On Crunch, static inspection of release `niltempus-9151749b60886c305c21`
used Lom `b8e22f185` and Bemenu `a2bc2ed97`. Following the ELF interpreter
and recursive `DT_NEEDED` entries through the recorded library paths
gave 13 distinct loader and library names across 9 store outputs for
Lom, and 40 across 27 outputs for Bemenu. The direct dependency counts
were 5 and 12. These counts exclude the programs themselves, runtime
loads and font data. They describe this build only.

Both executables import thread creation and join. Lom uses a CPU worker.
Bemenu names private DejaVu Sans and Sans Mono directories. Its library
dependencies include X11 libraries. That gives no reason to expose an X
socket, display credentials, font search across the host or the whole
store. A packaged comparison still needs pinned files at the correct
loader paths and worker threads without permission to fork descendants.

Both SDKs check the connected Unix streams, peer credentials, peer pidfds,
access mode and file seals. The Rust producer also reads
`/proc/self/fdinfo/N` and reopens `/proc/self/fd/N` read-write. The
current direct profiles cannot run these clients unchanged. Qualify a
narrow way to access the inherited source without exposing host procfs.

### Hold the selected files through preparation

2026-12-30. The private [Runtime check](../../../crates/sophia-runtime/src/supervisor/linux_shell.rs)
in `87faf5b10` holds an `O_PATH` descriptor from the first capture of
each listener. A request borrows the descriptors from its reserved
attempt and pins the panel configuration. Runtime checks that each
name still denotes the same device and inode with the expected type,
owner and permissions. The open descriptors prevent inode reuse after
unlink. They do not freeze the contents of a regular file.

The x13 ran the [reservation tests](../../../crates/sophia-session/tests/support/linux_shell_request.rs)
in a private temporary directory. All eleven passed in each of two
builds. The Mini cross-built both with Rust 1.96.1. One used
`native-session,native-pixel-pull`, the other
`native-session,native-pixel-popout,experimental-linux-lock,experimental-linux-services`.
Run the Session library tests filtered by `linux_shell_request` with
`SOPHIA_T533_REQUIRE_PASSRIGHTS=1` and `--test-threads=1`. This requires
a real byte-only listener.

Each replacement after preparation kept the same owner and mode.
Changing the shell listener, service reader or configuration rejected
the panel request and left the menu request valid. Granting group
write access also failed the check, even on the original inode.
The comparison ended before channel handoff or process creation.
No installed desktop, display or input device took part.

After the regular-file check landed in `64ba1ef63`, the x13 passed
all twelve tests in each profile on `7e8a7125f`. Selection rejected
a directory before reservation and preserved the system's `NotFound`
error for a missing file. Changing the operator's original symlink
did not redirect the selected path. A directory or a new symlink at
that resolved path failed both a new request and the final check of
the existing request.

### Direct pull launch in a disposable guest

2026-12-31. The [direct shell check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-direct-linux-shell-launch)
at `b94d7c63a` used the SDKs from `d7aec6cc7`. The Mini cross-built
the Linux test binaries with Rust 1.96.1. QEMU emulated two x86-64 CPUs
with the Void 6.18.71_1 kernel. The guest had no network, shared host
directory, desktop installation or Bubblewrap executable. Its initramfs
SHA-256 was `2a9e7e1f5367499f4d91b6fbf9b4fee8d2509ef3c4de97ef6271c9dc81576725`.
The helper was statically linked with musl. The cross build used
the Linux close_range syscall for the missing libc declaration.

Session ran as UID 1000. The generic C client mapped the inherited
source, checked the role and relay peers, authenticated through the
Factotum fixture and negotiated revision 19. The supervisor held the
same PID that connected. Only that PID appeared in the assigned leaf.
Logout delivered TERM and the producer returned zero. A new launch in
a fresh leaf was revoked for a fault and ended on SIGKILL. The two
leaves, intake group and parent drained. The intake peak was one task.

A separate boot passed 13 Session selection tests, three Runtime refusal
tests and the kernel adapter test. The adapter connected to the selected
sockets, checked peer pidfds, reopened its own sized and sealed source,
read the selected config and started a worker thread. A launcher had
no config or reader. Fork, Internet sockets and writes to the config
failed. Replacing the role listener, reader or config before mount
failed the spawn. The x13 also passed the adapter test before the
application root extraction. Neither run used a physical seat.

The host profile still expects the ordinary glibc loader and three
libraries. The packaged panel and menu need their own selected images
and fonts, an authenticated reader, actual frame delivery, restart,
lock, unlock and a clean second login. The guest establishes none of
those. This remains opt-in and the installed release is unchanged.

### Packaged shell launch and menu images

2026-12-31. The [packaged tests](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-packaged-linux-shell)
at `63ac07311` used the same stock kernel in isolated QEMU guests on
the Mini. The executable and library hashes for release
`9151749b60886c305c21` matched the [inventory](#packaged-input-inventory).
The guest contained the two programs, 41 distinct runtime objects for
53 dependency names across both programs, and four DejaVu font files.
Each child saw its own list. The launcher had no X socket. The guest
used no Bubblewrap, host shares, network interface or disk. The Mini
cross-built the Session test with Rust 1.96.1 and optimized `sha2` in the
test profile. No production timeout changed.

Three fresh boots ran the packaged panel and menu side by side. The
panel used `examples/minimal/live-shell.kdl` from Lom `b8e22f185`.
Both processes authenticated through the test Factotum and negotiated
revision 19. The PID of each direct child matched the admitted peer and
the sole process in its own leaf. The test served both wires while the
second client connected and for another 250 ms. Both exited zero on
logout and their leaves and intake drained. Earlier, a trial that stopped
serving the first connection during startup lost the panel on shutdown.
The pair did not receive a display or a services grant.

In three separate boots, the supplied display exercised the launcher.
Two openings in the first process and one in its replacement produced
nine equal pairs of image digests. The first 16 hex digits changed from
`fbe430aaba8aab47` to `0027a3574ccc1ccb` on input. Each retained image
survived retirement. Neither logout nor forced retirement left an orphan.
This covers admission and CPU rendering on a simulated display. The
launcher ran alone for these draws. No KMS or physical scanout was tested.

A negotiation alone missed a blank menu. The first rendering probe saw
four colors and no text. Tracing the disposable guest showed that the
font loader's `access` calls returned `EPERM`. Allowing that check in the
private root for a producer with explicit fonts restored the glyphs and
cleared the font diagnostics. The scanner could create and remove a
directory on a private, nonexecutable tmpfs limited to 1 MiB and 128
inodes. It could not create files. The panel used a local stream pair
for cancellation. The kernel check rejected datagram pairs and verified
that the deferred launch retained its file handles after the caller
dropped its copies.

A control boot passed 13 Session checks, three Runtime launch refusals,
the kernel adapter check and three list checks. The loader accepted the
intact menu and rejected wrong executable and font hashes and a writable
list. A separate boot ran the application root check and all 12 private
application tree tests with `dash` and `xprop` against synthetic endpoints.
Neither a live application launch nor an installed desktop was involved.

| Initramfs | SHA-256 |
| --- | --- |
| Pair | `778fb31398506c0092d088f74ddc93cc2b92be2b76c7c722d2d7e897d1abaa05` |
| Menu | `b643aa669a3ba4b6b62b0876857132f7f717b5d499c99c086922161c4bd6dfbb` |
| Controls | `e7d8bfe9ae5723a43b48308568fc368322fa1e864bbd118e8441355d759f0ec1` |
| Application trials | `c75428ed6cbeb0a5c8be28de479d34250d3c7c41c6cc0094db8c7a480416b57a` |

The preceding combined branch `f31a6fd2d` passed the full Linux check
on Bean. It produced 1,020 passing test summaries including two focused
runs. One child printed the known `service_peer.rs` reader revocation
panic while its parent passed. Two GPU proofs remained unavailable.
That check used Bubblewrap for the outer build environment and covered
neither the subsequent package changes nor the ignored guest runs.

### A live panel reader beside menu input

2026-12-31. The [paired menu check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-packaged-linux-shell)
at `a58fb3ce3` used the preceding package and the live shell example
with a seconds clock. The owner bound both slots before the first
launch. The first trial tried adding a slot to a running owner. Session
refused that late selection. The production rule is unchanged.

Three boots authenticated both roles and gave only the panel a second
connection as a system reader. The reader count was one while the panel
was active and zero after logout. On a supplied 1920-wide output, each
run accepted two different 1920 by 24 panel images. A second series of
three boots used a 1280 by 720 output for both roles. The panel drew
before opening the menu and again after the fixture typed `x`. Each run
accepted three panel images and reproduced both menu hashes above.
The edited menu image stayed intact after menu logout. Closing the menu
left the reader alive. Both groups and the intake drained at the end.
The archive hashes were
`79555c285c1a4d5e2f77ef87baf6e09379e4410d22c55f44321f2844d5c58034`
for the first series and
`ea46a7f19771a7fe580595433013957b8490049d28f5026a05da4085b0ca4369`
for the second. This exercised reader admission and demand. No host
provider supplied a sample and no frame reached physical scanout.

A separate signal check exposed a race. The package can exit on
revocation before the signal arrives. The original generic SDK peer
also sometimes exited before SIGKILL. Session could revoke the connection
while the client still dispatched the last negotiation reply. The test
peer now installs its TERM handler only after reaching ready state. The
owner checks that handler on the unreaped PID while serving the wire.
Six fresh boots then reported exit zero on logout and SIGKILL on the
fault path. No production deadline or signal changed.

## Native Linux metadata broker

2026-12-30. The [broker comparison](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-linux-metadata-broker)
passed on the x13 with Sophia `0fcec2036` on `3fddbd2cf`. The Mini
cross-built the Linux binaries with Rust 1.96.1. The x13 ran them in
a temporary directory as an ordinary user with the installed private
WM and profile from release `niltempus-1d8cf31a1169207de2b7`. The
helper required the glibc loader, libc and libgcc_s. Session itself
also linked the seat, input and graphics libraries.

The first broker timed out before admission. Its filter allowed only
the blocking socket used by Volume. The 9P client opens a nonblocking
Unix stream and uses `SO_ERROR` to check a pending connection. Giving
the broker that exact socket type and option fixed startup. Volume
kept its blocking socket rule.

Session selected the native broker with `--wm-launch=native` and
`/usr/bin/false` as its Bubblewrap path. The native WM changed focus,
retired and recovered the committed frame on a fresh launch. The
same broker then handled disclosure, rejected a different client,
revoked an obsolete action and retired the surface. The native WM
and Bubblewrap control produced the same frames in a separate run.

The native broker's kernel peer PID matched the direct child.
Owner drop, termination and closure of the driver all left no child
to wait for. The Bubblewrap test that closes the driver deliberately
printed `UnexpectedEof` on the child side. The owner detected the
exit and reaped it. The independent shutdown test stopped the wrapper
and verified that both broker and namespace client ended first.

The Linux tests also refused a replaced socket, an unrelated peer,
a missing role, an extra channel, extra paths, arguments and caller
environment. The WM and provider probes and all fifteen Session
provider checks passed. On macOS the ten custody and filesystem tests
passed. The listener and its kernel credential tests are Linux-only.

The scene was synthetic. No login or physical display changed. This
run did not qualify a Nix-built broker, WM profile reload or a desktop
without Bubblewrap installed.

## Native Linux output authority

2026-12-30. Sophia `720fd3aa8` passed the [output comparison](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-linux-output-authority)
on x13. The Mini cross-built the Linux test executables with Rust
1.96.1. In a temporary directory x13 built the generic C peer and
the two static libraries from the same checkout's pinned C SDK. The
peer needed libc alone. This run built the peer directly and did
not run the full native preparation command.

Both launches admitted the client through Session and Factotum.
Under Bubblewrap the peer and supervisor child had distinct PIDs.
Under the direct launcher they matched. Session pointed the unused
Bubblewrap path at `/usr/bin/false`. Both tests validated and rejected
requests without changing the supplied topology. Applying a layout
and restoring it advanced the epoch twice. Termination after the first
apply caused rollback to the original snapshot and retired the peer.
The owner had no pending transaction or cancellation at exit.

The two refusal tests covered a missing relay, a second stream, an
issuer, extra environment and path grants, and replacement of the
listener with a socket of the same owner and mode. The broker, WM
and four service providers also passed their launch comparisons after
the change to library selection. A broker control deliberately closed
its connection and logged `UnexpectedEof`. Its owner reaped it.

The fixture names are short because Linux limits the length of a
Unix socket pathname. An earlier run failed to bind the final case
in a long temporary path. No display device, installed session or
desktop configuration changed. Physical restoration and a login
without Bubblewrap remain unproved.

## Native Linux lock renderer

2026-12-30. The x13 ran the [lock comparison](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-linux-lock-renderer)
twice in separate temporary directories. Both runs passed three Runtime
and three Session tests each. The Mini cross-built the executables with
Rust 1.96.1 and Zig's C compiler against the pinned C SDK. The C peer
needed only libc. The runs used the launcher in `1b3e73c85`. After the
runs the fixtures were made to set mode 0644 explicitly, the same mode
the test host supplied with umask 022. That test setup change was
compile-checked only.

The same peer connected under Bubblewrap and as Session's direct child.
The direct child's PID matched the admitted peer. Under Bubblewrap the
PIDs differed. Both peers authenticated through Factotum, offered a
sealed 4 by 4 BGRA image and waited for source release before requesting
a frame. The supplied owner issued a permit and acknowledged the
candidate. It retained all 64 bytes across revocation and replacement.
The first process exited after Factotum loss while owner polling was
paused. Its successor authenticated with a new registration and
submitted the same bytes on connection epoch 2.

The direct peer read the selected file and could not open it for writing.
Attempts to read `/etc/passwd` and `/proc/self/status` failed, as did
opening an IPv4 socket. The refusal checks covered a second channel, extra paths
or environment, a changed configuration file, GPU selection and a
different private listener at the same path. They checked the listener
both before the first request and between selection and spawn.

The first fixture tried to submit while the SDK was finishing the
preceding request. It now services the outstanding request and retries
only when the SDK returns `SOPHIA_9P_BUSY`. The new test observes exit on
a pidfd. It leaves the older report-file test
`isb_image_offer_crosses_through_the_normal_provider_owner` unchanged.
Its intermittent timeout under load remains open.

This was a headless test with a supplied lock object. No display, PAM
conversation or installed login was exercised. Packaged Kleis, GPU
grants, physical lock coverage and unlocking still need separate checks.

## Packaged Linux roles

2026-12-31. The Mini ran the [role checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-packaged-linux-roles)
in diskless x86-64 QEMU guests on stock Void kernel `6.18.71_1`. The
initramfs contained no Bubblewrap, and the guest had no network card
or host shares. The tests ran as UID 1000. The image used a private
profile, the action `focus-column-next` and an executable that exits 1
for the `/usr/bin/false` controls.

At `35959bf65` the ABI probe passed all three checks. The four roles
retained their own sockets or streams and could read the listed libc.
They could read neither a sibling in that library directory nor a file
in the guest's `/etc`. The WM refused a bad loader hash, an extra font
and an extra library before taking ownership of any child. In another
boot 13 shell request checks and three shell package checks passed.
The two ignored drawing tests were outside that run.

The Session test executable included `native-session`, `native-pixel-popout`,
`experimental-linux-shell` and `experimental-linux-services`. The Mini
cross-built it with Rust 1.96.1 and optimized `sha2` in the test profile.
The broker and the two pinned SDK test clients used separate lists
for the store loader and libc. Only the broker also needed libgcc.
The private Hagia from release `niltempus-1d8cf31a1169207de2b7` matched
SHA-256 `a5d90d96b2e288df29151b65e7d2aaec26bcfa2bf17b3914aa08c7dfdb84ebb0`
on x13 and the Mini. It used the existing fixed `/lib64` profile. The
store-loader WM check used the small ABI probe.

In four boots the broker admitted and retired metadata, kept its PID
through WM replacement and exited cleanly. The new WM restored the
scrolled frame and focus. The C output client exercised validation,
rejection, restoration and rollback on disconnect. The CPU lock check
passed three times. On the first boot the client died after presenting,
while waiting for revocation.

Two diagnostic runs localized that failure. In five of twelve trials
the final assertion at `lock_authentication_peer.c:306` fired. In another
twelve trials two terminal calls returned `SOPHIA_9P_IO` with `EPIPE`.
A pending journal write could race the peer closing the stream. The
[test correction](../../../crates/sophia-session/tests/support/lock_authentication_peer.c)
at `a677ef379` accepts a broken pipe or connection reset only during the
final wait after source release and only with `POLLHUP` on the role
socket. A socket pair check rejected a live peer, a bad descriptor,
a protocol error and other I/O errors. No SDK, Session or timeout
changed.

All twelve replacement runs then passed. Each required a new launch
and the old image's 64 bytes to remain intact. Three more fresh boots
each passed all four Session tests and drained the guest groups. The
Session executable was identical before and after the test change.
The final initramfs SHA-256 was
`9e93c754ffc7c999777a240eb3931cff0bde09ac7d6cbc0bb3ecdbdfdd537e24`.

A separate optimized Zig cross-build of Hagia `8f648b5` under Nim
2.4.4 crashed in the profile parser. A small program calling
`parseAuthorityCandidate` without Sophia or its launcher also received
SIGSEGV in `parseKdl`. The unoptimized parser read the same input eight
times. The cause remains open. Do not substitute that cross-build for
the checked release.

The full Bean gate covered `4656f5531`, before these changes. The guest
checks used a supplied scene and lock object. They leave the installed
WM reload, Kleis, physical outputs, PAM and the older report-file
timeout under load unproved.

## A CPU worker in the direct Linux lock renderer

2026-12-31. The Mini ran the [worker check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-cpu-lock-worker)
at `9eb8d9b27` in two fresh x86-64 QEMU boots. Both used one image
with Linux `6.18.71_1`, a supplied lock object and no Bubblewrap,
drives, host shares or network card. The test ran as UID 1000.

The niltempus pull profile at `d0cc4b3` pins Kleis `192c6cb43`. Its
CPU path still starts a worker with two eventfds. The normal build
links GBM, EGL and GLES. For this experiment a private copy replaced
the GPU shim with functions that exit 117 on any call and omitted the
graphics libraries. The CPU renderer, worker, configuration reader and
vendored SDK came from the pinned source. Nim 2.4.4 cross-compiled it
with Zig, ORC, `useMalloc`, `-d:release` and `--opt:none`. Its list
pinned the glibc 2.44-25 interpreter, libc and libm.

In both boots the renderer ran with two tasks and submitted a solid
128 by 96 image through the sealed channel. The test compared all
49,152 bytes with the configured opaque color `#13579b`. It checked
the live pidfd, invalidated Factotum and waited without polling the
owner. The renderer exited with status 1 after revocation. The
successor registered under a new PID and connection epoch 2. Both its
pixels and the retained first image matched the expected bytes.

The separate C SDK peer passed its original 4 by 4 pattern and clean
exit checks. Each boot recorded both missing-program controls, then
five successful executions, no failed executions or lost events and
empty cgroups on exit. In another guest all three Runtime checks
passed. The lock worker signaled an eventfd but could neither fork
nor open an IPv4 socket. The lock peer could not create a socket
pair or change the counter flags or initial value. The WM, metadata
broker and output peer could create neither a thread nor that counter.

| Artifact | SHA-256 |
| --- | --- |
| CPU-only renderer | `8ba491df866811862a7c0ab49b6b64d7ce86c1b277adc2381c101352b74a25ac` |
| Interpreter | `e2e9975273f65f7cb730f4fcc8a9a5aae62763b6263de877a8b896311819d7b6` |
| Session image | `d5d4053b2a5ba962c0e01d1852901c97af029179e4235c731936caafcf7a3f2f` |
| Runtime image | `327de826770e1a7dce139ac0f7391be265d076cc56ee78dc72a004f81e02106c` |

The optimized CPU-only build crashed with SIGSEGV. In a guest without
Sophia's launcher, both speed and size builds crashed in `parseKdl`
before connecting. The unoptimized build read the same file and reached
the deliberately absent socket. This resembles the Hagia failure above.
The cause remains open. These tests do not qualify the shipped renderer,
animation, GPU access, display coverage, PAM or an attended unlock.

## Stock CPU lock renderer

2026-12-31. The Mini repeated the [worker check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-cpu-lock-worker)
with the unmodified Kleis executable from the Nix build of `a122e3339`.
The disposable Linux guest supplied a CPU configuration and a list of
the loader and eleven libraries at their store paths. The executable
had SHA-256 `645f5f421fe4ed79e76c3d164f0034be3f823f89e462dd21c759c2677a30e764`.

The renderer failed before connecting at `0c1c13f53`. Changing only
the Session binary in the 93-entry image to include the complete
library alternative in `909596748` let both fresh boots pass. The
renderer used two tasks, exited with status 1 on revocation and
registered under a new PID for the second epoch. All 49,152 retained
bytes matched. The C peer passed too. Each boot recorded five successful
workload executions, no failures or lost events and empty groups at exit.
All four [packaged role checks](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-packaged-linux-roles)
passed in their own guest.

Those boots used regular files. A third boot passed with six relative
links reconstructed from the recorded destinations, including one
between GCC outputs. The archive check matched all thirteen payload
digests. The original link spelling and intermediate hops are unknown.
These runs leave the installed login, PAM, GPU and physical lock untested.

## Linux namespace launch without an external launcher

On 2026-12-31 the Linux x86-64 build at `00748b8f8` ran in QEMU TCG
under kernel `6.18.71_1`. The initial filesystem held four Rust test
programs, their libraries and a static init. It held no Bubblewrap,
Nix store or shell. The workload ran as UID 1000. The guest had no
network adapter or graphics device.

Eight top-level checks passed. Runtime admitted the broker from the
supervisor's PID evidence. A confined X application could use its own
socket and cookie. It could not reach the host's abstract socket or
change the grants. Three authenticated 9P exchanges carried system
and battery readings and a single volume action between providers
and readers. The three Linux peer tests covered the driver, the role
and their child fixture. The role opened a private pseudoterminal,
wrote only to its selected output and private temporary directory,
and could not start after replacement of its selected input.

The initial filesystem SHA-256 was
`415725c9ca145c8b35c5b186d392fa220c1e775efbba0e3f3ff4f0e5e6ecae92`.
The serial log SHA-256 was
`2ad46747346339398db5c52b683ca15e054e1293f9b4a3c34af93f4b93d2f2ea`.
The [host commands](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-linux-namespace-launcher)
also exercise sibling cleanup and the lock comparison.

In a separate operator run, xterm exited 32 at `fe880f020` because it
could not allocate a terminal. A private devpts instance and a link
from `/dev/ptmx` to `pts/ptmx` restored terminal allocation. The enrolled
xterm check passed twice at `7d20bb24b`, including resume. Neither run
qualified an installed desktop, PAM, GPU or physical seat.

## First native login on Crunch

On 2026-12-31 niltempus installed `niltempus-2e57c3b729ff51fb59a3` with
Sophia `6b4d68c4a` and Niltempus `dbe11cacc`. The Sophia executable
and root profile digests in the live session matched the reviewed package.
The profile differed from the preceding release only in the release ID.

The retained guest image for run 140640 contained the 95 inventory files,
the inventory and the manifest, all byte-identical to the package. It
contained no Bubblewrap executable. The guest exercised the bar, popout,
workspace changes, virtual audio controls, lock, unlock, forced bar
restart and logout. The guest used xterm, a logout shortcut and virtual
devices. This run did not exercise the separate namespace smoke helper.

On hardware, the first login used one 1920 by 1080 display. The bar and
launcher negotiated revision 19. The lock rejected the first attempt and
unlocked on the next. Logout returned zero and restored the keyboard and
terminal. It waited five seconds for one terminal before quiescence.
The same wait occurred on older builds. The second login used the same
release. Neither bar reached a leaf limit.

The evidence directories on Crunch are `konche-release-2e57c3b7` and
`konche-release-2e57c3b7-live` under
`~/.local/state/sophia/development-evidence/`. Their SHA256SUMS digests are
`f406d2f087982689018c5f0f4e9616cc1240b84b3742ae487d460b3c9c13cece`
and `50f09d0d2c8892ef70b82c3efda19b3312fc8ec824fdebfa65f1f78cde8bda0c`.
The [installed check](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#t547)
still needs rollback. This single display run cannot establish the
two-output lock, hotplug or per-output bar results.

## Rollback and guest teardown on Crunch

On 2026-12-31 niltempus rolled back from `niltempus-2e57c3b729ff51fb59a3`
to `niltempus-1bd464f84e2aad54240b` and returned. The older release
uses Bubblewrap. The native release does not. Both transitions waited for
the preceding login group to disappear. Both logouts returned zero.
The bar, launcher, sound, lock and unlock worked after each selection.
The operator did not have to recover from a failed login. There is no
capture after the return or direct record of the final resource counters.

The original guest 140640 had a teardown failure. Session reported
`app_groups=0` and exited zero, but the guest still counted six tasks
after two seconds. Its init failed at lines 71 and 93. The original
verdict missed those failures. In a disposable repeat on the same release,
the remaining tasks belonged to the guest script. Stopping its background
loops let init observe `populated 0` and power down cleanly. The guest
also showed an xterm process and its shell in the session group, both gone
after logout. The earlier two-task result has no equivalent rerun.

Two disposable guests on the same release exercised launch failures.
In one, the focus demo lacked execute permission and the Rust colour
client was absent. The first group peaked at two tasks and drained. The
sampler saw no process for the second client. The next C colour client
drew a window in its own user, PID, network, mount, IPC, UTS and cgroup
namespaces with no effective capabilities, no new privileges and a
seccomp filter. Logout returned zero and init observed an empty login
group before power down. Sampling every 300 ms can miss a short process.

These failures tested execution errors. In the other guest an altered
program and a world-writable program both started in isolation. Session
withheld the picture channel from each. Both exited with status 1.

The records are under `~/.local/state/sophia/development-evidence/` on
Crunch. The SHA-256 digests identify each directory's `SHA256SUMS` file.

| Record | Digest |
| --- | --- |
| `t547-rollback-20261231` | `97315d0860c221966abb9438de2caa2126f72dfad3e26660cba2e9e62831c702` |
| `t547-guest-teardown` | `d53f4e6a1dfba981b94483c1a01fac3a439a01aa919f3991ccadb5e64ee4933f` |
| `t547-denied-launch-guest` | `8d7b2e894efd26f120dc270023a72515a9c28a085c9e621dc48015bcbf4b8647` |

## Grant refusal and a subsequent isolated launch

A disposable guest ran Sophia
`eb88b786f4aa66c20f136ab6e28c0d0c9454ddbe` in place of the Sophia
programs in `niltempus-b629c4c2a77c0b78cbf5`. The installed
`sophia-colour-c` had a window recipe without the developer launch
grant. A request through `sophia launch` returned `denied` with a null
process and exit status 1. Session recorded `DeveloperLaunchDenied`.
No window appeared. All 64 native groups had zero tasks and bytes,
including peak counters, before the request and two seconds later.

The normal Super+F10 shortcut then launched the same program. It drew
a window in its own seven namespaces with no effective capabilities,
no new privileges and seccomp filtering. Logout with that window open
returned zero. The login group was empty and Session reported
`app_groups=0`. The application group still showed 110,592 bytes
charged after the successful launch at the logout observation. One
process reported by the sampler was already gone when inspected.
Outside native groups the sampling interval was 100 ms. The cause
and final lifetime of the charge remain open.

A separate guest on the same preview used seatd 0.9.3, the shipped
lock provider and a virtual keyboard. The operator sequence switched
from tty1 to tty2 and back while locked, rejected a wrong password,
switched away and back again and unlocked with the correct password.
The terminal then received keys and logout returned zero. No sampled
frame exposed the desktop under lock. There was no run against the
old failure and no elogind test in this guest.

| Crunch evidence directory | SHA-256 of `SHA256SUMS` |
| --- | --- |
| `t547-policy-refusal-eb88b786f` | `1100e820e4ea33171f7e25d9276e399b5a9e5d08f27570254bb90d8401d592e8` |
| `t297-vt-guest-eb88b786f` | `8f9113d794694dd1cfce9567150fee9aa626502a1b75b45cc06bca3f29daf230` |

[t547](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#t547)
and [t297](../plans/8jcykhdc-secure-session-lock-authority-and-lock-provider-role.md#t297-attended-acceptance)
still require the installed release on hardware. Repeat the affected
checks with that release, including the final resource counts.

## Large native windows and logout charges

The [December 31 package preview](8tjtezjh-how-session-keeps-a-static-wallpaper-through-reload-and-output-replacement.md#linux-verification-and-package-preview)
showed the native C colour client at 1280 × 800 before and after a lock.
At 2560 × 1440 the window did not appear in either observation, about
seven and nine seconds. Both ended before the client's 15-second timeout.

The source explains a possible silent wait. At four bytes per pixel,
1266 × 1396 requires 7,069,344 bytes. The Linux x86-64 pull build of
[the image service](../../../crates/sophia-session/src/namespace_launch/image_service.rs)
grants 4,194,304 bytes per slot. The configuration fails the size check
and the service discards the result. The guest did not trace the refusal
itself. Check both first placement and enlargement of an already working
window when its neighbour closes.

After logout the native group had zero tasks. Its `memory.current` in
bytes remained nonzero in the three diagnostic runs.

| Output and sequence | First observation | After five seconds |
| --- | ---: | ---: |
| 1280 × 800 | 372,736 | 368,640 |
| 2560 × 1440 | 446,464 | 442,368 |
| 1280 × 800 after unlock | 385,024 | 385,024 |

Without a native program, the wallpaper-only repeat showed zero bytes
at logout. These readings do not establish what held the charge or for
how long. Keep the resource part of the installed login check open.

## Void login with a separate input guard

On 2027-01-01 a fresh Void x86-64 guest reached the desktop with UID
1234 and a home under `/home/people`. The account belonged only to its
own group and `sophia-login`. The package was
`niltempus-f955732089fcc65b65d9`, Niltempus `7af06ced6`, Sophia
`a591799dd` and Konche `b1465600a`. It included the desktop's PAM
service. The guest had no XTerm. Earlier disks had exposed the need for
the guard to read keyboards independently and for the installer to
supply the lock service.

The login started the guard with the user's UID, primary group `input`
and no supplementary groups. The wrapper received readiness and arming
over a status socket. The guard stayed outside the desktop groups.
The bar and launcher negotiated revision 19. The launcher opened.
Firefox and the audio services ran in `app`. Session and Hagia stayed
in `owner/session`. These observations establish placement. They do
not establish bar recovery under application memory pressure.

Kitty failed to find a font and Firefox displayed boxes. The first
logout returned to the greeter and removed the login tree. Both shell
components exited successfully, but Session refused a clean receipt
because a cgroup event counter was nonzero. The failing sample was
unavailable. The private `run4/SHA256SUMS` digest is
`b5c23c3e0b76afc2cc57e9ddab4f29a643d2ac561753969949243175cf9ffa67`.

Two focused Linux checks followed the full workspace check at
`1f3880c2f`. Neither substitutes for the installed hardware check.

| Sophia revision | Check | SHA256 of the log |
| --- | --- | --- |
| `df109cf65` | 12 CLI launcher tests and 5 guard status tests passed | `6aa72ecf363d013f62eadcde00eb56db7de61ec5b226befc07e3ab205be4e097` |
| `d4e18bab5` | 10 launch limit tests and strict package Clippy passed | `53cfc2c87c369d3ca5bd8c3e3ca99ba9fe599d23880d41763346af9ffdd7281e` |

The latter change preserves the group, file and event sample in an
error before the login removes the groups. It keeps the same conditions
for a refusal.

### Shell retirement on a clean Void guest

The next disk used Niltempus `9465faabc`, Sophia `d4e18bab5`, Konche
`b1465600a` and DejaVu fonts. Kitty and Firefox displayed text.
The lock rejected an incorrect password and then restored both windows
on unlock. Logout returned to the greeter, but Session exited with status
1. Its receipt identified 194 local `memory.max` hits on the 128 MiB
bar leaf. All other local memory counters were zero. The launcher and
parent had no hits. The digest of the private `run5/SHA256SUMS` is
`5b462e9cefaf1d320a05bddbe5b12893d6325f96e3ba9d6c94981d39f1a1b9ad`.

Sophia `984888dddb538bba076bfc09ad52fa928a9cdd6a` retains the memory
cap and reports those hits separately. The shell process must exit
successfully, its endpoint must close and its single-use leaf must be
empty before this rule applies. Any OOM, swap or task limit failure
still prevents a clean receipt. Live checks, parent checks and the
ordinary application path retain their original rules.

On a clean disk release `niltempus-b4c6bba0146d7dec0922` changed only
the Sophia revision among the three source pins. The terminal showed
`0::/sophia-pull/u1234/app`. Both shell components negotiated revision 19
and exited successfully. Before logout the independent sampler recorded
57 hits and a peak of 134,217,728 bytes on `shell/p1`. Session logged
`status=memory_limit_hits slot=0 connection_epoch=1 memory_max_events=57`.
The launcher had no such record. Session and handoff both returned zero.
The greeter returned with no login groups, user processes, guard or
runtime directory left. All twelve files matched the private
`run6/SHA256SUMS` with digest
`ae33e89340083ba82776b0c74a35039e01b63cc4f60f13be84cc4ad79963c8d3`.

On the separate two-output integration branch, `9e1aab07f` includes this
fix. The focused Linux run passed 12 limit tests, 30 Session library
tests and one diagnostics test. Two guest helpers were ignored. Strict
workspace Clippy passed. The corrected login guest used the single-output
package. Firefox and unlock ran on the previous disk. The installed
hardware check, bar recovery, second login and rollback to a previous
release remain open under [t547](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#t547).

### Overview from an empty workspace on the x13

On 2027-01-01 the first x13 login on `niltempus-b4c6bba0146d7dec0922`
ran Sophia `984888ddd` with Hagia `eb3697707` and the packaged profile.
Only the laptop panel was enabled. Super+O was bound to
`policy:toggle-overview`. Session recorded one surface in the snapshot,
transaction 28 with zero placed surfaces, the committed policy action and
`active_output_empty`. At the same tick the owner loop failed. The error
was `production CPU cycle failed in phase KmsSubmit: MissingSource(DmaBuf { handle: 5 })`.
Native suspension drained, both shell processes exited successfully during
cleanup and the login ended with status 1. The trace shows no Hagia exit
before the failure. The private startup and failure extracts have SHA-256
`94424f3569ce903a84568df62309aea81d90d6f6c54a8ef091d16c0705d5fc98`
and `2a3634613f60a1c86c573275b1ea320c6e8286a269072fa4dcd6ed874c6f0d10`.

A hidden source can be sampled by an overview instance even when the
ordinary presentation order is empty. The CPU cycle selected its renderer
and collected native sources from that empty order. Linux tests reproduced
the missing DMA-BUF and missing CPU source for both ReplaceApplications
and Overlay, the modes Hagia uses for Super+O and held Alt+Tab. All four
failed on the previous code. `58a0df150` passed all four by using the
sampled surfaces and retaining repaint work across a quiet publication.
The application order stays empty. The tests use simulated completions.

`22c94ef2d` follows the background treatment in Niri `e311ceca1`.
A workspace frame scales the same wallpaper, including when the output
crops a row. The switcher draws 80% black over the desktop. The tests
check rendered CPU pixels, native layer placements and opacity on two
simulated heads, withdrawal and the lock cover. On Linux the Engine,
renderer and live backend tests passed 1,942 with 15 ignored. After a
test-only iterator change the two background cases and strict Clippy
passed. The full graphics log has SHA-256
`622848f885be91a8d09f37a9a53c1be752a723e2f37a8940587e3e9480e6866a`.

The private follow-up package `niltempus-2355796bfee8cfe4c64f` pairs
Sophia `22c94ef2d` and Niltempus `7806c26b0` with the same Hagia. On the
x13, the login starting at 11:45 EST ran that package. Through record
36567 it committed six overview actions and thirteen recent-window
actions without a fatal error. Every transaction placed one surface.
The startup and action extracts have SHA-256
`3613e85fe70e495d8a6b0052bd444ec1bbedf7809b457e026c9b3c57336ceeb3`
and `f75000d2156bd8e3dba0af62a3f697310bab85957356590dc4221a2cecadf179`.

The operator saw one regular bar and space for it in the previews.
The dark surround between workspace frames agrees with Niri's default.
Hagia `eb3697707` filtered out inactive empty workspaces. With one window
and three configured workspaces its overview returned just one row.
Hagia `e02b88e6b` offers one trailing empty workspace per output when
capacity permits. On Linux the overview and adapter suites passed 22 and
14 tests. The full Hagia check passed with no skips. Its log has SHA-256
`bff32e69d9f295c34ed158125f198c15caa5a30857366d77112f7c84c2b974a1`.
The private package `niltempus-1e115aa4e0b5202087bd` takes this Hagia
through Niltempus `c87e0d246`. Comparison with the running package
found Hagia was the only changed executable. The 31 checks passed before
activation. The checklist has SHA-256
`e446e9e6f4ae6bb5f2993a7fa2d9be7b8bac1c6d256dfd078e28c013ea090391`.
At 12:08 EST the x13 started the new package. The running Hagia and
Sophia matched their release files. The operator gave one affirmative
reply covering the spare row, cancellation with Escape, wallpaper at
the top of a preview and dimming under Alt+Tab. The browser launcher
was running in the same process group as 23 Brave processes.

In that login two Super+O actions and six Alt+Tab actions committed.
Across the three recorded logins all ten Super+O and 25 Alt+Tab
transactions placed one window. No owner fatal or WM restart appeared.
Both finished sessions recorded emergency exit 130. The private receipt
`x13-receipt-1e115aa4.txt` has SHA-256
`2dd5a4c5e99c18fbdfba6c7dc45b60fbec07b2b93a1ae02017c1567a52f05b6e`.
Opening overview from an empty workspace with another workspace
occupied and a normal logout still need physical confirmation under
[t081](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t081).

### A clean Void login and a matched rollback on 2027-01-01

The locked offline Linux `cargo xtask check` passed at `3a16e19cb` on
Bean. Its log has SHA-256
`368f365d89088330eae91973f58ef54fc1fc54f886daf4a6cab56a7fe9f7a623`.
The final Sophia source `3e5a9e649` added the output ordering fix
`cfb18551d` and the login contract. On Crunch all 11
`input_shape_epoch` tests, including the reversed output proposal,
passed on that revision. Strict backend Clippy passed with all features.
Neither run establishes hardware scanout.

Niltempus candidate `888707401` built `niltempus-8f8563a5b13458386d53`
from published dependencies including Sophia `3e5a9e649`, Konche
`b1465600a` and Hagia `e02b88e6b`. All 96 checksums and the separately
hashed release manifest matched on the guest runner.

A new Void guest installed fonts and the package. UID 1234 had the
login group and no input group. The desktop, terminal, Firefox and
launcher worked. A wrong password left the cover in place and the
correct password unlocked the desktop. An extra argument caused an
error in the harness's greeter restart command. The greeter restarted
and installation returned zero.

A second guest installed `niltempus-1e115aa4e0b5202087bd`, upgraded
to the new candidate and rolled back to the earlier package. The
running paths confirmed each selection. All four logouts across both
guests returned zero without emergency recovery and left no user
process, runtime directory or login group. The clean installation
recorded 98 bar memory limit events without a kill.

The private evidence manifests on the Mini under
`x13-guest-20270101` verified with these SHA-256 digests.

- `run7/SHA256SUMS`
  `3350a1ac6d3bbd612b24fc06a32b726202c7b737fea6b98139107e7fec1c3782`
- `run8/SHA256SUMS`
  `eb8ea83ac85bf0716b76bf4181d2e40daaf3538a88e26d6aa70083648bd4b48f`

These were isolated virtual machines. Normal logout, upgrade and
rollback under the physical login still need their own evidence.
