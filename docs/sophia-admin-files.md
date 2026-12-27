# Administrative file records

Status: t254 export, bounded file client and the only Session/CLI transport.
Session and `sophia msg` use 9P2000.L. The export uses the existing
HostDomain admission and ControlTicket queue; command validation and execution
remain with their owners. The paired
[transport qualification](notes/investigations/t75i0gx8-define-bounded-administrative-file-records-before-migrating-control.md#transport-qualification-result-and-default-candidate-october-14)
(2026-10-14, source `639dab440`) and the
[installed acceptance](notes/investigations/t75i0gx8-define-bounded-administrative-file-records-before-migrating-control.md#installed-acceptance-october-15) (2026-10-15)
passed for the source and release they name. Neither certifies an installation
of a later source, including the one that retired the legacy socket.

## Selecting the transport

Session and the CLI select `9p2000.L`. `--control-transport=9p2000.L` and
`sophia msg --transport 9p2000.L` are accepted; `current-ipc` is retired and
refused on both sides (t255, 2026-11-19). `--socket PATH` overrides
`SOPHIA_CONTROL_SOCKET`. The desktop profile must still grant
`session { control "host-admin"; }`; naming the transport does not grant access.
There is no protocol probing, downgrade or retry.

A session that an older release started with `--control-transport=current-ipc`
keeps that endpoint until its next login, and this CLI cannot reach it; use
that release's own `sophia msg`. Rollback is the previous whole desktop release,
with its matching CLI and Session binaries. Never retry an uncertain mutation
while switching releases. The admission grant remains startup-only and
disabled by default.

`sophia-runtime::AdminClient` uses the independent Rust SDK's 9P pipeline. It
reads bounded snapshots under absolute deadlines, sends one complete invocation,
and reopens pending status at one-millisecond intervals until the attributed outcome
arrives or the original deadline expires. It checks connection, request and
catalog identity and the command owner's legal success outcome. Short writes,
malformed or mismatched records and lost replies leave the result uncertain.
A complete write refusal establishes non-acceptance. Any transport or protocol
failure closes the client; it never reconnects or repeats an invocation.

The CLI preserves command spelling, JSON outcome names and exit codes. The JSON
invocation `request_id` is the accepted file request identity, starting at one.
Catalog JSON retains
its existing presentation fields. These JSON fields are not a 9P wire envelope.

## Version 1 line grammar

[The admin schema](../protocol/sophia-admin-files-v1.kdl) specifies the
token order and bounds for all eight line forms. The first two tokens
are `v1` and the line kind. Decimal values and counted text have variable
byte widths. Read the remaining fields in declaration order, stopping at
the length prefix before consuming the final text.

The `ctl` file accepts one invocation record. Its corresponding `status`
record describes readiness, a pending request or an outcome; accepting bytes is
not a successful command result.
These are separate files with one versioned grammar each, not the old socket
envelope inside a 9P write.

```text
v1 invoke CONNECTION REQUEST GENERATION OWNER LENGTH:NAME\n
v1 ready CONNECTION\n
v1 pending CONNECTION REQUEST GENERATION\n
v1 outcome CONNECTION REQUEST GENERATION OUTCOME LENGTH:DETAIL\n
```

Here `\n` means one LF byte. Fields before the counted text have exactly one
ASCII space between them. CONNECTION, REQUEST and GENERATION are nonzero u64
values written in canonical unsigned decimal: no sign or leading zeroes.
LENGTH uses the same decimal spelling but allows zero and counts UTF-8 bytes,
not characters. It must equal the complete remaining text before LF. There is
no escape processing, shell expansion or trailing padding.

Every record is at most 512 bytes including LF. NAME is 1–128 bytes, using the
existing control-name rules: ASCII letters, digits, spaces, hyphens, underscores
and dots, with no leading or trailing whitespace. OWNER is `policy` or
`session`. Syntactically valid names still require catalog membership and an
admitted grant; parsing a new name never creates an operation. Existing session
operations and registered policy actions retain their existing owners.

DETAIL is at most 256 UTF-8 bytes and may be empty. Control characters are
forbidden, including CR, embedded LF, tab and NUL. OUTCOME is exactly one of
`committed`, `completed`, `unchanged`, `rejected`, `stale`, `denied`,
`unavailable`, `overloaded`, `timed-out` or `indeterminate`. Preserve the existing
distinction between policy commit, Session completion and uncertain effects.
The codec does not decide which outcomes an operation may legally produce.
Ready means this connection has not accepted a request. Pending identifies an
accepted request without claiming dispatch or success. An outcome preserves the
request's identity and catalog generation, including when its effects are uncertain.

Examples, each followed by LF:

```text
v1 invoke 7 9 12 policy 8:next tab
v1 invoke 7 10 12 session 10:restart-wm
v1 outcome 7 9 12 committed 0:
v1 outcome 7 10 12 indeterminate 19:completion not seen
```

## Discovery records

`api` identifies the role, its file grammar revision and the supported
read and write operations. Version 1 has one exact ASCII line, including
the final LF.

```text
v1 api admin read=api,info,commands,status write=ctl\n
```

The host and delegated command roots serve the same line under their
own admission and revocation checks. It describes file modes only.
The catalog, command budget and grant still determine which requests
can reach an owner. Reading `api` leaves catalog discovery, request
identity and `status` unchanged. It reveals no commands or other clients.
The existing `info` and `status` snapshots describe this connection.

`sophia msg api` and `sophia operator api` open only `api` and require the
complete line and EOF. With `--json` the `api` field holds that line
without its LF. On older exports the file may be absent. An explicit
query then fails. Existing clients need no new startup exchange.

`info` describes the admitted connection and its service session:

```text
v1 info SESSION_LOW SESSION_HIGH CONNECTION COMMAND_MS FRAME_MS IDLE_MS\n
```

The session identity consists of two u64 words in canonical unsigned decimal.
Either word may be zero; the pair must not be all zeroes. CONNECTION is nonzero.
The three timeout fields are nonzero u32 milliseconds. They describe the command
deadline, incomplete transport/reply deadline and idle deadline. The initial
service values remain 10000, 2000 and 60000 ms. These fields do not extend a
command's deadline when its status is read. The complete record is at most 512
bytes. A new service session is a new identity; clients must not replay an
uncertain invocation after reconnecting.

`commands` is one immutable catalog snapshot, with a header and exactly COUNT
rows. Each row ends in LF:

```text
v1 catalog GENERATION COUNT\n
v1 command OWNER LENGTH:NAME\n
```

GENERATION is a nonzero canonical u64. COUNT is canonical decimal, from 0 to
259. NAME follows the invocation rules. Rows are strictly ordered by owner
(`policy` before `session`), then by ASCII name; duplicates are forbidden.
There may be at most 256 policy actions. Session names are limited to `logout`,
`reload-profile` and `restart-wm`. This preserves the current catalog; it adds
no executable selection or output invocation. An empty catalog is valid.

The complete snapshot is at most 39,432 bytes: a 64-byte header allowance plus
259 rows of at most 152 bytes. The decoder checks the total bound and count
before allocating rows. Missing rows, surplus rows, malformed names, unknown
owners and unsupported Session names are refused. The encoder validates the
same catalog before formatting. A catalog supplies names, not permission to
invoke them.

## File lifecycle

The opt-in runtime export implements these rules above the shared 9P core.
The [bounded lifecycle model](../validation/specula/admin-file-lifecycle/README.md)
checks cancellation, replay, status retention and unsettled execution custody.
Owner integration is checked with a generic supervised policy fixture.
An independent Go client checks the administrative records
and file lifecycle. The qualification records linked above cover performance
and one installed session.

| File | Open mode | Read or write behavior |
| --- | --- | --- |
| `info` | Read-only | Connection identity and limits, pinned at open. |
| `commands` | Read-only | Current complete catalog, pinned at open. |
| `status` | Read-only | Current ready, pending or outcome record, pinned at open. Reopen to observe a change. |
| `ctl` | Write-only | One complete invocation per offset-zero write, at most 512 bytes. |
| `api` | Read-only | Fixed version and file modes, pinned at open. |

Reads accept byte offsets and short counts within their pinned snapshot, with
EOF at its end. No read consumes an outcome. Writes to read-only files, reads
from `ctl`, nonzero write offsets, partial lines and multiple lines fail before
dispatch. There is no cross-write staging. The negotiated message size must
accommodate a complete 512-byte control write plus its 9P framing.

Keep one pending request and one current outcome per admitted connection.
Reserve the ticket and outcome capacity before accepting an invocation. A
strictly newer accepted request acknowledges the previous outcome; no separate
acknowledgement command is needed. Malformed, replayed or capacity-refused
writes cannot erase that result or advance the request watermark. Once accepted,
stale-generation and unknown-command refusals produce attributed outcomes and
consume their request identity. Counter exhaustion refuses further requests.
An indeterminate result does not release an unsettled execution ticket.

Opening `commands` establishes that connection's discovered generation. The
client must read and validate the full snapshot before invoking; the server
still checks the current generation and command at dispatch. Limit retained
catalogs to one per connection: concurrent opens share it until its last fid
closes. Bound all remaining fids and pinned status records through the shared
core's declared limits. New opens and operations on retained fids must recheck
admission. Old snapshots cannot authorize a stale command.

Flushing a status read or closing its fid only drops that read or snapshot.
Clunking `ctl` does not cancel an accepted command. Connection loss cancels a
queued ticket through the existing owner; it cannot undo a dispatched effect.
A cancelled write reply is not evidence that the command did not execute.
The client must report uncertainty whenever it cannot establish a terminal
outcome, and must not reconnect and replay. Service restart invalidates old
connections and does not reconstruct their results.

Session owns the service for its entire lifetime. Dropping the service stops
and joins its worker, closes old fids and cancels undispatched tickets before
removing the endpoint. A fresh service has a fresh session identity and no old
results. Retained owner tickets refer to their original state, so a late finish
cannot settle the new service's matching connection/request numbers. Replacing
only the service beneath surviving Session command owners is not a supported
hot-reload path. A process crash loses volatile outcomes; this interface does
not provide durable exactly-once execution across restarts.

`Tversion` releases fids but preserves the transport's connection identity,
request watermark, pending ticket and visible outcome. A subsequent attach on
that transport cannot repeat an accepted request. Closing the root fid likewise
does not create a new administrative identity.

## Runtime limits and admission

`bind_files` creates a private `admin.9p` socket beneath an owned, private
runtime directory. It admits at most 32 connections. Each connection has at most
16 fids, eight pending wire requests and 128 KiB of unsent replies. Negotiated
message sizes range from 1,024 to 65,536 bytes. Snapshot QIDs and administrative
connection identities never wrap or reuse values within a service session.

The worker closes a connection that has not attached within two seconds, or
has no authorized file activity for sixty seconds. It also closes a connection
after two continuous seconds of buffered input or unwritten replies. Partial
input cannot renew that interval by arriving a byte at a time. A complete,
drained exchange ends the interval; semantic command execution does not count
as blocked wire work. The ten-second command deadline produces `timed-out`
before dispatch and `indeterminate` after dispatch may have begun.

The sixteen-ticket limit includes dispatched work whose result is already
indeterminate. Only owner settlement releases that capacity. Capacity refusal
returns `EAGAIN`; a second invocation while this connection still has a pending
result returns `EBUSY`. Neither advances the request watermark. Malformed lines,
wrong connection identities and replay return `EINVAL`. These transport errors
are distinct from an accepted request's attributed command outcome.

The connection value must match the admitted attach, not select another caller.
The owner must verify catalog generation and action identity immediately before
dispatch, preserve monotonically scoped request identities and refuse replay.
The worker rechecks HostDomain on each operation, on retained fids, at the
ticket's claim handshake and before sending snapshot bytes. It holds the
publication guard while admitting an invocation or delivering those bytes.
A codec consumes exactly one complete record; it is not a stream accumulator.
No 9P flush, clunk or disconnected reader may undo a committed effect
or authorize a retry after an indeterminate result. Admission must be rechecked
at the existing claim boundary. Read-only inspection grants no command access.

Use the existing `ControlCommand`, `ControlCatalog` and `ControlOutcome` values
in `sophia-protocol::control_records`. No duplicate command executor belongs
in the file adapter.
The deferred output-process invocation extension is excluded.

## Validation

`sophia-protocol/tests/admin_files.rs` checks independent literal records,
non-ASCII byte counts, command spaces, exact bounds, every outcome, zero and
overflow identities, noncanonical numbers, unknown versions/owners/outcomes,
missing or duplicate line endings and embedded control characters. These are
codec controls, not proof of admission, replay prevention or live execution.
`admin_discovery.rs` adds literal discovery/status records, full-size catalogs,
strict sorting and command membership, malformed counts, identities and deadlines.

`sophia-runtime/tests/admin_file_service.rs` uses literal 9P messages over Unix
sockets to check admission revocation, snapshot pinning, short reads, replay,
wire resets, connection/fid limits, access modes, incomplete frames and owner
claim/settlement. `admin_file_deadlines.rs` exercises the real ten-second
deadline, distinguishes queued cancellation from uncertain execution, and
checks capacity retention and late-result fencing. These tests use the public
service/ticket API, not a private test-only executor. They do not establish
performance or live-session acceptance. `admin_file_recovery.rs` adds service
teardown, fresh-instance result isolation, file-client settlement and no-replay
checks. `admin_client_refusals.rs` supplies malformed role records inside valid
9P replies. CLI tests run discovery and outcome checks and refuse the retired
selector. The generic Session owner test checks policy commits, WM replacement,
stale actions, reload settlement and logout. It does not launch
an installed desktop or prove recovery after a whole-process crash.

`admin_files_oracle.rs` runs the pinned third-party Go 9P client against the
production export. It checks discovery, modes, malformed records, settlement,
snapshot retention, replay, stale/unadvertised commands and revocation, including
denied reattach. Its deliberately wrong owner settlement must fail. Rust supplies
controlled owner timing; the Go peer imports no Sophia record codec. This is
interoperability evidence, not live command or recovery acceptance.

The [t254 investigation](notes/investigations/t75i0gx8-define-bounded-administrative-file-records-before-migrating-control.md)
records implementation progress and remaining gates.

## Agent files

These two exist only when the desktop profile has a valid
[`agent-access`](configuration.md#agent-access) entry. They are read-only text outside the
version 1 line grammar, and are not listed in `api`.

`agent` says how things are now:

```text
state on
since 2026-12-27T14:03:11Z
until 2026-12-27T14:18:11Z
apps colour
client 4711 /usr/bin/sophia
last 2026-12-27T14:03:20Z connected client=4711 program=/usr/bin/sophia
```

While access is off, `state off` stands alone or is followed by `ended` with the time and the
reason. A `barred` line says that a listed application changed, and that access stays off
until the next login. `client none` means that no agent is connected. Later versions may add
lines, so ignore unknown ones.

`agent-log` keeps the last 256 lines of this login. The first line, `older N`, counts
those that are gone. It records switching on and off, connections, refusals, launches,
windows, and the kind and outcome of each input event. Refusals get one line a second,
and `refused more=N unrecorded=M` counts the others. It never records which key or where
a click was. Open a file again to read it anew. The file ends with the login. The
session log keeps the same lines, without the names of programs and applications.
