---
id: itav5tja
date: 2026-12-30
kind: investigation
status: closed
tags: [investigation, shell, protocol]
---
# What native shell components lack for a toolkit-drawn desktop shell

## Question

Could a desktop shell drawn by an ordinary widget toolkit run as native Sophia
components today, with one process for each role? If not, what is missing, and
is the missing part Sophia's or the toolkit's?

niltempus asked this on 2026-12-30 while looking at a large single-process QML
shell. Sophia stays [independent of any particular shell](../../style-guide.md#shell-and-wm-independence-required),
so the question here is about the generic component contracts. The toolkit
served as a demanding example of what a client asks for.

## Current resumption

The reading is finished and its result is the nine gaps below. Eight became
tasks t534 to t541 in the [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md),
and the first is t461. Nothing was implemented or decided. Three of the tasks
start with a decision, because they extend what the content contract withholds
on purpose. No backend work in any toolkit should start before t461, t534 and
t535 have settled.

## Evidence

Four readers worked in parallel on 2026-12-30, three of them without building
or running anything. Their sources were:

| Source | Identity |
| --- | --- |
| Sophia | `d003aa549` |
| Lom | `d02c4f7` |
| Quickshell fork | `4048eb58`, branch `service/triad-ipc`, 0.3.0 plus 11 commits |
| Omarchy shell | `045aa1b5e`, branch `quattro` |
| Qt | 6.11 headers and plugins as installed on crunch |

The fourth built the Quickshell fork with every host option off and ran it
without a display. Its build tree, logs and two captured images were in a
temporary directory and are not retained. The figures below record what was
seen and cannot be reopened.

I checked these statements against the source myself: the `content-input` rule in
[configuration](../../configuration.md) and in
[Input And Dismissal](../../content-shell.md#input-and-dismissal), the
[bar with one popout](../../sophia-shell-pull-v1.md#a-bar-with-one-popout) and
its 4 MiB source, the component launch policy in
`crates/sophia-session/src/live_session/metadata_shell/component_launch.rs` and
`crates/sophia-runtime/src/supervisor/protection.rs`, the bound shortcuts, the
state of t040, t045 and t111, and one captured image. The rest is the readers'
account and is marked where it matters.

## Finding and resolution

The toolkit side is the smaller half. The limits are in what Sophia gives a
component, and several of them are deliberate.

### The nine gaps

| # | A full shell needs | What a component gets today | Task |
| --- | --- | --- | --- |
| 1 | A stable pixel path to build against | `pixel-pull-v1` under shell revision 19. Both documents call it private, and it is not yet qualified at a protected login | t461 |
| 2 | That path in the SDKs | The C adapters exist outside the default build and the installed libraries, with socket-pair controls and no live Session | t534 |
| 3 | Pointer input on its own surface | One coordinate-free action when the primary button is released inside a declared target. No position, hover, press, other buttons, modifiers or drag. Wheel steps are specified for bar indicators and no crate implements them (t040) | t535 |
| 4 | Keys and text outside the launcher | Text and focus are bound to a launcher opening. The general text trial has no shell grant | t536 |
| 5 | More and larger surfaces | Four components, one for each role. Under the pull profile a bar may have one popout, and each component has one 4 MiB source that it repaints in full before every offer | t537 |
| 6 | Rules for transients across components | Only a bar holds a popout. An outside press dismisses it and lock withdraws it. Nothing found closes it when the launcher opens or on Escape | t538 |
| 7 | Theme and settings shared by components | One read-only `config` path for each component. No home directory and nothing writable that persists | t539 |
| 8 | A way to summon shell UI | Bindings reach the launcher, the lock, the window switcher and a terminal. [Scripting](../../scripting.md) says shell discovery and invocation are future extensions | t540 |
| 9 | Notices from ordinary applications | A [trial](../../portal-notification-files.md), off by default. The portal plan says a portal command does not establish a native provider path | t541 |

Lom shows that gap 3 is real for an existing client. Its own documents say
hover and pressed styling have no admitted pointer stream.

### Three of these are choices, not omissions

**Input.** The content contract says that text, continuous values and local
coordinates need separately admitted extensions, and that such an extension
"cannot become an ambient input feed for a toolkit". A widget tree wants that
feed. t535 and t536 therefore begin with a decision about how much a component
may learn about the pointer and the keyboard inside its own presented surface.

Correction, 2026-12-30: this understated what is already written.
[Target-resolved input](../../target-resolved-input.md#event-classes-pacing-and-failure)
specifies normalized values for drags, local coordinates under a separate
capability, and hover and pressed looks that Engine selects. It lists
continuous shell targets as open. So the direction exists and none of it is
delivered to a component. The [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535)
carries the corrected scope.

**Confinement.** A component runs with no network, an empty home, a cleared
environment and no session bus. Bubblewrap applies no system-call filter, so
programs in `/usr/bin` start, but they run inside the same domain and fail on
contact with the host. The example shell has 426 process references in 66
files. A shell built that way cannot be moved across. Host facts have to come
through the [services role](../../sophia-service-files.md) instead.

**Fixed roles.** At most one each of bar, launcher, dock and edge. General
overlays such as an on-screen display have no role.

### What already works

- The services role carries processor, memory, battery and volume facts, and
  volume actions on Linux. The [concept note](../concepts/uy81of9i-separate-shell-processes-stay-consistent-by-sharing-modules-and-session-facts.md)
  explains why a shell split across processes depends on it.
- The launcher catalog, workspace indicators and the render-only lock provider
  are connected.
- CPU drawing is a sound first step. The pull profile carries CPU resources
  only, and a CPU client needs no GPU grant.

### The toolkit side, for the record

The reader that built Quickshell reported 277 of 277 targets built with
Wayland, X11, Hyprland, i3, every service module, Bluetooth and network off,
and no source change. The program started and left cleanly under Qt's
`offscreen` and `minimal` platforms with no display variable set. The software
renderer drew a correct 320 by 200 image, which I looked at. `PanelWindow`
failed with "No PanelWindow backend loaded", so a display backend has a place
to attach. From reading, the core is mostly POSIX. One `memfd_create` call and
a hard libdrm dependency were the only host ties found. Nothing was built or
run on macOS or FreeBSD.

This shows that the layers above the display run without one. It shows nothing
about GPU drawing, frame pacing, input or passing frames to Sophia.

## Validation and remaining work

No check ran against Sophia. `cargo test` and `cargo xtask check` were not run,
because nothing but notes and the task ledger changed.

Not determined:

- what happens at run time when the launcher opens over an open bar popout;
- whether revision 19 becomes a public profile, and how a scale change is
  handled beyond a fresh launch;
- whether `config` may be a directory, and whether a bound file follows an
  atomic replacement;
- touch input to shell targets;
- the cost of Qt's software renderer for an animated shell;
- the component policy under Procage on macOS.

The [task ledger](../../../todo.md) owns the state of every task named here.

## Connections

The [capability map](../../native-desktop-capabilities.md) is the wider status
table and predates the pull profile and the services role. The
[reference-client audit](../../shell-reference-client-audit.md) asked the same
question of the first content contract and named offscreen drawing as a
hypothesis. The earlier adapter was set aside for Lom under t035, and this
note does not reopen it.
