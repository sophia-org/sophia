---
id: i0kdi787
date: 2026-12-17
kind: plan
tags: [plan, x11]
---
# Make advertised X11 extension versions honest

## Scope and exit

A static comparison on 2026-12-17 checked the X authority's decoders against
the xcb-proto request tables and against yserver (`joske/yserver` fd11ae2a).
All 120 core requests decode. Several extensions, however, advertise a version
whose requests the authority then refuses. A client believes the version it is
told, so each refusal becomes an X error. GTK ends the process on any X error
it did not trap.

The exit has two parts:

- Every request inside an advertised version is answered in one of four ways:
  served, declined with BadImplementation, refused as Xorg would refuse a
  policy denial, or, for a hole the version never assigned, BadRequest.
- Every request a bounded client trace shows being sent is served.

**Boundaries.** These are unchanged:

- RandR observation stays read-only (`docs/sophia-x-authority.md`, the RandR
  section).
- Modesetting, leases, keymap replacement, device-hierarchy mutation and
  independent source control stay outside the admitted subset.
- A write request in those domains is either refused, or accepted only when it
  asks for the state that already holds. The precedents are XKB
  `LatchLockState` and core `SetModifierMapping`.

**Admission rule.** Behaviour expands only behind a client trace, per
[the compatibility matrix](../../x11-compatibility-matrix.md). Each task starts
with that trace.

On 2026-12-23 niltempus accepted the client trace rule as the completion
criterion. The review of t354, t355 and t357 used the retained traces
below and the Linux check at `50bb776f4`, including
`decoder_refusals_follow_the_advertised_version_for_every_minor`.
The remaining refusals are deliberate. A previously untraced client
can still exit on an X error. Reopen the relevant request with its trace.

**Ported code.** yserver's pure protocol code (encoders, parsers, constant
tables) is ported under its MIT notice, following the font-handling precedent
in `THIRD-PARTY-NOTICES.md`.

## Task details

### t352

**Error tiers for SYNC, XInput, XKB and RANDR.**

These four decoders sent every minor they had no arm for to BadRequest. They
now classify by the advertised version, as RENDER, XFIXES, GLX and VidMode
already did:

| Extension | Defined minors (BadImplementation when unimplemented) | Holes (BadRequest) |
|---|---|---|
| SYNC 3.1 | 0..=19 | none |
| XInput 2.1 | 1..=59 | 0 |
| XKB 1.0 | 0..=25 and 101 | 2 |
| RANDR 1.5 | 0..=44 | 1 and 3 |

A declined minor is not counted as a parse rejection in dispatch telemetry.

Evidence:

- `decoder_refusals_follow_the_advertised_version_for_every_minor`: every
  minor, both byte orders.
- The conformance case `extension_errors` now also sends one defined minor and
  one hole for XInput, XKB and RANDR.

### t353

