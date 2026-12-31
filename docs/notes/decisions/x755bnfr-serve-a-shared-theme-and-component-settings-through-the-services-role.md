---
id: x755bnfr
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, services, shell, configuration]
---
# Serve a shared theme and component settings through the services role

**Accepted on 2026-12-30.**

## Context

Components that should look alike have no common file to read, and none of them
can follow a change without a relaunch. t539 asks for both. The
[investigation](../investigations/eipak3w6-how-shell-components-can-share-a-theme-and-follow-its-changes.md)
found why a file grant does not solve this well:

- On Linux a bound file is expected to keep its old contents when an editor
  replaces it. This is not yet tested.
- On macOS an ordinary shell component has no protected launch yet, and
  providers launch with no file access at all.

Lom's first need is close but different. Its t014 waits because an edited
`config` file is not seen. **A shared theme alone does not answer that.** This
record therefore covers two objects that are carried in the same way.

## Decision

Add two services in the next free contract revision, 6 today. Session supplies
both from files that the operator names. Neither has a provider or actions.

| Service | Contents | Who gets the same bytes |
| --- | --- | --- |
| `theme` | The session's one theme file | Every component with the grant |
| `settings` | The file named by that component's own `config` | That component only |

```kdl
session {
    theme "/absolute/path/to/theme"
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar"
        config "/absolute/path/to/panel/settings"
        services "theme" "settings"
    }
}
```

Everything stays denied by default. A grant for `theme` without a `theme` file,
or for `settings` without `config`, is a configuration error. `config` and its
mount keep working for components that do not ask for `settings`.

### The format belongs to the clients

Session never parses the bytes, and Sophia names no format or toolkit.
Components that share a theme agree on its format among themselves. Session
checks only that the source is a regular file within the size limit.

### How the bytes are carried

| Bound today | Effect |
| --- | --- |
| Journal of 64 records and 4,096 bytes | **Unchanged.** It carries only the existing small `ObjectPublished` announcement, never the contents |
| Whole record of 1,024 bytes | **Exceeded by these two objects only.** Each gets its own limit |
| Eight services | **Raised to 16.** Six exist and these make eight, while Bluetooth, brightness, media and a tray are still to come under t110 |

Each object is one record: the usual 32-byte header, a short body with a version
number and a length, then the bytes. A reader opens the file and reads it at
increasing offsets, as it reads any 9P file. The open pins one whole version, so
a later one cannot mix with it. Candidates, events and all other objects keep
the limit of 1,024 bytes. `limits` still reports 1024, because it is the same in
every revision, so the contract states the new limit.

The journal has room for 16 services. An `ObjectPublished` record is 56 bytes,
and a reader holds at most one unacknowledged for each service. With the two
records from negotiation, 40 and 48 bytes, that is 18 of 64 records and 984 of
4,096 bytes, before any action results. Raising the number adds no service and
grants nothing.

The version number for `theme` is the same for every reader. The object
generation stays separate for each connection, as it is now.

### Following a change

- Session reads the files at login and on `reload-profile`, on every host. On
  Linux it also reads them when its file watcher reports a change.
- An unchanged file publishes nothing. Several quick changes may be merged, and
  a reader ends on the newest version.
- Session waits for no component. One that cannot use a version keeps its last
  good one.
- If a file becomes missing, too large or unreadable, Session keeps the last
  good version and tells the operator. If it was never readable, the service is
  `waiting` and the component uses its own default.
- The grant ends with the reader connection or the launch. Changing a grant
  needs a new login, as for every component setting.

### Lock

A lock sets every other available service to `waiting`, and a reader must then
hide its facts. **`theme` and `settings` keep their state.** Otherwise each
component would have to drop its appearance at every lock.

All other lock rules hold: no announcement, and no new open until the unlock.
Nothing is disclosed, because a component keeps only bytes it already had. They
are the operator's own files, not facts about the host or the user's activity,
and a component cannot draw over the lock.

## Choices for niltempus

| Choice | Options | Recommended |
| --- | --- | --- |
| 1. Size limit for each file | 16, 64 or 256 KiB | **64 KiB.** With four components, Session holds at most the current theme and four older pinned ones, or 320 KiB, and 512 KiB of settings |
| 2. How components switch | One after another, or all together | **One after another.** Switching together needs a barrier, and one stalled component would hold back the rest |
| 3. Programs started by a recipe | May read `theme`, or not | **Not now.** No client needs it, and it can be granted later |
| 4. Include `settings` | In the same revision, later, or not | **Same revision.** It meets Lom's need with the same mechanism and avoids a second change to both SDKs |

## Alternatives

- **A read-only directory grant in the launch policy.** It needs no wire change
  and could carry settings as well as a theme. It shows the component every file
  in the directory, and each client needs its own watcher. It has no path on
  macOS until ordinary components have a protected launch there. It remains a
  possible Linux-only step if this record is refused.
- **An object on the component's own shell role.** It needs no second
  connection. It would change the shell layout while t535 to t538 also change
  it, and would repeat the grant, version and pinning rules that the services
  role already has. It stays open if niltempus wants every component to have a
  theme without a reader connection.
- **Relaunch components after a change.** It works today, but the screen loses
  each component for a moment and any open popout closes.
- **A theme format defined by Sophia.** Components could then differ less, but
  Session would have to follow every toolkit's needs.

## Consequences

- A component that wants either object opens a reader connection. A component
  that already reads host services uses the same one.
- Both SDKs must accept a larger record for these two objects only. Clients of
  earlier revisions keep every rule they had.
- The services limit rises once, in this revision, so the next four services do
  not each need to change it.
- Two components can show different versions for a while, or until the operator
  corrects a file that one of them cannot use.
- A host without a watcher needs `reload-profile` after an edit.
- On Linux the watcher follows the name that the profile gives, not the target of
  a link. Session sees the link replaced, but not an edit to the file behind it.
  The operator then runs `reload-profile`, or names the real file.
- **A client does nothing for either case.** It cannot see the path or tell why no
  new version came. It keeps what it has, waits for the next announcement and
  never polls or reconnects to look for a change.

### A separate small fix

[Configuration](../../configuration.md) says that `config` selects a file, but
the code also accepts a directory. **The code should change**, because a
directory grants more than the contract states. The launch policy and
`check-session-profile` should both refuse anything but a regular file, with a
test for each. This needs no task and does not depend on this record. A profile
that names a directory today would then be refused at login, so the message must
say why.

## Acceptance and connections

niltempus accepted this on 2026-12-30 with the choices as recommended. The basis is one model for the four component records of that day: what a component may learn or cover follows Sophia's accepted contracts, what the user sees follows the conventions that panel shells already follow, and sizes, counts and timeouts are defaults that may change without a successor record. That covers 64 KiB, switching one after another, no recipe readers for now, settings in the same revision and the raised services limit. After acceptance the order is the contract, layout and golden
records, both SDKs, Session, and then a client. The investigation lists the
tests. `settings` adds one: a component never receives another's file.

- The [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t539)
  sets the scope and exit of t539.
- [Service files](../../sophia-service-files.md) is the contract this would
  extend.
- The [session and power decision](k7r2wmze-let-granted-bars-lock-log-out-restart-and-shut-down.md)
  set the precedent for a service that Session supplies itself.
