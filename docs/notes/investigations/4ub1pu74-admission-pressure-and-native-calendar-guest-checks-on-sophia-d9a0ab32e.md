---
id: 4ub1pu74
date: 2026-12-25
kind: investigation
status: investigating
tags: [investigation]
---
# Admission pressure and native calendar guest checks on Sophia d9a0ab32e

## Release and scope

The signed package record on Crunch is
`~/.local/state/t331/t407-calendar.p67oITE8` (SHA256SUMS prefix
`f08e57587bda`). The machine-local integration lock at `74e7ef4` built
`niltempus-18350509e9db410207ef` from Sophia `d9a0ab32e`, Hagia
`d045bf3`, Narthex `0d960d7`, Lom `2338b8a`, Bemenu `f494e88` and Kleis
`192c6cb43`. The program hashes for Hagia, Narthex and Kleis match the
[earlier candidate](pyoghtg5-guest-evidence-for-descriptor-recovery-and-the-two-component-desktop-on-sophia-59997fe69.md).
The guest for each trial was disposable. All input was scripted. The signed guest record in the same directory
has GUEST.SHA256SUMS prefix `3e34aa02c710`.

## Hidden windows (t407)

The old release held every update to a window waiting for admission.
A tab without a placement can keep drawing indefinitely. Its draws
exhausted the 256 entries shared by the session. One waiting window
suffices in the layout test. The old two-output guest control `pc1` on
`niltempus-c1f3bb4fc7107d1c0c85` ended the owner loop before any of
the three terminals finished drawing.

The [admission rule](../../dod.md) now folds compatible standalone CPU
updates as they arrive, keeping the exact snapshot a pending layout has
already staged. Work that cannot fold has a limit of 64 groups per
surface and 256 in total. Withdrawing the affected admission preserves
the obligations of every Present. A surface in a shared atomic group
can therefore leave with another surface. The limits bound entries.
They do not impose a separate aggregate byte quota.

A second error appeared when following a superseded software Present
through Session into the renderer. The old handoff lost the superseded
state. Test revision `370487a13` committed the withdrawn pixels. With the
flag carried through, the backend separates the group before stream
admission, settles it after resource registration and issues one Skip
and one Idle. The CPU, GPU and direct batch entry points are exercised
with no real display. The tests also cover a staged draw, a bad patch,
atomic groups, pressure during removal and a full control queue. The
seeded test runs 100 sequences of 800 events. It checks admission and
settlement without layout commits.

## Simultaneous startup

Guest records live under
`~/.local/state/t331/t018-matrix-rehearsal.XQQWzYeh/native` on Crunch.
The ten candidate trials `pn1` through `pn10` used frame-tree, virtual
2560×1440 and 1920×1080 heads, and three terminals starting together.
Each printed 400 numbered lines, filled the terminal in its own colour
and reported completion. The driver selected each tab, checked which
terminal received Enter, then sampled the centre of a composed image.

All ten sessions exited normally. Nine passed the complete check.
In `pn8`, the first two centre samples were white. Both expected fills
were present at x=3…482, y=1119…1430, within a 480×312 rectangle. This is
consistent with a fill in the original 80×24 cells before a resize.
The first logged frontend configuration for each of these two surfaces
followed the corresponding reveal click. The drawing receipts preceded
both clicks. There is no terminal-size measurement from that draw. Retain the
failure. Only 2, 9 and 2 backing selections were logged for the three
surfaces in that run, so it also lacks the sustained waiting seen in
the other nine trials.

A separate diagnostic, `pd1` on driver `e50eaed`, filled the terminals
immediately. All three reported 24 rows by 80 columns before filling and
108 by 425 after reveal. All three centre samples were white. An independent
scan of 15 saved captures found exactly 149,682 pixels of the expected
colour in each of those windows and in both affected `pn8` windows.
The small fills were at the top in `pd1` and the bottom after scrolling in
`pn8`. The driver's fixed bottom sample therefore missed the `pd1` fills.
The remaining ten captures from `pn1`, `pn8`, `pn9` and `ps1` each contained
3,580,122 matching pixels and passed at the centre.

This reproduces the effect of drawing before the first resize. The centre
of the enlarged terminal lies outside the original cells. It supports
that explanation for `pn8` without establishing its unrecorded size.
Both failed assertions stand. The nine simultaneous runs with sustained
drawing each passed the original check on all three tabs.

