---
id: queue-02
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# CP-14.3 — Development-session readiness and Milestone 14 closure

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-01-critical-path.md).


Milestone 14 now targets a reliable personal development session: terminal,
Firefox, clipboard, layouts/tabs, two monitors, dependable input, recovery, and
logout. Readiness is demonstrated through working tasks and resolved failures,
with no consecutive-clean-day requirement. The
[retired CP-14.2 comparison](queue-20-cp-14-2-same-hardware-comparison.md#t053)
and the optional soak are outside this milestone.
The [decision and former queue](../sources/2026-09/legacy-active-0618-2026-09-04-milestone-14-retargeted-to-development-session-readiness.md)
retain the change in exit criteria. Work through these stages in order.


## t001

Accept [desktop composition](../../desktop-composition.md) in one normal
session: select the desktop from `sophia/desktop.kdl`, retain the current
Hagia/Narthex/Quickshell arrangement, and confirm WM reload does not replay
login applications. Native shortcut help was reported working in the
installed session on 2026-09-06; see the research log.



Previously completed evidence: [Implement the native application launcher through the generic revision-4 shell protocol: session-owned catalog and execution policy, Engine-owned input/GPU presentation, and independent Narthex…](../sources/2026-09/todo-cutover-completed.md#legacy-done-001).


2026-09-10 acceptance preserved the running desktop but rejected the changed
policy and rolled back. The [generation mismatch investigation](../investigations/v4geoq2j-policy-reload-compares-independent-configuration-generations.md)
records the installed identity, reproducer and repair. On repaired release
`d5acca885be5`, replacement accepted generation 2 without rollback and the
existing desktop processes survived. Ghostty's size, position and overlap were
visibly wrong until the operator navigated windows, so t001 still lacks clean
visual acceptance. The same investigation retains this observation and the
pending restoration check.

The restoration reload also distorted Ghostty on the left monitor, and
navigation repaired it. The linked investigation now records a deterministic
stationary-translation repaint failure and its repair. The offline gate passes;
acceptance still requires a newly installed candidate to reload cleanly without
needing navigation to repair the display.

On 2026-09-11 the user accepted a clean policy reload on installed Sophia
`30851491` with Hagia `36bbb94`: existing windows retained correct geometry,
no startup windows duplicated, and subsequent picker/workspace interactions
worked. The linked investigation records the unchanged owner and shell
processes, replacement Hagia executable hash, and activated configuration.
This satisfies t001's normal desktop composition/reload exit; expanded-window
stacking and other physical gates retain their separate criteria.

## t002

Accept the installed Sophia/Hagia/Narthex launcher changes with
Super+Space through normal use: search, keyboard/click activation, Escape,
terminal entries and opening a third window. The desktop-composition and
native-launcher configuration is installed. The first login failed argument
validation because the selected `brave-origin` browser was unregistered; its
explicit core registration now passes installed-session validation. The next
login exposed duplicate nominal DRM modes in the output projection; the
projection and full-modeline selection fixes are installed. That release
presented both heads, then rejected frontend publication because the authority
snapshot lacks backend timing metadata. Release `3fc0ab14` completed installed
login on 2026-09-06: both outputs committed, startup ready, zero recovery
attempts, and revision-4 shell connected. Super+Space dispatched Ghostty;
Ghostty then failed during its MIT-SHM mask upload. The upload repair passes
an isolated Ghostty startup probe; installed interaction acceptance remains
pending. No live reload was performed.


2026-09-10 operator check: Super+Space opened the picker and Escape dismissed
it, but typing and arrow keys did not respond. Search and activation acceptance
remain unsatisfied. Wheel navigation worked; mouse motion and selection did not.
The [launcher input investigation](../investigations/yifbnqjz-launcher-capture-loses-visible-cursor-updates-during-modal-input.md)
records reproduced cursor-accounting and VT modifier-state defects, their
repairs, and the remaining uncertainty about the live keyboard trigger.

On the newly installed `d5acca885be5` session, the operator confirmed working
picker keyboard input and launched Ghostty. The investigation above records
the running candidate and process evidence. Clicking an app name was then
confirmed to launch it. Hover highlighting is not implemented in the current
input/protocol path; the investigation records that limitation. The operator
then confirmed Escape dismissal and searching for and launching btop in a
terminal while existing windows stayed usable. Process inspection retained
the original Kitty, Ghostty and two additional Kitty instances, with btop
running and all desktop component PIDs unchanged. This supplies the remaining
terminal-entry and third-window evidence for t002 on this release; exact
configuration hashes and the final snapshot are in the investigation.

## t003

Accept the client-failure repairs in normal use: Ghostty opens from the
launcher, and a Brave typing test leaves the desktop usable. Packed MIT-SHM
uploads are repaired. Normal sessions contain rejected/failed input deliveries
while proof sessions remain strict. The original Brave `RouteRejected` reason
is unresolved; new diagnostics must guide any follow-up. See the
[diagnosis](../sources/2026-09/legacy-active-0633-2026-09-06--ghostty-mask-uploads-and-browser-input-failure-containment.md).

[Ghostty startup was physically accepted](../milestones/2mb23diq-ghostty-launcher-startup-accepted-in-ordinary-use.md)
through Super+Space on installed `8921174c`. The Brave typing check remains
required; this observation does not complete all of t002 or t003.

Ghostty startup through the picker was confirmed again on installed
`d5acca885be5`, with its process still present after the operator's report.
The operator then confirmed that text appears in Brave's address bar and in
Ghostty after switching focus, and that the desktop remains responsive. This
accepts both named t003 workflows on `d5acca885be5` in session
`00000001789093895563-1c5b322b-e1c9-4c19-aab1-33644a07f1c5`. The
[launcher investigation](../investigations/yifbnqjz-launcher-capture-loses-visible-cursor-updates-during-modal-input.md#repaired-installed-session)
records the exact executable/configuration identities. This typing check does
not establish resolution of the separate GPU negotiation or t077 crash issues.

Later live use on `ef1ba0e7` exposed a
[repeating Brave GPU watchdog hang](../investigations/h0vxis10-brave-gpu-watchdog-repeats-during-live-use.md).
The dumps establish the hang, but its blocking operation and the separately
reported orange/black border flash remain unconfirmed.


Previously completed evidence: [Accept Kitty startup and Super+Enter on a replacement release.](../sources/2026-09/todo-cutover-completed.md#legacy-done-002).


## t004

Accept Hagia's maximized/fullscreen stacking repair in normal use.
Super+F enlarged the window under its later neighbor; Super+M's column sizing
worked. Hagia orders expanded windows above ordinary placements. Installed
acceptance subsequently exposed navigation targets hidden underneath the
maximized window; the [maximized navigation investigation](../investigations/3asecq4a-maximized-windows-obscure-keyboard-navigation-targets.md)
owns that report and candidate evidence. Acceptance must cover expansion above
neighbors, visible keyboard navigation away and back, dialog stacking, and
ordinary tile order after restoration. Follow Triad: Super+F expands the focused
pane to work-area edges, while Super+M sizes its column with gaps retained.
Navigating away must restore the F pane to strip geometry; returning restores
its expansion. Verify F/M transitions preserve the saved column width and keep
the focused pane above moving neighbors throughout the transition, with no
transient neighbor flash through the newly exposed gap. Check
Super+Shift+F fullscreen separately from Super+F edge maximization.


Previously completed evidence: [Separate normal desktop lifetime from application startup proofs.](../sources/2026-09/todo-cutover-completed.md#legacy-done-003).


## t005

Accept panel-only login after reinstalling Sophia and its launcher. The active
desktop profile now starts only `quickshell-panel`; Super+Enter retains its
terminal mapping. Ordinary Hagia startup no longer arms the proof-only
focused-application deadline. Headless sessions survive the old eight-second
boundary, including failed/background startup applications. The installed
binary and launcher still need replacement; do not validate the edited
profile against the old release again. Record the result in the
[maintained startup investigation](../investigations/startup-panel-only-startup-physical-acceptance.md).


## t006

Unblock GTK application startup with RENDER 0.6 transforms and filters.
On installed `f323323d`, Super+Space starts both Ghostty and Thunar, but each
exits on `SetPictureFilter` (opcode 144, minor 30, `BadRequest`) before
admission. Implement and test the sampling semantics and query surface before
advancing the advertised version; rerun both real clients afterward. The
earlier MIT-SHM fix remains valid. Launcher dispatch is working.



## Related scopes

- [1. Recover reliably](queue-03-1-recover-reliably.md)
- [2. Establish the live session](queue-04-2-establish-the-live-session.md)
- [3. Make failures diagnosable](queue-05-3-make-failures-diagnosable.md)
- [4. Exercise real development workflows](queue-06-4-exercise-real-development-workflows.md)
- [5. Close Milestone 14](queue-07-5-close-milestone-14.md)

**Result.** RENDER 0.6 implemented and advertised: `SetPictureTransform`,
`QueryFilters` and `SetPictureFilter` all answer, and the version constant
moved in the same commit the requests started working. Commits `8811fcf5`
(sampler groundwork), `2f0fb615` (the 0.6 surface), `38a15da5` (the GTK
probes).

**Evidence.** Thunar and mousepad both complete GTK's startup against a
headless authority with `first_error=none` across 146 requests, where the
live session ended them on major 144 minor 30. `x-authority-thunar-smoke` and
`x-authority-gtk3-smoke` are retained as regression probes.
`x-authority-render-smoke` reports `version=0.6`. Twenty-six dispatch tests
cover transform sampling (identity, translation, constant-divisor scale, a
diverging projective point), bilinear blending, the filter table's exact
bytes, and the refusal terms.

**Why refusing politely could not have worked.** Both toolkits sent a 0.6
request against a 0.5 advertisement. Their client libraries do not gate
`SetPictureFilter` on the version they are told, so honest versioning did not
protect the minor; the request had to answer.

**A prediction the measurement did not support.** The plan expected trapezoids
(minors 10-13) to be the next refusal, on yserver's field evidence that GTK
CSD shadows are drawn with them. Sophia's own traces show neither GTK3 client
sending RENDER at all in this configuration -- both take the GLX path -- so
the trapezoid family stays unimplemented and undemanded. It remains a standing
over-promise against the advertised base version, answering `BadImplementation`
to anything that does send one; if a trace ever shows that, it becomes a
measured task. Building it now would have been a survey of what a server
usually has, which is the thing this project keeps declining to do.

**Limits.** Filters honour nearest and bilinear; convolution is deliberately
not advertised, so a client that wants kernel work disables it cleanly.
Transforms are full projective. Gradients and `CreateSolidFill` (0.10) stay
absent -- cairo renders gradients client-side below 0.10 and only sends them to
a server that claims it. The probes are headless and admit no window, so they
prove startup and the absence of refusals, not pixels. **Physical acceptance is
not claimed here**: this task is `@development`, and seeing Thunar and Ghostty
open from Super+Space rides the `@physical` session tasks t001-t005.

**What the live session found after this task closed.** t006 was completed on
headless evidence: both GTK clients finished startup with no protocol error.
The operator then launched Thunar in a real session and it died anyway, three
more times, each further in than the last:

- `RENDER` minor 10, `Trapezoids`, at serial 425. GTK draws the shadow under a
  window decoration with them. Implemented in `03a8aed2`.
- `RENDER` minor 23, `CompositeGlyphs8`, at serial 10241. This one was not a
  missing feature but a defect in the glyph path: a glyph falling outside the
  destination could not be formed into an update, and that refused the whole
  run. Text is placed by a pen walking a line, so a run routinely overruns
  what it is drawn into. Fixed in `9ed3866c`, along with the same shape in the
  trapezoid and composite paths and the source-alignment correction clipping
  requires.
- `RENDER` minor 34, `CreateLinearGradient`, at serial 9370. Cairo paints
  widget backgrounds with gradients. Implemented in `3a604d1f`, which also
  moved the advertised version to 0.10 and added the Pad and Reflect repeat
  modes a gradient needs past its ends.

**Two lessons, both paid for.** A headless probe cannot testify that a code
path is unused: with no window manager nothing admits a window, so GTK never
paints, so it never draws text or shadows or backgrounds. Every one of these
was invisible headlessly and immediate in a real session.

And three of today's refusals were requests *above* the advertised version,
sent by clients that never read the advertisement -- `SetPictureFilter`,
trapezoids, gradients. The version is a claim this server makes for its own
honesty. It is not a gate a client respects, and scoping work as though it
were is what produced each of these stops in turn.
