---
id: 746b2np8
date: 2026-09-25
kind: investigation
status: investigating
tags: [investigation, session, gpu, acceptance]
---
# Contained GPU proof separates observed device exclusion from native retirement

## Question and scope

Which parts of [t097](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t097)
are implemented or independently observed, and what is the smallest useful
current contained proof? This investigation starts from accepted `caca7e37`.
No hardware execution, live session, installation, main-tree operation or task
closure is authorized by this checkpoint.

## Current resumption

The [reconnect test](#reconnect-at-the-byte-limit-december-18)
checks both sides of the panel's budget limit across device loss.
The [shutdown check](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#last-flip-before-revocation-december-18)
matches each late completion to the panel's own receipt.
The [current package](#hotplug-package-december-18) pairs Sophia
`c37dfa68a` with Lom `9eeb5b7`. Four software guests matched every
receipt. Only the physical run can show what appeared on HDMI-A-2.
On crunch, the [attended runs](#physical-hdmi-december-18) matched both
outputs to kernel completions. Only DP-2 showed a picture in the second
run. Reseating HDMI restored the picture in a later installed session.
At the [next installed login](#installed-login-december-18) both
monitors showed the desktop without reseating the cable.
For the [launcher retry](#launcher-handshake-december-18), check
`cause` on the next failed negotiation after the diagnostic ships.
The [December 19 checks](#hdmi-detection-december-19) stopped before
Sophia started. AMDGPU failed to read the iGPU monitor's EDID during
the cable swap. Direct reads on the same HDMI bus failed even at one
byte. [Two earlier runs](#dell-p2319h-on-crunch) identified this Dell
on the same iGPU under Linux 6.18.60_1. Keep DP-2 connected and
preserve the working boot settings. Verify automatic removal and
return before repeating the physical test.
The earlier physical package cannot identify a borrowed primary
framebuffer.

[Native retirement tracing](#native-retirement-tracing-december-18)
now covers flip replacement, topology handoff and cleanup retries.
Two software runs each matched seven panel receipts to kernel
completions and framebuffer removals. The physical runs identified the
adapter and initial grant. Retirement and fresh grants across removal
and return still need a physical trace.

Each independent component with direct GPU access now
[checks its mounted device](#direct-component-launch-december-18)
before the client runs. Session binds that observation to the authenticated
peer and negotiated grant. Two launches passed with a stand-in device.

The [isolated proof](#isolated-retirement-december-17) now checks the exact
charge held across disconnect and every outstanding content obligation
after release. Its presentation outcomes remain synthetic. The recent
[two-output runs](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#journal-revocation-december-17)
used software rendering.

After device loss, [late presentation](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#late-presentation-after-revocation-december-17)
now settles the disconnected grant's candidate. Its backing stays
charged while any consumer holds the image.

The [protected child](#mounted-render-node-december-17) now checks
the mounted node against the original inventory before it reports
the observation or starts the client.

The [startup and replacement tests](#startup-and-replacement-december-17)
cover a refused direct bar and a device that disappears and returns
before the frontend acknowledges installation.

The [next contained run](#proof-preflight-december-17) must follow the same
authenticated child and grant from device admission through native release.
Keep the full child and parent records for that run. Daily diagnostics
omit process IDs and do not archive child output.

## HDMI detection, December 19

On crunch, all five preflight checks ended with HDMI-A-2 disconnected
in automatic mode. The second stopped on the initial reading. Each of
the other four recorded one card1 change in both the kernel and udev.
Between 7.2 and 19.3 seconds after that change, AMDGPU logged
`EDID err: 2` and `No EDID read.` The timestamps measure time since
the event. We have no independent timestamp for cable insertion.
All five checks restored force-on. None started Sophia.

Linux 6.18 calls [status 2](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/amd/display/dc/dc_types.h#L114-L122)
`EDID_NO_RESPONSE`. [AMDGPU stops HDMI detection](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/amd/display/dc/link/link_detection.c#L998-L1013)
on that result. In automatic mode the [DDC probe](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/drm_edid.c#L2596-L2611)
can fail before DRM consults the firmware override. With force-on
restored, the 128 bytes in sysfs matched the configured EDID file.
That match cannot establish that the monitor answered.

The filtered messages, timing table and checksums are in
`~/.local/state/t331/t097-kernel-O0HAtarl/readings-8EaWeVIT`.
The tty4 cable comparison (`~/t097-cable`) recorded one card1 change.
AMDGPU logged the same error after the unplugged sample and 4.8 seconds
before the operator confirmed reconnection. HDMI-A-2 still read
disconnected 12 seconds after confirmation. The check restored force-on.
All six files verified in
`~/.local/state/t331/t097-cable-NqDKH6D7/swap-C8BvZFQh`.
No session ran during the swap.

At 11:28 on the same boot, `~/t097-ddc` verified that HDMI-A-2 on
`0000:16:00.0` used I²C bus 9. With HDMI disabled and force-on
restored, `edid-decode` 1.32.0 reported `Input/output error` on a
direct bus read. It returned no EDID to compare with the override.
The helper removed the temporary `i2c-dev` module. See
`~/.local/state/t331/t097-ddc-rc7NOCQH/reading-1vit0mQZ` and its
checksum file.

The [utility](https://github.com/gjasny/v4l-utils/blob/v4l-utils-1.32.0/utils/edid-decode/ddc.cpp#L137-L163)
starts with two 128-byte blocks. [DRM](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/drm_edid.c#L2497-L2508)
probes with one byte. The [AMDGPU transfer path](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/amd/display/amdgpu_dm/amdgpu_dm.c#L8214-L8255)
can return the same error for several failures.

At 11:41, with Sophia stopped and HDMI scanout disabled, `~/t097-probe`
read from offset zero at EDID address `0x50` on the same adapter.
It requested 1, 128, 256 and 1 bytes in that order. All four attempts
returned `EIO` (errno 5). The zero exit status records completion of
the probe. No read succeeded. The helper removed `i2c-dev`.
The result and checksums are in
`~/.local/state/t331/t097-probe-2tafCO62/reading-bNk3C0Q6` and
`reading-bNk3C0Q6.sha256`. A limit on large reads alone cannot explain
the two one-byte failures. This test does not distinguish a driver
failure from a physical communication fault or establish how the bus
behaves during active HDMI scanout.

The attended launcher (`~/t097-seat`) now uses
`~/.local/state/t331/t097-reprobe-u87ffsr4/start`. Of the 20 pinned
inputs, only the path to `panel.kdl` in `desktop.kdl` changed. The
launcher excludes the initial recovery window from the measured cycle.

## Dell P2319H on crunch

On November 4, two Niri runs identified the Dell P2319H on HDMI-A-2
at 1920×1080, 60 Hz. Both used the iGPU at `0000:16:00.0`. In the
same comparison, both XLibre logs recorded Linux `6.18.60_1`, card1
and the full 256-byte Dell EDID on HDMI-2. Neither kernel command line
specified a forced display or an EDID override. Both EDID blocks passed
their checksums. The complete EDID matched the October 24 hash from
card0 HDMI-A-1. See `~/.local/state/t331/cpu-ref-01/runs/` on crunch
(`niri{1,2}/outputs.json`, `native-postflight.json` and
`xlibre{1,2}/Xorg.log`) and `t339-gpu-profile-16/display-discovery.json`
under the same evidence root.

The generic 128-byte override dates from November 8. The December 19
failures occurred on `6.18.68_1`. These observations establish prior
identification on the same port. They do not isolate a kernel regression
or rule out a later fault in the HDMI connection. The older kernel is a
useful comparison with the same cables and display settings.

## Hotplug package, December 18

On December 18, `~/t097-seat` on crunch pointed to
`~/.local/state/t331/t097-feedback-e4lXNsXd/start`. This one-shot
test of an uninstalled pair replaces the earlier
`t097-scanout-tQFx1hyM` package. Keep Sophia slot 1 and Lom slot 2
intact. The launcher checks both binaries against the manifest.

The launcher verifies the kernel and driver inputs against the saved
record. It temporarily returns HDMI-A-2 to automatic detection, leaving
the boot arguments alone. With DP-2 connected, disconnect and reconnect
only the iGPU HDMI cable. Require the two status changes with kernel and
udev records. A failed detection check stops before any Session launch.
The launcher restores force-on at exit. Check the terminal for the
restore result, especially after an interruption.

After confirmation, repeat the cable cycle in the 45-second session.
Record both clocks advancing, continued updates on DP-2 while HDMI is
out, both clocks advancing after return, and the return to tty4. Check
the device and grant joins, all reservations, presentation feedback
and native retirement, including borrowed framebuffers. A kernel flip
alone cannot establish a visible picture.

The 20 package pins, local prerequisites and isolated preflight passed.
Seven wrapper controls used temporary files, including refusal, an
interrupt and a failed child. The [four guest runs](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#last-flip-before-revocation-december-18)
denied the panel direct GPU access. The supplementary checks rejected
160 altered or insufficient cases, including a missing, outstanding
or duplicate acknowledgement field at shutdown. The controls combine
guest logs and earlier hardware records in memory. Physical acceptance
remains open.

The [GPU admission](../../../validation/tla/ShellGpuLaunchAdmission.tla),
[component admission](../../../validation/tla/ShellComponentAdmission.tla)
and [content lifecycle](../../../validation/tla/ShellContentLifecycle.tla)
models checked 89, 4,049 and 47,979 distinct states respectively.
All seven negative controls violated their expected invariants.
These models check authority and custody. They cannot establish a
reader's acknowledgement or a visible scanout. See
`~/.local/state/t331/t100-drain-C4l8Q9gt/spec/README.txt` on crunch.

## Recheck, December 18

The next attended package on crunch is
`~/.local/state/t331/t097-recheck-nzzjsajP/seat/start`. It pins Sophia
`e1bafd93f` (binary SHA-256 prefix `82ce68728cc9`) and the revision 10
panel (`88f734a08da3`). It includes the
[borrow trace and checker](#borrowed-framebuffers-december-18).
The profile and launch checks passed with devices hidden. A remote
launch stopped before creating a run directory. The installed desktop
and the earlier physical evidence remain unchanged.

With the desktop stopped, first check that HDMI-A-2 changes from
connected to disconnected and back on its own when the cable is
removed and returned. Capture both kernel and udev events. A forced
connection can hide the transition. Once both changes work, use the
[45-second procedure](#reservation-evidence-december-18) on tty4.
Keep the full run and the operator's observations for review.

Two software KVM runs of that binary each matched 90 receipts across
three grants. Both drained removal and return without abandoning a
scanout. Each run had 85 successor flips, three releases on topology
changes and two at shutdown. Peak observed backing was 491,520 bytes.
Each replacement reserved 122,880 bytes for its predecessor. All five
image pairs per run differed only in the clock. Each replay rejected
117 altered inputs. Both guests denied panel GPU access and recorded
no borrowed framebuffers. The direct GPU and borrow cases in the replay
remain synthetic. The package's `README.txt` documents replay and
`EVIDENCE.SHA256SUMS` covers 71 retained files.

## Borrowed framebuffers, December 18

The startup run matched 90 distinct panel candidates to their receipts,
charges, native bindings and kernel completions. Peak observed backing
was 860,160 bytes. Of the 90 releases, 46 removed a framebuffer and
44 on HDMI reported `retry=false framebuffer=0 rmfb=skipped`. The
original checker requires removal on every frame. The sustained panel
[borrows the pool's primary framebuffer](../../../crates/sophia-backend-live/src/drm/panel_flip.rs)
while alternating two strips. This explains how a frame can retire
without removing a framebuffer. The old records cannot prove which
framebuffer each of the 44 releases borrowed.

With `sophia_retirement=debug`, `77bb0d681` records
`sophia_scanout_borrow` before cleanup drops the borrowed handle from
its removal list. Match the output, head, target generation, native
owner and frame to the subsequent retirement. A skipped first removal
requires one such record with a nonzero handle, successful destruction
and release, and no retry. For a flip the record follows the replacement.
An owned framebuffer still requires successful removal. The borrow
record proves the submission's ownership status only. The pool releases
its own buffers separately.

Evidence in `~/.local/state/t331/t097-borrow-lgYQ0duv/` includes
`inspect_startup.py` for the older run, `verify.py` for the next
physical run and `exercise.py` for the two saved software traces.
The focused test failed before the change and passed with and without
the sustained panel feature. Backend tests with all features passed
(1,266 passed, ten ignored). Each guest replay retained 88 matches
and rejected 117 alterations, including missing or late borrow records,
conflicting removals and explicit pool release failures. Borrow cases
were synthetic. No physical session ran with the new trace.

## Physical HDMI, December 18

Both runs used the [pinned candidate](#reservation-evidence-december-18)
under `~/.local/state/t331/t097-grants-IWnEDfMN/`. Each bound one
authenticated grant to renderD128 and recorded the reservation. Lom
selected the Radeon RX 7900 GRE through Vulkan. Both sessions exited
cleanly. Neither exercised a replacement grant.

In `seat/run`, 44 panel frames per head matched kernel completions.
The operator unplugged and reconnected the iGPU cable. Sophia observed
zero hotplug events and the verifier rejected the run. The boot command
line forced HDMI-A-2 on and supplied a 1080p EDID. Outside Sophia,
`hdmi-events-Wnwpd5Ob` recorded no change. After clearing the force
with `detect`, `hdmi-events-9QOvFsD4` and its state log recorded a
disconnect on card1 (Raphael, 0000:16:00.0). The connector still read
disconnected after reconnection and another probe.

Restoring `on` brought back the configured mode. In `startup/run` both
cables stayed connected. During the session HDMI-A-2 reported enabled
and On at 1920×1080, 60 Hz. Each output had 45 distinct panel frames
matched by grant and candidate to a native binding, then by output,
owner and frame to a kernel completion. The operator saw a picture
only on DP-2. The HDMI signal and visible pixels remain unverified.
Keep `seat-first-run.sha256` and `startup/run.sha256` with the logs.

The operator then started the installed desktop through greetd
(`niltempus-46d9a61cdf97118866fa`, Sophia `8c62e2d09`, session
`00000001797630578515-8ac15ef9-e8f0-44c6-9886-51517f021409`).
HDMI was blank at first. Unplugging and reconnecting it during the
session restored the picture. The forced mode and EDID remained in
place. Through event 596 the managed log showed both heads ready at
startup, a single topology application and one bar grant. No second
topology application or bar grant accompanied the visible recovery.
The cause of the initial blank display remains unknown.

## Installed login, December 18

At 18:34 EST on crunch, the operator logged in through greetd and
confirmed that both monitors displayed correctly without reseating HDMI.
Session `00000001797636881246-c95cb07a-ba76-4ff6-857e-6ee45fec33ae`
ran `niltempus-55fbe93a5e61065eacc5` (integration `9664a48c5`, Sophia
`fc04fb1b8`). The running executable matched the tested package. The
desktop profile changed only in its release paths.

Session opened both cards and committed two independent outputs.
DP-2 and HDMI-A-2 were enabled. The shell mapped outputs of
2560×1440 and 1920×1080. The revision
13 bar negotiated a direct grant on renderD128. The kernel still
forced HDMI-A-2 on and supplied its EDID. This login establishes
visible startup on this boot. The earlier blank display remains
unexplained. No cable removal, return or grant replacement was tested.

The launcher in slot 1 failed its first negotiation and succeeded
3,136 ms later. The bar kept its original grant. Of 21 retained sessions
since December 5, 18 recorded a launcher negotiation. Ten first attempts
failed, all 5,498–5,576 ms after the first Session startup record.
All ten recovered. Session [starts the five-second handshake](../../../crates/sophia-session/src/shell_component_processes/authentication.rs)
when it holds the supervised process and launch registration. The
client still has to authenticate and attach its 9P root. The managed
records omit the start of negotiation and the failure reason, so the
timing alone cannot establish a timeout.

See `~/.local/state/t331/master-live-Zv9tSZGE/` on crunch. The
installed checks, live process and output records, operator observation
and launcher timing tables are covered by `INSTALLED.SHA256SUMS`.

## Launcher handshake, December 18

The [transport](../../../crates/sophia-runtime/src/shell_transport/negotiation_service.rs)
used to report `AcceptTimedOut` whenever the shared deadline expired,
even after accepting the socket. In two-display software guests the
installed binary gave that answer both when the launcher waited
5.2 seconds before exec and when a peer connected but withheld attach.
Unmodified launches on one and two vCPUs succeeded on the first try.
So did a 3.9-second delay.

The new build keeps the deadline and retry policy. Session retains a
fixed `cause` on `negotiation_failed` and still drops free text.
Read the following as the server's state when it checked the deadline.

| Cause | What Session had yet to do |
| --- | --- |
| `accept_timeout` | Accept the peer socket. |
| `attach_timeout` | Obtain an attached 9P root for the accepted peer. |
| `hello_timeout` | Process the attached client's Negotiate record. |
| `refusal_ack_timeout` | Observe acknowledgement of a refusal. |

The same two guest faults now gave `accept_timeout` and `attach_timeout`
respectively. In all four fault runs the launcher recovered on epoch 3
within 1.50–1.55 seconds of failure. The bar kept epoch 1. The
[socket tests](../../../crates/sophia-runtime/tests/shell_negotiation_service.rs)
also expired the deadline after attach and during refusal. These
experiments establish two ways to produce the retry. Neither identifies
the cause of the installed incidents.

One lead if `accept_timeout` recurs is font discovery. The installed
launcher scans system fonts before connecting. In a private namespace
on crunch it connected to a disposable listener in 1.27 and 1.22 seconds
with all fonts visible. Between those runs it took 0.58 seconds with
the Nerd Fonts directory hidden. This measured time to connect only.
No one flushed the system caches. None of these runs reached the deadline.

On crunch, see `~/.local/state/t331/launcher-start-bf9c9S4a/` for the
nine guest logs, binary hashes, `results.tsv`, `verify.py` and
`font-times`. No installed release changed during the experiment.

## Reservation evidence, December 18

The one-shot `seat/start` package has already run. Preserve its evidence.
The package pins Sophia `c3f35b5d5` (binary SHA-256
prefix `6c75ec753cc1`) and the same revision 10 panel (`88f734a08da3`).
Offline profile and launch checks passed. A remote invocation stopped
before creating a run directory.

At an active local tty4 login with no desktop running, start with DP-2
and HDMI-A-2 connected. During the 45 seconds, watch both clocks change,
disconnect only HDMI, wait for the remaining clock to advance, then
reconnect HDMI and confirm both clocks advance. Keep the entire run
for review, including any exit 2 from the checker. The console carries
untrusted client output. Review device exclusion, authenticated grants,
Vulkan selection and native releases together with the visible result.

With `sophia_retirement=debug`, Session emits one
`sophia_shell_content_reservation` for each successful reservation. It
records the slot, connection and grant epochs, predecessor bytes and
the staging, resident and retiring limits. Admission and charges are
unchanged. The regression test observes 16 admissions, a refusal and
one more admission after release. It sees no reservation at info level.
The checker now requires a matching reservation even at full allowance,
and a separate reduction notice whenever predecessor bytes remain.

Input revocation starts the hotplug debounce in
[the topology loop](../../../crates/sophia-session/src/live_session/owner_loop/topology_phase.rs).
The old output can still present until scanout drains. The checker
requires two receipts per head before the notice. It also reconciles
any later frames through kernel completion and framebuffer removal
before the corresponding drain, which must precede endpoint retirement.

Guest 01 omitted the reservation records in its log filter and failed
the check. With the filter corrected, software guests 02 and 03 each
matched 88 presentations to 83 flip replacements, three releases on
topology changes and two at shutdown. Peak observed backing was 491,520
bytes. Each replacement carried 122,880 predecessor bytes. All five
image pairs per run changed only in the clock. Each replay rejected
69 altered or mismatched inputs, including missing reservations and
receipts after drain. The direct GPU cases in the replay use synthetic
records. Both guests denied GPU access to the panel.

## Reconnect at the byte limit, December 18

The [Session test](../../../crates/sophia-session/tests/support/component_reconnect/gpu.rs)
keeps the launcher and dock connected while the panel loses its supplied
device after submission. With three roles, each nominal envelope is
17 MiB and a new panel needs at least 16 MiB. Holding 1 MiB plus four
bytes from the old panel refuses its replacement with `content_budget`.
The refusal preserves the previous attempt, its outstanding submission
and the registry's charges. Releasing one four-byte lease admits a
fresh grant before the old frame completes.

The three roles and the predecessor then reserve 51 MiB for resources
and 39 MiB for backing, plus producer source storage in each budget.
The late completion settles the old candidate. When the replacement
is submitted, its predecessor's last source reader has gone. The
fixture still holds two scanout copies until the replacement flip,
then one until teardown. Final accounting is quiescent.

The test uses the real private transport, sealed image worker, admission
and retirement owners. It supplies device identity, projection and
completion. It passed 32 repeats. Adding four bytes to the predecessor
charge in an isolated test build refused the valid restart. Subtracting
four let the over-budget attempt reach the device check. Both changes
failed the test. No physical memory limit or driver behavior follows
from these results.

On crunch, `~/.local/state/t331/t097-boundary-jiuQ2gUu/` holds the
two changes, test logs and replay. Only the checker changed in the
seat manifest. For the pinned single bar, each reported backing charge
must equal staging plus resident plus retiring bytes. That checker
validated each reported reduction against predecessor charges and
used the resulting limits for that grant. It could not distinguish a
missing reduction record from a full grant using the console alone.
All 85 software presentations and both reduced grants reconciled.
The expanded replay rejected 36 alterations, including an incorrect
charge and a consistent sum over a grant limit.

## Console check, December 18

On crunch, `~/.local/state/t331/t097-seat-XnBfdhrI/start` preserves the
wrapper's exit status in `run/exit`. After a zero exit it runs the pinned
`verify.py` on the private console log. Exit 2 at that stage means the
trace needs review. Keep the whole run, including incomplete traces.

The check follows the bar through two heads, one head and both heads
again. For each grant it matches the child device inventory and
exclusions to the supervisor binding, the negotiated device and the
panel's Vulkan selection. It checks endpoint replacement, per-output
receipts, native completion timestamps, backing charges and framebuffer
removal through shutdown. The console mixes untrusted client output
with Session records. A consistent trace still requires independent
review and confirmation of visible clock changes on the physical heads.

Replay in `~/.local/state/t331/t097-replay-nz7Zh8VK/` matched all 85
presentations in clock run 03. Peak reported backing was 491,520 bytes.
Synthetic device records exercised the three grant matches. The checker
rejected 24 negative controls, including the unmodified software log
as a hardware run. See `exercise.py`, `results` and `SHA256SUMS`. Direct
GPU admission and saturation remain open.

## Two-monitor preflight, December 18

The private run directory on crunch is
`~/.local/state/t331/t097-seat-XnBfdhrI/`. Its manifest pins the
Sophia binary from retirement run 03, Lom `88f734a08da3`, Hagia,
the release's preflight and authentication helpers, the session
wrapper and both display settings. The profile selects direct access
for the bar and no other component. Offline checks accepted the
profile, the WM policy fragment, the panel and theme, and the assembled
launch arguments with the wrapper's prepared environment. The entry
point refused a nonterminal invocation before creating run state.

Offline checks do not negotiate the panel protocol. In a software
guest with the staged Session arguments, the original panel
`7d31e6787313` requested revision 13. Session refused the frame
capability (`262144`) because the launch omitted frame transactions.
The default build of Lom `302c1f0` negotiated revision 10 with the
same arguments. The seat manifest now pins that build.

Evidence on crunch is in
`~/.local/state/t331/t097-remote-qSmVxe1L/clock/`. Run 02 records
the refusal. Run 03 used the replacement panel. Screenshot pairs
showed changes confined to the clock on both heads before removal,
the surviving head during removal and both heads after return.
The retiring panel reported `PeerClosed` on removal. Session released
the endpoint and its replacement presented. All 85 receipts matched
kernel completions and framebuffer releases. Of those releases, 80
followed flips, three occurred during topology changes and two during
shutdown. The guest used a CPU panel and virtual outputs. It exercised
neither direct GPU admission nor the physical connectors.

The 45-second observation requires an attended local text login on
tty4 and both DP-2 and HDMI-A-2 connected at the start. Leave DP-2
connected throughout. Observe the moving clock on both outputs,
remove HDMI, observe the remaining clock and restore HDMI. Keep the
console trace in the private run directory and verify the child,
supervisor, selected adapter and grants against native retirement
before claiming any hardware result. If a pinned input changes, stage
a fresh candidate. Neither this preflight nor a zero exit establishes
GPU acceptance or saturation behavior.

## Native retirement tracing, December 18

At `44a26f283` a contained run can use
`RUST_LOG=info,sophia_retirement=debug` with the Session console captured.
The extra records stay out of the daily journal. Keep the normal binding
and completion records, the child and supervisor observations, and the
panel receipts. The December 10 source patch is no longer needed.

Match the two grant epochs, output and candidate generation in the
presentation to `sophia_shell_native_binding`. Follow its native owner
and frame on that output to `sophia_shell_native_completion`. Check for
a monotonic kernel timestamp. For a flip,
[`sophia_scanout_replacement`](../../../crates/sophia-backend-live/src/scanout/rendered_scanout/custody.rs)
names both identities and says whether a serial was present. Check the
successor's completion too. A blocking topology change can retire the
old frame without a successor flip. Keep that case separate.

[`sophia_scanout_retirement`](../../../crates/sophia-backend-live/src/scanout/rendered_scanout/retire.rs)
records the framebuffer held at the start of each cleanup attempt.
Use the exact output, head, target generation, native owner and frame.
Framebuffer numbers can repeat, even across cards. A first-attempt
removal needs a nonzero framebuffer, `retry=false rmfb=removed` and
`destroy=Destroyed released=true`. A borrowed framebuffer or a retry
after a successful removal has no handle to remove and reports
`framebuffer=0 rmfb=skipped`. A failed mode blob cleanup can retain
custody after RmFB. The [test](../../../crates/sophia-backend-live/tests/support/output_topology_custody.rs)
exercises both failure orders and the borrowed case.

On crunch, software KVM run 02 used Sophia `dbd317c7e10d`. Run 03
used a fresh build at `a1174ba9a` (`09a1d1e05124`). Both used panel
`7d31e6787313`. In each, all seven candidates had matching receipts, kernel
completions and first-attempt removals. Four had successor flips. Two
retired during removal and one during return, between the corresponding
input transition and drained topology record. The final component
[quiescence check](../../../crates/sophia-runtime/src/shell_content/accounting.rs)
requires zero outstanding bytes and obligations. Ten alterations per
run failed replay. See `02-joined`, `03-joined`, the matching proofs
and SHA-256 manifests in
`~/.local/state/t331/t097-retirement-4ydT5uzM/`.

This verifies software scanout and compositor accounting. The guest
denied direct GPU access. It cannot establish the hardware adapter,
driver memory release or physical connector behavior.

## Direct component launch, December 18

At `d52bf9c52` the [component launcher](../../../crates/sophia-session/src/live_session/metadata_shell/component_launch.rs)
and the isolated proof share the [pre-exec check](../../../crates/sophia-session/src/live_session/metadata_shell/gpu/domain.rs).
The observer checks the mounted node's filesystem, inode and device
number, the device inventory, display exclusions and inherited descriptors.
It removes its private variables and calls exec with the original arguments.
The PID and authentication relay survive. CPU-only components keep their
original launch specification. Descriptor and lock-provider launches are
outside this change.

For each attempt match `sophia_shell_gpu_domain` to
`sophia_shell_component_gpu_domain` by observation ID, grant epoch and
device numbers. The latter comes from the connected supervisor after
negotiation. It identifies the slot, peer, supervisor and both content
epochs. At `75794e1a0` the daily journal keeps the observation ID, device
numbers, slot and epochs. The [reducer test](../../../crates/sophia-session/tests/diagnostics.rs)
checks that process IDs, paths and malformed fields stay out. All 40
diagnostics tests passed. The two CLI checks and the protected process
tests for replacement and exact negotiation also passed.

On crunch, a private adaptation of the authenticated component test used
`/dev/null` in place of a render node and supplied its inventory. It ran
the built Session observer (`0a013b5a371c`) and the SDK peer, then called
the parent reporting method on each successful negotiation. Both attempts
had matching observations and distinct process pairs. The first fixture
lacked the required bar capabilities. Its child observed the domain but
the parent recorded no binding. Altering the observation ID, minor number
or either tested grant field failed the replay. See `join/` under
`~/.local/state/t331/t097-production-9v3oMQx6/`. The stand-in changes were
confined to the test mount.

The [software guests](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#startup-ordering-december-18)
used GPU-denied components. The remaining hardware check must join the
selected adapter to this same grant, then match its output and candidate
to the native owner, frame, flip and final framebuffer release. Use the
[retirement records](#native-retirement-tracing-december-18) above.
Neither a domain observation nor a native binding proves release.

## Isolated retirement, December 17

At `00e5bea14` the [proof host](../../../crates/sophia-session/src/live_session/metadata_shell/gpu_content_proof.rs)
checks the GPU launch epoch against the negotiated connection and both
content epochs against the proof profile. After disconnect it compares
the remaining charge and backing with the bytes of each distinct resource
in the last renderer-held bundle. If the renderer holds no pixels, both
charges must be zero. Dropping the bundle must leave the same grant with
no outstanding content, snapshots, input or replies.

Only then does the host emit `sophia_shell_gpu_content_retirement` before
completion. Match its observation ID and epochs to admission, and its
generation to the final render. A failed final render must retain the
render's byte count in both `held_bytes` and `held_backing_bytes`.
`quiescent=true` describes the subsequent release. The record always
says `native_presentation=false`.

The [protected C peer](../../../crates/sophia-session/tests/support/metadata_shell_gpu_content_proof.rs)
used a stand-in device identity. Generation 2 retained 8,192 bytes and
the same backing charge. The old host emitted no retirement record.
The host refused a wrong GPU epoch before accepting any renders. An early
exit produced no completion. Accounting tests rejected missing or excess
charges, changed grant identity and a pending reply with zero bytes.

With host devices hidden, the all-feature Session suite passed 1,288
tests with 75 ignored. Both proof-domain tests passed. The default
workspace suite passed 6,435 tests with 113 ignored.
See `red`, `session`, `cli`, `workspace` and `offline/` in
`~/.local/state/t331/t097-resume-J0InCynN/` on crunch. The separate
replay verified five input hashes, accepted both historical traces and
rejected all seven changes. Neither historical trace contains the new
record. No GPU was opened for this check.

## Mounted render node, December 17

Bubblewrap resolves the render path after the parent checks the device.
At `14115c37a` the [protected proof test](../../../crates/sophia-cli/tests/gpu_proof_domain.rs)
mounted `/dev/null` at `/dev/dri/renderD3` and supplied a different
expected inode. The child started the client because the character
device number still matched.

At `7768a8c5f` the child also compares the mounted filesystem and inode
with the parent's inventory. Changing either value or omitting the inode
kept the client from running. With both values correct, the client received
its original arguments and neither private variable. The observation
format, SDKs and ordinary live launch path are unchanged.

On crunch, `~/.local/state/t331/t097-proof-node-4oM2Bzpy/` holds the
failing control in `before.log`, the 15 Session tests in `after.log` and
the two CLI tests with the environment check in `final.log`. The default
workspace suite passed in `default.log`, as did formatting, layout and
strict Clippy checks for the affected targets. The tests used a private
device namespace. They establish which node was mounted, without exercising
a GPU or observing native retirement.

## Startup and replacement, December 17

At `6eb96e5bf` Session removed a direct bar when it could not admit
a GPU, then tried to enable frame transactions on the remaining CPU
launcher. That error aborted startup. At `b6ca03f6d` the frame option
applies only if the bar survives admission. The parser still checks the
original selection. The [preparation test](../../../crates/sophia-session/tests/support/component_desktop_preparation.rs)
sets the frame option directly in a readback build. Only the launcher endpoint exists
and neither component has a process or grant.

The [coordinator test](../../../crates/sophia-session/tests/support/render_device_coordinator.rs)
held the frontend reply for generation 2, removed its device and returned
the same identity. The old coordinator exposed the device on that reply.
At `aaa355ed2` Session remembers the loss, accounts for the late install,
revokes generation 2 and waits for generation 3. Adding a different device
while the original stays present still admits generation 2.

These checks use supplied inventories and frontend replies. See
`~/.local/state/t331/t097-frame-refusal-bIUb1zru/` on crunch for the
two failing cases in `before.log` and `before-return.log` and the
coordinator results in `combined.log`. The all-feature Session suite
passed, with 1,277 library tests passed and 75 ignored. The default
workspace suite, layout, formatting and strict Session Clippy checks
passed too. The GPU and component admission models and their negative
controls passed. The coordinator tests cover the order of device
observations and acknowledgements that the models omit.

## Component revocation, December 17

On December 17, review of `c67541f09` found that Session followed render
device changes for the legacy shell and lock provider, but independent
components kept the identity captured at startup. Session now
closes each affected 9P connection and requests process shutdown on loss or
replacement. The `gpu_grant_revoked` record identifies the slot and both
epochs. A missing device suspends retries. Readmission requires a fresh
grant after frontend acknowledgement and cleanup of the old attempt.

Two device-hidden tests used real 9P endpoints with supplied device,
authentication and native completion evidence. Removing the stop call left
one attempt negotiating and another able to serve requests. Both tests
passed when the call was restored. The old panel could no longer receive
input, its pinned pixels remained readable and the CPU launcher stayed
connected. Reusing the render path and device number with a changed inode
also revoked the panel.

The default workspace suite passed. Session passed 1,115 tests with native
support and 1,160 with capture enabled, with 73 ignored in each run. The
first isolation setup omitted the runtime directory and failed three tests.
The reruns used a private runtime directory. The GPU admission model checked
89 states and rejected both negative controls. Commands, source hashes and
logs are in `~/.local/state/t331/t097-admission-kUHrHIcN/`.

The remaining check is a contained run on one candidate that joins direct
GPU selection and device exclusion to native presentation and retirement.
The [December 9 GPU run](#authenticated-bar-on-the-selected-amd-render-node-december-9)
used supplied outcomes. The physical replacement below used a CPU panel.
Neither establishes how quickly an exiting child releases an open GPU file.

## Proof preflight, December 17

At `8815626cb` the [panel lock runs](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#panel-cancellation-under-lock-december-17)
used software rendering. The separate offline recheck on crunch verified
all five saved hashes, accepted the two reference traces and rejected
four device or grant changes and three retirement changes. See
`~/.local/state/t331/t100-cover-t29BRcxS/offline/{controls.sha256,offline.log}`.

At `1a51cd1bc` the native build creates scanout resources directly
when panel borrowing is disabled. With borrowing enabled, it still
creates resources only when the panel supplies no framebuffer.
Snapshot validation and GL readback use the same reservation length.
Both backend configurations passed their device-hidden tests.
The software guest matched 20 presentations across both outputs,
four per output before lock and six after unlock. The panel timed
out under lock and reconnected on grant 3. All five locked samples
were black. No old launcher binding or pixels survived unlock.
See `presentation.log` and `verification.jsonl` under
`~/.local/state/t331/t097-scanout-DRn1hIHF/` on crunch. The guest
exercised the ordinary scanout path. Physical GPU release and the
experimental borrowed framebuffer were outside this run.

The [two-output guest recheck](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#stale-panel-feedback-december-17)
at `d8ff17614` matched all 20 panel presentations across two grants.
The guest used software graphics and denied direct GPU access. The
separate saved GPU and framebuffer traces again passed their own
verifiers and all seven altered traces failed. See `controls.sha256`
and `offline.log` in `~/.local/state/t331/t100-feedback-igDdad0a/`.

On crunch, the authenticated owned-ring verifier at niltempus
`c6e44e5` accepted the December 9 bar03 trace. Changing the adapter,
grant epoch, parent observation ID or inherited device inventory caused
four separate refusals. The December 10 physical verifier reproduced
the original receipt byte for byte and rejected a borrowed replacement,
a missing release and a different successor owner. The input hashes
matched. See `~/.local/state/t331/t100-integrate-adVkk64u/offline.log`.

Keep both as controls. The GPU trace supplied presentation outcomes and
the physical trace used a CPU panel. Both runs predate the
[component observation](#direct-component-launch-december-18). A normal
negotiation alone cannot establish the child's device inventory.

For a contained run, pin one build, kernel, driver and client. Require
the protected peer and supervisor, observation ID, GPU epoch, render
device identity and adapter to agree. Check inherited descriptors and
exclude other GPUs, KMS, input and display sockets. Record both content
epochs, resource and charge at saturation, revocation and replacement.
Match the exact head generation, native owner and frame to the kernel
flip, framebuffer removal and last consumer release. Require zero final
backing, child exit and clean teardown. Reject a partial trace even if
the replacement looked correct. This checks compositor accounting only.

## Current resumption, December 10 — physical replacement

On crunch, the CPU panel presented candidate 1 on HDMI-A-2 at 1920×1080,
60 Hz. Grant 1 retired, and grant 2 presented its own candidate 1.
The kernel completion timestamps for native frames 5 and 6 under owner 1
were 920301862442 and 920305045867 µs. At the accepted replacement
callback, the diagnostic build recorded old framebuffer 135, a successful
RmFB on its first attempt, and release of the predecessor by the custody
owner. The two presentations each reported 184320 bytes of content backing.
This observation covers the framebuffer handle and Sophia's custody of it.
It does not establish when the underlying GPU memory was freed.

The complete run failed at shutdown. A fifth component launch was pending
at the 24-second bound. Shutdown requested cancellation, and the component
poll reported that cancellation as a process cleanup failure. Native
retirement reported drained. PAM closed, tty4 returned to its login prompt,
and no test processes remained on that VT. Preserve the failed exit alongside
the narrower hardware observation. The first attempt, its trace patch and its
line-numbered result are under `~/.local/state/t331/t097-kms-QSc3Hedb/`.

The follow-up held each panel for 14 s. Within the same 24-second bound,
grant 1 retired and grant 2 presented on HDMI-A-2. Native frame 6 replaced
frame 5 under owner 1 at flip serial 55229179. RmFB succeeded on the first
attempt for framebuffer 135, and Sophia released its custody. Session exited
0 with clean shutdown. PAM closed, tty4 was restored, and no test processes
remained. The physical verifier reproduced the saved result from the raw
log. The receipt and checksums are under
`~/.local/state/t331/t097-hold-DNAOLNOz/`. This completes the single-output
framebuffer check.

A separate device-hidden control reproduced the pending-launch failure with
an authenticated shell component. Shutdown now withdraws the registration
and keeps the outstanding worker, child and lease until cleanup settles.
A stop that cancels the spawn completes cleanly. A worker that already
failed still reports its original error. The regression failed on the
previous code and passed after the repair. A second test exercised both a
returned protected child and a failed launch. The full workspace gate passed
with protected checkout permissions. The earlier gate that used group-writable
fixtures remains a failed attempt. Receipts are under
`~/.local/state/t331/t100-pending-bFqfvJjd/`. The physical run above
predates this repair.

## December 10 — GPU panel replacement on virtual KMS

The installed Lom executable rendered on the spare RX 7900 GRE through
Venus. Its protected process matched the virtual render device by DRM
device number and read the rendered panel back into its owned ring.
Sophia used the production native path with the framebuffer observation
patch. Both heads presented content from the old and new grants.

The guest sent TERM through a pidfd to the verified grant-1 Lom process.
On head 1, grant 2 candidate 1 directly replaced grant 1 candidate 3.
Kernel-timestamped frames 15 and 17 belonged to the same native owner.
The replacement removed framebuffer 54 on its first attempt and released
the old frame. On head 2, frame 19 intervened between grant 1 frame 16
and grant 2 frame 20. Both replacements removed the predecessor framebuffer
and released custody. Frame 19 had no shell-candidate binding.

`verify-retire.py` replays the candidate, presentation, kernel flip,
framebuffer and custody records from guest run 14. It rejects a borrowed
buffer, a failed removal and a release that required a retry. Evidence is
under `~/.local/state/t331/t097-venus-JymkCneU/`. The host granted the
isolated guest launcher access to the unplugged GPU's render node. The
guest owned the connectors and DRM framebuffer IDs. Physical HDMI
scanout and visible pixel correctness are separate observations.

## December 10 — accelerated dual-head pixels and lock coverage

Under virgl, the default two renderer workers intermittently drew the panel
black on one head. In run 17 all 85 sampled source regions contained 30,720
nonblack pixels. Seven final GL regions were black, and three of twelve
stable kernel framebuffer reads showed the blank panel. Full repaint,
serializing the two workers' draw calls, and combining those controls each
left blank regions. The existing single-worker-per-card option produced
all 174 expected final regions in runs 22–23 and all 24 sampled panels.
Runs 24–25 then restored both accelerated heads from zero, with 181 visible
panel regions, 24 stable framebuffer observations, and committed workspace
actions before removal and after return. The guest harness at `fdb16890b`
waits for the guest kernel to observe the first returned connector before
issuing the second return. The [virgl investigation](r2m9cx6v-static-retained-dma-buf-images-can-sample-black-before-hotplug.md)
records the unresolved context ownership question. The driver-level cause
and the behavior on physical outputs remain open.

Runs 26–27 combined Vulkan Lom, GPU-denied Bemenu and a launched X application.
The selected render node appeared in Lom's device namespace and its adapter
reported the same device number. The observer found no primary, framebuffer
or input device under either client's guest device tree, and no render node
under Bemenu's. In each run Session kept the lock on two heads, one, and two
again. Five stable kernel framebuffer reads per run counted every pixel black.
After guest PAM accepted the unlock, the same focused application received a
key and painted its new color. Run 26 excludes a pre-lock sample that crossed
a flip. The guest owned the connectors. Receipts and negative controls are in
`verify-covered.py`, `verify-all-gpu.py` and `region-summary.json` under
`~/.local/state/t331/t097-venus-JymkCneU/`.

The two-output run also exposed an independent Lom error. At the same grant,
frames 53 then 54 entered the queue, but output 2 completed frame 54 before
output 1 completed frame 53. The panel exited with `InvalidCandidate`.
Lom `55fb981` records frame input metadata at successful queue admission.
On a repeat with the same grant and the same completion order, it accepted
both and continued through frame 92. The refusal path still checks the
transaction and removes the rejected pending input. Run 30 used the signed
Lom change. Run 31 paired it with Sophia `791cf5db6`, passed the same
coverage and device checks, and restored both components after unlock.
See `~/.local/state/t331/t100-lom-order-BmzOsvnW/order.json`.

Runs 33–34 removed both connectors during lock. The guest observed zero
connected displays, and a Shift key at that point did not reach the
application. Both heads read fully black before removal and after return,
before PAM unlock. Afterward the panel resumed at an independently
admitted GPU grant. In 34 stale menu-colored pixels remained after
unlock. Opening the fresh launcher, editing and dismissing it cleared
those pixels on both heads and returned keyboard input to the same
application. Each pixel count covers one stable framebuffer read.

## December 9 — what a page flip releases

The proposed single-credit hardware assertion below failed before KMS in two
independent production-runtime controls. With 32 bytes of accepted pixels
and no test-held reader, the charge survived revocation. Both removing the
component and queuing its successor allowed collection to return those 32
bytes while the old scanout copy was still displayed. This matches the
[existing reconnect accounting](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md):
the content cap charges the accepted resource once. Native head buffers
have their own bounded custody.

In the joined replacement control an additional resource hit the resident
limit while the original still rendered. The old and new grants reused the
same resource ID and candidate generation. Once the new copy was submitted,
a wrong-owner flip left both copies held. The matching flip left only the
successor; replay of that callback released nothing. Device completions were
supplied. A separate two-output control used production topology rebind and
supplied grants. The surviving output advanced during loss and after return,
and only the fresh grant presented candidate 1 on the returning output.

The installed Session binary also ran in an isolated software KMS guest.
The two virtual heads settled to one at topology epoch 2 and back to two
at epoch 3. The guest logged two DRM hotplug events and exited successfully.
That first run had no component peer. A second run used the installed
Session, Hagia and an owned-ring CPU panel holding one frame per grant.
The topology verifier passed loss and return. On surviving output 1,
candidate 1 presented before loss, after loss and after return under
connection/grant epochs 1/1, 2/2 and 4/4. The native owner/frame pairs
were 1/9, 2/4 and 4/7. This covers a fresh grant on the surviving head.
The deterministic two-output control above also covers the returning head.
Two earlier full-rate guest attempts hit the 500 ms flip watchdog before
the hotplug barrier. Full-rate continuity remains open. The controls,
guest receipts and joined frame identities are under
`~/.local/state/t331/t097-gates-NAgykU9S/`.

For physical acceptance, record content resource collection and native
predecessor cleanup independently. Join the accepted replacement flip to
the predecessor's native identity and actual cleanup result, including any
deferred cleanup; the flip alone cannot establish buffer destruction. A
quota covering both native head buffers and content resources would change
the accounting policy. This follow-up changes test coverage only.

## Authenticated bar on the selected AMD render node, December 9

The installed proof host isolated the selected render node, then refused
the installed bar at authentication. It had reserved a descriptor launch
and supplied a namespace ID from an empty registry. Sophia `f30275adf`
creates the confined namespace and lets the operator select the production
bar launch identity. The descriptor remains the default. The integration
verifier at niltempus `2fa43b7` requires the revision 10 owned-ring
contract and the sole launch-auth socket for this case. Its original
revision 6 mode still requires the historical descriptor inventory.

On crunch, the signed-source debug host and the installed release's Lom
rendered two 256×24 frames, 24,576 bytes each. The child saw only
`renderD129` (226:129), with no input or display socket. The parent bound
the same observation, grant and device to the protected process. RADV
reported the matching integrated Vulkan adapter at PCI `0000:16:00.0`.
The image named by the running kernel's boot command line matched the
`vmlinuz` member of the cached Void `linux6.18-6.18.65_1` package by SHA-256.
Bubblewrap was 0.13.1.

The first outcome was synthetic presentation. The second was a deliberate
renderer refusal. Lom exited and backing reached zero. The explicit legacy
frame-protocol selection exercised revision 10. The probe neither drives
the daily revision 13 schedule nor acquires DRM master. Receipts, binary
digests and command are under `~/.local/state/t331/t097-current-cH8bRTGZ/`,
with the final-head run in `bar03/`.

The device-hidden budget control kept 28 MiB charged after disconnect,
refused a replacement that could not fit, and admitted the fit only after
a source consumer released its lease. The Session reconnect controls used
production component service with supplied backend completions. The output
topology suite supplied connector facts. Those controls establish three
parts of the transition independently.

On the final tree, the focused CLI, Session, budget, reconnect and topology
suites passed 161 tests with two ignored. The integration verifier's offline
gate passed. The default workspace run reported seven failures, all in the
C and Rust desktop SDK snapshot targets. The canonical check stopped on the
C copy of `sophia-control-ring.md`. Both pinned copies lack the revision 13
mapped-control paragraph already present on `003088221`. The proof change
did not modify either SDK, the contract or the snapshot checks.

The outstanding hardware gate needs one causal trace. On an isolated KMS
output, record the old bar grant, resource, submitted native owner/frame and
head generation. With the old frame still held, exhaust the budget and
observe a further request refused while the accepted frame stays charged.
Revoke the grant. Record its charge immediately before and after the exact
kernel completion that releases the last holder, and establish that the same
bytes become available once. For t100, carry the neighbor and replacement
grant identities through output removal and return. Require the neighbor to
keep making progress and the successor to start with a fresh grant. The
existing contained host supplies its own completions, so rerunning it cannot
supply either hardware exit.

## Live bar observations, December 8

On the active crunch release `niltempus-5eb16ce4039a46465c35`, the bar
negotiated a direct grant for device 226:129. Its executable digest matched
the release. At the time of observation the host had two card nodes and two
render nodes. The bar's mount namespace exposed only `renderD129` under
`/dev/dri` and had no `/dev/input` tree. Its three open DRM descriptors all
named that render node. Their DRM fdinfo records independently named amdgpu
and PCI device `0000:16:00.0`, matching sysfs. This was a
post-launch observation of the existing session.

For the first 256 bar generations in connection and content-grant epoch 1,
each prepared and presented byte total equalled staging plus resident plus
retiring bytes. All 256 bindings matched distinct kernel-timestamped native
frames on output 1. At presentation 254 generations had a nonzero retirement
charge. The peak observed backing was 368,640 bytes. Generation numbers can
recur on a new connection, and a generation can bind to another native frame
on repaint. Keep the join scoped to the grant and retain the native frame
identity when following an allocation's final release.

The running kernel was `6.18.65_1`, the installed Void kernel package was
`6.18.67_1`, and Bubblewrap was 0.13.1. The September proof package pins
different versions and selects the other GPU, at PCI `0000:03:00.0`.
The installed CLI's current `shell-gpu-content-proof` entry point refused
an unarmed invocation with devices hidden. Rebuild the proof request for
this interface and the granted GPU. For the contained proof, qualify the actual running
kernel and binaries, record the selected Vulkan adapter before rendering,
and follow a charged allocation across revocation through exact native
retirement and reclamation. Exhaust the bounded backing budget while an older
frame is held and check that already accepted work survives. The existing
desktop supplied normal-operation observations only. The scripts and numeric
receipts are in `~/.local/state/t331/producer-hints-pcQcIFLF/live-{gpu,backing}.*`.

## Evidence reconciliation

| Exit | Reusable evidence | Limit or remaining check |
| --- | --- | --- |
| Explicit default-denied policy and old quota migration | Existing config policy, typed `ShellGpuLaunchPolicy`, exact inode/device handoff and GPU model | Current focused checks pin the implementation; permission is not a VRAM quota |
| Selected adapter and real rendered bytes | Retained September 18 preflight, exact DRM identity and two nonuniform Vulkan outputs | Evidence belongs to those exact binaries and driver |
| Exclusion | Retained Lom record observed exactly one DRM entry | It did not observe every named input/display path or inherited descriptor |
| Resource credit | Held render lease survives disconnect; dropping it permits zero resource/backing credit | First Presented was synthetic; no physical native frame retired |
| Production retirement | Existing component/backend controls exercise real owners with simulated completion | No simulated completion establishes a physical KMS result |
| Kernel prerequisites | Current package/kernel/config inventory and real harmless protected-child launch | No custom GPU-quota kernel patch is required; inventory is not cryptographic attestation of the running kernel |

The retained preflight is
`sophia/.artifacts/lom-panel-native/20260918T170952Z/gpu-content`.
Its manifest pins Sophia `4049fea8f265e50ae6f72976e011f68231e72e50`
(binary SHA256 `492698b92eaf6229cc624030e2f1c7f749794379f2ee1a139d43a3dcb31d0234`)
and Lom `2b791037887ec75b31fa67265f6b41b008a458fe`
(binary `48f85c5c3d6b5c6bc55a371406b5b6b125d231cf242ab4cfb9c4cce5edec1919`).
The Minimal config hash is
`a0c88fc211df32888b8ec19df06dd839f925adcbdb5e0fc7a73b71a22db754fa`.
The current legacy-mode verifier accepts the retained schema-2 log.

That log reports RADV on RX 7900 GRE, PCI `0000:03:00.0`, vendor/device
`1002:744c`, exact DRM `226:128`, and only `renderD128` in the private DRI
inventory. It contains two 24,576-byte 256-by-24 nonuniform renders. The first
completion is expressly `presented_synthetic`; the second is RendererFailed 9.
The runner retains a source lease through disconnect, then drops it and checks
both source and resource-backing credit reach zero. Later session failures do
not undo these narrow successful measurements. They also do not convert this
preflight into native-session acceptance.
The old parent's discovery API also opened other render devices on the seat;
the retained child observations are not evidence of selected-only parent access.

## Current proof boundary

The proof still uses the production `ProtectionDomainSpec`, GPU policy,
`ProcessSupervisor`, protected-peer authentication and shell content transport.
Only the isolated proof starts the CLI's observation mode before Lom. After
bounded checks, `Command::exec` replaces that observer with the pinned client,
preserving PID, namespace and grant. No normal session path, backend API, wire
format, device-negotiation owner or scheduler changes.

The observer checks the selected character device's actual `dev_t`, exactly
one DRI entry, absence of `/dev/input`, `/tmp/.X11-unix` and `/run/user`, and
absence of DISPLAY, XAUTHORITY, WAYLAND_DISPLAY and WAYLAND_SOCKET. Recursive
device and inherited-descriptor inventories each have a 64-entry bound.
Extra hardware devices, block devices and inherited sockets refuse. Standard
null/zero/full/random/urandom pseudo-devices are allowed; the private device
inventory additionally permits the standard tty/ptmx pseudo-devices. Inherited
tty/ptmx descriptors are not allowed. These allowances do not grow for fixtures.
The `inherited_devices=none` record means no nonstandard/hardware device, not
absence of the permitted stdin null descriptor.
Descriptor classification uses file type: anonymous-inode objects such as
dma-buf, sync_file, drm_syncobj, eventfd, pidfd and memfd are not classified by
this check. It does not establish absence of inherited GPU objects. Protection
builder inheritance remains a separate mechanism and control.

The observation is not admission authority. A fresh random observation ID is
correlation data. The parent emits a matching binding only after the existing
protected peer is authorized and negotiation succeeds; that binding names its
host peer/supervisor PIDs, device and grant epoch. The verifier's
evidence for those host PIDs is the parent record's position after authorization,
not an independent correlation with the child's namespace PID. The verifier's
`--require-domain` mode requires exactly one observation and one matching parent
binding, alongside the existing actual Lom adapter and completion records.
Grant environment alone cannot satisfy this evidence path. The checks describe
the enumerated resources at exec, not all future driver behavior. Sysfs,
other filesystem and network containment continue to come from the production
domain contract and its focused controls; the `/dev` inventory is not an
exhaustive access-exclusion proof.

`SOPHIA_LOM_GPU_EXPECTED_DEVICE=226:128@0000:03:00.0` additionally refuses a
different selected identity before launching the child. The proof parent uses
`snapshot_seat_render_inventory`, the existing metadata-only inventory, rather
than the API that opens every render device on the seat. It selects the exact
node, revalidates node identity and
one-device sysfs projection, and carries its validated inode/device identity
into the launcher. This narrows replacement races; it does not atomically pin
all hotplug transitions.

The old shell build launcher is not the proposed entrypoint: its target-directory
and worktree `.git` assumptions remain outside this slice. The reviewed command
uses copied, checksummed prebuilt binaries directly. A new observation is
required for the new gate; the historical log is not rewritten or reclassified.

## Prerequisites and accounting limits

Read-only inventory reports Void Linux, kernel `6.18.52_1`, installed package
`linux6.18-6.18.52_1` / source revision `a52dd0f42ba`, bubblewrap 0.13.0,
kernel taint 0, user namespaces available, the standard namespace/cgroup config
options enabled, and DRM/AMDGPU modules configured. `prerequisites.json` retains
exact values and the installed kernel-config checksum. Actual protected-child
controls exercise these standard mechanisms without a GPU. This is not an
attestation that no local kernel bytes changed; other driver combinations remain
untested.

The existing GPU model proves logical grant freshness and current authority in
its finite model. Its Stop transition is not a promise that a blocked kernel
returns. Source/resource backing is conservative per accepted resource; copied
head buffers and driver VRAM are different owners. Neither the isolated
RendererFailed release nor the component fixture's simulated retirement can
close the outstanding physical native-retirement exit.

## Validation and proposed execution

Worktree evidence lives in `sophia-borders/.artifacts/t097-audit`. Current baseline
checks pass: ten GPU policy/projection tests, ten protection controls and fourteen
resource-accounting controls. The pinned `ShellGpuLaunchAdmission` model passes;
its two deliberate faults violate ActiveGrantNamesCurrentAuthority and FreshGrantEpoch as
expected. The existing verifier corpus passes, and the original CLI refuses an
unarmed invocation without accessing a device.

New controls cover a real protected harmless child using `/dev/null` as a fake
selected character device, then exec of a marker client. Extra/missing DRM,
input/display paths, display environment, wrong device identity and an oversized
inventory prevent exec. A direct invocation with grant environment alone is
refused. Supplied descriptor-directory controls check socket rejection and the
exact inventory bound. These controls do not claim a Lom/GPU process ran.
Compiled negatives bypass device observation or permit an inherited socket;
both fail their intended assertions. Verifier mutations exercise missing,
duplicate and mismatched parent/child records.

Before the metadata-only inventory correction and CLI domain extraction, full
CLI/Session all-feature suites passed 1,033 tests with 41 ignored; their default
suites passed 359 with 21 ignored. Both had zero failures. After that correction,
five focused Session controls, the protected CLI fixture, default all-target
compilation, strict all-feature/all-target Clippy and the verifier corpus pass.
The inventory check in that focused run matched source text, not hardware
syscalls. Integration removes that check because it repeats the implementation;
the metadata-only call boundary is established by source review. The behavioral
identity and protected-child controls remain. Three profile permission/migration
controls pass. Formatting, whitespace,
metadata and layout pass. The initial layout failure (test cfg placement and
the CLI file crossing its ceiling) is retained; no debt limit was raised.

Exact source, binary, config and command identities accompany the signed
candidate evidence. Main integration and hardware execution are separate gates.

The proposed outer wall deadline is 30 seconds with a five-second forced-stop
grace; the internal content loop has a 15-second deadline after negotiation,
which itself is bounded. `ProcessSupervisor::Drop` requests termination and
polls reaping, but can remain blocked by an uninterruptible kernel task. A timeout
is a failed proof with potentially unresolved cleanup, never a success or a
claim that kernel/VRAM resources were forcibly freed. Keep the process identities
and logs for operator inspection. No main compositor, TTY, KMS card or input
seat takeover is part of this command.

Signed candidate `ff2cb23857c413cd87000da346a4d5f65e03fd4e` supplies the reviewed,
unexecuted script at
`~/.local/state/sophia/development-evidence/t097-ff2cb238/run-proof.sh`.
That immutable 58-file bundle's `SHA256SUMS` digest is
`3e7e9ce4e1cadede868dc86144a25dfb2a537b1ec24b67d643be67a08388bf6d`;
the integration review independently verified every entry. It pins CLI SHA256
`4271958561552deefe89f3c09c2cd4f2a4ed8f4c19267121876ce2175480535c`,
Lom `ad349869a8ce3f9eff77c6b91465b80cb54198b6` executable
`f071f8be5ab426c907bca99a2d99ad90ff2198b06bc46a7b611c5ac80ed9be73`,
the Minimal config above, kernel `6.18.52_1` and bubblewrap `0.13.0`.
The script clears live-display and smoke variables, redirects stdin to null and both
stdout/stderr to the evidence log (never a terminal), uses the
explicit device expectation, pins both binaries and the Minimal config, and
requires the domain-aware verifier. Physical execution still requires separate
authorization. Broader t097 retirement evidence and all other task exits remain
open.

## Gate stdin correction, 2026-10-07

Two final t309 gates on `9836aadd1` failed the valid case of
`protected_proof_exec_checks_exclusions_before_releasing_the_client`. Both
recorded socket stdin and the exact refusal, "GPU proof inherited a socket or
unrelated device". The initial explanation of load sensitivity was withdrawn.
The same frozen test and CLI then passed with null stdin, failed with socket
stdin, and passed with null stdin again, with devices hidden in every arm.
This reproduces the inherited-stdio mechanism identified earlier in
`t306-01/50-fd-refusal`; the older runs without recorded stdin remain separately
qualified evidence.

The narrow repair from unpublished `cb42e3244` is now carried by `9b3922d59`
on top of the accepted t309 integration. The fixture declares its standard
descriptors, and `xtask` gives the workspace test child null stdin. A regression
re-executes under socket stdin: a proof with declared stdio runs its client;
one that explicitly inherits the socket is refused before its client runs.
Production defaults and descriptor inspection are unchanged.

The complete repaired proof test binary passed when launched directly with
socket stdin. The full isolated `cargo xtask check` also passed on `9b3922d59`,
with socket stdin deliberately supplied and attested at the gate entry.
Evidence is retained in `development-evidence/gate-stdio-isolation-01`:
`RED-IDENTITIES.json`, `RED-RESULTS.json`, `GREEN-IDENTITIES.json`,
`green-socket.log`, `gate.log` and `RESULT.json`.

The two t309 red gates stay red. Its third gate passed on the unchanged t309
source with explicitly null stdin, recorded as a corrected recipe in
`t309-startup-refusal-01/final/RUN3-RECIPE.txt`; t309 was then published as
`9836aadd1`. This follow-up makes the fixture independent of that launcher
choice. No GPU, native session, install or physical acceptance was performed,
and this repair does not close t306 or t307.

## Connections

- [GPU permission decision](../decisions/mn4mzcnf-separate-shell-presentation-from-gpu-execution-permission.md): explicit execution permission is independent of content and hard quotas.
- [Critical path](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t097): owns the acceptance exits.
- [Reconnect investigation](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md): retained source credit and simulated production-owner retirement remain distinct.