In `pn1` the two busy surfaces registered 1,761 and 1,763 backing
selections. The session committed 2,538 single-surface layouts with
zero moves and configure deliveries. These are separate counts. In
`wm/layout/authority_observation.rs`, a fresh selected candidate with
an eligible extent can request relayout even when its size is unchanged,
unless a pending layout already owns that size. The owner loop in
`wm_phase.rs` queues that work to recover first frames and late pixels.
Coalescing backing updates leaves this recovery path intact. A change
to suppress repeated layout work would need to distinguish an omitted
tab from a surface waiting for its first frame or an extent change.

The `ps1` control waited for a receipt from each terminal before
releasing any of the drawing loops. All three measured 108 rows and
425 columns at fill time. Each tab showed the final colour at both the
centre and the additional sample inside the original cell area. This
control had three single-surface commits without moves or configuration
deliveries. The extra size and cell sample are diagnostics introduced
for this control. They were absent from the earlier trials.

The signed driver at integration repository revision `c9a8df7`
records both forms of the test. A 400-line loop describes application
writes. The visual selection counts come from the Session console.
They do not count distinct retired frames or prove a total memory
bound. Test-only revision `e2c6ac44f` checks for exactly two retained groups
after each draw across 400 updates per window. It verifies both patched
rows and the unchanged pixels as well as the selected transaction IDs.
Bean ran that test separately. The packaged revision passed all 99
selected Session cases and the full `cargo xtask check` on Bean.
That machine had no display device for direct scanout or pixel checks.

## Descriptor reference (t039, t101)

In `ref10` the wrapper launched a separate reference profile using
Narthex and no Lom or Bemenu. The profile started the terminals
sequentially. The shell negotiated revision 8, restarted after the first
visible switcher and reconnected at epoch 2. The original process was
gone. The stale click caused no activation. Reopening the switcher
and clicking Right produced broker validation and admission of
activation 4, focus commit 17, application of that transaction to
surface 4194316 and a Right receipt. Third had focus before the click.
Both heads completed and the session logged out cleanly.

The checker binds executable hashes and distinct mount namespaces
across roles at each observation. It does not require namespace numbers
to differ across restarts. Six changes to copied evidence each failed
verification, covering the inert click, validation, epoch, old peer,
terminal receipt and Narthex path. The WM protocol directory is
unchanged from `59997fe69`. Schema inspection and process separation
do not constitute a capture of WM traffic. These are software-path
observations using QEMU and synthetic input. They leave the installed
reference login and actual device checks open.

## Panel and calendar (t081, t099, t101)

On the same package, the two isolated guests in
`~/.local/state/t331/t081-guest-captures` used two 1280×800 outputs
and CPU drawing. The signed `COMPONENTS.SHA256SUMS` in the package
record (prefix `092f8d5b8cfd`) binds their evidence, the resize
diagnostic, the pixel recount and the earlier Bean and guest records.

* `workload/boot1` completed 40 calibration clicks, 40 seconds of
  interaction and 20 seconds idle. All 60 workspace changes and two
  launcher opens succeeded. The bar peaked at 491,520 bytes of presented
  storage. Closed Bemenu recorded zero idle context switches per second,
  down from about 20 in the earlier guest. The native limit remains 20.
* `captures/boot2` verified six A/B/A empty-workspace captures. On each
  output the pixel immediately left of the clock did nothing. Both clock
  edges opened the calendar at x=858…1197. Previous and next restored the
  original month image. Close and reopen worked. Clicking a workspace
  button dismissed the calendar, then a second click switched workspaces.
  The journal supplies action receipts. Dismissal is inferred from the
  consumed event number and the observed state. The capture recipe
  reported colour summaries through untrusted output.

Both functional checks passed. Both strict checks stopped at the denied
bar GPU permission. The short workload also exempts guest timings, CPU
and wakeups from scoring. Neither boot exercised PAM, the installed
wrapper, real display widths or the 30-minute budget. Both logout replies
were unknown, followed by recorded logout and exit zero. In the capture
guest Lom reported PeerClosed during shutdown and exited as a failure.

### Lom exit during logout

The binary journal in `captures/boot2` records completed logout at
62,361 ms, slot 0 reaped with `exit=failure` at 62,435 ms and quiescent
components and cleanup at 62,458 ms. The process exit row timestamps
reaping. The console contains `indicator receive failed: PeerClosed`.
The earlier `t081-guest-8b0aa4ac/boot4` shows the same sequence on Lom
`dd1f45a`, before the calendar change. In `workload/boot1` and the earlier
`boot5`, both slots instead reported `exit=signal` after completed logout.
All four journals record quiescent component shutdown.

