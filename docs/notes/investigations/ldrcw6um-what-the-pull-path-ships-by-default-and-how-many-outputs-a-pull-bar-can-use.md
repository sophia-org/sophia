---
id: ldrcw6um
date: 2026-12-30
kind: investigation
status: closed
tags: [investigation, shell, protocol, sdk]
---
# What the pull path ships by default and how many outputs a pull bar can use

## Question

Before [t534](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t534)
starts, what do the two SDKs and Session build and install by default for the
component pull path, and which independent clients already use it? Before any
trial on two monitors, how many outputs can a bar on that path present on?

## Current resumption

The [independent clients](#independent-bar-clients-on-2026-12-31) and
[packaged Session](#nix-package-comparison-on-2026-12-31) passed on one
virtual output. The [second output](#who-needs-the-second-output) remains
outside those comparisons. A [later check](#one-bar-on-a-desktop-with-several-outputs)
covers a single bar on a selected output while other outputs are present.
The [January trial](#two-source-bar-trial-on-2027-01-01) adds a two-source
host and separates the 9P and Session checks from the guest results.

## Evidence

Sophia `4ee5691ad`, with the SDK copies it vendors (import `72b8b3c98`). The
SDK checkouts on the reading machine were older, so newer commits on the SDK
remotes were not read. The client is Lom at `11d0125`, whose base `b8e22f1` is
the commit pinned for release `niltempus-9151749b60886c305c21`.

## Defaults at the first reading on 2026-12-30

**C SDK.** The default target builds `libsophia-9p.a` and
`libsophia-desktop.a`. `install` copies them, their pkg-config files and the
headers in `src/`, except `sophia_shared_memory.h`
(`vendor/c-desktop-sdk/source/GNUmakefile:187-191`). The pull code in
`src/st1/` is added only when `LAUNCHER_PULL=1`, and that build refuses
`install` (`GNUmakefile:18-24`). The bar and popout interface is in
`src/st1/panel.h`, which is not installed. Special targets build and check it:
`pull-peer`, `check-pull`, `check-launcher-pull` and `check-panel-pair`.

**Rust SDK.** The pull path is behind the feature `experimental-panel-pull` in
`sophia-shell-client` (`vendor/rust-desktop-sdk/source/crates/sophia-shell-client/Cargo.toml:29`).
No default feature enables it, and it compiles on Linux x86-64 only. A crate
that depends on the SDK with default features does not get it.

**Session.** `native-pixel-pull` and `native-pixel-popout` are in no default
Cargo feature set (`crates/sophia-cli/Cargo.toml:43`,
`crates/sophia-session/Cargo.toml:131`). The Nix default package does enable
`native-pixel-pull` (`flake.nix:129`). The popout is only in the package
`sophia-pull-popout` (`flake.nix:154`). So "default" has two answers: off for
a plain Cargo build, on without the popout for the packaged desktop.

**Clients.** The C `pull-peer` (`src/tests/st1_peer.c`) and the Rust
`private-panel-st1` example present a bar alone, against a Session test binary
in a guest (`tools/probes/t461/linux/pull/shell.sh`). A bar with a popout
exists only against a socket pair (`src/tests/panel_pair_test.c`) and against
golden records (`tests/support/panel_pair.rs`). No independent C or Rust
client built from the installed SDK libraries presents a bar and a popout
against a live Session. Lom does: the
[host checks](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)
record its calendar popout at the crunch login and in guest boots of the
assembled desktop. The `sophia-agent`
launcher takes a WM, a layout and an application, and has no option that
starts a shell component (`tools/disposable_agent.py`, checked against its
`--help`). Its build is pinned at `ede5d5085`, from before the pull path was
qualified. Whether its trial installation could carry a component in its own
profile was not checked.

The present pull tooling under `tools/probes/t461/linux/pull/` and two Session
test supports name particular clients. The
[independence rule](../../style-guide.md) treats those as debt. A proof for
t534 needs generic SDK clients and must not extend them.

## One output

A bar on the pull path presents on exactly one output.

- The profile record "describes one allocation and output"
  (`docs/sophia-shell-pull-v1.md:48`). Its second entry is the popout, which
  must be on the same output.
- The runtime joins exactly one panel for a pull binding
  (`crates/sophia-runtime/src/shell_transport/files/panel/listener.rs:245-267`).
- The client refuses to start at revision 19 unless Session publishes one
  output (Lom `src/service.rs:382-387`).
- The login that qualified t461 on crunch used one output
  ([host checks](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)).

The structures around it are already per output: Session publishes facts and
keeps work-area claims for each output, and Engine builds bindings for each.
Memory is not the limit. Two 24-pixel bars need about 420 KiB of the 4 MiB
source. The limits are the one-target record and the join.

The installed profile enables two outputs, DP-2 and HDMI-A-2. With a second
monitor attached, the bar is expected to refuse to start. What the desktop
shows then was not determined.

The earlier pixel path presented a panel on every output. The
[shell files contract](../../sophia-shell-files.md) still lists "Panel
allocation per output with its reservation" among what the bar must do
(`docs/sophia-shell-files.md:1333`). No note records the loss on the pull
path.

## A second output with a pull bar, as read

Read on 2026-12-30 at Sophia `4ee5691ad` and Lom `11d0125`. No monitor was
attached and nothing was run, so every statement here is what the code is
expected to do.

**At startup with two outputs.** Session publishes facts for both outputs.
The client refuses and exits (Lom `src/service.rs:382-387`). Session records
`sophia_shell_component schema=1 status=start_failed` with the slot and a
cause, and goes on (`crates/sophia-session/src/live_session/component_service.rs:266-290`).
Failures and the next retry time are kept for each component slot
(`live_session/metadata_shell/component_session.rs:105-119`), and the retries
are spaced out with a `start_backoff` record. So the bar is expected to be
absent and retried at widening intervals for as long as two outputs are
active. The launcher's slot is not charged.

**While a pull bar is running.** A change of topology is a rebuild. The owner
loop pauses shell presentation first
(`live_session/owner_loop/topology_phase.rs:222-234`), which stops every
component and not the bar alone
(`component_session.rs`, `set_presentation_available` and `stop_all`). After
the new topology settles, the components start again. The launcher is
expected to return. The bar then meets the startup case above. If a changed
set of facts ever reaches a running client without a rebuild, the client ends
with "content output facts changed; restart required" (Lom
`src/service/observations.rs:112-115`) and is started again by the same
policy.

**Containment.** The loss is expected to stay with the bar's slot once the
rebuild has settled. Two limits on that statement:

- The rebuild interrupts every component, so the launcher is stopped and
  started once at the moment the monitor appears.
- The pause runs under the owner loop's error return
  (`live_session/owner_loop.rs:904-905`). A stop or a revocation that fails
  there ends the loop. Whether either can fail in this case was not read.

Not read: what the work area does while the bar is absent, whether the retry
interval has a ceiling, whether the bar returns by itself when the second
monitor leaves, and what Session shows the user. None of this is evidence for
or against any exit. It says only what to expect before a trial.

## Who needs the second output

The gap is specific: t101 and t081 ask for a native panel on every output,
and a bar on the pull path cannot present one. No trial of that acceptance on
two monitors should run until it is settled, and evidence from the earlier
pixel path, or from any other transport, does not count for it. Lock checks
and access diagnostics on two outputs have requirements of their own, given
last in this list, and are not held back by this gap.

- **t101 and t081.** Their exits ask for two outputs on the installed release
  and for native panel presentation on every output
  ([plan](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)).
  The installed release cannot do that for the bar. The role that coordinates their release and proof
  must either wait for a pull path with a panel on each output, or have
  niltempus change the exit. Lom's t006 and t008 are the peer tasks.
- **t492.** The old ring may go only when no supported client or installed
  desktop still needs it
  ([plan](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t492)).
  A desktop with two monitors still needs it for the bar. The same coordinating role must name the per-output panel as a
  condition, or record that it is dropped.
- **t537, stage 2.** "More than one target for a component, and a source sized
  to its targets" is the nearest existing scope. A panel on each output is not
  in its accepted stage 1 and has not been added to stage 2. Adding it is a
  decision for niltempus, with a record of its own, since two bars also raise
  the question of which one owns a popout.
- **t297 and t387.** Their two-output and hotplug cases concern the lock cover
  and the grant. They do not need a bar on the second output, but the bar must
  not fail the session when a second monitor appears. That behavior is the
  undetermined item above and should be read from the code before a run.

## Not determined on 2026-12-30

- Anything newer than the vendored SDK import.
- Whether the C pair code builds inside the default archive.
- Whether an independent client built from the installed SDK libraries has
  shown a popout in a live run. Lom's popout is recorded, as above.
- What a user sees when the pull bar refuses two outputs, beyond the expected
  behavior read above.

## Independent bar clients on 2026-12-31

The [C client](../../../vendor/c-desktop-sdk/source/examples/panel/main.c)
used the installed headers and static libraries from C SDK `0178334bb`.
The [Rust client](../../../vendor/rust-desktop-sdk/source/examples/sophia-panel-rs/src/main.rs)
built outside the SDK workspace. Its ten Sophia packages resolved from a
local Git dependency on Rust SDK `0db8f731a`. The five Rust source files
matched the pinned example. Both clients used the default SDK interfaces.

Session came from Sophia `d7aec6cc7` with `native-pixel-popout`, cross-built
on the Mini for Linux x86-64. The guests used existing builds of the window
manager, Factotum and the intake helper. Both runs used revision 19, a
single virtual 1280 by 800 output at scale 1 and virtual input. The
[developer guide](../../building-on-sophia.md#a-bar-with-an-optional-popout)
gives the two masks and the matching Session build.

### Observations

Under `~/dev/tmp-t534/g/out` on Crunch, `c-085514` and `rs-091106` each
contain the input digests, console, steps and eleven screen captures.
The Session binary digest starts with `eb7cc6899294`. The C and Rust
client digests start with `e91929870678` and `e0e17a1b5627` respectively.

- Each client presented a 1280 by 24 bar and a 240 by 160 popout. A click
  inside the popout closed it. A press outside dismissed the next opening.
- Lock hid both surfaces. On unlock the bar returned alone. Capture 8
  still showed its open indicator. Capture 8b showed it closed after
  another presentation, before the next click. Both clients reopened.
- Critical memory pressure cancelled four picture offers in the measured
  3.2 seconds. When pressure eased, each client showed both surfaces again
  without further input. Capture 10 shows the open indicator and popout.
- Each client stayed on connection epoch 1, exited successfully at logout
  and left no child for the guest subreaper.

At the preceding Rust revision `2bec039d5`, `rs-090009` used a workspace
build. The separate build in `rs-090455` timed out in the driver. Session
recorded candidate 1 as presented. Other output split the client's
`presented bar` message across console lines 115 to 117. The same binary
(`0b5cb5d06f00`) passed in `rs-090530`. The final revision borrows the
retirement record on the paired path and avoids an unused clone on other
builds. The separate client was rebuilt and run again at that revision.

With Rust 1.96.1 the shell client library passed offline `cargo check` with
default features and with defaults disabled on ARM64 macOS, ARM64 Linux,
x86-64 Linux and x86-64 FreeBSD. Only x86-64 Linux ran the panel guests.

### Import and public build on 2026-12-31

Sophia `2e1aee010` imported the two trees above. The full Linux check on
`fd5439cc6` exited 0 on Bean. Its 1,019 Rust test summaries reported
12,202 passes, 390 ignored and no failures. The log digest was
`b0714ea40863ae568f92e54537b8c948854be2983032a7219e9ea8bd6599c437`.
The existing portal deprecation and ring manifest warning remained.
The service reader-loss test passed despite a child panic at
`service_peer.rs:112`. Bean had no graphics device.

After publication, the Mini rebuilt the separate Rust client for Linux
x86-64 from the [public repository](https://github.com/sophia-org/sophia-desktop-sdk-rs/commit/0db8f731a67a31720add9b101a2de3da60771a50).
The manifest and lock changed only the Git address. Cargo resolved all
ten Sophia crates to the same commit and produced an ELF with SHA-256
`59e9304319dd7bea89c3521b9cc46f714086e6d3728a7b5e31c3bd9d360db43e`.
That build checked public resolution and linking. The guest evidence
above belongs to the earlier build from a local Git address.

### Limits

The guests did not run the Nix package or a physical desktop. Neither
showed cancellation of the first bar offer or a commit refused exactly
at stream expiry. The one-output limit still applies.

## Nix package comparison on 2026-12-31

At `1ab08e86e`, on Sophia `a5cf22564`, Nix resolved the default and
`sophia-pull-popout` to one derivation. The named `sophia-pull` used a
different derivation. Both builds ran on Crunch with one job and four
cores. Nothing was installed. The SHA-256 digests identify the packaged
`bin/sophia` in each guest.

| Output | SHA-256 |
| --- | --- |
| Default | `65739ae85340ed8b252a37b7e382b3728fb52e6e4fe6044889ea5b056b797b5e` |
| `sophia-pull` | `1032c931c7c86f269a77f570f24916ed8a9a8bcfdf696fd067d5f0af07e4669e` |

Four disposable guests used one virtual 1280 by 800 output. The records
under `~/dev/tmp-t534/nix/out` on Crunch contain the package path, input
digests, steps, console and screenshots for each run.

- `default-c-095126` and `default-rs-095154` used the same C and external
  Rust binaries as the earlier comparison. Each presented the bar and
  popout, closed it by click and by dismissal, locked and unlocked.
  Capture 8b showed the corrected marker without input. Four picture
  cancellations under memory pressure preceded recovery of both surfaces.
  Each client and desktop exited successfully and drained.
- `default-baronly-095224` offered `0x10040781` on each of three launches.
  Each failed negotiation with `MissingCapability` and released its endpoint.
  No bar was granted or presented. The desktop remained up without an
  on-screen warning, then exited with code zero and drained.
- `pull-baronly-095236` used the same bar-only binary, SHA-256
  `8f756492ff0760bea1d64f26703392b54b2c1f3dff9b587b35d85c504bf2bf76`.
  The named package granted and showed the bar. The client exited
  successfully and the desktop returned zero.

The refusal run's original `steps` ends in `FAILED`. The driver treated
the refused client's exit as a failure while waiting for desktop logout.
The saved console records that logout. The offline check in
`review/check_refusal.py` (SHA-256
`b8f1e0255de0029560cf24cf47755fe52132b3c803e3252c3bd92a78b24f7a10`)
verified the identities, refusals, releases, absent picture and shutdown.
It rejected 15 altered records and the real positive control. A separate
read of all 24 screenshots matched the recorded pixel counts and bounds.
No guest was repeated to replace the original verdict.

These runs did not exercise a physical screen, a second output or the
remaining [t538 cases](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t538).

## One bar on a desktop with several outputs

On 2026-12-31, `c61711c27` gave a revision 19 or 20 pull bar a single
logical output for the launch. It also corrected a separate launcher
failure. The launcher had to join as many panels as Session published
outputs, although it had only the panel for its opening. A supervised
launcher in a Linux guest completed three openings with an unrelated
output listed first. Removing the join fix lost the connection. The
test supplied the display state.

With that tree the focused Linux runs passed 479 Runtime tests, 304
Session tests with the pull features and 445 with all features, 680
backend tests and 25 Engine head composition tests. The Session sets
overlap. A separate `shell.sh` guest ran the C and Rust producers from
`eb74b371e` and `141d86edf`. Each gave four frame receipts and a producer
death. The `run.sh` guest that also starts an application stopped before
the window helper signed in, on both `2103dd887` and `c61711c27`. That
application check remains unproved.

At `c936dc66c` the profile can [prefer a connector](../../configuration.md#independent-shell-components).
Two tests first failed when the parser accepted the setting but Session
ignored it. The wrong output won and an ambiguous connector was accepted.
All ten [placement tests](../../../crates/sophia-session/tests/support/component_reconnect/one_output.rs)
then passed on Linux with the pointer feature enabled and disabled.
The cases include both row orders, stacked and offset outputs, a mirror
group, missing and ambiguous connectors, a change in primary and loss of
the pinned output. Selection uses committed heads. A staged layout
cannot redirect a running bar.

The focused checks on the Mini are in
`~/.local/state/sophia/t535-session.yDl66RYf/t543-named/` with manifest SHA-256
`ea8c7f49ec21b9de6a160be24c9ee4f5649707739be8aa20022b92ed17775b72`.
None of these checks exercised two physical monitors, two simultaneous
bars or a surviving bar during a hotplug.

### Workspace runs

The first offline check at `c61711c27` stopped after 7,509 passes and
three failures. The setup script had created `.artifacts` with mode
0775. The same test binary refused three reviewed program paths at
0775 and passed all six checks at 0755. The original log has SHA-256
`49aba3205f4357d300b57c1f55450b4913f921f3c5370b70a02ed5af6de4de9d`.
The next run set umask 022 before creating any directories.

The complete offline `cargo xtask check` passed on Bean at
`c936dc66c99b8026449a4fa80d3d2820df71b172`, tree
`fbd64cdd6ac7565b96ea57e606a595d603ee042c`. Its 1,032 test groups
reported 12,405 passes, zero failures and 421 ignored. The log at
`~/sophia-t543-c58CwAE3/gate-c936/gate.log` and the copy on the Mini
at `~/.local/state/sophia/t535-session.yDl66RYf/gate-c936/gate.log`
have SHA-256
`8e75986e43fb70f2b1b522b6fe2b1ed02137ba8f3b8eb35a7dc01ce6b2f01eb9`.

The supervised guests above ran on the parent. No supervised guest
exercised the connector preference here. Bean had no graphics device
for the buffer age, GLX or EGL pixel checks and there was no direct
scanout archive. The existing portal client and ring transport warnings
remain.

### A supervised bar on a named output

The guest on Crunch at `b8e4ed811dd61ce208c326bad9366b36c724df85`
ran a real Session process owner, intake helper, cgroup leaf and Rust
revision 20 pull client. The client was `sophia-panel-rs` built with
`experimental-target-pointer` at SDK revision `141d86edf`. Its SHA-256
was `65841ebd773dbd28e506c3fbd79c1803df28aae73627c339b78495ef477e6e7f`.
The test supplied the displays, their names, the primary, the configured
preference, the Factotum fixture and the flip.

| Preferred connector | What the client and Session reported |
| --- | --- |
| `HDMI-A-2` | Output 2, 800 pixels wide, successful exit |
| `pci-b/DP-2`, with two connectors named `DP-2` | Output 2, 800 pixels wide, successful exit |
| `unplugged` | Primary output 1, 640 pixels wide, successful exit |
| `DP-2` on both GPUs | Service failed with cause `layout`, no reservation, client exited with failure |

Each placed bar drew a nonuniform image of the correct width. Its
reservation stayed on its output when the primary moved. All four
groups drained. Disabling connector lookup on the Mini sent the first
case to output 1 and failed the test. The earlier Bemenu control ran
at `c54293740`. Neither control establishes physical scanout.

The original checker could not tell a successful connection close
from a successful client exit. The revised guest reports Session's
process outcomes. The checker at `9cc4536c9` accepted both the Crunch
and Mini traces and refused all 23 altered copies of each. The Mini
log omits the revision and executable digest, so the Crunch log is
the reproducible reference. The Mini holds the logs in
`~/.local/state/sophia/w3p7-named-bar-evidence/`, with SHA-256
`d6b2faa2894d3404b1cc922fc12326d199e875b8537c192fbdc2d20066ffcdf9`
for `SHA256SUMS`.

This checks one bar beside another output. The [multi-output exit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543)
still requires independent bars, input, different scales and hotplug
with both SDKs.

## Two-source bar trial on 2027-01-01

The private Linux x86-64 build enables `experimental-output-host` and
selects a CPU bar with `outputs "each"`. The profile decides before
launch. A named connector and this selection cannot coexist. The
ordinary build retains the single-output path.

The trial funds two 4 MiB sources, each with four destinations, before
exec. The [physical account](../../sophia-shell-r22.md#sources-and-bytes)
uses 41,984,000 bytes, or 54,579,200 bytes with the launcher. The
connection grants at most 2 MiB per picture. Two copies need 4 MiB of
staging. Six live places need 12 MiB resident and 12 MiB retiring. A
picture must fit both axes and the byte limit. An 8192 by 64 bar fits
exactly. Adding one row exceeds the grant.

### What ran

* The revision 20 control on Crunch used the two SDK sliders in turn at
  `be95219bc` (tree `0e1747601`). All four guests passed with 640 by 360
  and 800 by 600 outputs side by side and stacked, with output bindings
  compiled in and out. One bar occupied the selected output. The check
  compared the software composition after the flip, both work areas,
  a press and its end. The sliders emitted no activation. This covers
  the legacy case m29 only.
* On Bean, `729b28273` passed 88 Runtime, 164 Session and 9 backend checks.
  Ten were ignored. The focused lint and layout checks passed.
* The 9P socket case at `f2284da07` supplied a negotiated revision 22
  export, acquired two bars, opened both streams and removed one output.
  It read discovery on the same fid throughout. Only the departing bar
  lost its allocation and stream. The separate Session case held a loan
  as an output left, settled the loan, then restored the output. The
  surviving allocation stayed usable and the returning output received
  a fresh binding. Both tests passed. The test-only clone flagged by
  Clippy was removed at `1b66df646`.
* On Bean, `d97d624d3` passed 263 focused checks including the socket
  and held copy cases. Ten were ignored. Workspace Clippy stopped on
  the size of the application startup enum. The full check did not run
  on this tree.

The first four guest series stopped on client selection, missing keyboard
data, unreadable keyboard data and counting the launch wrapper as a
second client, respectively. They remain failed. The fifth series checks
that the wrapper is the parent of the one client. Its evidence manifest
on Crunch at `~/.local/state/sophia/t543-in/legacy-series-5-passed/SHA256SUMS`
has SHA-256
`76f49511d462dfc24838d6b47d0fa9a875ba9024a3876f456089aaf3fad712af`.
The Mini holds the three Bean logs under
`~/.local/state/sophia/t547-p5.qSHhLr49/t543/`. The SHA-256 of
`host3/log` is
`908d4e33be19fd7ac417256c7cad7a4e17ff1021d312446ba29756dad2dff07a`
and that of `socket/log` is
`b306aa1df1d4675cee58ef2e91b3d19e96536702955f2ef0909a3bfc6048727e`.
The SHA-256 of `gate-d97/log` is
`57c7db0f2dbba1c275a05ff57c91e622be7dc7aa7ffe55e6384eb2f48f0665c4`.

### First revision 22 guest

On Crunch, Session at `c5ae6d049` negotiated the base mask with the C
client at `8c2a29808`. The client reported both bars ready and consumed
the first click on output 1. Session refused the repaint and the series
stopped before launching the Rust client. The manifest under
`~/.local/state/sophia/t543-in/fixed-base-1-failed` has SHA-256
`8bdd9ff22bf71c646f2bfdd60284ba1acd5df8a7a9101c31d69a6bb03ac5d241`.

The refusal had no reason in the console. Reading the code showed that
negotiation enabled the single-output check as well as the per-binding
check. Presenting output 2 overwrote the first check's predecessor.
The replacement on output 1 correctly retired its own picture, which then
failed that check. At `3403c0ffc` only the single-output profiles keep a
connection-wide pair. The per-binding stream checks the top edge itself.

### Independent repaints in five guests

At `3403c0ffc` the same C client and the Rust client at `972abfc33`
each ran once per guest. Both negotiated the base and pointer profiles
on 640 by 360 and 800 by 600 outputs, side by side and stacked. The fifth
guest used two 640 by 360 outputs side by side and the base profile.
All five met the [test matrix](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix)
conditions for their arrangement, m01, m02 or m03, and for dismissal,
m21. The equal pair used the two funded sources of this host. The m01
golden example uses three.

* Both SDKs read an empty discovery record before asking for a bar.
  Each bar reserved its own top 24 pixels. Clicks reached the intended
  output. A press on output 2 dismissed the popout of output 1 without
  activating the second bar.
* In all ten launches, output 2 showed two new pictures during the hold
  on output 1. Output 1 showed none during the hold and one afterwards.
  Its loan settled once. Both groups were empty at shutdown.
* The guest supplied flips and clicks. It compared the software
  composition after the flip with the accepted pictures. The pointer
  runs negotiated the extension but did not measure hover or drag.

The binaries had SHA-256
`b908cb2ab2899fe1c844659451aef67343921717ece8ca0b0d1f3e7180396579`
for C and
`369ebbb52caf212e4327d3966046c73acbcbb724149cb47077ff380461e93460`
for Rust. On Crunch, the manifest at
`~/.local/state/sophia/t543-in/fixed-series-2-passed/SHA256SUMS`
verified with SHA-256
`8650fdbf88e119a27ea3567093cdf1b40000014af9e3e613af6c678f2081a81c`.

### Selection

On the Mini, Session tests at `40693bff0` exercised the refusal before
launch for insufficient sources or bytes (m26). A test peer on 9P offered
a legacy mask for a bar on each output (m27), the new mask for a legacy
entry (m28) and the wrong legacy mask for the build (m30). All four
passed on the trial host. The two applicable tests passed on the older
build. The helpers ended, their unexposed reservations drained and a new
grant could start. These cases did not execute SDK clients or check
custody after exec. They do not count as guest runs.
The manifest in `~/.local/state/sophia/t547-p5.qSHhLr49/t543/selection`
has SHA-256
`6ac510c4b5ae7cba1df34254a785e876f5ec74472add1a61766eb50030cb0a1e`.

With a launcher present, the focused Linux test at `75e9e7f2f` exposed
both bar sources through the launch channel. The three sets charged
54,579,200 bytes. A replacement with the old sets still held was refused
without changing either account. Once destinations drained, two lost
sources left 46,116,864 bytes free and a new pair succeeded. Four lost
sources left 37,720,064 bytes and the next pair failed before launch.
The test passed in the Mini VM. It verifies accounting under lost custody,
without proving an exposed writer exited or a supervised client restarted.
The selection directory's `account.SHA256SUMS` has SHA-256
`5a10a0b3961081cfa610004ec6722958bbfcf311acd6a73eed5194f996a232f7`.

### Mixed scales and a gap

On Crunch, both guests at `9c30720c3` passed on the first attempt with
C `be0387fb1` and Rust `58afcd2ad`. The base mask ran horizontally and
the pointer mask vertically. Session normalized negative profile positions
through `OutputPolicyLayout::prepare`. Output 1 started at (0, 0). Output 2
started at (680, 40) or (40, 400), leaving a gap of 40 logical pixels.
The 640 by 360 and 800 by 600 outputs had bars of 640 by 24 and 800 by
48 pixels. Each software composition matched the client's picture.
Both targets on output 2 received their own click. The 400 by 240 pixel
popout dismissed on the next outside press without activating output 1.

These runs exercise m04 through m06 and the scaling rule in m07. The
clients asked for 24 logical pixels. Both receipts record the difference
from m07's example of 26 and 52 device pixels. Neither run measured
hover or drag. The SHA-256 of
`~/.local/state/sophia/t543-in/layout-series-1-passed/SHA256SUMS` is
`3491d2d5f1027c69f8f9469f60b139457d64f19c626b2b31e58e6898dde64470`.

### Cancelled repaint in the example panels

C `ca16a0ebb` and Rust `1ac68150a` replayed a scripted cancellation
on a bound bar. Both earlier programs exited on the first cancellation.
Both new programs retained the displayed picture and offered the same
repaint with fresh numbers after the loan returned. A second cancellation
required a click on that bar before another try. A bar whose first picture
is cancelled twice cannot receive that click. It waits for a new binding.
The scripted peers do not establish a live m20 result.

### Removing and returning the second output

The first guest at `c2e980138` stopped before any measurement. The
fixture read bindings between the welcome and the first publication.
At `86610f359` it waited for publication. The base horizontal and pointer
vertical guests then passed with each SDK. Each client mapped two 4 MiB
sources before the second output appeared. One process and one launch
served all ten steps. Output 1 kept allocation (1, 1), binding 1 and
source 1. Output 2 used binding 2, then 3 and 4 on its two returns, then
5 after rescaling. At scale 2 it showed an 800 by 48 pixel bar above a
400 by 276 logical work area.

On the first removal, Session ended output 2's open popout without a
dismissal event. Output 1 could open the next popout. On the second
removal, one copy on source 2 was held. Output 1 presented a new picture.
Binding 3 stayed Retiring until that copy settled exactly once.

The fixture supplied the topology changes, flips and clicks. These runs
cover m11 and m25. They exercise m12 with an open popout without forcing
a commit in flight, m13 after copy confirmation, m14 without injecting
an old binding, and m17 with a scale change only. Neither guest tested
hover, drag or physical scanout.

On Crunch under `~/.local/state/sophia/t543-in`, the SHA-256 digests
of the retained manifests are

* `change-series-1-failed/SHA256SUMS`
  `e096deaf0453d8733a466631f4ce75a3b922721e3c91de92390d9ba4d9b4ab68`
* `change-series-2-passed/SHA256SUMS`
  `5cbea015ae656efe4b7f8f2eaa5a91e232de257e9585fe07083332f5b1f2056d`

### Covering and moving the bars

The same change clients ran against signed builds on Crunch, once
each at base horizontal and pointer vertical with 640 by 360 and
800 by 600 outputs. The fixture supplied the changes, clicks and
flips. Neither run exercised physical displays or pointer drags.

* At `62ce7eb55`, Session proved coverage of both heads at lock
  epoch 1 (m19). Both software images were fully covered. Neither
  click activated a target under cover. Replaying the old targets
  during covering, once covered and after unlock produced no activation.
  Both bars returned with their pictures and allocations, then each
  repainted on its own click. The fixture supplied an accepted verdict.
  This case used idle bars and did not exercise the authenticator,
  the provider, the physical input gate or a frame interrupted by lock.
* At `2060e61c7`, work areas and clicks followed output 2 as it moved
  away and back (m15). Its former location no longer activated it.
  Reversing the input order preserved both bindings, allocations,
  facts generation and bindings revision. Session sorts its publication
  by output id. The clients never received a reversed file (m16).

The move exposed an input routing failure. The runtime set indexes
frames by output id order. Rebuilding input projections in proposal
order assigned a window to the wrong display when those orders differed.
With only the change to `native.rs` from `af586dd9f` backed out, the
reversed proposal test missed the window. The other 19 backend tests
passed. With the fix all 20 passed, along with nine Session matrix tests.
The guest received a supplied layout. No physical proposal was observed.

On Crunch under `~/.local/state/sophia/t543-in` the manifest hashes are

* `lock-series-1-passed/SHA256SUMS`
  `23fc917a6665b2ec627889f0d15bec05c18de8874f3955aaf0180825f0f5aeb5`
* `move-series-1-passed/SHA256SUMS`
  `271fecce19af228f6ef2881d509041da9506795b400749d782823e6dd1df8fce`

In a separate scripted check, C `7ad3a0e94` and Rust `f577412d2`
retained a bar picture and credit after frame outcome 3/11. The next
click on that bar committed the owed picture before the new one.
These trials share the first-picture limitation of the cancelled loan
above. They leave cancellation of a popout removal frame unresolved.

The [two-output exit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543)
remains open. The remaining guest matrix and physical monitor checks
are separate.

### Private integration with the shared login profile

The first merge failed to compile the layout fixture. Its two named
outputs now explicitly disable automatic addition of unnamed connectors.
The merged host at `9e1aab07f5d2a36ec6a934a830f3422098f475ed` includes
that correction and the shell retirement change. It lives on a separate
branch from the shared desktop package. No installed profile changed.

Both shell configuration suites passed on the Mini, 13 tests in the
ordinary build and 14 with `experimental-output-bindings`. On Bean the
Linux run passed 12 launch limit tests, 30 Session library tests and
one diagnostic test. Two launcher-only helpers were ignored. The
library selection included `one_output::matrix::`. The filename
`bar_matrix` alone selects zero tests. Strict workspace Clippy passed
with all targets and features. The SHA256 digest of the Linux log is
`391af559c5a366c9dbc3a65ebebeec28f4f42a977b4d65a9c9d8a541559e9fa9`.

The later example panels at C
`32c46a47efabada9458ce1eb92f4c54f3d4fa100` and Rust
`885e401e4dad0678625a16c749632705ae07b81b` implement a cancelled
popout removal. The affected bar waits 1,000 ms after outcome 3/11
before retrying. A new click on that bar can bring one attempt forward.
In the scripted checks the other bar continued to repaint. A cancelled
bar-only frame still waits for input. These revisions use the public
SDK interfaces. The earlier guest receipts above apply only to the
listed builds.

The Quickshell adapter at `653cbb852bf4ac15ba75691e33274a13ef45d950`
and Konche widget at `3ef8bf3bd4590fd0e7a033c80d24690f39193560`
are separate private changes. Quickshell's scripted peer checked the
first cancelled hide and a later successful cleanup. The widget check
used a mixed workspace list with two screens and stubbed UI dependencies.
Neither observation proves the packaged shell on multiple displays.

### Cancelling one repaint while the other output progresses

The m20 guests used host `8ef8be8e17f54d9b7a1357ca42cb7f05214e1a83`
and the C and Rust example panels at `32c46a47e` and `885e401e4`.
After the grants check, base horizontal and pointer vertical each ran
once with 640×360 and 800×600 outputs. Both clients negotiated revision
22 with masks `0x430040783` and `0x470040783` respectively.

In all four runs the fixture cancelled one waiting offer on source 2.
One click produced a single retry. While its copy was held, one click on
bar 1 produced a new picture. Releasing the copy showed the owed picture
on bar 2. Each bar advanced exactly one tone. The two settlements on
source 2 account for the cancellation and the retry. The bindings,
sources and allocations stayed fixed, with one process per client.
Both desktops stopped and their groups emptied.

The manifest at
`~/.local/state/sophia/t543-in/pressure-series-1-passed/SHA256SUMS`
on Crunch has SHA-256
`2bd0e4eb4c5dbc52e703e5396ae8fe3e3cd9b52f78d28f83e26a5a7e400e8ebe`.
This checks the response to a supplied cancellation of a plain repaint.
It leaves real memory pressure, a second cancellation and popout pictures
unmeasured.

### Private integration check on Bean

On 2027-01-01 the locked, offline `cargo xtask check` passed on signed
commit `fcad381363b1fcdb26b0cb0d5d1805c2c31fb6e4`, tree
`b0586a2c2ec9437cb7c986cc45307e68a6052812`. The C SDK check verified
`c4417b03524fb050ff1782f38c4f7251ae79e592` and the shell C wire check
reported `status=pass native=false`. This closes the earlier strict C99
and archive link failures. The log ends with exit code 0 and has SHA-256
`efa3db59434cc3bf179978c75019bfd3dcc59d11b0d6a542c77f27ca56317fcb`.

Bean had no display device for the pixel checks. The two guest runs
above used their own host and panel revisions. Physical acceptance and
the x13 desktop release remain separate.

### Reordered binding rows in the two clients

On 2027-01-01 the Linux checks on Bean passed on Sophia
`cfb43fd11230228d67ec39ef242942a36f01f2c5` with C
`8d2097f3f023ee849dee1b464a824d1ccb147a90` and Rust
`34db354cde03a2531cbad5f2d3562b195a453b56`. The new m16 test in each
SDK runs with both masks. A scripted peer reverses the binding rows
while output 2 has a loan and restores their order later. Neither
publication causes a new request, stream, picture offer or frame.
Output 1 repaints while the loan is outstanding. Output 2 shows its
own picture once the loan ends. Both bars still take their own clicks
and the popout on output 2 opens and closes. The bindings, allocations
and streams stay with their outputs.

The peer changes only `output-bindings`. The `Outputs` and SP2D rows
keep their order. The live host sorts by output ID, so the move guests
and these scripted tests establish different parts of m16. Neither
demonstrates a live Session publishing a reversed `Outputs` file.

The locked offline Rust SDK check logged 1,468 passes and one ignored
test. The shell C wire check and the staged `OUTPUT_BAR=1 check-output-bar`
also passed. The log at `gate-cfb43fd11/gate.log` under the Mini's
`t547-p5.qSHhLr49` directory has SHA-256
`de6825f0dd685dae8a1a0960c7058290759a6fba21fb66dce473682559a8c3ec`.

### Four outputs, replug and a mirror beside an independent output

On 2027-01-01 the first capacity guest stopped on the C client at
`2421e33ce`. The software target used the fourth output's index to
look up a renderer slot in a pool of three. It panicked before measuring
either row. Removing the unused history left the presentation state
per output intact. The host regression now completes all four flips.
The separate move test now services the owner turn before checking for
silence at the old position.

On `7f0fd1ba7ab49c864c77e7df537b02dae919add5`, the 12 Session matrix
tests, 21 agent-kit tests, controls, strict Session Clippy, format and
grant checks passed before six guests ran on Crunch. Capacity, change
and mirror each ran once with base horizontal and once with pointer
vertical, using 640×360 and 800×600 as the two input sizes. Each guest
ran both C `8d2097f3` and Rust `34db354c`, with one launch and one
process per client.

- For m08 and m10, output 2 had width 801 at scale 2. Session refused
  it with reason 1 while a source was still free. Output 3 took source
  2 and output 4 got reason 2. Outputs 1 and 3 each took one click
  and repainted once. Outputs 2 and 4 had no action, allocation,
  picture or reservation. The reasons come from Session's published
  rows. Three of four outputs were eligible for two sources. The m10
  golden case calls for four eligible outputs and three sources.
- For m11, m12, m13, m14, m17 and m25, old targets gave zero actions
  while absent, returned, retiring, replaced or rescaled. A click on
  the current target gave one action. The open popout had no forced
  commit in flight, the held copy was already confirmed and the size
  change was a change of scale. This guest exercised stale targets.
  The socket check below covers a stale commit separately.
- For m09, output 1 had two heads and output 2 had one. After the
  click on output 1, the primary showed the new picture while its
  mirror still showed the old one. The next flip brought them into
  agreement. Output 2 kept its picture until its own click. The two
  allocations stayed fixed. The host test also checks that the
  primary flip suffices for logical presentation.

These are supplied software targets. The guests did not drive a physical
monitor or form a mirror from a desktop profile. The SHA-256 digests of
the manifests under `~/.local/state/sophia/t543-in` on Crunch are

* `capacity-change-series-1-failed/SHA256SUMS`
  `b54b87cce437132b21345b76754e3119f34d1f6aa52b83090e390b338ef9e24d`
* `three-series-1-passed/SHA256SUMS`
  `6885b0ca4a8227c17be13115b1d8cc0b48f8a8bfe88903e96d023a9c8a1f98d2`

### Stale commits and rollback on either side of publication

On `f75622d49f7b7a469174d45dc3517f87f39e3e62`, two Runtime tests and
two Session tests passed on Crunch, as did strict Clippy for both
test targets. The first stale-commit test had moved its synthetic
clock backwards. Correcting the test clock required no production
change.

The m14 socket test reintroduced the same output with binding 3 on the
same connection. A frame commit for retired binding 2 received
`ContentReason::Stale`. Discovery still reported bindings 1 and 3 and
the new stream closed normally.

For m18, Session tried both removal and rescaling. Before publication,
a full journal blocked the change. Rollback restored input on the
original picture without changing the binding, allocation or held loan.
After publication the Retiring row stayed in force until the held copy
ended. The other bar kept working. Settlement produced one higher
generation on the same source. The Runtime test observed removal over
9P, with one allocation end, one stream close and one new binding
publication. Repeating settlement produced no duplicates.

These were local tests with supplied picture and flip state. They did
not run either example client or a guest. The log hashes in
`~/.local/state/sophia/t543-in/rollback-checks-1` on Crunch are

* `runtime-tests.log`
  `604eebe5f7a437cc8b9b03eb6e31003b2f7613c4faeceb75e7ed1bfc1d8a1eee`
* `session-tests.log`
  `17721687c40fdaac78e3fda2a85723896254b0b8b240afb495494a2db95700ac`

### A one-row bar and a change to another output

The Session test at `89666a59c` supplied the owner's topology rebuild
order and software flips. When the selected output disappeared, the
shown bar ended without receiving an empty output list. The next launch
selected the remaining output. The test ran in both directions. The
separate m33 draft lost the connection even when only the other
output changed. Omitting the pause kept the picture but left its input
without current authority. The Mini's private
`w3p6-t543-m32-evidence/SHA256SUMS` has SHA-256
`860bfe0f3dcbeddfe7a9cbc50e4a7e8a30286bae20b062a0547de3f97d83575b`.

On the private `integration/v0.1-foundation` branch, `d0f1042e2`
keeps a placed bar across the pause and registers its picture for input
restoration when the selected output is unchanged. On Crunch, with
`native-session,experimental-output-host,native-pixel-pull`, 29
one-output tests passed and four guest tests were ignored. The pause
and publication filters passed four and two tests respectively.
The pointer filter passed 91 with two ignored. Strict Session Clippy
passed in both builds. Logs are in `t543-in/keep-checks-1`.

Without the experimental output host, 13 one-output tests passed but
the m33 test was compiled out. The ordinary rebuild still stops the
bar. Keep m33 open until the same test passes with the feature off
and the guest checks both legacy clients on their matching builds.

### Matching the one-row behaviour without output bindings

The follow-up `fbcc77fe88a39e0d32249e7e71bab15dd7ef84b0` moved the
topology pause and picture registration out of the output-bindings
feature. A placed bar can retain a press when only another output
changes. A lock during that pause cancels an unanswered click even
in a build without pointer records. The owner loop still stops an
unplaced bar, other roles and a bar that loses the seat.

On 2027-01-01 Crunch tested the following configurations of
`sophia-session` with `native-session,native-pixel-pull`. Counts are
passes in each library filter. The filters overlap. Pointer counts
omit the nested child process summary.

| Extra feature | one_output | output_pause | output_publication | lock | pointer |
| --- | ---: | ---: | ---: | ---: | ---: |
| None | 17 | 4 | 1 | 107 | 66 |
| `experimental-target-pointer` | 20 | 4 | 1 | 109 | 90 |
| `experimental-output-host` | 29 | 4 | 2 | 110 | 91 |

All five change tests ran in every build. The neighbour changed size,
scale and presence. The selected bar kept the same allocation, work
area and picture, with a click after each change. Loss of its own
output still ended the bar and the next launch selected again.
Separate tests covered a change to the selected output, loss of the
seat and locking with an unanswered action. Each lock filter ignored
nine tests and each pointer filter ignored two. The last two one-output
filters ignored four guest helpers each.

Strict library and test Clippy passed for all three feature sets.
The pointer-only `sophia` CLI binary built on Linux. The workspace
format check passed on the Mini. The tests supplied the order of
owner turns. The live C and Rust guest cases still need both legacy
builds before m32 and m33 can close.

The logs are in `~/.local/state/sophia/t543-in/keep-checks-2` on Crunch.
The SHA-256 of the output of
`sha256sum {a,b,c}-{list,one_output,output_pause,output_publication,lock,pointer,clippy}.log cli-build.log`
in Bash was
`88a79d860da8aed8c6b1d6d2355b3604453dad7f6211d9767d9bc0e6aa6cfe0a`.

### Losing a selected output with the revision 20 clients

On 2027-01-01 the four disposable guests on Crunch covered m32 and m33
of the [output matrix](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix).
Each ran the C slider from `be95219bc` and the Rust panel from
`0e1747601`. Both negotiated revision 20 with mask `0x70040783`.
The host ran `6a06f1c3a05a303329955aa35efaf97a5294f91a`, tree
`dfbaa916eae3a9bb7825365e8df8715237d771d9`.

| Host build | Horizontal | Vertical |
| --- | --- | --- |
| Pointer and output bindings (`legacy`) | C and Rust passed | C and Rust passed |
| Pointer only (`legacy-off`) | C and Rust passed | C and Rust passed |

In all eight runs one process held the bar on output 1 (640 × 360).
Output 2 appeared at 800 × 600, shrank to 400 × 300, went away and
returned. The first client saw one row once. Its allocation, picture
and 24 pixel reservation stayed the same. Its slider answered one click
before the changes and one after each change. The neighbour retained its
whole work area.

When output 1 went away, Session recorded `output_removed` and revoked
the grant. No bar picture or reservation remained. Session reaped the
client and launched it again. The second connection saw only output 2
and showed a new picture. Its slider answered a click there. The guests
stopped with empty process groups.

The first horizontal run on `e9a98617f` failed in the checker. It
expected only a press and its end. Both sliders also report a value at
press and a final value at release. Both were 128 at the centre of the
slider. The corrected checker requires both in order and locates the
output loss and exit between launches. It rejected 5,596 altered
transcripts. The client and Session code stayed the same.

Session supervised real processes. The fixture supplied the topology,
primary selection, clicks and software flips. The runs did not exercise
a physical unplug or a button held across the change.

The receipts are under `~/.local/state/sophia/t543-in` on Crunch.
Both sets of checksums verified. The SHA-256 hashes of `SHA256SUMS` are

- `loss-series-1` (failed checker)
  `31ced7e44cf371ca3b5296528ef375af24794cf7862943a89efdc649ca1839b2`
- `loss-series-2` (four complete pairs of receipts)
  `d1cd07b48e9ede09d479a7d538b43295fca90ee954a7fcf72f7265a7f6b240cc`

Keep t543 open on `integration/v0.1-foundation`. The matching legacy
builds now cover m32 and m33. The named opening and keyboard cases
still need t540 and t536 before they can run against both clients.
