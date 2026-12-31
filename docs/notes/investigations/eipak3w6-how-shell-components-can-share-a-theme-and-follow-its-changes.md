---
id: eipak3w6
date: 2026-12-30
kind: investigation
status: investigating
tags: [investigation, shell, configuration]
---
# How shell components can share a theme and follow its changes

## Question

t539 asks for one read-only theme source that the desktop profile can grant to
several components, which they follow without a relaunch. What may a component
read today, what happens when that file is replaced, and how could it learn of a
new version on Linux and macOS?

## Evidence

Read at `7021d8126`, without building or running Sophia. One small sandbox
test ran on macOS. Nothing ran on Linux.

### What a component may read today

A protected component on Linux sees:

- the system paths and Nix store that every Bubblewrap domain gets
- its executable
- the directory that holds its shell socket, read-only
- the one path that its `config` setting names, read-only

Its environment is cleared, and Session sets `SOPHIA_SHELL_CONFIG` to the path.
`component_launch.rs` in `sophia-session` builds this policy, and
`supervisor/protection.rs` in `sophia-runtime` turns it into mounts. The
component cannot widen it. Two components may already name the same `config`
path, because each has its own domain. A component has one such path, so sharing
it means sharing all settings.

### Whether the path may be a directory

The code accepts one. It resolves the path, checks that it exists and binds it,
and no check requires a file. [Configuration](../../configuration.md) says
otherwise: the setting selects a private *file*, and Session mounts only that
file. **The code is looser than the contract.**

Session also resolves symlinks before it binds. A path that resolves into
`/nix/store` is refused at launch, because `protection.rs` allows no binding
that overlaps the store. This is from reading and was not tried.

### Whether a bound file follows an atomic replacement

| Grant | Linux, Bubblewrap | macOS, path rule |
| --- | --- | --- |
| One file | Expected: no. The mount holds the old file | Observed: yes, on a new open |
| Its directory | Expected: yes, on a new open | Observed: yes, on a new open |

The Linux column follows from how bind mounts work and **has not been tested
here**. Session also resolves symlinks only at launch, so a switched symlink
would not be followed on Linux in either case.

The macOS column comes from `sandbox-exec` on Darwin 27.3 with a `literal` and
a `subpath` rule, the two forms that Procage policy 0.17.1 documents. In both, a
descriptor opened before the replacement kept the old contents. The directory
rule also exposed a neighboring file. The file rule did not. A symlink to a file
outside the grant was refused.

### What macOS allows

`procage_darwin.rs` gives file rules to the window manager only. The shell probe
and the providers must have no path and no environment variable, and are refused
otherwise. There is no Procage launch for an ordinary shell component yet, and
so no `config` path there.

### What could announce a new version

- `ConfigWatcher` in `sophia-config` watches a file's directory, so it sees a
  replacement. It works on Linux only and returns an error elsewhere.
- Profile reload keeps running components, and their settings wait for the next
  login.
- The [services role](../../sophia-service-files.md) already gives a component a
  separate, default-denied reader grant. It announces versions, merges missed
  ones and pins an open object. It works over a named socket and over an
  inherited stream. Revision 5 also has a service that Session supplies without
  a provider process.

## Finding and resolution

Three ways were compared.

| Way | For | Against |
| --- | --- | --- |
| Bind a directory and read it again | No wire change | Exposes neighboring files, needs a watcher in each client and a file rule on macOS |
| A notice on each shell role connection | No second connection | Changes the shell layout that t535 to t538 also need to change |
| An object in the services role | Reuses the grant, journal, pinning and both transports | Needs a revision, and a client needs a reader connection |

### Recommended design

**Session reads the file and serves its bytes as a `theme` object in the
services role.** Components get no new path.

```kdl
session {
    theme "/absolute/path/to/theme"
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar"
        services "theme"
    }
}
```

- There is one theme for each session, with no provider and no actions. A grant
  without a configured theme is a configuration error.
- Session does not parse the contents. It bounds their size, with 64 KiB
  proposed. The present limit of 1,024 bytes for a record is too small, so the
  object needs its own limit.
- The object carries a version number that is the same for every reader.
- **Components switch one after another.** Each sees a whole version, never a
  mixture. Session does not wait for them, because one stalled component could
  then hold back the rest. A component that cannot use a version keeps its last
  good one, so two components can differ until the file is corrected.
- If the file is missing, too large or unreadable, Session keeps the last good
  version and reports the error to the operator.
- A lock withdraws other services. It must not withdraw the theme, or components
  would lose their appearance. A new version waits for the unlock.
- Session reads the file again on `reload-profile`, on every host, and also when
  the watcher reports a change on Linux.
- The grant ends with the launch or the reader connection.

A theme alone does not let a component's own `config` change without a relaunch.
The [proposed decision](../decisions/x755bnfr-serve-a-shared-theme-and-component-settings-through-the-services-role.md)
adds a second object for that.

### This needs a decision record

It adds a service revision, a new size limit and an exception to the lock rule.
niltempus also has to choose the size, whether switching one after another is
acceptable, and whether programs started by a recipe may read the theme. The
recommendation for the last is no. No code, layout or SDK should change before
that.

## Evidence from the finished service

Run on 2026-12-30 in a QEMU guest on Linux 6.18.71, with Session from the signed
commit `c5ebb270f`. Two trial programs built on the published Rust SDK `890dea090`
ran as a bar and an edge component, each in its own sandbox, and printed what they
received. Neither drew anything.

| Edit in the guest | Bar | Edge |
| --- | --- | --- |
| None, first read | theme 1, its own settings 1 | theme 1, its own settings 1 |
| Theme replaced by a rename | theme 2 | theme 2 |
| Three replacements in a row | theme 3, the last one | theme 3, the last one |
| Theme deleted | no change | no change |
| Theme restored with new contents | theme 4 | theme 4 |
| The bar's settings replaced | settings 2 | no change |

Session launched each component once. Neither exited, and each printed the same
start time throughout. The session log reported the missing file once and its
return once. An earlier boot tested nothing, because the trial programs did not
offer the capabilities that their roles require.

This was one boot, on local files. It shows no physical desktop, no lock, no
stalled component and no C client. Tests of the file exports cover the lock and
the stall, and both SDKs read the same golden records.

**A slow filesystem can stall Session.** It reads both files on its owner loop.
Opening them without blocking protects against a pipe or a device, but not
against a network or failing disk that is slow to answer. A file on such a disk
would hold up the desktop while Session reads it. Use local files. Reading on
another thread would remove the limit, and nothing has needed it yet.

## Validation and remaining work

Tests the design needs:

- a profile without the grant, where the theme is absent from the root and
  cannot be opened
- two components that receive the same version after an atomic replacement, with
  neither process relaunched
- one stalled component, while the other still changes
- a held old version that stays whole while a new one is published
- a missing file, a file at the size limit and one byte past it
- several quick replacements, where a reader ends on the newest
- a replacement during a lock, seen only after the unlock
- a reader on an earlier revision, whose other services still work
- the same golden records read by the C and Rust SDKs, over both transports

Still open:

- the Linux column above, with a file, a directory and a switched symlink
- whether `config` should refuse a directory, or its contract should allow one
- a `config` path that resolves into the Nix store

The [task ledger](../../../todo.md) owns the state of t539.

## Connections

- The [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t539)
  sets the scope and exit.
- The [earlier investigation](itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md)
  left the directory, replacement and Procage questions open.
- The [session and power decision](../decisions/k7r2wmze-let-granted-bars-lock-log-out-restart-and-shut-down.md)
  is the precedent for a service without a provider.