At Sophia `d9a0ab32e`, `ShellComponentProcesses::request_stop` in
`crates/sophia-session/src/shell_component_processes.rs` closes the
connection before requesting process termination. Lom can therefore see
the closed endpoint and exit before the wrapper receives the stop signal.
The journal timestamps neither operation, so this ordering between
processes is inferred. A client sees the same error on unexpected
disconnect. Keep the client error and the acceptance checks unchanged.
The completed logout, quiescent shutdown and clean session outcome
support treating this specific exit as teardown. A mid-session exit
still needs separate recovery evidence.

## Installed descriptor recovery (t039 and t101)

Crunch selected the signed release above, keeping
`niltempus-e0c40c629c30d0563944` as the whole-release rollback. The
signed `REFERENCE.SHA256SUMS` (prefix `8466f2120a28`) in the package
record binds the installed results, controls and original inputs. The
first attempt stopped before input because the staged driver lacked
an imported module. The fresh bundle passed isolated imports before
the next visit. Neither attempt changed the installed profiles.

On December 25, `t039-reference-tty4.fuYLwk` ran a separate PAM login
on tty4 with the release wrapper, native scanout and Narthex alone.
The reference profile (SHA256 prefix `43775fb50357`) used DP-2 at
2560×1440 scale 1 and HDMI-A-2 at 1920×1080 scale 2. The daily component
profile uses scale 1 on both. The terminal clients were synthetic.

* Narthex negotiated revision 8 at epoch 1. The proof restart revoked
  the connection with its first visible switcher retained. The first
  peer was gone and a different signed Narthex process authenticated
  at epoch 2. Clicking the old switcher admitted no action and Third
  kept keyboard focus.
* The two switcher presentations had epochs 33 and 37. On reopening,
  the broker validated activation 4, Session admitted it and Hagia
  committed focus transaction 17. Session applied it to surface 4194316.
  Right alone received the following Enter.
* Hagia stayed at WM epoch 1. Its executable and the broker and shell
  executables matched the release on both observations. All three roles
  had distinct mount namespaces. The unchanged WM schema and the passing
  Bean tests `wm_manage_request_contains_only_blind_policy_data` and
  `wm_cannot_share_a_domain_with_metadata_roles` establish the metadata
  boundary alongside those live observations. There was no packet capture.
* Both native heads reported completion, both metadata roles stopped,
  Session exited zero, and PAM restored tty4 without residual processes.
  The checker rejected six altered copies covering the stale click,
  validation, epoch, peer retirement, terminal receipt and shell path.

This completes the descriptor lifecycle and supplies the independent
Narthex rollback observation. Virtual input does not verify physical
buttons, keys or display pixels.

## Component catalog after reload (t101 and t408)

The first component attempt could not inspect the protected login helper.
The driver at `3a1e3cf` excluded that helper while retaining executable
identity checks. In `visits.kGJ4u8EG/component`, Lom negotiated revision
13 with direct GPU and Bemenu revision 10 without GPU. The terminal
shortcut produced the before receipt, then the after receipt after
launch generation 2. The second client retained focus after dismissal
and launcher replacement. The first launcher retired at epoch 2 and
its replacement connected at epoch 3. Catalog launch transaction 1 then
started a third terminal with the before recipe. The driver expected
after and stopped. The receipt mismatch preceded any check of that
terminal's focus. Cleanup succeeded. Keep this visit failed.

Session built catalog generation 1 once. In `component_catalog.rs`,
`visit_scan` returns when the snapshot already exists. The worker owns
the registered commands captured at startup. The connected execution
path passes the catalog command to the spawner. Replacing the launcher
does not refresh the snapshot. The next recovery fixture gives the
launcher a separate unchanged command so its receipt cannot be confused
with either shortcut generation. That fixture cannot decide the reload
contract for a shared entry.

## Installed component visits on December 25

The signed `INITIAL-HARDWARE.SHA256SUMS` file (prefix `9c8d2a166380`) in
the release record covers `visits.gZ4WtjUy`, including the workload's
separate Session journal. Each isolated tty4 login returned the terminal
and left no processes behind. The visits used virtual input on DP-2 at
2560×1440, 120 Hz and HDMI-A-2 at 1920×1080, 60 Hz, both at scale 1.

* **Capture passed.** The capture profile (`ab44cc30d67d`) kept the
  direct GPU bar and omitted the launcher. On both outputs, the active
  highlight moved from slot 0 to 1 and back. All six composed images
  were black below the panel. Both clock edges opened the calendar.
  The pixel immediately to the left did nothing. Previous, next and
  close worked. An outside click dismissed the calendar without switching
  workspaces and the same click then switched. The journal establishes
  actions. Appearance comes from a pixel reducer through the untrusted
  console. This does not test the physical display.
