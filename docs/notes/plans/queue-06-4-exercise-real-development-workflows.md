---
id: queue-06
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# 4. Exercise real development workflows

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-02-cp-14-3-development-session-readiness-and-milestone-14-c.md).



## t017

Use terminal editing/building and Firefox for real work; verify clipboard
transfer in both directions, keyboard shortcuts, focus, resize/move, workspace
navigation, and both monitors.


## t018

Complete the [physical tab acceptance](../../tabbed-layouts.md#verification-and-operator-acceptance)
for frame-tree/Notion and i3/split-tree: empty/nested groups, hidden-member
activation, shell recovery, title changes, fullscreen, and floating occlusion.
The layout fixtures cover the tab implementation. The operator checks below remain open.
The [September 25 evidence review](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#tabs-reference-shell-and-component-desktop)
maps the separate Narthex reference run and the current component-desktop
limitation; it does not claim the physical matrix was executed.

### Tab checks

- **Software.** Record group membership, focus, presented tab actions,
  refusal of stale actions after title changes or shell restart, and bar
  suppression in fullscreen. Freeze Sophia, Hagia and Narthex across layouts.
  The [disposable probe](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#disposable-tab-probe-2026-12-24)
  now shows membership and selection across a refused command. All four
  tab commands were rejected. The [guest shortcut checks](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#tab-switches-through-hagia-on-2026-12-24)
  showed keyboard switching and delivery to each selected terminal on
  all four layouts after dismissal of the startup reference sheet.
  The [pointer guests](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#tab-clicks-through-narthex-on-2026-12-24)
  exercised hidden-member clicks in all four layouts on the first output.
  Use a release containing both `de56bd5fc` and `075e7aed3` for the
  installed check and exercise the other output and scale as well.
  The [held-press checks](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#holding-a-tab-press-across-replacement-on-2026-12-24)
covered shell replacement and title changes on both the pressed tab
and its sibling on frame-tree.
  The [fullscreen guests](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#fullscreen-tab-routing-on-2026-12-24)
  showed application clicks during fullscreen and tab clicks after
  restoration in all four layouts. Check the pixels on the release.
  The [second-output guests](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#second-output-and-floating-occlusion-on-2026-12-24)
  covered all four layouts at one scale and full floating occlusion
  in frame-tree. The [scale control](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#second-output-scale-control-on-2026-12-24)
  distinguished the two configurations in split-tree. Neither run
  recorded the applied scale. [Backend and Session tests](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#tab-coverage-between-frames-on-2026-12-24)
  cover partial occlusion and the wait for the uncovered frame.
  Use a release containing `dc0961b5d` for the installed check.
  Include empty and nested groups, movement and resizing.
  The single-application input grant ends when a second window appears.
- **Physical.** One agent-driven run on the installed signed release can
  cover all four layouts. Capture results for each layout in the
  [release visit](queue-16-portals-and-confined-applications.md#one-release-visit).
  Check bar pixels, pointer alignment with tabs, both outputs and scales,
  floating occlusion, native retirement and logout. Use the installed
  release's admitted controls for multiple windows. Record any missing
  operation as a gap. Optional watching can confirm panel output.

### Hardware result on 2026-12-26

One agent-driven run on Crunch passed all four layouts on two real
monitors: DP-2 at 2560x1440 and scale 1, HDMI-A-2 at 1920x1080 and
scale 2. The release was `niltempus-9ced241eaa24d4815573`, installed as
current, whose manifest binds signed Sophia `1d675a990` and signed
integration commit `0704b28`. The run pinned 21 files by hash before it
started.

| Layout | Steps passed | Failed |
|---|---|---|
| frame-tree | 18 | 0 |
| notion | 18 | 0 |
| i3 | 19 | 0 |
| split-tree | 19 | 0 |

Each layout ran the group, tab, title, fullscreen and floating steps on
the first output, sent every window to the second, and repeated tabs,
fullscreen, floating and the Narthex restart there before logging out.
frame-tree and notion also split, resized, emptied, moved and rejoined
a group; i3 and split-tree also split, moved, resized and nested
groups. The tab steps
click every tab at its centre and both edges and check the pixels
shown. No X error was logged, teardown left no process, and the login
prompt returned. niltempus watched both screens and reported that they
looked good. Evidence: `~/.local/state/t331/t018-hardware-tty4.I105lY`.

The first hardware run, on the release built from `55cd18cb2`, failed
in all four layouts ([t419](queue-13-authority-and-lifecycle-hardening.md#t419)).
It stays a failure; the fix is [t418](queue-13-authority-and-lifecycle-hardening.md#t418).

A control shows the driver's checks are not empty. In a guest on the
same release, with the keys of the hand-over step withheld, that step
failed, the next was not run, and the summary reported one failure
(`c1-skip-hand-over-frame-tree` under
`~/.local/state/t331/t018-matrix-rehearsal.XQQWzYeh/native`).

Gaps. Keys and pointer were injected through uinput, so the run proves
the software path only; a physical keyboard, pointer and cable stay on
the release checklist. The workload session was not part of the
hardware run; it passed twice in the guest. The control ran in a guest,
not on hardware.

## t019

Observe idle, VT resume, and normal logout during actual use. Turn any
blocking failure into the next concrete repair task within this stage; retain
its evidence, add a focused regression where feasible, and recheck the affected
workflow after correction. The [status-1 logout investigation](../investigations/64o6l37g-normal-logout-reports-failure-after-x-protocol-errors.md)
retains physical acceptance of the logout repair on installed `8921174c`: exit
status zero with ten protocol refusals preserved and successful TTY recovery.
The subsequent
[runtime crash investigation](../investigations/fltuldiq-runtime-session-crash-retains-no-specific-cause.md)
tracks a separate owner-loop failure whose specific cause is not yet known.


Exit: every listed workflow has retained observations, with no unresolved
failures preventing those tasks or safe recovery. Unrecoverable sessions, lost
input, application-blocking failures, visible corruption, undrained work, and
unbounded resource growth are blockers. Longer sessions are useful evidence,
not mandatory hour/day counters that restart after every fix.

## t429

The guest matrix uses two outputs because Crunch has two monitors, and a
rehearsal should match the machine it rehearses. Two outputs hide
several faults:

- Next output and previous output are the same move.
- No output has two neighbours, so no pointer crossing, bar edge or
  placement lies between two others.
- Losing an output always leaves exactly one, so nothing chooses which
  survivor takes the windows.

What varies on real desks is the shape of the layout more than the
count. People stack monitors vertically, build grids of four or six, and
set a portrait monitor beside a landscape one. A row tests none of that.

Add short sessions to the niltempus native driver, beside the matrix and
not in place of it. Each runs in its own guest:

1. A row of three: focus each output going forward, then going back, and
   check the order; move a window from left to right through the middle;
   cross both inner edges; remove the middle output and check where its
   windows go.
2. A vertical stack of two: cross the pointer up and down, and check
   what next output means.
3. A grid of four: an output with neighbours on two axes, and two
   outputs that share only a corner.
4. An offset pair, one at a negative position: an edge that is shared
   for only part of its length.

Mixed scale is already on Crunch's own monitors. Rotation waits until
Sophia supports it.

The four layouts stay on two outputs. These sessions can have no
hardware confirmation on Crunch, so their evidence is guest evidence
only.

Also settle one mismatch found on 2026-12-26: the configuration accepts
32 outputs (`SOPHIA_CONFIG_MAX_OUTPUTS`), while topology records,
inspection and capture each hold 16. What a profile with 17 outputs does
has not been checked.
