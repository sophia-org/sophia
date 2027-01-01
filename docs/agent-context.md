# Project notes and agent recall

Keep zk useful to people. Decisions, normative contracts, acceptance criteria
and evidence belong in the source documents. Keep a readable `Current resumption`
in the owning investigation, even when Mem0 is available. `todo.md` remains the
task ledger; mandatory working rules belong in `AGENTS.md`.

Write for human readers using *Dreyer's English*: clear, concise, idiomatic prose
and concrete wording. Omit needless jargon and agent-oriented boilerplate.
Preserve exact contracts, candidate identities and evidence limits.

Start with the agent instructions and README, then select the assigned task or
use `zk queue`. Read the task's scope and exit before acting. Read architectural
contracts relevant to the change; the command below does not select them for you
or override required instructions.

## Disposable development

Start desktop development with Sophia's own 9P agent. On a Linux development
host, choose a trusted external WM executable (absolute path `wm`) and its
layout name (`layout`). On crunch, review `~/.local/bin/sophia-agent` with
`cat` and `--help` for the installed paths, layout and grant options. The
[private setup](sophia-operator-security.md#disposable-desktop-check) describes
the prerequisites. Keep host control and personal grants off.

**Start read-only.** Run this from the checkout you want to test.

```sh
git rev-parse --short HEAD
git status --short
export SOPHIA_OPERATOR_WM="$wm" SOPHIA_OPERATOR_LAYOUT="$layout"
cargo-slot sophia cargo xtask agent-kit
```

This builds a private kit from the working tree, grants only `inspect` and
checks one reply. It requires a ready 9P scene with outputs and surfaces,
a disposable desktop, confirmed shutdown and exit 0. It prints counts and
removes the temporary kit. A successful inspection verifies startup and
shutdown. Use a focused check for the behavior you changed. If you cannot
run the agent or the interface lacks an operation, record the gap and use
the closest test or guest.

**Choose the check for the change.**

| What changed | How to check it |
| --- | --- |
| Sophia itself | Run a focused test from this checkout. To check a regression, [compare the same probe on two builds](#comparing-an-installation-with-the-checkout). Keep the shared launcher intact. |
| WM behavior | Use [one WM session](sophia-operator-security.md#reusing-the-disposable-desktop). List the approved commands, inspect, invoke once if permitted, wait for a change and stop. Compare focus and the independent X11 focus history. |
| An X11 app | Build outside the desktop. Use [one trusted app](sophia-operator-security.md#inspecting-an-x11-application-before-acting) with synthetic data. Inspect its geometry, choose a local point, act and check the resulting pixels. Capture covers the whole disposable output. |
| 9P scripts | Run `cargo-slot sophia cargo test --offline -p sophia-runtime --test scripting_clients` with private test services. The [Python and Go clients](../examples/scripting/README.md) use host sockets for event watches. The agent returns snapshots over JSON and keeps its granted streams private. |

Use `--session` for steps that need the same desktop. This checkout probe
checks one reviewed command against the WM catalog and reads focus without
granting invocation. Choose a name supported by your WM.

```sh
cargo-slot sophia cargo xtask agent-kit -- sh -ec '
  printf "%s\n" "{\"op\":\"commands\"}" "{\"op\":\"inspect\"}" "{\"op\":\"stop\"}" |
    "$SOPHIA_OPERATOR_KIT/disposable_agent.py" \
      --wm "$SOPHIA_OPERATOR_WM" --layout "$SOPHIA_OPERATOR_LAYOUT" \
      --session --allow commands --allow inspect --command focus-column-prev
'
```

Require both replies and a final `stopped=true` with exit 0. In a WM session
you can send `{"op":"wait"}` after `inspect` to wait up to 500 ms for change.
Use the new snapshot on `changed` or `gap`. A `timeout` leaves the same
cursor in place. An interrupted action may already have taken effect.
Never replay it automatically.
Record the build, grants, observation and exit status. Keep images and raw
input out of evidence. After an edit, rebuild the changed component and
repeat the same steps with the same layout and test data on a fresh desktop.
Synthetic input and software frames cannot establish physical behavior.
Record any remaining human observation for release acceptance.

### Comparing an installation with the checkout

On crunch, the pinned launcher uses [build `ede5d5085`](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#disposable-development-update-on-crunch-2026-12-23)
with Hagia and the `scroller` layout. Verify the recorded hashes. Set `kit`
to the directory containing the launcher's `disposable_agent.py`. Use the
same WM and layout as above.

```sh
cargo-slot sophia cargo xtask agent-kit --compare "$kit"
```

The same check runs once per build on fresh desktops, installed first.
Omit `--compare "$kit"` for the checkout alone. To use your own probe,
append `-- PROGRAM [ARG ...]` as in the WM example above. The probe
runs on the host, with no stdin. It must be trusted. It selects the
launcher from `SOPHIA_OPERATOR_KIT` and can label its observations with
`SOPHIA_OPERATOR_BUILD` (`installed` or `checkout`). Keep grants, input
and test data identical. The command reports each result and fails if
either probe fails. Each probe has 180 seconds. The temporary kit is
removed afterwards. To keep a [private kit](sophia-operator-security.md#disposable-desktop-check)
for several experiments, use `agent-kit --build NEW_DIR`.

### Testing bar placement and native windows

Use the default inspection for window-manager state. The WM grant cannot
read shell bindings, drive a native client's image grant or report guest
cleanup. For those checks, use the [disposable role guests](../tools/probes/t461/README.md#agent-kit-guests)
on Linux x86-64 with KVM. Select trusted client binaries by absolute path.

```sh
cargo-slot sophia cargo xtask agent-kit --bar "$slider_rs" 640x360 800x600 horizontal
cargo-slot sophia cargo xtask agent-kit --bar "$slider_rs" 640x360 800x600 vertical
cargo-slot sophia cargo xtask agent-kit --bar-matrix fixed base "$bars_c" "$bars_rs" 640x360 800x600 horizontal
cargo-slot sophia cargo xtask agent-kit --native-windows "$colour_c" "$colour_rs"
```

Each command builds a Session test from the checkout, boots a separate
guest and returns one JSON object on stdout after teardown. Require exit 0,
`stopped=true` and `groups_empty=true`. Keep the checkout revision, client
hashes and result together. Diagnostics go to stderr. The guest modes are
independent of `--compare` and never attach to a running desktop.

`--bar` uses separate revision 20 launches. To check simultaneous bars,
use the [bar matrix](../tools/probes/t461/README.md#one-bar-connection-on-two-outputs)
with the matching C and Rust clients. Each runs in turn. The revision 22
guest holds one copy while the other output repaints, then presses the
other bar while a popout is open. Read `cases` and `not_run` for the
coverage of that command. The native window check supplies sizes and
observes client frames and end events. All three use disposable guests.
Physical display checks remain separate.

## Check what exists before building a test tool

Agents have planned a new harness more than once when one was already in
the tree. Look here before writing a driver, probe or runner. Each row
points at the text that owns the instructions; this table repeats none of
them.

| To test | Use | Read |
|---|---|---|
| Independent bars on two outputs, input and copy progress | `cargo xtask agent-kit --bar-matrix` | [One bar connection on two outputs](../tools/probes/t461/README.md#one-bar-connection-on-two-outputs) |
| A desktop experiment without a live login | `sophia-agent` | [Disposable development](#disposable-development) |
| Headless provider login, retirement and replacement on Darwin | `headless_provider` example with `procage-headless` | [Test the headless provider](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-headless-provider) |
| Protected macOS login to an empty 9P root | `crates/sophia-launch-authentication/tests/support/procage_wm.rs` | [Test the supervisor](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-supervisor) |
| Procage launch channel and WM resource requirements | `tools/probes/procage` | [Run the trial](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#run-the-trial) |
| Native PureDarwin file grants and two private streams | `tools/darwin/run sandbox-check` | [Run the trial](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#run-the-trial) |
| PureDarwin process information rules | `tools/darwin/run pidinfo-check PD_TREE [KERNEL]` | [Test process information](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-process-information-in-puredarwin) |
| PureDarwin sysctl read rules and ioctl command compilation | `tools/darwin/run sysctl-check PD_TREE [KERNEL]` | [Test sysctl reads](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-sysctl-reads-in-puredarwin) |
| PureDarwin global Mach service prefixes and task port denials | `tools/darwin/run mach-check PD_TREE [KERNEL]` or `tools/darwin/run ports-check PD_TREE [KERNEL]` | [Test Mach rules](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-mach-rules-in-puredarwin) |
| PureDarwin set-ID execution on the root and `nosuid` filesystems | `tools/darwin/run modes-check PD_TREE [KERNEL]` | [Test execution rules](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-execution-rules-in-puredarwin) |
| PureDarwin process information, signals and the strict Procage profile | `tools/darwin/run info-check PD_TREE [KERNEL]` or `tools/darwin/run signal-check PD_TREE [KERNEL]` | [Test the channel profile](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-channel-profile-in-puredarwin) |
| PureDarwin program grants and retirement | `tools/darwin/run program-check PD_TREE [KERNEL]` | [Test a program grant](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-a-program-grant-in-puredarwin) |
| Protected launcher negotiation and restart on Darwin | `private_shell_session` example with revision 7 and 10 test clients | [Test the private shell](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-private-shell) |
| PureDarwin Rust launch and private streams | `tools/darwin/run rust-check PD_TREE PROCAGE_TREE [KERNEL]` | [Test the Rust launcher](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-rust-launcher-in-puredarwin) |
| A protected WM, two synthetic windows and a restart in PureDarwin | `tools/darwin/run wm-check PD_TREE PROCAGE_TREE KERNEL WM PROFILE [--full BUNDLE]` | [Protected WM check](puredarwin-vm.md#protected-wm-check) |
| Private WM policy and checkpoint on the same authenticated stream | `cargo-slot sophia-procage bash tools/darwin/build-private-session PD_TREE PROCAGE_TREE OUT_DIR checkpoint` with a paired driver | [Private WM checkpoint recovery](puredarwin-vm.md#private-wm-checkpoint-recovery) |
| Check lifetime of a Linux application with a detached helper | Run the eight ignored `application_tree` checks in `sophia-linux-peer` | [Linux application lifetime](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-linux-application-lifetime) |
| Compare a direct Linux WM with the namespace launcher on the same private 9P root | `cargo test -p sophia-session --lib --all-features direct_linux_matches_namespace -- --ignored --nocapture` with the paired profile and action | [Linux WM comparison](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-direct-linux-wm) |
| Exercise direct Linux broker admission, WM recovery and reaping | Place `sophia-metadata-broker` beside the Session test executable and run `live_broker_files` | [Broker comparison](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-linux-metadata-broker) |
| Compare a direct Linux output authority with the namespace launcher | Use the generic C peer and both `native_proof_peer_uses_` Session tests with supplied topology | [Output comparison](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-linux-output-authority) |
| Compare a direct Linux lock renderer with the namespace launcher | `cargo-slot sophia tools/probes/t256/check-lock.sh` before the outer workspace sandbox | [Lock comparison](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-the-linux-lock-renderer) |
| Check the direct Linux pull launcher, its cgroup and shutdown | Use the kernel adapter controls and the generic SDK guest | [Check the direct Linux shell launch](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#check-the-direct-linux-shell-launch) |
| Compare native Linux service providers with the namespace launcher | Run the four matched providers with a private runtime directory | [Provider comparison](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#compare-linux-service-providers) |
| Check provider lock withdrawal and volume actions | Use a system battery and the private simulated sound server in `sophia-services` | [Four providers and volume actions](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-all-four-providers-and-volume-actions) |
| Try a private Linux WM in a disposable normal Session | Build `sophia-cli/experimental-linux-wm` and select `--wm-launch=native` or `--wm-launch=private-namespace` | [Session launch and rollback](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#try-the-private-wm-in-a-normal-linux-session) |
| The portable scene and virtual USB input on an Apple silicon Mac | `tools/darwin/run desktop-check` | [PureDarwin VM window](puredarwin-vm.md) |
| X11 protocol behavior on the wire, with no session or GPU | `tools/probes/x11_conformance/check.py` and `cargo xtask check x11-profile` | [X11 conformance profiles and XTS5](validation.md#x11-conformance-profiles-and-xts5), `tools/probes/x11_conformance/README.md` |
| One small X11 application from connect to close, with its pixels read back and no display | `tools/probes/x11_first_window.c`, driven by `cargo test -p sophia-x-authority --test first_window` | the header of each |
| A native window from Create to Retire with software readback and either SDK | `one_window_through_the_sdk` | [Test header](../crates/sophia-9p-authority/tests/support/window_colour.rs) |
| A native window that stalls or repairs a partial image in Session | `images::tests::transfer::` on Linux | [Window transfer controls](notes/investigations/btvms1il-when-a-native-window-stops-sending-pixels.md) |
| What an X client makes of the served keyboard, read with libX11 | `tools/probes/x11_keymap.c`, driven by `cargo test -p sophia-x-authority --test keymap_reader` | the header of each |
| The X Test Suite (XTS5) against the X authority | `tools/probes/x11_conformance/xts.py` with a built `~/src/xts` | the same section |
| Revision 20 target input, record bytes and event order | `python3 -IB tools/check_shell_r20_pointer.py` or add `trace FILE` for JSON lines | [Pointer checks](notes/investigations/ulo6gcgm-how-bar-input-and-button-releases-survive-a-new-picture.md#checking-a-trace) |
| Shell pixel ring frames: exact pixels and settlement, in one process with no display | `cargo test -p sophia-runtime --test shell_ring_workload` | the header of `crates/sophia-runtime/tests/support/ring_workload.rs` |
| Shared 9P pixels for windows and shell components in a stock Linux guest | `bash tools/probes/t461/linux/pull/run.sh --boot "$pull_c" "$pull_rs"` | [Userspace intake](../tools/probes/t461/README.md#stock-userspace-intake) |
| Protected shell producers, retained frames and producer death | `bash tools/probes/t461/linux/pull/shell.sh "$pull_c" "$pull_rs"` | [Protected launches](notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#protected-launches-and-mixed-settlement-on-crunch) |
| Mixed 9P settlement, exact pixels and a lost source receipt | `bash tools/probes/t461/linux/pull/runtime.sh --mixed` | [Settlement checks](notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#settlement-and-source-lifetime) |
| Queue accounting, receiver behavior and the copy slot model across Unix hosts | `sh tools/probes/t461/check-portable.sh` | [Portable queue accounting and receiver](../tools/probes/t461/README.md#portable-queue-accounting-and-receiver) |
| Historical native copy slots, protected launch and writer retirement in a diskless Linux guest | `bash tools/probes/t461/linux/slot/run.sh` | [Linux copy slot fixture](../tools/probes/t461/README.md#linux-copy-slot-fixture) |
| Historical slot test with authenticated application workers, a stalled copy, a second client and a quiet deadline in the Linux guest | `bash tools/probes/t461/linux/slot/run.sh --dispatch` | [Application dispatch in the guest](../tools/probes/t461/README.md#application-dispatch-in-the-guest) |
| Application grant loss or Configure replacement after transfer completion | `cargo test -p sophia-session --features native-session --lib a_completed_transfer_cannot_outlive_its_recipe_or_configure` | [Authenticated dispatch on Crunch](notes/investigations/btvms1il-when-a-native-window-stops-sending-pixels.md#publication-after-authenticated-dispatch-on-crunch) |
| Unix listener accounting and SDK limits in a disposable Linux guest | `tools/probes/t461/linux/run.sh` | [Linux guest launch limits](../tools/probes/t461/README.md#linux-guest-launch-limits) |
| A full Linux message queue, writer lifetime and locked panel replacement | `sh tools/probes/t461/check.sh` and the isolated Rust tests | [Pixel queue and resident panel checks](../tools/probes/t461/README.md) |
| Confined Linux senders, shared writer copies and retirement in either order | `sh tools/probes/t461/check-confined.sh` | [Confined queue writers](../tools/probes/t461/README.md#confined-queue-writers) |
| Three shared slots with a cooperating producer, snapshot or direct read, software only | `tools/probes/t466/check.sh` with the reference fill | [Three shared slots](../tools/probes/t466/README.md) |
| Compare eventfd writes on the same software frame queue | `tools/probes/t466/check-wake.sh` with the reference fill on Linux | [Wake policies](../tools/probes/t466/README.md#compare-wake-policies-on-linux) |
| Recount the private two-process transfer, native EGL readback and wake checks | `python3 -B recount.py` in the extracted t466 archive | [Headless run](notes/investigations/zys46xgi-how-many-bytes-a-window-requests-for-a-small-redraw.md#reproduce-the-headless-run) |
| The same five workloads through the private Session receiver | `ordered_window_transfers_match_the_reference_pixels` on Linux | [Transfer replay](../tools/probes/t466/README.md#replay-the-same-pictures-through-session) |
| CPU per frame of the shell pixel ring's receiver, in burst and at 60 Hz | `crates/sophia-runtime/tests/shell_ring_cpu.rs`, ignored by default | its header |
| Input on a guest seat with virtual devices | the native guest seat | [Disposable input on a native guest seat](validation.md#disposable-input-on-a-native-guest-seat) |
| Login, lock and unlock in a guest | the QEMU flows | [Private remote login in QEMU](validation.md#private-remote-login-in-qemu), [Session lock in QEMU](validation.md#session-lock-in-qemu) |
| A bounded run on the real displays | `tools/run_cpu_campaign.sh` with a run prepared by `tools/native_vt4/prepare.py` in the niltempus repository | `tools/native_vt4/README.md` there |

XTS5 has no RENDER tests. A fault in a RENDER request needs a wire case of
its own.

A guest and the real desktop can run the same client differently. An
xterm with `renderFont` draws through RENDER; one without it uses core
requests only. Give a guest the client settings of the desktop it stands
in for, or say which requests it cannot reach.

Add a row in the patch that adds a reusable test tool.

## Retrieve only the needed section

Run from the Sophia checkout. The command reads local Markdown without a model,
network connection, persistent memory database or new index:

```sh
cargo-slot sophia cargo xtask context task t364 --max-bytes=24000
cargo-slot sophia cargo xtask context outline docs/architecture.md
cargo-slot sophia cargo xtask context read 'docs/notes/investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#t369'
```

`zk context` accepts the same arguments.

`task` resolves an exact open task ID in `todo.md` and follows its `[details]`
link. For a completed task, use `read` with the path and anchor from its
`done-YYYY-MM.md` entry, as for t369 above.

`outline` lists heading anchors and line numbers. `read` returns a heading
and its nested sections, stopping at the next heading of the same or higher
level. Without an anchor, it returns the introduction before the first level-two
or deeper heading. Paths are relative to the checkout root. To follow a relative
link inside a note, resolve it against that note's directory first.

Each source has a SHA-256 digest of its full current contents, and reads include
line ranges. These identify local bytes, including uncommitted changes; they do
not attest that a candidate was tested, signed or merged. Use `git rev-parse HEAD`
and `git status --short` when preparing a cross-machine handoff. Re-read a source
whose digest changes. Git carries notes across machines; Tailscale alone does
not synchronize them.

Output defaults to at most 12,000 UTF-8 bytes, including provenance. Oversized
reads fail without partial text. Choose a narrower section with `outline`, or
explicitly request `--max-bytes=24000`. The byte bound is not a tokenizer count.
The reader supports ATX headings (`#` through `######`), ignores fenced code,
and disambiguates repeated anchors with `-1`, `-2`, and so on. Use its outline
anchors; it is not a full Markdown/HTML renderer. Setext and explicit HTML
anchors are not supported.

Use zk to discover related decisions and investigations, and fff for source and
content searches. Imported `sources/` notes are historical evidence. Check the
current contract and dated successor before using an old finding as guidance.

## Resume and delegate

Keep one short `Current resumption` section near the top of the owning active
investigation. Aim for 300–500 words: exact candidates, latest result or blocker,
what remains unproved, next bounded action, and links to the relevant evidence
and acceptance criteria. Update it at a meaningful checkpoint; retain the dated
evidence below. Do not create a second task ledger or overwrite historical results.

For another agent, send a bounded assignment:

```text
Task and question:
Checkout, branch and source revision:
Owned files and excluded scope:
Current result/blocker and remaining gate:
Contract and evidence section links:
Requested result and verification:
```

The recipient reads the referenced sections rather than inheriting the whole
conversation. Return findings, changed paths, checks and evidence limits. Record
durable findings in their owning note before handing off. Agree on file ownership
through Herdr when available; a note or task lane is not a distributed lock.

## Use Mem0 to find sources

Mem0 provides concise agent recall for project `sophia`. Store short source
pointers, useful search terms, recurring pitfalls and summaries that will help
future work. Include the source path and heading, plus its revision. For
uncommitted text, use a content hash and make clear that it identifies local
bytes, not a tested or merged candidate.

Search at task start when prior work may help, normally returning at most three
results. Verify relevant source sections with `zk context` before acting. Read
working rules from the current `AGENTS.md`; a remembered summary cannot replace
them. If memory is unavailable or unhelpful, use zk and fff.

After updating a durable source, save concise recall under a stable key when
it adds value. Read an existing entry before replacing it and pass its returned
version as `expected_version`. On a conflict, re-read the entry and source before
deciding what to save. Avoid repeated searches and unchanged writes without a
reason. Memories do not update themselves when files change.

Do not create a second task ledger, copy whole notes or transcripts, or store
credentials. Memory is a source-discovery aid, not acceptance evidence or task
ownership. Keep the human-readable handoff and exact evidence in zk.

## Measure the benefit

For t249, compare the bytes and words of its whole linked plan and current
investigation with the selected task section and current resumption section.
Check that the selected text preserves the candidate, next action, and physical
acceptance limits. This measures retrieved context size, not total API tokens or
avoided reasoning. Actual savings require agent usage records on comparable work,
including repeated reads, output, cache accounting and any memory extraction.

Include memory searches, writes and processing costs in the comparison. The
local Mem0 service is available, but availability and successful recall do not
establish token savings. Claim savings only when comparable usage measurements
support them.
