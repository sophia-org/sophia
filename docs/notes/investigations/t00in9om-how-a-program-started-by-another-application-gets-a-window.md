---
id: t00in9om
date: 2026-12-24
kind: investigation
status: investigating
tags: [investigation, 9p, launch, admission]
---
# How a program started by another application gets a window

## Question

Version 1 of the [native application contract](../plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#t384)
covers applications that Session launches. A terminal command or a helper
that an application spawns has no independent native admission in
that draft. Whose identity and rights should such a child get, and how does it
obtain a connection? This note is prior art and options for t384. It
was read from documents and public sources. Nothing was built or run.
Claims marked (unverified) came from memory or secondary sources.

## What a child inherits today

- `SOPHIA_NAMESPACE_DIR` and the readable `discovery` file. They are
  "locations and observations, never credentials"
  ([namespace discovery](../../namespace-discovery.md)).
- Not the launch channel. Its descriptor is close-on-exec once the SDK
  adopts it, so an ordinary exec drops it
  ([launch authentication](../../factotum-launch-authentication.md)).
- The same document says "Fork and intentional capability transfer are
  not prevented". A forked child, or one handed a descriptor on purpose,
  can use its parent's connection. Option 3 below is therefore already
  possible for a cooperating parent.
- Forbidden: any fallback to UID-based or unauthenticated access. No
  attach argument selects a principal, namespace or right.
- Developer launch is host-admin only: "Confined callers cannot inherit
  this authority" ([developer launch](../../developer-launch-files.md)).

## Other systems

| System | What the child gets | Consequence |
| --- | --- | --- |
| Plan 9 rio | The parent's window through the inherited namespace. Its own window through `window`, which writes `new` to `/dev/wctl` | "rio places windows but does not mediate programs' access to the display device". Isolation is convention |
| Wayland | Whatever can reach `WAYLAND_SOCKET` or `WAYLAND_DISPLAY` is a client with no identity (unverified) | security-context-v1 has the sandbox engine, never the application, hand the compositor a tagged socket, and forbids nesting |
| Flatpak | `flatpak-spawn` gives "a copy of the sandbox it was called from", optionally tighter | Same identity, equal or fewer rights. Identity read from `.flatpak-info` is spoofable |
| macOS | The terminal's "responsible process" and so its privacy grants (secondary source) | A terminal's grants are ambient for everything run in it |
| Android | Nothing. An application sends an Intent and "the system starts that component" | The target runs under its own identity |
| systemd scopes | An `app-<id>-<random>.scope` cgroup named by the launcher | Best effort. A process can fake it |

Sources: 9p.io `rio(1)` and `rio(4)`; wayland.app
`security-context-v1` and `xdg-activation-v1`; docs.flatpak.org command
reference; flatpak.github.io portal `OpenURI`; source.android.com
application sandbox; systemd.io `DESKTOP_ENVIRONMENTS`.

## Options

| | Mechanism | Child's identity and rights | Security property | Cost |
| --- | --- | --- | --- | --- |
| 1. Launch request | The parent writes a request to a Session file. Session starts the child with a fresh admission and launch channel | Its own, fixed by Session policy. The parent learns started or denied | No delegation. The broker creates the identity | The child is not the terminal's process. Handing over the pty, working directory and environment needs design |
| 2. Launcher role | A terminal admission holds a right to create child admissions that are a subset of its own. Session records the parent | Derived, never greater than the parent's | Attenuation with attribution | A new delegation surface. A compromised terminal exposes its children. Wayland forbids the nested form |
| 3. Shared admission | The child uses the parent's connection and is another window of the parent | The parent's | No new authority | No attribution. Parent and child read each other's windows and input |
| 4. None | Status quo | None | Smallest surface | Graphical programs run from a terminal fail, which pushes people to option 3 by descriptor passing |

## Direction

On 2026-12-24 niltempus chose option 1: the parent asks Session to
launch the program, Session gives it a fresh admission, and the parent
learns only whether it started. The design is owed under t384. The
systems that enforce anything (Android, portals, the Wayland
sandbox extension) have the trusted broker create the identity, never
the parent. That points to option 1 as the base. Option 2 fits only as
a Session-minted, non-nestable subset if a terminal's children must
keep its pty. That last sentence is an opinion, not a finding.

## Not checked

9front's own manual pages (the site refused the fetch), the Flatpak
portal `Spawn` flags, the portal's pidfd path, and primary Apple
sources.