* **Component recovery failed.** Lom negotiated epochs 1, 4, 6 and 8
  with direct GPU access at revision 13. Bemenu negotiated epochs 2, 3,
  5 and 7 with GPU access denied at revision 10. Peak backing stayed at
  860,160 and 819,200 bytes respectively. The driver could not establish
  the final Lom process identity. A test reproduced the lookup failure
  when a worker vanished between listing its thread and reading its
  children. The run did not record which thread, if any, disappeared.
  The Hagia restart step was never reached.
* **Navigation failed.** Returning from an empty workspace committed
  transaction 17 to the first terminal, which received the line. The
  driver expected the second. Hagia's scroller selects the first eligible
  window when this view has no focused ordinary window. The output and
  overview steps were never reached.
* **The workload stopped early.** The first 240 workspace actions
  matched their receipts and committed. ACK p95 was 1,234 µs and the
  maximum was 1,298 µs. All 22 launcher openings in that block reached
  the expected output. During the first idle block the journal recorded
  pointer transitions while the driver sent no input. It does not
  identify the source. The driver retained its previous coordinates.
  The next 200 scripted clicks issued 50 clock actions on output 2
  and no workspace actions. All 22 subsequent launcher openings were on
  output 2. The driver stopped at the block boundary and Session
  confirmed logout. These partial measurements cannot qualify a soak.

## X text after a resize

In the t018 guest trials `ft5`, `nt1` and `ft6-1x`, xterm exited on
BadWindow from ImageText8 immediately after a shrink. The last trial
used scale 1 on both heads. The rejected requests did not log their
coordinates. A wire test at `ffa138dce` reproduced that error by
drawing to the old cursor row of a valid child after reducing its
height from 80 to 40. The old draw path tried to export a patch for
an empty intersection. The fix at `f8fef6d63` clips the logical cells
and glyph bounds before rasterization. Fully clipped text produces
no update. The partial draw at `5d7917996` produces exactly 6×6 damage.

Bean passed the X authority suite, Clippy, formatting and layout.
The first workspace check failed at the vendored C portal test's
child exit assertion. The unchanged workspace passed on repeat and
the same portal test passed 30 isolated runs. Its first failure is
unexplained. The installed release predates this fix. Repeating the
failed guest scenes still requires a new build.

## Installed retry and image rejection

The signed `RETRY-HARDWARE.SHA256SUMS` file (prefix `8755b5e873c9`)
covers `visits.AGGmKuHY` with integration probes at `f215dc5`. The
installed release and budgets stayed fixed. All three visits failed.
All three returned tty4 without residual processes.

* Component recovery completed all six deliberate replacements and
  eight launcher openings. Hagia restarted at epoch 2 with its layout
  preserved. The 14 terminal receipts include the focus checks after
  restart. The driver reached logout, where `sophia msg` exited 2.
  Session completed logout in 104 ms, components stopped quiescently
  and the wrapper reported exit 0. The driver raised before parsing
  the response, so the exact reply was lost. Probe `814ccea` reads the
  JSON on stderr and distinguishes an unknown outcome from a refusal.
  It also requires one completed logout, clean exit and terminal return.
  That correction has only had offline checks.
* Navigation exercised all 16 steps including empty views, both
  outputs and overview selection and cancellation. At the final
  connection check the driver found a second bar negotiation. Lom
  reported `image resource was rejected: 1` during startup, after its
  first two panels had appeared. Session retired epoch 1 and opened
  epoch 3 before the first terminal opened. Keep the continuity check.
* The workload reset the pointer after waits, outside the timed
  blocks. The first 440 workspace clicks had ACK p50/p95/p99 of
  1,203/1,229/1,247 µs and maximum 1,362 µs. All 44 launcher openings
  reached the expected output in 37 ms or less. Two 400 s interaction
  blocks and two 200 s idle blocks completed. Two more clicks were
  recorded in the third interaction block. All 442 clicks join to
  acknowledged, admitted and committed workspace changes.
* The workload journal shows event 459 on bar epoch 1 committed via
  transaction 551. At sequence 29843 the bar disconnected. Sequences
  29845 and 29846 show exit and retirement. At 29853 a new bar
  negotiated epoch 3, about 1.06 s after disconnection. The last click
  used epoch 3 and event 1. The sampler correctly failed when the
  original Lom process disappeared. The host recorded completed logout
  and Session exited zero. The visit lasted about 22 min 40 s.

The console in both failed sessions names reason 1, shell
`ContentReason::Stale`. Lom treats it as fatal in
`advance_image_offered`. The evidence does not distinguish which
server check produced that reason. This is a live failure, separate
from a peer closure during logout. Neither the replacement nor partial
latencies establish an uninterrupted soak.
