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
are, and they never list a component command. A host lists `v2` in its root
only when it serves version 2, after the existing entries, as it lists the
optional files only when they are present. That entry is the only thing a
version 1 client can notice, and a client that checks the listing exactly
will fail on it. One such check exists: the admin oracle
(`tools/9p-oracle/cmd/admin-oracle/main.go`) requires exactly five entries.
It keeps its run against a host without version 2 and gains a second run
against one with it.

The delegated command root has no `v2`. Its only new owner would be denied
there, and an operator would see component names that it can never use.

A client that knows version 2 opens `v2/api`. If the directory is truly
absent the host is older, or the root is a delegated one, and the client uses
version 1 and has no component commands. Any other error is an error: the
client does not fall back, and it never repeats a request in the other
version. Neither side negotiates.

A connection uses one version. Reading either `api` commits to nothing, and
neither do the root's other files, `profile`, `agent` and `agent-log`, which
belong to no command grammar. The
first successful open of any other file fixes the version, and an open of a
file of the other set then fails. The choice lasts for the connection, across
a new `Tversion` and a reattach. A connection therefore has one catalog, one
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

**Generation.** A connection holds one bounded snapshot of the catalog, as
in version 1, and the version 2 generation names that snapshot. It is a
counter of its own that never wraps. It rises when the version 1 catalog
changes, when a component is launched or lost, and when a component's list
changes. A list equal byte for byte to the current one raises nothing, and
Session coalesces replacements as the shell contract bounds them. The
version 1 generation does not rise for a component.

A rising number tells a client to read the catalog again. At dispatch
Session checks only the owner of the row that was invoked, against what the
snapshot held for it:

- for `policy` and `session`, the version 1 generation, which is also what
  the WM is asked about;
- for `component`, that component's exact connection and list version. A
  component that reconnects publishes a new list, with or without a relaunch. A name
  that left the list and came back is a new version, and the invoke is stale.

One component can therefore never make `logout`, a WM action or another
component's command stale.

**What a component command depends on.** A live Session and that
component's presented surface. In shell revision 21 only a bar advertises
openings, so the catalog holds at most 8 component rows from one component.
The bounds above leave room for the other roles. It does not depend on the WM, and
is served while the WM is absent, being replaced or stopped.

## Invoking a component command

Session sends the component one opening request, with no argument. It never
tells the component that a caller asked, and a caller's request can never
give a popout the keys. The request names the bar's live presentation, with
real identities. A bar with nothing presented cannot be asked.

**Before and after the claim.** Session claims the request before its first
effect outside itself. Withdrawing another component's popout is such an
effect, and so is sending the request. Before the claim the command can
still be cancelled cleanly. After it, an answer that does not arrive is an
uncertain outcome. Nothing is replayed, and custody that is not settled is
not released.

The service ends a queued command as `timed-out` by itself when its
deadline passes, at any time before the claim and whatever the order below
would have said. A caller cancels only by losing its connection. Its queued
request is then dropped, and no outcome is written, since nobody is left to
read one. The order covers a request that
Session comes to dispatch. The first row that applies gives the outcome.

Session reserves the pending place and the queue credit for the request
before it claims, so that nothing is withdrawn for a request that cannot be
sent.

| Order | Condition | Outcome | DETAIL |
| --- | --- | --- | --- |
| 1 | The caller has no control grant | `denied` | empty |
| 2 | GENERATION is not the connection's snapshot, or the component's connection was lost or replaced, or its list changed since | `stale` | empty |
| 3 | The identity and opening were not a row of the snapshot | `unavailable` | `unknown` |
| 4 | The session is stopping | `unavailable` | `stopping` |
| 5 | The session is locked | `unavailable` | `locked` |
| 6 | The component is still connected and its grant was revoked | `unavailable` | `revoked` |
| 7 | The bar has nothing presented | `unavailable` | `absent` |
| 8 | The launcher is open | `unavailable` | `launcher` |
| 9 | An opening request is pending for the component, or no place or credit can be reserved | `overloaded` | empty |
| — | Claimed. Another component's popout, if open, is withdrawn. The request is sent. | | |
| 10 | The component acknowledged it as consumed | `completed` | empty |
| 11 | The component acknowledged it as stale | `unavailable` | `declined` |
| 12 | No answer: a missed deadline, a lost component, a lock or a Session stop | `indeterminate` | empty |

`completed` says that the component took the request. Nothing says that
anything is shown. A stale acknowledgement means the opening did not happen.
It does not bring back a popout that was withdrawn for it. On
`indeterminate` the component may have acted, and a caller must not repeat a
toggle. `rejected`, `committed` and `unchanged` are never produced for this
owner.

**Between the claim and the send.** Withdrawing another component's popout
can take time. Just before it sends, Session checks again that the session
is not locked, that the component has the same connection and the same list,
that its grant stands and that its bar is still presented. If any of these
changed, the request is not sent. Session never delivers it into a lock,
never holds it for the unlock and never sends it to a later connection, a
later list or a later presentation of the component.

The outcome is then `indeterminate`. It is written when the withdrawal
settles or at the command deadline, whichever comes first, and is never
overwritten. If the deadline comes first, Session keeps the ticket and its
custody until the withdrawal settles, although the caller already has its
outcome.

`timed-out` keeps its version 1 meaning, a deadline that passed before
dispatch. The [decision](notes/decisions/ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md)
says the same since its clarification of 2026-12-31.

The command line spells the two tokens as one argument, `ID/NAME`, as a
profile binding does. The file grammar keeps two tokens.

**Locked.** Component rows stay in the catalog while the session is locked.
An invoke that reaches row 5 ends as `unavailable`. One that an earlier row
catches ends as that row says, `denied`, `stale` or `unavailable`. Nothing is
kept for the unlock. Read from the source at `d7aec6cc7`: the control path does not
consult the lock for `policy` or `session` commands today. This draft does
not change that and does not rely on it.

Another component's open popout is withdrawn before the request is sent, as
the [transient rule](notes/decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
says for a Session opening.

## Not in this draft

A narrower grant for component commands alone, arguments, a reply that says
what was shown, version 2 in the delegated root, and any change to version 1
or to the operator files.
