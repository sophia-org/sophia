# Scripting Sophia

**Role:** normative architecture and CLI contract.
**Status:** experimental session control service and `sophia msg` implemented
for registered policy actions and confirmed WM restart. Control is disabled by
default; `session { control "host-admin"; }` enables it at session startup.
The [private operator trial](sophia-operator-files.md) reuses the command
records for delegated policy actions. No installed session issues these grants.

Sophia supports the architectural goal of a scriptable display server with
replaceable window-manager and shell clients. Scripts request deliberate
changes through a session-owned interface. Each authority interprets its own
operations, and Engine retains validation, scene state, input, rendering,
presentation, and scanout.

This contract applies to any conforming WM or shell. It requires no particular
client executable, implementation language, or private command vocabulary.
[Architecture](architecture.md) owns the authority boundaries;
[Namespaces and Portals](namespaces-and-portals.md) owns resource isolation
and transfers; the [native protocol family](sophia-policy-ipc.md) owns shared
wire and lifecycle rules. This document owns scripting-specific requirements
within those contracts. The [administrative file records](sophia-admin-files.md)
define the independent-client surface.

## Current And Proposed Support

| Capability | Current state | Extension boundary |
| --- | --- | --- |
| Named WM actions | The WM registers bounded action names and ordinals; existing policy requests carry argument-free actions | Implemented discovery and invocation through the session endpoint |
| WM restart | Scripted restart completes after the intended replacement commits a usable policy | Profile reload remains unadvertised pending transactional repair |
| Shell behavior | Negotiated descriptor, candidate, presentation, and activation exchanges | A generic shell command catalog needs a separate protocol extension |
| Parameterized commands | The WM action path has no arbitrary argument payload | Specify a bounded argument contract before adding setters |
| State queries and event subscriptions | [WM inspection](sophia-wm-inspection.md#files-and-records) serves admitted readers a snapshot and a retained event stream | [t370](notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#t370) covers scripting across roles and languages |
| Public control endpoint | Explicit host-admin opt-in, bounded worker, typed owner settlement | Delegated callers need a separate authorization contract |

The existence of a session operation or role message does not make it a public
scripting API. In particular, a shell activation acknowledgement is not a
general command-injection mechanism.

## Ownership And Routing

```mermaid
flowchart LR
    Script[Script or CLI] --> Admission[Session control admission]
    Admission --> Owner[Responsible authority]
    Owner --> Validation[Validation and settlement]
    Validation --> Result[Correlated result]
    Result --> Script
```

| Owner | Responsibility |
| --- | --- |
| Session runtime | Endpoint creation, caller admission, command authorization, routing, supervision, revocation, and bounded transport I/O |
| WM client | Registered spatial-command semantics, private model changes, and layout/focus proposals |
| Shell client | Shell presentation policy and permitted interactions within its negotiated role |
| Engine | Authoritative input, scene validation, atomic visual commit, rendering, presentation, and scanout |
| Input, output, session, and portal services | Their existing device, topology, process, capture, and transfer operations under the corresponding authority contracts |

The runtime routes a spatial command without learning the WM's layout
semantics. The WM reduces the admitted action against its private state and
returns a proposal through its existing role connection. The same validation
and settlement rules apply regardless of whether a request originated from a
physical binding or an authorized script. Script provenance must not be
represented as a fabricated physical keypress or trusted user gesture.

No policy process may own a client-facing endpoint. WMs and shells connect to
the session; they do not listen for scripts. The public control endpoint must
be separate from the supervised role endpoints. An admitted scripting client
does not become a WM, shell, or broker peer, and cannot forward their protocol
messages or capabilities as commands.

Scripting also creates no direct WM-to-shell channel. Role-to-role effects
continue through their existing authority paths, including Engine commits and
broker-mediated activation. Session reload, restart, and launch retain their
session ownership even when a WM exposes bindings that request them.

## CLI

```sh
sophia msg api
sophia msg commands
sophia msg policy 'registered action name'
sophia msg session
sophia msg session restart-wm
sophia msg session reload-profile
sophia msg session logout
sophia msg --json commands
```

An explicit `--socket /absolute/path` overrides `SOPHIA_CONTROL_SOCKET`.
Session and the CLI use the [administrative 9P files](sophia-admin-files.md).
The `current-ipc` control socket is retired and its selectors are refused.
There is no protocol probing or automatic fallback after a failed command.
The session exports that variable to its host application launches. There is
no guessed endpoint. Human-readable output is the default; `--json` uses the
independent reference client's catalog/outcome shape. Exit status is 0 for
successful owner settlement, 1 for a server-reported failure, and 2 for local,
transport, or uncertain-reply failure. The client never retries a mutation.
`reload-profile` is settled by the Session reload owner; discovery determines
whether it is available to this caller.

`api` prints the [role version and file modes](sophia-admin-files.md#discovery-records)
without reading the catalog. With `--json` the `api` field contains the
verified line without its trailing newline.

`commands` discovers the operations available to the authorized caller in the
current session. Policy names come from the active WM's admitted catalog;
Sophia must not maintain a second list of WM-specific verbs. Public callers
select names, rather than supplying internal action ordinals, session tokens,
or target handles. Discovery is bounded and does not disclose application
metadata or the WM's private model.

The first policy-command scope is existing argument-free actions. A WM can
provide steps, preset cycles, or bounded configured slots through that catalog.
Absolute setters and other parameterized commands require a separately
specified argument contract: transport bounds belong to Sophia, while spatial
meaning and value validation belong to the WM. Arbitrary payload forwarding
must not stand in for that contract.

Shell discovery and invocation are future extensions. They require negotiated
commands and outcomes appropriate to the shell role. Script access must not
turn a shell into a placement authority or authorize it to select an arbitrary
application by identity. Targeted activation retains its existing broker,
recipient, generation, and presentation requirements.

The host control and WM inspection permissions are independent. An admitted
WM inspection reader can query snapshots and watch events.
Permission to change a workspace does not imply permission to enumerate
window titles, read clipboard contents, capture pixels, or subscribe to
application activity. General process execution and synthetic input are also
outside the first command scope.

### An agent's input

While the person has switched [agent access](configuration.md#agent-access) on, one program
can use the listed applications, or the whole desktop, through `sophia agent`. It reads one JSON request from
each line of stdin and writes one answer to each line of stdout:

```sh
printf '%s\n' '{"op":"windows"}' | sophia agent
```

| Request | What it does |
| --- | --- |
| `{"op":"windows"}` | Lists the open windows with `id`, `application`, `width` and `height` |
| `{"op":"launch","application":"NAME"}` | Starts a listed application. `ok` does not say that its window is open. |
| `{"op":"key","window":"ID","key":"escape"}` | Presses and releases one key |
| `{"op":"click","window":"ID","x":10,"y":20}` | Clicks the left button at a place in the window |

`key` and `click` reach only the window that has the focus. For any other the answer is
`not focused or not shown`. Without `reach="desktop"` an agent has no action that moves the
focus, so there it can use only the window that the person has chosen.

With [`reach="desktop"`](configuration.md#the-whole-desktop) there are three more:

| Request | What it does |
| --- | --- |
| `{"op":"policy","action":"NAME"}` | Names one of the window manager's actions, as `sophia msg commands` lists them |
| `{"op":"close","window":"ID"}` | Asks one listed window to close, as the person's shortcut does |
| `{"op":"capture","screen":"DP-1","file":"PATH"}` | Takes a picture of one screen |

X windows are listed only if the config also has a [`passphrase`](configuration.md#the-whole-desktop)
entry. Each has the `application` `x11`, takes `key` and neither `click` nor `close`.

There, the window with the focus has `"focused":true` in `windows`. No action takes a window's
name: name a focus action and look again until the right one has the focus. No window has the
mark while the focus is on one that the agent cannot see. `ok` says that the window manager
did the action, or that the window was asked to close. `failed` does not say that nothing
happened. `not-listed` is the answer for every name that the agent cannot use, whether there is
such a thing or not.

`capture` without `screen` takes the screen that has the focus. Without `file`, the answer
has the picture in `png`, as PNG in base64. With `file`, `sophia agent` writes it to
that path, which must not exist, and only you can read it. That is better for a large
screen. Session itself writes no picture to disk. The answer has `width` and `height`. The picture
shows what the screen shows, without the pointer. It does not wait until the person pauses.
`busy` says that there is no picture of any screen now, and not why.

An answer has `"ok":true`, or `"ok":false` with `error`. `ok` for input says that Session
delivered it, not what the application did. A key that closes the window gives
`window closed, perhaps by this input`. Input needs the window to have the focus.

The agent pauses while the person uses the desktop, and until they have done nothing for
[`quiet-seconds`](configuration.md#agent-access). Input then gives `paused`, and `launch`, `policy` and
`close` give `busy`. A key or click that was cut short gives `paused` too, and nothing of it is
played later. After the pause, input gives `look at windows first` until a `windows` request,
because the focus can have moved. Before that request the others stay `busy`: after
each `busy`, ask for `windows` before you try again, or it never ends. The `reason` beside
`busy` says so too. Never repeat a request whose answer did not come. After access has
ended, the command ends at its next request. It uses the
[driver files](sophia-driver-files.md#a-host-programs-grant).

### What of the profile does not hold

`sophia msg session` prints the file `profile` beside the
[administrative ones](sophia-admin-files.md):

```text
left-out Super+K unknown policy action fcous
left-out-sequence Super+W ... unknown policy action hnit
reload-refused 2026-12-27T14:03:11Z shortcuts Super+L names the unknown policy action nope
no-window-manager 2026-12-28T09:12:40Z after 3 restarts: public WM restarts are used up
window-manager-silent 2026-12-28T09:20:05Z no layout for the changed monitors
monitor-silent 2026-12-28T10:03:52Z pci-0000:03:00.0/DP-2
```

`complete` stands there when no bind was left out. After 64 lines,
`left-out-more N` counts the others. `reload-refused` stays until a reload
succeeds or the file again holds the active profile. `no-window-manager` stands
there while Session has stopped restarting a window manager that kept failing;
[`restart-wm`](configuration.md#without-a-window-manager) brings it back.
`window-manager-silent` stands there when the monitors changed and the window
manager gave no layout for them within 10 seconds: the windows stay where they
were until its next layout. `monitor-silent` names a connected monitor that gave
no picture in time and that Session goes on without, see
[Available outputs at startup](configuration.md#available-outputs-at-startup).
The file is read-only text
outside the version 1 line grammar, and is not listed in `api`. Remote
operators do not see it. Later versions may add lines, so ignore unknown ones.

### What an agent did

Two files beside the [administrative ones](sophia-admin-files.md), `agent` and
`agent-log`, exist only when the desktop profile has a valid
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

With `reach="desktop"` the first line is `state on reach desktop`, and `apps` has every
application that the agent may start.

The line `paused` stands there while the agent waits for the person. While access to the whole
desktop is on, `x11 not shared` with the reason says that the agent sees no X window.

While access is off, `state off` stands alone or is followed by `ended` with the time and the
reason. A `barred` line says that a listed application changed, and that access stays off
until the next login. `client none` means that no agent is connected. Later versions may add
lines, so ignore unknown ones.

`agent-log` keeps the last 256 lines of this login. The first line, `older N`, counts
those that are gone. It records switching on and off, pauses, connections, refusals, launches, named actions,
windows, and the kind and outcome of each input event. Refusals get one line a second,
and `refused more=N unrecorded=M` counts the others. It never records which key or where
a click was. Open a file again to read it anew. The file ends with the login. The
session log keeps the same lines, without the names of programs and applications.

## Scripts In Other Languages

[`examples/scripting`](../examples/scripting/README.md) holds the same small
client in Python and in Go. Each runs as an ordinary process and uses only the
published files. Neither needs a Sophia SDK. The session must grant
`inspection "host-admin"` to look and `control "host-admin"` to act. The two
permissions are independent and off by default.

Each service answers questions through its own files.

| Question | File |
| --- | --- |
| Is the WM connected, and what history is still held? | inspection `status` |
| Which outputs exist, with their geometry and work areas? | inspection `snapshot` |
| Which opaque surfaces exist, where, and which has focus on each output? | inspection `snapshot` |
| What kind of change did an owner report since that snapshot? | inspection `events` |
| Is the output owner available or recovering? | inspection `output-status` |
| Which commands may this connection run? | admin `commands` |
| What became of this connection's last request? | admin `status` |

No file here answers with a title, application, process, workspace name or
pixels. [Disclosure](sophia-wm-inspection.md#disclosure) lists what is left out.

The example `run` command uses both services.

1. Open a snapshot.
2. Read the catalog and check that it offers the command.
3. Submit one invocation, then read `status` until its outcome. Accept only
   `committed` from policy and `completed` from session, or `unchanged` for
   `reload-profile`.
4. Open a new snapshot and compare.

Submit an invocation once. If the connection ends or the deadline passes
before an outcome, the result is uncertain. Report that and stop. Do not
reconnect to try again.

An outcome and an inspection event share no identity. A later snapshot shows
what differs afterwards. It does not prove that the command caused it. Another
command, a person or an application can change the same scene.

A watch follows events from its snapshot's cursor. On `ESTALE` or a change
in the loss generation, report the gap and open a fresh snapshot and watch
on the same attachment. Skipping to the newest event would hide the loss.
Stop if the connection closes or the inspection generation changes. Either
can indicate revocation or a replaced WM.

`crates/sophia-runtime/tests/scripting_clients.rs` runs both scripts against the
real admin and inspection services. The test stands in for Session. It checks
one settled request, a session without the control grant, an unlisted command,
revocation, lost history, and a paused or killed script. A separate
[headless Session check](notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#headless-acceptance-2026-12-23)
observed focus changes and a responsive second client with each watcher
paused and then disconnected.

## Namespace And Caller Security

Three boundaries apply independently:

| Boundary | What it enforces |
| --- | --- |
| Sophia resource namespace | Access to X resources, properties, selections, events, and cross-namespace transfers |
| OS process protection domain | Access to host files, sockets, inherited descriptors, debugging, and other ambient channels |
| Scripting authorization | Which control operations a particular admitted caller may request |

A Sophia namespace is not an OS sandbox. Selecting the confined namespace
profile alone does not prove a process cannot reach a host control socket.
The current confined launcher allocates a namespace for a client group; it
does not automatically isolate every application into a separate namespace.
Classic-shared deliberately permits shared-X access within its group.

X admission, matching UID, possession of a namespace ID, role membership, or
discovery of a socket path does not implicitly grant scripting authority.
Scripts need not be X clients. Where a command needs a namespace context, the
session must derive it from verified admission and authorization; a namespace
field supplied by the caller is never proof. A new control connection must
not inherit an unrelated X connection's permissions merely because their
credentials appear similar.

Two useful authorization scopes must remain distinguishable:

- **Namespace-scoped automation:** acts within the caller's admitted resource
  scope. Cross-namespace access requires the appropriate explicit authority
  or portal flow. A global policy action that cannot honor this scope must be
  refused, rather than silently dispatched as desktop administration.
- **Desktop administration:** deliberately grants control over global desktop
  behavior, such as arranging windows across outputs or changing workspaces.
  These operations may affect windows from several namespaces. They do not
  grant access to those applications' data.

A host-user access mode can deliberately authorize reachable, unconfined
processes running as the session user. That trusts all such processes, not
only a terminal or a selected executable. Owner-only filesystem permissions
exclude other users; they do not provide a same-user application allowlist.
This mode must be named explicitly and must not be advertised as
namespace-restricted scripting. Control selects this mode only through an
explicit host-administration opt-in; the default is disabled. On Linux the
service pins the socket's peer with `SO_PEERPIDFD`, checks the session UID and
current credentials, and compares pinned user, mount, and PID namespaces.
Sophia's protected roles occupy different namespaces and receive neither the
socket mount nor inherited control descriptors. A supplied socket path does
not bypass admission. Admission is checked again before command dispatch.

These checks establish the supported Sophia/Linux boundary. They do not attest
arbitrary third-party confinement: seccomp, Landlock, cgroups, or another
sandbox sharing all three namespaces do not by themselves exclude a caller.
An authorized host process can proxy its authority. The mode trusts that host
user domain; it supplies neither per-executable grants nor per-message sender
identity. Missing kernel/proc prerequisites disable the endpoint while the
desktop continues. See the [admission contract](sophia-control-v1.md#scope-and-authority).

Selective grants require an enforceable caller boundary. They cannot establish
isolation from an unconfined process that can replace authorized tools, read
their credentials, or modify the session's configuration. Confined callers
need explicit delegation and verified protection against reaching or
inheriting broader host authority. Grant issuance and delivery remain
prerequisites for a future delegated-access extension, outside this contract.

The session keeps caller credentials, namespace identity, and authorization
decisions outside the WM. The WM receives only the permitted opaque action
and role facts. Shell command handling retains its negotiated disclosure
limits. Existing clipboard or capture permissions do not authorize desktop
control, and desktop control does not authorize those transfers.

## Completion, Recovery, And Cost

An admitted mutation must retain a correlation identity through dispatch and
the responsible owner's terminal outcome. Requests bind to the applicable
session, recipient, catalog, and authority generations. Admission order is
preserved for ordered commands; relative changes must not be coalesced as if
they were replaceable state updates.

Accepted means admitted for processing. Committed means the responsible
authority settled the change. Presented means the relevant visual state
reached its presentation boundary. These are different outcomes. A CLI must
not report completion merely because it wrote bytes, queued an action, or
observed a replacement process start. No-op success must be explicit where
the owner supports it.

Rejected, stale, revoked, unavailable, overloaded, and timed-out operations
need machine-readable outcomes with bounded diagnostics. A disconnect after
dispatch may leave the caller unsure whether a mutation completed; report
that uncertainty rather than claiming the command had no effect. Automatic
reconnect must not replay an ambiguous mutation. Cancellation must not be
reported as undoing work that already committed.

Role replacement invalidates old recipient/catalog identities. Security
transitions and session teardown revoke affected admission and pending work
under their owning lifecycle rules. Unauthorized or malformed requests must
have no side effects. Failures preserve the last coherent state according to
the owner's recovery contract.

Before exposing reload through this interface, verify its
owner's validation, checkpoint, rollback, and completion behavior. Structural
profile validation alone cannot certify settings whose semantics belong to
the WM. A rejected candidate must preserve or restore the working state;
starting a replacement process is not proof that it restored a usable policy.

Transport must bound message sizes, concurrent connections, outstanding
requests, subscriptions if later admitted, and diagnostic volume. Parsing and
blocking socket I/O stay outside input and rendering work. Session servicing
must enforce fair work budgets so a slow reader or command flood cannot
starve physical input, frame service, security transitions, or recovery.
The hot path must not spawn a process per request or acquire unbounded queues.
The [control bounds](sophia-control-v1.md#resource-and-scheduling-contract)
fix transport ceilings. Measurable aggregate service budgets still require
implementation acceptance evidence.

## Guidance For Independent Clients

WM authors keep their action catalog and semantics inside the policy client.
They use the existing action/projection path and preserve commit-aware private
state; they need no scripting listener or metadata access. Adding a command
name does not automatically make every caller eligible to invoke it.

Shell authors use only negotiated shell facts, candidates, and interactions.
A future command extension must state its permitted effects, disclosure,
settlement, and recovery before it can be advertised. Unsupported command
families must fail explicitly rather than fall back to another role's socket.

Scripting-client authors discover available names and support, handle terminal
outcomes, and treat replacement or reconnect as a fresh authority context.
The interface must be implementable from its published contract and
schema using ordinary Unix IPC, without a required SDK or a reference WM or
shell executable. The CLI is a convenience client of that interface.

## Verification And Remaining Work

`tools/check_control_protocol.sh` checks generated vectors, Rust and independent
Python clients, the real endpoint, config opt-in, sequencing, cancellation,
deadlines, and queue pressure. `--live-owner` also runs the namespace denial
proof and a supervised policy fixture through the live session's action and
restart settlement paths. These tests need Linux Unix sockets and bubblewrap;
they do not install software or launch a graphical session.

A short optional installed-session smoke discovers commands, invokes one safe
registered action, and requests restart while checking the desktop remains
usable. Physical input/frame fairness under sustained traffic remains an
operator observation, not a claim established by codec tests. This feature
adds no 36-row acceptance gate. Reload rollback, delegated grants, shell
commands, parameters, queries, and subscriptions need their own implementation
and evidence before publication. Existing WM and shell wire capabilities are
unchanged.
