---
id: ks8kqzcr
date: 2026-12-23
kind: investigation
status: investigating
tags: [investigation, portability, darwin, x11, 9p, applications]
---
# How PureDarwin applications would reach Sophia

## Question

Would PureDarwin's Cocoa applications need their own frontend in Sophia, as
X11 clients have the X authority?

## Evidence

- PureDarwin `03eebbd96`, read on 2026-12-23 and not run. The
  [WindowServer framework](https://github.com/PureDarwin/PureDarwin/tree/03eebbd9634905d2a15504a6e996118accdc340d/src/Frameworks/WindowServer)
  holds `rpc.h`, `rpc_backend.h`, `rpc_select.c`, `rpc_x11.c`,
  `rpc_wayland.c`, `rpc_web.c` and `message.h`.
- Sophia `51e93c175`: [Building on Sophia](../../building-on-sophia.md), the
  [9P application frontend](../../sophia-9p-authority.md) design and the
  X authority's extension names.

## Finding and resolution

No Darwin-specific frontend is needed. PureDarwin's applications already
speak X11, and the general answer for native clients is the 9P application
frontend that Sophia has accepted but not designed.

### PureDarwin applications choose a display backend at run time

Cocoa applications reach the display through PureDarwin's own WindowServer
framework, not a Mac wire protocol. The framework has a Wayland and an X11
backend. Each implements the same 42 entry points, and `rpc_select.c` picks
one per process: X11 when `PD_WINDOWSERVER=x11`, or when `DISPLAY` is set
and `WAYLAND_DISPLAY` is not. A Sophia session offers an X display and no
Wayland display, so these applications would select X11 unchanged.

The X11 backend includes xcb headers for XKB, XFIXES, RENDER, MIT-SHM, SHAPE,
DRI3, Present, RandR and Xinerama. The X authority names all of these except
Xinerama. Whether the backend requires Xinerama, and whether each request it
sends is served, is not established.

### A Sophia backend has nothing to speak yet

A third backend beside the X11 and Wayland ones is plausible on PureDarwin's
side. The interface is small, the two existing backends are about 3,500 and
4,700 lines, and the files are licensed `MPL-2.0 OR BSD-2-Clause`.
PureDarwin's contribution rules ask that someone in the project agree to own
a change before it is sent.

Sophia has no protocol for such a backend. X11 is today's application path.
The 9P application frontend is an accepted target whose application API and
desktop integration remain open; the checked-in crate serves an empty
application root beside private trials.

### What the interface asks of a native frontend

| Need | PureDarwin entry points or messages |
| --- | --- |
| Windows and their state | create, activate; normal, minimized, maximized, hidden, closed, fullscreen |
| Frames | acquired and committed CPU frames; DMA-BUF frames with an idle notice |
| Subsurfaces | create, attach, move, import, export, destroy |
| Input and cursor | event messages; named, image and hidden cursors |
| Selection and drag | offered and read by MIME type |
| Desktop integration | per-application menus, status items, recent items |

Two rows meet existing Sophia boundaries. Selection and drag content must
cross a portal. Menus and status items carry application identity, which the
window manager may not see, so they belong with a shell role. Neither
mapping is designed here.

## t379

On 2026-12-24 niltempus chose XKB keymap text and retained the
format field for later alternatives. Report modifier state on every
key and button record. Keep ordinary keys held before focus private,
including their releases. Motion and scroll each use a single cell
per pointer lease with no acknowledgement. Replace unread motion
and accumulate unread scroll before the next transition.

Measure transition queue bounds, the acknowledgement deadline and
multiple records per read before fixing them. The first content format
is the pixel ring with a copy at acceptance, chosen on 2026-12-26.
The [version 1 decisions](../plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#5-scope-of-version-1)
also cover frame replacement, initial size preferences, untrusted labels,
the per-window outcome limit and file versioning.
Require an authenticated attach for each Session launch. Defer
`RequestSize` beyond version 1. Track [launches from another application](../plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#t384)
separately. Implementation and acceptance follow t364.

Develop Sophia's native protocol for ordinary application windows.

niltempus placed this on the critical path on 2026-12-23, after t364. The
private native trials lack a general way for an ordinary application to
show its own pixels and handle input. The [frontend design](../../sophia-9p-authority.md)
owns the contract. The [proposal](../plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md)
reviews content, 9P operations, object allocation, input encoding and
compatibility scope.

**Relaxed on 2026-12-26:** it ends without images, as the
[path plan](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t379)
says. Create stays refused, so in the exit below the window is
opened by the test-only producer, and no client shows or opens one by itself.
Closed that day; the path plan lists what is proved and what is not.

Exit, from that design's acceptance section: a real independent client
creates content, responds to routed input, resizes, disconnects and
reconnects through the production owners. Negative controls establish
namespace exclusion, stale-identity refusal and resource retirement.

## Validation and remaining work

Nothing was built or run. The PureDarwin statements are from source at one
revision.

- Running PureDarwin applications on the X authority first needs Sophia on
  PureDarwin, which waits on t378.
- A Sophia backend for PureDarwin's framework follows t379 and needs that
  project's agreement. It is not a task yet.

## Connections

- [What the descriptor side channels need from each host](xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md)
  covers the host questions that come before any PureDarwin session.
- [Building on Sophia](../../building-on-sophia.md) states that the shell
  role protocol is independent of the protocol applications use.