**Closed on 2026-12-27.** Phase A below is served. `HideCursor`, `ShowCursor` and `AddTraps` stay refused, since no
client that Sophia admits sends them. Phase B, moving animated cursors, waits as one sentence in
[t531](kgo1ugnz-held-capture-and-blind-wm-capabilities-for-niri-parity.md#t531).

**Cursors: RENDER 0.10 and XFIXES 6.0.**

The trace is `sophia x-authority-busy-cursor-smoke`. It runs a GTK3 window that
sets the `wait` cursor under Adwaita, whose watch has 60 frames.

On origin/master `81ce76e01`, GTK exits with status 1. It reports
BadImplementation for request 144 (RENDER) minor 31 (`CreateAnimCursor`), then
libXcursor's two XFIXES `SetCursorName` calls (minor 23) are refused as well.
The trace is kept outside the repository at
`~/.local/state/sophia-x11-gaps/ws1-busy-cursor/before-81ce76e01.log`.

The reason the window is never mapped: the probe harness ends a client at its
first authority transaction, and a mapped window ended the run before GTK built
the cursor.

The work is in two phases.

**Phase A: no change to the Session protocol.**

- `CreateAnimCursor`: validates as Xorg does, then shows frame 0. Landed in
  `20687f614`.
- `SetCursorName` and `GetCursorName`. Landed in `20687f614`. With both, the
  busy-cursor probe exits 0 with `first_error=none`; the trace is
  `~/.local/state/sophia-x11-gaps/ws1-busy-cursor/after-createanim-setname.log`.
- `AddTraps`: through the existing trapezoid rasterizer.
- `HideCursor` and `ShowCursor`: per-client counts. While hidden, the cursor is
  a transparent image.
- `GetCursorImage`: landed. The trace is
  `sophia x-authority-cursor-capture-smoke` (ffmpeg `x11grab -draw_mouse 1`),
  which asked for it on every frame and got `BadImplementation` before; kept
  at `~/.local/state/sophia-x11-gaps/ws1-cursor-capture/`.
- `SelectCursorInput` with CursorNotify: landed. The trace is x0vncserver,
  which selected it on the root and got `BadImplementation`. The same trace
  also shows XKB `GetKbdByName` refused (t355) and an `OpenFont` `BadName`
  for a font Sophia does not carry.
- `GetCursorImageAndName`: still waiting for a client trace.
- `HideCursor`/`ShowCursor` and `AddTraps`: of the installed binaries, only
  window managers (xfwm4, mutter, kwin) call the first, and only x11perf
  calls the second. Neither is a client Sophia admits, so both stay
  `BadImplementation`.

**Known limit until Phase B: an animated cursor shows only frame 0.** The
frames and their delays are kept, but nothing advances them, so a busy cursor
is a still image. The compatibility matrix and `docs/sophia-x-authority.md`
say so, and must keep saying so until Phase B lands.

**Phase B: real animation.** This needs a frame field on
`AuthorityPointerCursor` (`crates/sophia-protocol/src/authority/cursor.rs`)
and whatever Session files consume it. Before starting, send wB:pR the proposed
`AuthorityPointerCursor` change and the list of Session files it touches, and
wait for agreement. The proposal must also say how `GetCursorImage` follows
the displayed frame: which frame's pixels it answers with, and whether the
serial changes per frame (Xorg's does, since each frame is its own cursor)
or stays the animated cursor's identity as it does now.

### t354

**VidMode reads and RandR `GetScreenInfo`.**

VidMode 2.2 initially served only `GetModeLine` and `SetClientVersion`.
The plan considered the following reads for Mesa, SDL and Wine.

- `GetAllModeLines`
- `GetMonitor`
- `ValidateModeLine`
- `GetViewPort`
- `GetDotClocks`
- `GetGamma`
- `GetGammaRamp` and `GetGammaRampSize`
- `GetPermissions`, reporting read access only

Writes answer VidMode's `ClientNotLocal`.

The original proposal for RandR `GetScreenInfo` (minor 5) had four fields.

- one size: the root;
- one rate: the primary output's;
- rotation: normal;
- the rate list only for clients that negotiated 1.1.

**Landed.** Two traces were run against `4553f2d33`; the logs and wrapper
scripts are in `~/.local/state/sophia-x11-gaps/ws2-vidmode-randr/`.

- `xgamma` sends VidMode `GetGamma` (minor 16) and nothing else from the list
  above. It got `BadImplementation`.
- `xrandr --q1` sends RandR `GetScreenInfo`. It got `BadImplementation`.
- `xrandr --verbose` already ran clean.

Both requests are now served, and both clients exit 0 with
`first_error=none`. `GetGamma` reports 1.0 on every channel, because Sophia
applies no gamma.

**t354 closed under the trace rule.** Commit `b37fbe04a` serves the
two traced requests. Tests passed for gamma, root size and refresh rate.
Two limits remain.

- **The rate list goes to every client.** Recording each client's RandR
  version was not worth it yet: libXrandr negotiates 1.1 or later before
  `GetScreenInfo`, and both libXrandr and xcb size the list from nInfo. The
  encoder carries a `shortcut:` note.
- **The other listed VidMode reads stay `BadImplementation`.** No retained
  trace sends them. The installation lacked SDL1 games, Wine and xvidtune.

### t355

**Traces so far.** These run against `b37fbe04a`; the logs are in
`~/.local/state/sophia-x11-gaps/ws3-xkb/`.

- `setxkbmap -print`, `setxkbmap -query`, `xset q` and `xwd -silent` already
  run clean.
- `xwd` without `-silent` sent XKB `Bell`, which was refused. Bell is now
  served (t313, closed).
- x0vncserver sends `GetKbdByName`, and that is the one request in this
  section with a client behind it. The indicator and component reads are
  still unseen.

**`GetKbdByName` landed.**

What x0vncserver sends: `XkbGetKeyboard(dpy, XkbAllComponentsMask,
XkbUseCoreKbd)`, which libX11 turns into want = need = 0x7f, load False, no
names. x0vncserver reads only `names->keycodes`.

What Sophia answers, following XLibre's `ProcXkbGetKbdByName` (`~/src/xserver`
`6cba172ed`):

- `reported = 0xbf`: Xorg reports nothing the keymap lacks, and Sophia's
  keymap has no geometry.
- One block per reported component, each built by the same code that answers
  its standalone request.
- A keymap name is `BadMatch`. Any other name, or `load`, is answered
  `found = reported = 0`, as Xorg answers a keymap it cannot build. So the
  keymap is never replaced.

libX11's reply parser (`XKBGetByName.c`, `XKBCompat.c`) needs two things:

- The outer length must be the exact sum of the blocks.
- No compat map may have an empty body.

Sophia's compat reply had an empty body, so standalone `XkbGetCompatMap`
through libX11 also failed. It now sends Xorg's four empty group maps.

Result: x0vncserver logs `Using evdev codemap` and keeps running. Its log is
`~/.local/state/sophia-x11-gaps/ws3-xkb/x0vncserver-own-log.txt`.

**t355 closed under the trace rule.** Commit `f96aa0bf3` serves the
current map for the traced request. The libX11 reply test passed.
`GetIndicatorState` also has a tested reply with no indicator lit.
`GetNamedIndicator`, `ListComponents` and the unimplemented setters stay
refused pending a trace. No keymap replacement is authorized.
`Bell` belongs to t313.

### t356

**Traces so far.** These ran against `285b1ba9b`; the logs are in
`~/.local/state/sophia-x11-gaps/ws4-xi2/`.

- `xinput list`, `xinput test-xi2 --root` and xdotool already ran clean.
- `xinput list-props` sent `XIListProperties`, which was refused. It is now
  served, with an empty list.
- The passive-grab, focus, AllowEvents and warp requests need an interactive
  client. The probe harness ends a client at its first window map, so it
  cannot reach them. They wait for a trace taken against a live Session.

**XInput 2 requests.**

These delegate to the core paths:

- `XIWarpPointer`
- `XISetFocus`
- `XIAllowEvents`
- `XIPassiveGrabDevice` and `XIPassiveUngrabDevice`

Passive grabs must also carry their XI2 event mask into the grab they activate.

These are answered locally:

- `XIGetSelectedEvents`
- `XIListProperties`
- `XIDeleteProperty`
- `XIChangeProperty`, refused
- `XISetClientPointer`, device 2 only
- `XIChangeHierarchy`, refused

**Passive grabs have landed.**

- **The trace that admitted them.** On 2026-12-17, GTK3 drag-and-drop was
  traced against Xvfb with xscope, outside the repo, at
  `~/.local/state/sophia-x11-gaps/reference-traces/`. It sent 20
  `XIPassiveGrabDevice` and 40 `XIPassiveUngrabDevice` requests: keycode grabs
  on the root, on the master keyboard, with KeyPress|KeyRelease.
- **What was implemented.** Button and keycode grabs share the core
  passive-grab lists. They carry their XI2 mask into the active grab, which
  `active_from_passive` used to zero.
- **Refusals and failures.** These follow Xorg's `Xi/xipassivegrab.c`. A
  modifier that fails is reported with Xorg's status:
  - 1 for a detail above 255;
  - 10 for another client's overlapping grab;
  - 8 for a grab type the device's class cannot take.
- **Enter, FocusIn, touch and gesture grabs** are answered as already held.
  This is Xorg's own answer for a detail it cannot grab.
- **Outside the admission rule.** The traces showed no client sending
  `XIWarpPointer`, `XISetFocus` or `XIAllowEvents`, so those stay out.
- **Keyboard grabs have landed too.** A `-v4` trace of GTK3 menus and popups
  (`gtk3-menu-v4.xscope`) showed every menu grabbing device 3, the master
  keyboard, beside the pointer, with XI2 events 2-10 selected.
  - `XIGrabDevice` on device 3 is now a keyboard grab with that mask. Like core
    `GrabKeyboard`, it takes no pointer route from the Session.
  - Before, two things went wrong:
    - The socket layer refused every grab of a device other than 2 with
      status 1.
    - Every `XIGrabDevice` reply used the core layout, with the status in
      byte 1 instead of byte 8 (`xXIGrabDeviceReply`). libXi reads byte 8,
      so it saw every grab succeed, including the refused ones.
  - Known limit: neither core nor XI keyboard grabs send FocusIn/FocusOut with
    mode Grab.

### t357

**SYNC 3.1.**

Initially SYNC had no error base, so an unknown counter produced BadWindow.
The proposal had three parts.

- Allocate SYNC's error base, then add fence requests and `SetPriority` /
  `GetPriority`.
- `Await` and `AwaitFence` park the client on the mechanism `GrabServer`
  already uses.
- Alarms with AlarmNotify.

**The error base has landed.**

- SYNC now advertises error base 188, the next free after RANDR, covering
  Counter, Alarm and Fence.
- An unknown counter is SYNC's `Counter` error and an unknown fence its
  `Fence` error, each carrying the id. Before, both were core `BadWindow`.
- `ChangeCounter` refuses an overflow with `BadValue`, as Xorg does. Before,
  it wrapped silently.

**t357 closed under the trace rule.** Commit `0c04836d0` supplies the
error base. The test for unknown counters and fences passed. SYNC
`DestroyFence` already handles DRI3 fences. Other fence operations,
priorities, `Await`, `AwaitFence` and alarms stay refused pending a trace.

## t365

**Per-output gamma control and RandR reporting.** During the
[installed discovery check](../investigations/q2rdcytg-randr-output-property-discovery-must-agree-with-metadata-and-values.md#acceptance),
`xrandr` warned about gamma size on both outputs. Capture the client's
requests before changing the replies. Today Sophia exposes no ramps.

Discover the gamma lookup tables each active DRM/KMS controller supports.
Keep color adjustment under Session authorization. Define how calibration
and night light compose, how outputs sharing one controller are handled,
and how to restore the previous state on revocation or device handoff.
Keep RandR read-only. Report only the ramp that applies to the output.
Keep zero and empty replies where no ramp is exposed.

Exit when the advertised length matches all three channels on supported
and unsupported outputs, an authorized adjustment affects only its intended
display, and unauthorized or stale requests leave the display unchanged.
Test failed commits, unplug and return, VT switches and logout. Verify
readback and visible restoration on two displays. Record the client trace
and the hardware used in the compatibility matrix.

## Connections

- [The X11 compatibility matrix](../../x11-compatibility-matrix.md) records
  each task's admission row.
- [The Sophia X Server Frontend](../../sophia-x-authority.md) states the
  read-only RandR and input boundaries these tasks keep.
- t313, in
  [the drawable readback investigation](../investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#t313),
  covers XKB `Bell`.
