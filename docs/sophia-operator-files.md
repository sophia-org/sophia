# Delegated operator files

**Private trial, Linux, t364.** The Session library can issue a command stream,
an inspection stream or both to a test client. The
[disposable installation](sophia-operator-security.md#disposable-desktop-check)
uses a separate trial binary. No personal desktop profile, network service
or lock provider issues these streams. The low-level file
service takes a verified principal. The native Session trial uses the
[authenticated seat](sophia-operator-security.md#one-admission) to check
proof and custody before handing out any stream.

## Authority

The trusted seat owner starts with no enrollments. Each enrollment binds an
individually identified human device or confined agent to one profile,
a sorted subset of registered policy commands at a particular catalog
generation and an optional inspection source at a particular WM generation.
An empty subset grants no command stream. A missing source grants no inspection
stream. At least one must be present for a command or inspection enrollment.
Session operations are never eligible.

| Profile | Desktop | Admission |
| --- | --- | --- |
| Isolated | Disposable | Enrolled device or agent |
| Assistant | Personal | Enrolled device or named agent with one-time or standing consent |
| Operator | Personal | Enrolled device or explicit elevation of the named agent for this connection |

For Isolated only, the library also accepts a separate
[window input enrollment](sophia-operator-security.md#window-input-approval).
It has neither commands nor inspection. A verified, approved invocation
can open one [driver stream](sophia-driver-files.md) to the named window.
Only the disposable desktop launcher and test harness connect this
stream to a delivery queue.

The separate [toggle enrollment](sophia-operator-security.md#toggle-approval)
permits a request to read, or to read and activate, one application-supplied
toggle. It has no driver, command or inspection stream. The test harness
and the [disposable installation](sophia-operator-security.md#one-native-toggle)
open the [semantic files](native-semantics-files.md).

The disposable Session fixture also tests a separate Operator enrollment
for [desktop input or frames](sophia-desktop-files.md). It grants neither
command nor inspection access. The installed test can grant frame
reads alone or [both streams](sophia-operator-security.md#acting-on-a-disposable-desktop).
A separate [one-use launch approval](sophia-operator-security.md#launching-one-disposable-application)
authorizes a single confined test application without any of those streams.
The table above governs command and inspection enrollments.

The seat accepts at most 16 enrollments and one active operator. Replacing
policy revokes the active operator first. Invalid policy leaves the seat
disabled. By default the owner asks every time. One-time approval applies
to one attempt. The authenticated seat requires independent presentation
of the [review and activity indicator](sophia-operator-security.md#review-visibility-and-local-stop)
on every output before issuing streams. Losing the indicator ends access.

Only an individually enrolled confined Assistant on a personal desktop can
have **Always allow while unlocked**. The trusted owner can invoke that
assistant again without asking, subject to fresh proof, the activity
indicator, the same scope and a five-minute limit on each new grant.
A client cannot set consent or invoke itself.
Lock ends the grant but retains this preference. Unlock and reconnect
never issue a grant. An explicit stop withdraws the active assistant's
preference too. The authenticated owner can stop a named principal
even while idle. The low-level seat holds preferences in memory.
Production must bind saved preferences to a verified identity and approved
scope outside client write access. A numeric trial ID cannot serve as a
durable identity.

Only the trusted owner calls admission. In particular, the principal enum
is an input from that owner, never a claim accepted over the wire. The owner
must control descriptor inheritance. A process with a copy of the connected
socket can use the grant while it remains live. Each Session enrollment
requires a Linux pidfd for the admitted process or trusted relay. Issuance
and subsequent authority checks fail closed on process exit, even if a copy
of a stream survives. A pidfd proves process lifetime alone. The issuer must
independently verify identity, launch custody and confinement before delivery.

## Transport and operations

Each stream uses a dedicated socket pair and the [9P profile](sophia-9p-profile.md).
Pass only the connected client end as standard input to one of these commands.
No command looks up an endpoint or reconnects.

```text
sophia operator [--json] api
sophia operator [--json] commands
sophia operator [--json] policy NAME
sophia operator inspect [--json] status
sophia operator inspect [--json] snapshot
sophia operator inspect [--json] watch
```

* The command root uses the [command file records](sophia-admin-files.md)
  unchanged. `api` describes the file modes without disclosing the command
  subset or establishing a catalog generation. Open `commands` before
  writing `ctl`. The server validates the
  immutable subset again on every invocation. A raw attempt to invoke a
  command outside the catalog is rejected before it reaches the owner.
  `status` attributes the result to the connection, request and catalog.
  The C and Rust administrative clients can keep this stream open.
* The inspection root uses the read-only [WM inspection files](sophia-wm-inspection.md).
  No admin, WM writer, portal or pixel records are reachable from it. The
  source must remain current. Snapshot changes may coalesce. Follow the
  inspection recovery rules on loss.
* The CLI executes one operation per process. For continuous access retain
  the two streams in the same client. Closing either stream of a combined
  grant ends both when the owner observes the loss. Use separate grants
  for sequential one-shot tools.

The owner must observe lock and catalog transitions before further work.
A grant lasts at most five minutes on a monotonic clock. Revocation fences
outstanding reads and pending commands. Claims authorize preparation only.
Immediately before applying an effect the owner calls `commit_operator`
with the current catalog and a bounded, nonblocking effect. It checks the
grant, deadline, generation and single-use ticket under the revocation fence.
Never wait for a WM reply inside the fence. Loss after dispatch can leave
the client uncertain. Never replay. An acknowledgment alone cannot establish
a change in application state. Observe the result independently.

The Session owner trial can run with both host listeners disabled.
Session interrupts access before routing local input. Pressing Pause
during an attempt or grant also withdraws that principal's standing
consent. The enrollment remains. The next invocation needs a fresh grant.
The owner commits only projections that can settle immediately, such as
a focus change between settled windows. If an action needs a resize,
admission or presentation-state negotiation, the owner refuses the
projection before sending frontend controls. The trial proves a change
to policy focus. Actual keyboard delivery requires separate evidence.

Tracing records the grant identity, profile and ticket outcomes without
arguments, pixels or text. A client may retain delivered data. Revocation
cannot retract it or undo an earlier commit.

## Production gates

The Sophia t364 implementation plan owns the remaining gates.
No personal installation grants application input,
global shortcuts, capture, streaming, clipboard, login or credential entry.
Software that accepts speech uses the same grants as any other client.
