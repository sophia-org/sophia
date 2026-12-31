---
id: dq7fgap3
date: 2026-12-31
kind: investigation
status: closed
tags: [investigation, shell, protocol, session]
---
# What a ported desktop environment still lacks on Sophia

## Question

Suppose somebody later ports a whole desktop environment, in the manner of
Xfce, to native Sophia roles. Which parts would have no place to go?

niltempus asked for this list on 2026-12-31, so that the gaps can be taken up
later. Xfce is the example because its parts are separate programs. Nothing here
is a decision or a task, and nothing here names a client that Sophia should
know. An unported desktop's X11 programs are another matter: many run now
through Sophia's X server.

## Evidence

Read from the documents and the task ledger at 18a797f3f. No code was run. The
earlier [shell investigation](itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md) found nine gaps for a shell
alone, which became t534 to t541. This note starts where that one stops.

## Finding and resolution

A desktop environment falls into the roles that Sophia has. [Building on Sophia](../../building-on-sophia.md)
already says where each feature belongs. Some of those places exist only on paper.

| Part of a desktop | Its place on Sophia | State |
| --- | --- | --- |
| Window manager | WM role | Works, with private saved state |
| Panel | bar | Works for one output. Several outputs: t543. Hover, keys, larger and more popouts: t535 to t538 |
| Second panel | dock or edge | One of each role at most, four components in all |
| Application finder | launcher | Works |
| Lock screen | lock provider | Implemented; attended acceptance is t297 |
| File manager, terminal, editor | ordinary applications | Work as X11 programs |

### Gaps that have a task

| Part | What is missing | Task |
| --- | --- | --- |
| Window list in a panel | A read-only list, and focus after a click on a shown row | t542, t043 |
| Notifications | A path from ordinary applications to a presenter | t541 |
| Shared look and settings of components | A theme and settings service | t539 |
| Network, sound, Bluetooth, brightness, media, battery | Providers. Battery, volume and network exist to different degrees | t110 |
| Idle, screen saver, accessibility | Contracts | t110 |
| Wallpaper | A background role for each output | t049, deferred |
| Opening shell windows by key | Named openings | t540 |

### Gaps without a task of their own

These are the ones to come back to. The order is by how much of a port each
would hold up, in my judgement.

1. **The desktop itself.** Files and icons on the background need more than a
   picture. They need a surface below all windows that takes clicks, drags, a
   context menu and keys. t049 covers a background only. The table in Building on
   Sophia gives desktop icons to a shell surface, and no role offers one.
2. **Settings while running.** Xfce has one settings service that every part
   follows. Sophia's answer is the configuration file, with a graphical editor as
   an ordinary program. Such an editor needs to learn which settings exist, check
   a change and apply it. Most of the desktop profile applies at the next login.
   t539 covers the components' own theme, not this.
3. **Look of applications.** Toolkits read their theme, font size and scale from
   an XSETTINGS owner or a settings portal. Building on Sophia calls this the one
   unsolved item. A port would bring its own XSETTINGS program; whether one can
   serve all namespaces was not examined.
4. **Saving and restoring the session.** Building on Sophia gives it to Session.
   Starting applications at login exists. Remembering which were open, and where,
   does not, and has no task.
5. **System tray.** Applications put icons in a tray through X11 embedding or a
   bus. A confined bar can take neither. The services role lists a tray last and
   doubts that it has a portable form.
6. **Overlays that belong to no panel**, such as a volume display or a workspace
   name. A launcher's opening is the only general overlay now. t537 asks for a
   transient overlay in its scope; a component whose only job is one has no role.
7. **Passwords for system tasks.** A desktop brings a dialog for its host's
   authority service, such as polkit. The prompt has to be trusted by the user
   and closed to other programs. The lock's authentication and Factotum are near
   to it. No document says which of them would own this.
8. **Clipboard history and a screenshot tool.** Portals carry clipboard and
   capture. A program that keeps a history or takes a picture on a key has no
   default grant or user interface. [A stable everyday desktop](../plans/r01dsktp-a-stable-everyday-desktop.md)
   proposes screenshots by key.
9. **Window frames drawn by the desktop.** The window manager chooses styles from
   a fixed vocabulary and Engine draws them. A port cannot bring its own title
   bar artwork or buttons. This may be a choice to keep, and should then be said.
10. **Menus of applications in a panel.** A menu portal is described in Building on
    Sophia and not built.

### Changing parts while the session runs

A profile reload does not change the selected components, and a window manager
restart starts the same program. A proposal to reload the bar, the launcher or
the window manager alone, by role and never by name, is with the review lane. It
should say "any component role", so that a dock, an edge and the roles above
come under it without a new design. A window manager that saves no state must
still be replaceable: it plans again from the windows that it is given.

## Validation and remaining work

Nothing was tested. Rows marked as working repeat what other documents record.
Before one of the ten becomes a task, check it against the source and against a
real client's need: a port should supply the demand, as Lom did for the bar.

Suggested first, if a port is ever planned: 1, 2 and 4. Without them it would
look like a panel and a window manager, not a desktop.

## Connections

- [Shell gaps](itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md) and their [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md):
  the nine gaps that come before these.
- [Sharing facts between separate processes](../concepts/uy81of9i-separate-shell-processes-stay-consistent-by-sharing-modules-and-session-facts.md):
  why a desktop of many programs can still act as one.
- [Protocol gaps after the three components](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md): idle,
  accessibility and services, t110.
- [Compositor graphics queue](../plans/queue-17-compositor-graphics-and-effects.md): the background, t049.
- [Building on Sophia](../../building-on-sophia.md): where each feature belongs.
