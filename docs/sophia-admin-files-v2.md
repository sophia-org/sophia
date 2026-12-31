# Admin files, version 2

**Draft. No host serves this version and no client implements it.**
[Version 1](sophia-admin-files.md) is unchanged, byte for byte, and stays the
only served grammar until this draft is accepted.

Version 2 adds one command owner, `component`, so that a caller with the
control grant can ask a running shell component for a
[named opening](notes/decisions/ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md).
It changes nothing else. The exact tokens are in
[`sophia-admin-files-v2.kdl`](../protocol/sophia-admin-files-v2.kdl).

## Where it is served

Version 2 is a directory `v2` beside the version 1 files in the host root. It
holds its own `api`, `info`, `commands`, `status` and `ctl`. The version 1
files do not move and do not change: the `api` line, the catalog, its
generation, its count of at most 259 rows and its 39,432 bytes stay as they
are, and they never list a component command. A listing of the root shows one
new entry, `v2`. That is the only thing a version 1 client can notice.

The delegated command root has no `v2`. Its only new owner would be denied
there, and an operator would see component names that it can never use.

A client that knows version 2 opens `v2/api`. If the directory is absent the
host is older, or the root is a delegated one, and the client uses version 1
and has no component commands. Neither side negotiates.

A connection uses one version. Reading either `api` commits to nothing. The
first open of any other file fixes the version, and an open of a file of the
other set is then refused. A connection therefore has one catalog, one
generation, one `status` and one request counter, as in version 1. The
admission, the grant, the connection identity and the three deadlines in
`info` are the same in both.

## What differs from version 1

Every line starts with `v2`. The lines `api`, `info`, `ready`, `pending` and
`outcome` are otherwise version 1's. The `api` line is exactly:

```text
v2 api admin read=api,info,commands,status write=ctl\n
```

`command` and `invoke` have a second form for the new owner.

```text
v2 command policy LENGTH:NAME\n
v2 command session LENGTH:NAME\n
v2 command component ID LENGTH:OPENING\n
v2 invoke CONNECTION REQUEST GENERATION policy LENGTH:NAME\n
v2 invoke CONNECTION REQUEST GENERATION session LENGTH:NAME\n
v2 invoke CONNECTION REQUEST GENERATION component ID LENGTH:OPENING\n
```

Version 1 names cannot hold a slash, so the component and its opening are two
tokens and no name is parsed apart. ID is the `shell-component` identity of
the profile: 1 to 64 bytes of ASCII letters, digits, hyphens and underscores,
written bare, since it holds no space. OPENING is 1 to 32 bytes of the same
alphabet, counted as NAME is. Both are compared byte for byte.

Examples, each followed by LF:

```text
v2 command component bar 8:calendar
v2 invoke 7 11 31 component bar 8:calendar
v2 outcome 7 11 31 completed 0:
```

## The catalog

| Bound | Version 1 | Version 2 |
| --- | --- | --- |
| Policy rows | 256 | 256 |
| Session rows | 3 | 3 |
| Component rows | none | 32: at most 4 components with 8 openings each |
| Rows in all | 259 | 291 |
| Longest row | 152 bytes | 152 bytes. A component row is at most 122 |
| Whole snapshot | 39,432 bytes | 44,296 bytes: 64 for the header and 291 rows of 152 |

Rows are ordered by owner, in the order `policy`, `session`, `component`.
This is a stated order, not an alphabetical one. Component rows are ordered
by ID and then by OPENING, both in ASCII order. A duplicate is refused. The
decoder checks the count and the total before it allocates rows.

A component row exists only while that component is connected and its
current list holds the name. The catalog is still one immutable snapshot.

**Generation.** Version 2 has a generation of its own. It rises when the
version 1 catalog changes, when a component connects or is lost, and when a
component replaces its list with a different one. An identical list raises
nothing. The version 1 generation does not rise for a component.

A rising number tells a client to read the catalog again. It does not by
itself make an invoke stale. Session checks an invoke against the part of
the snapshot that its row came from:

- a `policy` or `session` invoke is stale only if the version 1 catalog
  changed since that snapshot. Internally it carries the version 1 generation,
  which is also what the WM is asked about at dispatch;
- a `component` invoke is stale only if that component reconnected or
  replaced its list since that snapshot.

A component that keeps replacing its list can therefore never make `logout`
or a WM action stale. How often a list may be replaced is bounded in the
shell contract.

**Without a WM.** Component rows need no WM. They are listed and served
while the WM is absent, being replaced or stopped, whenever the component
itself is connected. While the session is stopping they end as
`unavailable`.

## Invoking a component command

Session sends the component one opening request, with no argument. It never
tells the component that a caller asked, and a caller's request can never
give a popout the keys.

| Outcome | When |
| --- | --- |
| `completed` | The component acknowledged the request as consumed. Nothing says that anything is shown. |
| `unavailable` | Before the request is sent: the session is locked or stopping, the launcher is open, or the component or the name is gone. Also when the component acknowledges the request as stale, so that nothing was opened. |
| `overloaded` | The component already has an opening request pending, or its action ledger is full. Nothing was sent. |
| `timed-out` | The command deadline passed before the request was sent. Nothing was sent. |
| `indeterminate` | The request was sent and its answer was lost: the component missed its deadline or was lost, or a lock or a Session stop came first. The component may have acted. A caller must not repeat a toggle on this outcome. |
| `stale` | The row's part of the snapshot is not current. |
| `denied` | The caller has no control grant. |
| `rejected`, `committed`, `unchanged` | Never produced for this owner. |

`timed-out` keeps its version 1 meaning, before dispatch. This is narrower
than the accepted decision's wording, which names `timed-out` for a
component that does not answer. The decision needs a line to match once the
allocation owner has ruled.

The command line takes the identity and the opening as two arguments. The
`ID/NAME` spelling in the decision is the profile's binding syntax only.

**Locked.** Component rows stay in the catalog while the session is locked,
and every invoke of one ends as `unavailable`. Nothing is kept for the
unlock. Read from the source at `d7aec6cc7`: the control path does not
consult the lock for `policy` or `session` commands today. This draft does
not change that and does not rely on it.

Another component's open popout is withdrawn before the request is sent, as
the [transient rule](notes/decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
says for a Session opening.

## Not in this draft

A narrower grant for component commands alone, arguments, a reply that says
what was shown, version 2 in the delegated root, and any change to version 1
or to the operator files.
