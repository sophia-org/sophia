# Sophia 9P application frontend (`sophia-9p-authority`)

**Role:** application frontend design under the accepted public 9P direction.

The application API and desktop integration remain open. The checked-in
crate has an empty application root and separate private trials.
See the [public interface design](sophia-9p-control-bus.md) and its
[accepted direction](notes/decisions/1uoozfl8-adopt-9p2000-l-as-the-target-public-interface-while-preserving-authority-boundaries.md).
The [Hagia work](notes/plans/80blhke8-migrate-the-hagia-wm-role-to-admitted-9p2000-l-files.md)
provides the shared transport and WM role. The native application frontend
is next on the critical path after t364 under
[t379](notes/investigations/ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379).
The [proposed design](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md)
is open for review. This document owns the application contract.

The [one-core decision accepted on 2026-10-09](notes/decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
requires this frontend to use the shared `sophia-9p` core as an export. The
checked-in crate now does: it has no codec of its own and attaches through the
core's `Export` trait. It serves one empty, read-only root for each connection
the owner has admitted, refuses a connection without an admission, and stops
serving attached fids when the admission is revoked. The ordinary root
has no drawing or input files. Session starts no application listener.
The [native text trial](native-text-files.md) serves separate, preassigned
connections for a presented editor and its optional input method.
The [window driver trial](sophia-driver-files.md) needs a separate,
owner-supplied stream and a disposable target. The installed test
can deliver to one confined X11 window or to the second window of a
[native witness](native-surface-files.md) over a separate application
connection. The [native frontend](../crates/sophia-9p-authority/src/surface/frontend.rs)
binds that connection to its Session admission through `ApplicationExport`.
It translates the private role's solid fills and window controls into
transaction batches and acknowledgements. Session allocates the surface
and buffer identities and routes those records. The frontend checks
its own focus and the presented target before binding or delivering.
The ordinary application root remains empty.
The [semantic service](native-semantics-files.md) uses a separate pair of
test streams for one opt-in toggle with distinct read and action rights.
The [desktop trial](sophia-desktop-files.md) separates input from
completed frame reads. The disposable installation offers frame reads
alone or both streams for a confined X11 witness. A separate
[launch grant](sophia-desktop-files.md#one-application-launch)
starts one fixed registration in another confined group.
An operator screenshot can go directly to a client of the portal export.

## Purpose and scope

The target frontend lets an application create and update its graphical content
and receive routed input through synthetic files served over 9P2000.L. It sits
alongside X authority and reduces its own protocol into the existing Engine
transaction and input boundaries. X11 applications keep their existing frontend.

This application interface and the proposed 9P WM/shell/administrative services
share a protocol direction, not one grant or semantic owner. The application
frontend must not become the owner of session control, WM policy or shell
allocations merely because those interfaces also speak 9P.

```text
 X11 application                     9P application
        |                                   |
        v                                   v
 +------------------+             +----------------------+
 | X authority      |             | 9P app authority     |
 | X11 object state |             | file/object state    |
 +---------+--------+             +----------+-----------+
           |                                 |
           +---------------+-----------------+
                           | admitted visual transactions
                           v
                +------------------------+
                | Sophia Engine          |
                | scene and presentation |
                | target-resolved input  |
                +-----------+------------+
                            |
                            | opaque spatial facts / proposals
                            v
                +------------------------+
                | admitted WM policy     |
                | current: sophia_wm_v1  |
                | target: 9P WM role API |
                +------------------------+
```

## Ownership

| Owner | Responsibility |
| --- | --- |
| Shared 9P core | Wire decoding and encoding, connection machinery and dialect handling |
| 9P application frontend export | Per-connection object state, admitted application content and metadata, translation to existing visual transactions, role outcomes and routed-input encoding |
| Session | Caller admission, protection domains, supervision, grants, revocation and service routing |
| Engine and rendering owners | Scene truth, hit-testing, atomic visual commits, source retention, native backing retirement, rendering and scanout |
| WM | Metadata-blind spatial and focus policy over opaque nodes |
| Shell and metadata broker | Admitted UI and metadata disclosure under their separate contracts |
| Portal owners | Explicit cross-namespace transfer decisions and execution |

Application requests for size, fullscreen or focus are proposals interpreted by
the existing owners; file writes do not give applications global placement or
input authority. Metadata stays at the frontend/broker boundary and is not
included in the WM's filesystem view. A common codec or executable must not
merge blind policy with metadata-bearing protection domains.

## The authority contract

An application authority reaches Engine through one seam: the records in
`sophia_protocol::authority`. The X authority is their first implementor, and
this frontend targets the same records. Nothing else crosses.

The authority sends observed transaction batches with their surface routes,
metadata and presentation observations, dma-buf and fence registrations, CPU
buffer updates, metadata candidates, route lease updates and explicit pointer
grab requests. The Session sends routed input with its origin, client control
commands, service commands, output topology and allocation preference updates,
lease releases, grab responses, present clock samples and presentation
outcomes. Acknowledgements, input delivery receipts and delivery tickets
return under the same names. The client surface routes table, which tells the
Session which client owns a surface, is part of the contract because it reads
only these records.

The records are passive data. The contract adds no trait and opens no
in-process path for third-party code: each authority keeps its own queues,
bridges and recovery machinery, and the Session holds them through small
concrete handles. t316 rebuilds this crate against the contract.

Synthetic input injection is named there in part. The answers an injector
gives (accepted, and why issue or a request was refused) are protocol
records. The traits that issue and drive an injector stay with the X
authority, and no grant record exists: the X policy decides from the
admission context, which is not an injection grant. The grant record belongs
to the separately authorized implementation of the
[injected input design](#injected-input-target), which is the first caller
that would consume one.

The shared routed key carries the original evdev code. The X authority
uses its own mapper and per-key repeat flag through Session-private
adapters. The 9P application frontend must identify the keymap that
interprets its raw codes. The wire representation remains open.

## File API design space

The following is illustrative. Allocation syntax, formats, IDs, open/close
semantics and version negotiation have not been frozen.

```text
 /sophia/app/
   windows/
     <opaque-object>/
       state         admitted geometry and allocation facts
       content       bounded content submission
       events        routed input and lifecycle events
       outcomes      correlated proposal/presentation results
```

A complete design must define how a client creates an object, stages content,
submits damage and receives explicit outcomes. File byte offsets and protocol
request tags cannot silently replace transaction, allocation or connection
identities. Reads and writes can fragment; the parser must retain bounded
assembly state and must not present an incomplete buffer.

Possible content interfaces include bounded pixel uploads and an explicitly
specified drawing command stream. Neither is selected by adopting 9P. GPU
buffer sharing and synchronization require their own measured design and
ownership proof; 9P does not transport Linux file descriptors automatically.
Text widgets, terminal emulation, font layout and other application behavior
remain in clients or deliberately separate services.

## Admission, input and lifetime

Session establishes the application's resource namespace and effective rights.
The server restricts every attach, walk, open and operation to that admission,
including operations on previously opened handles. Linux mount namespaces can
expose only the intended view but do not replace server checks, FD custody or
revocation. In the accepted target, the first authenticated attach fixes one
principal and namespace for the connection; later attaches cannot change it.
A different identity uses a new connection, and existing fids are never
rebased. A mounted view sharing one connection shares that admission, rather
than independently authenticating each process using it. The attach and
custody implementation remains separate prerequisite work under t317.

Engine resolves input against presented state. The frontend receives only the
events routed to the admitted application and translates them into its own
protocol. Keyboard transitions, text input, repeat, capture, cancellation,
backpressure and release obligations require specified behavior. A UTF-8 file
or a mouse record alone does not establish a complete input contract.

In the opt-in [text trial](native-text-files.md), Session checks the
retired presentation, admission and current keyboard focus on every
turn. Engine maps physical keys and schedules repeat. The export pairs
each event with its receipt. [Independent C and Rust peers](notes/investigations/k1opar43-presented-text-focus-and-scoped-composition.md)
exercise both roles with supplied admissions and simulated presentation.
The method has no access to the raw key stream.

Client disconnect or explicit object removal revokes future use promptly.
Already queued, rendered, copied or submitted work retains its resources until
the existing consumers retire. Closing a 9P handle does not prove those consumers
have stopped. Reconnect creates fresh authority and cannot revive an old object,
input target, transaction or completion.

Frontend failure must be contained without claiming recovery behavior before
the joined owner transitions are demonstrated. Physical presentation evidence
remains distinct from headless tests with simulated completion.

## Injected input (target)

This section is the reviewed design for t320. The
[private window driver trial](sophia-driver-files.md) fixes its first
wire records for t364. Only the [disposable X11 trial](sophia-operator-security.md#single-window-input)
issues a driver grant to a confined driver. The one exception is a program of
the host, which the person admits by
[key chord](sophia-operator-security.md#access-by-key-chord) for a limited time. It
gets the windows of listed native applications, or with `reach="desktop"` every
native window that is not kept from agents. The
[seam decision](notes/decisions/0rtfm04h-injected-input-for-9p-applications-enters-the-routed-synthetic-ingress.md)
was accepted on 2026-12-01. The
[synthetic input principles](notes/decisions/htm85gg0-admission-ingress-and-provenance-for-synthetic-input.md)
govern throughout.

### The file and the grant

The application authority serves one input file for each admitted window. The
file is not in the application's tree and no walk from the application's root
reaches it. It appears only in the tree of a driver, an admitted client in a
namespace of its own, whose grant binds it there:

```text
 driver's tree                      application's tree
   inject/                            windows/
     <opaque-window>/                   <opaque-object>/ ...
       input    write, then read
```

A driver grant names the driver's connection-bound admission, one target
namespace, the seat, and a generation. The driver's `inject` directory lists
the windows of that namespace and no other. A window of another namespace
does not exist there: a walk to it is `ENOENT`, the same answer as a name that
was never issued, so the tree is not an existence oracle. Window names are
opaque, issued by the application authority, and never reused.

Two things are kept apart. The Session owns one injection switch for each
namespace, which says whether that namespace may be driven at all; XTEST
admission for an X client in the namespace and a 9P driver's grant on it both
require the switch and both end when it closes. The grants themselves are
separate and differently scoped. A 9P grant reaches the windows of one
namespace through the target-bound records below. It never enables, implies
or widens XTEST, which acts on a shared X display and stays the default-off
administrator capability the principles describe. The global enable is
necessary and authorizes nobody by itself. Capture, clipboard and
administration are separate grants.

An injector is one driver connection under one grant generation, however many
windows it walks to and however many times it opens or clones a fid. A seat
admits 16 injectors, X and 9P together, and each has one pending request, as
the [concrete X design](notes/plans/qoltxfr5-concrete-design-for-admitted-synthetic-input.md)
chose.

In the private trial, [Session](../crates/sophia-session/src/live_session/input/window_driver.rs)
qualifies the target and schedules repeat for a held key. The two adapters
share an [injector limit and namespace switch](../crates/sophia-input-authority/src/injectors.rs)
in the disposable test. Reopening a namespace creates a fresh generation.
The installed Session counts admitted XTEST connections but issues no
window driver grants. See the [trial limits](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#private-window-driver-on-crunch-2026-12-20).

### Records

A write carries exactly one record. The offset is ignored. A write whose
length is not exactly one record, or whose record does not parse, is `EINVAL`
and commits nothing; there is no assembly across writes, so a record is never
half applied. Records are little-endian and begin with their own length and a
kind:

| Kind | Body |
| --- | --- |
| key | keycode, pressed |
| pointer button | button, pressed, x and y in the window |
| pointer motion | x and y in the window |

These are the transitions the XTEST seam accepts. The driver supplies no seat,
device, serial, time, origin or target: the file fixes the target, and the
authority supplies the rest. Coordinates are local to the window; a driver is
given no desktop coordinates and learns none.

The injected record defines the event body for the application authority's
future routed-input encoding. In that encoding a key, button
or motion delivered to an application and the record a driver writes use the
same kind numbers and body layout, so one description serves both. The
routed encoding adds what delivery needs and the driver may not set. Nothing
in an application's events says whether an event was injected.

The keycode is the one `InputEventKind::Key` carries. Its keymap is not
decided here.

### Acceptance and its refusal

Each injector has one result cell, shared by all its fids. A write is
admitted by reserving, in this order and without waiting: the cell, then a
place in the routed queue. If the cell is occupied, or the queue is full, the
write is `EAGAIN`, nothing is enqueued, and the cell is left exactly as it
was. A refused write therefore costs the driver nothing and holds nothing.
The authority never blocks a write for room.

A successful write means the record was accepted into the authority's order,
with a sequence number the authority assigns. It does not mean the record
took effect.

### The terminal outcome

Every accepted record reaches exactly one terminal outcome, decided once by
the owner that commits the effect: applied, or cancelled with a cause. The
outcome is recorded in the Session's journal whether or not anyone reads it.
The time of the effect is the commit. Reading the result is a later and
separate event and says nothing about when the effect happened.

A refused write is not an outcome. It was never accepted, has no sequence and
occupies nothing; the journal records it as a refusal. A write refused
because the seat is locked and a record accepted before a lock and cancelled
after it are different rows and must not be reported as the same thing.

An accepted record carries a deadline stamped at acceptance. The delivery
owner holds one decision for the record, and commit and expiry compete for it
exactly once: whichever takes it decides, and the other finds it taken and
does nothing. Expiry is the delivery owner's own timer and does not depend on
the routed queue being serviced, so a stalled queue still expires its
records. Commit does not rely on that timer having run: it compares the
monotonic clock with the stamped deadline itself, and a record past its
deadline is cancelled as expired even when the timer has not yet been
serviced. On expiry the outcome is cancelled, expired; the injector's pending
request is released at once, with no reader's help; and the record can never
take effect, whenever the queue later reaches it. The unread result may still
occupy the injector's result budget until it is read or its fid is clunked.
The interval is not chosen here.

The driver may read the outcome from the fid that wrote the record:

- The result is one fixed-size record: sequence, outcome, cause. A read
  returns it whole. A read with a count smaller than the record is `EINVAL`
  and consumes nothing.
- A read before the outcome exists waits. A waiting read holds no authority:
  it is asked again when the outcome exists, and the result is consumed when
  the export answers that read and the core enqueues the reply, not before.
- `Tflush` of a waiting read ends the read. The record and its outcome are
  unaffected and the result stays in the cell.
- A read on a fid with nothing outstanding returns zero bytes at once.
- A driver whose `Rwrite` was flushed can learn whether the write was
  accepted only under these conditions: it reads on the same live fid that
  wrote; it is the fid's one caller, with its requests serialized; no earlier
  read consumed a result; and the write and its flush were ordered before the
  read. Then a result with a new sequence means accepted and zero bytes means
  not accepted. Outside those conditions, and always after transport loss,
  clunk or revocation, the outcome may be unknown to the driver. Nothing
  replays a record automatically, and a driver that writes it again accepts
  that it may be applied twice. The journal is where an operator finds out.
- The cell is freed when the export answers a read with the result and the
  reply is enqueued, or when the writing fid is clunked and the outcome is
  terminal. Enqueued is not delivered: what the socket then does is the
  core's matter, below. Clunking does not cancel an accepted
  record: the effect may still commit, the outcome goes to the journal only,
  and until it is terminal the injector's next write is `EAGAIN`. A late
  outcome is never delivered to another fid.
- The unread-result budget is the cell: one result per injector, never a
  queue.

The export settles reads, and the core settles sending. The result belongs
to the open instance of the fid that wrote, not to its number: a fid clunked
and opened again, or a new fid given a recycled number, starts with nothing
outstanding and cannot claim the old result. The core dispatches one
connection's requests in order, so competing reads do not race inside the
export: the first read the export answers takes the result out of the cell,
and any other read finds nothing outstanding. From that answer on the result
is the core's reply, queued for the transport, and three cases differ:

- A read that was still waiting when its `Tflush` arrived was never answered.
  It took nothing and the result stays in the cell.
- A read already answered has taken the result, whether its reply is queued
  or partly written. A `Tflush` or a clunk arriving then does not put it
  back. If the transport fails before the reply is whole, the driver has not
  seen the outcome and cannot ask again.
- The result node opts into guarded read delivery
  (`Export::guard_read_delivery`), so the core records its node and epoch
  with the queued reply and calls `Export::with_delivery` on every write
  attempt. If the grant ends between a short write and its retry, the guard
  refuses and the core closes the connection. A prefix of the reply may
  already be visible to the driver, but no complete result is guaranteed.

In each case the outcome itself is unchanged and journaled, the effect
happened once or not at all, and no hold cleanup waited on the read.

After revocation the driver's fids answer `ESTALE`, including a waiting read.
The record's outcome is still decided and journaled, as cancelled or, if it
had already committed, as applied. The driver does not see it. Visibility
ends with the grant; the record of what happened does not.

Cleanup of holds never depends on the cell, a read, or a fid. It is the
delivery owner's work and runs on revocation, disconnect, lock, focus
replacement and window destruction whether or not a reader exists.

### Validation at commit

The file validates early so that an obviously dead write is refused cheaply.
That check decides nothing. The decision is made by the application
authority's delivery owner at the moment it would apply the record, against
state it reads then:

- the driver's admission and grant generation are still current;
- the seat's control epoch equals the epoch stamped at acceptance;
- the target is the same generational window the file named;
- presented state would deliver this event to that window now: for a key, the
  window holds committed keyboard focus and no grab directs keys elsewhere;
  for a press or a motion, Engine's hit test at that point against the last
  presented frame resolves to the window; for a motion or a release while an
  injected button is held, the window is the one the press landed on.

A focus change, a new frame that covers the point, a grab, an epoch advance
or a revocation between acceptance and commit therefore cancels the record.
Its outcome names the cause and nothing is delivered to any window.
Injection does not raise, focus or map a window. Those are the window
manager's and the operator's acts.

### Refusals

| Condition | Answer |
| --- | --- |
| No grant, or the namespace switch is closed | the `inject` tree does not exist: `ENOENT` |
| Grant revoked, generation replaced, driver disconnected | `ESTALE` on every fid, from the next operation |
| Window destroyed or its admission ended | `ESTALE` on that window's fids |
| Seat locked or inactive | write refused `EACCES`; nothing is enqueued, the cell is untouched |
| Result cell occupied, or routed queue full | `EAGAIN`; nothing is enqueued, the cell is untouched |
| Malformed or missized record; short result read | `EINVAL` |
| Reserved chord, VT switch, authentication or unlock | outcome: cancelled, protected action |
| Not targetable at commit | outcome: cancelled, not targetable |
| Epoch advanced or grant ended before commit | outcome: cancelled, with that cause; visible only to a live grant |
| Ingress unreachable | `EIO`; no decision was made on the record's terms |

The journal keeps the precise cause, so an intentional denial is
distinguishable from a missing implementation and from a fault.

### Lock and revocation

The Session closes synthetic admission before a lock advances the control
epoch. From that point a write is refused. A record accepted earlier and not
yet committed carries the old epoch and is cancelled at commit; nothing
reports applied in or after the lock's epoch. Effects already committed are
not undone. Every injected hold is retired with the rest of the unlocked
state. The base design permits reuse after unlock without replaying
anything pending. The stricter t364 operator profile ends the grant on
lock. After unlock an operator must authenticate again. Temporary seat
inactivity alone preserves the grant and discards pending work.

Revocation is decided at the same commit point. Cleanup of a revoked or
disconnected driver's holds does not use the injection path, keeps reserved
capacity, and succeeds when the ordinary queue is full. A reconnected driver
attaches under a new epoch and inherits no pending record, result or hold.

### Holds and provenance

An injected record enters routing with origin synthetic and the session's
synthetic device, never a seat device's identity. The public routed record
has no field for which driver sent it. That identity, the driver's admission
and grant generation, stays in the application authority's private envelope
and in its ledger.

The delivery owner owns per-source holds. Each key or button a driver holds
is recorded against that driver, that grant generation and that window, apart
from physical state and from other drivers. A hold is a contribution to the
target window's delivered state only. Under this grant, what the driver
holds combines with physical input inside the driven window, and nowhere
else.

- it is not part of the seat's modifier state, so a physical key delivered to
  any other window is unaltered by it;
- it takes no part in Session or window-manager shortcut recognition;
- an injected press opens no pointer grab over physical input, and the
  physical pointer keeps routing by physical state;
- repeat for an injected held key is produced for the target window alone and
  stops when the hold is retired.

Retiring a hold removes that contribution. If it was the last holder of that
key for that window, the owner delivers the release to the window that saw
the press. It never issues a seat-wide release and never sends the release,
or anything else, to whatever is focused now.

Two namespaces, as the case to hold this to. A driver is granted namespace A.
Window `a` in A has focus; the driver presses Shift and holds it. The user
then types on the physical keyboard, and afterwards clicks window `b` in
namespace B, which takes focus.

| Moment | Window `a` (A) | Window `b` (B) |
| --- | --- | --- |
| Driver holds Shift | sees Shift press | sees nothing |
| Physical `x`, focus on `a` | receives `x` with the driver's Shift held, as A agreed to | sees nothing |
| Focus moves to `b` | receives the Shift release; the hold is retired | focus-in reports no Shift |
| Physical `x`, focus on `b` | sees nothing | receives unshifted `x` |
| Driver writes a key to `a` | cancelled, not targetable | sees nothing |
| Driver revoked while still holding in `a` (no focus change) | receives the release | sees nothing |

At no row does B receive an altered key, a repeat, a shortcut, a pointer grab
or a cleanup event that the driver caused.

The journal records, for each accepted record, the driver's admission and
grant generation, the target namespace and window, the kind, and the terminal
outcome. It does not record keycodes or coordinates. Which journal file
carries these rows is not chosen here.

### Keys, repeat and text

A driver injects key transitions: press and release. It does not inject
repeat; the delivery owner produces repeat for a held key as above. An
injected Shift and a physical Shift are separate contributions to what the
target window sees.

The Kitty keyboard protocol reports press, repeat and release as event types
and may attach the text a key produced. That is a terminal's encoding of what
it received, and none of it is imported: the injected record has no event
type beyond pressed, no repeat and no text. Text commits are not key events.
The [native text trial](native-text-files.md) excludes synthetic
origins. This design grants no authority to inject text.

### What exists and what is required

Existing, with its source:

| Guarantee | Source |
| --- | --- |
| A routed record marked synthetic, on a device of its own | `AuthorityRoutedInputOrigin::Synthetic`; `routed_xtest_injector.rs` |
| Synthetic admission closed before a lock moves the epoch, reopened at unlock | `session_lock_phase.rs`, `set_synthetic_admitted` |
| Each queued record stamped with the control epoch and publication | `broker_input_sender.rs`, `stamp` |
| A synthetic press completing the reserved chord is refused | `registry/delivery.rs`, `SyntheticChordRefused` |
| A nonblocking routed send that reports a full queue | `XAuthorityRoutedInputSender::try_send` |
| Fids of an ended admission refused at once, by connection-bound epoch | `sophia-9p-authority`, `Export::check` |

The following was the implementation gap at design review. For the current
subset and its limits see the [driver evidence](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#private-window-driver-on-crunch-2026-12-20).

- Admission with a completion that never blocks. The live X injector's
  `send_with_completion` uses a queue send that can wait; the file needs the
  reserve-then-try form above.
- The expiry for accepted synthetic work. Its semantics are specified under
  *The terminal outcome*; nothing enforces one today. The six-second delivery
  deadline covers tracked deliveries, and a synthetic record carries no
  delivery identity. The timer, the single decision it shares with commit and
  the interval, chosen from measurement, are new work.
- Proof that a record stamped with an old epoch is cancelled at commit on the
  shared routed path. The stamp exists; this design did not verify the drop
  for records without a delivery identity.
- The delivery owner's per-source hold ledger, the scoping of holds to the
  target window, and commit-time target validation. The application authority
  has no delivery owner yet.
- The Session's per-namespace switch, driver grant issuance and generations,
  and one injector count across X and 9P.
- The journal rows.
- The application authority's routed-input encoding.

### Device-free tests

Two harnesses, both without a device, display or live session. *File* cases
run the export through the `sophia-9p` core over a socket pair with a
supplied Session switch and grant. *Commit* cases run the real delivery owner
with a scripted presented state, so that a record is accepted, the state is
changed, and the owner then commits or cancels; a recording fake that never
applies an effect does not qualify for them.

Accept:

1. (file) A granted driver walks `inject`, sees exactly the windows of its
   namespace, writes a key to the focused window and reads `applied`.
2. (commit) The applied record entered routing with origin synthetic and the
   synthetic device, and the application's events for it are byte-identical
   to those for the same physical key.
3. (commit) A press, motions outside the window's geometry and a release all
   reach the window the press landed on.

Refuse at the file:

4. Without a grant, and with the namespace switch closed, `inject` does not
   exist.
5. A window of another namespace is `ENOENT`, as is a name never issued;
   nothing said at attach selects another namespace's tree.
6. Holding a 9P grant does not make XTEST discoverable or usable by any X
   client, and an XTEST admission exposes no `inject` tree.
7. A short, long or unparseable write is `EINVAL`; nothing is enqueued.
8. With the routed queue full, a write is `EAGAIN`, nothing is enqueued, the
   cell is free, and the next write after room appears is accepted once.
9. A second write while the first is pending, from the same fid, from a
   cloned fid, from a second open and from another window's file, is
   `EAGAIN` each time: one pending request per injector.
10. A seventeenth injector on a seat holding X and 9P injectors together is
    refused.

Results:

11. A read smaller than the result is `EINVAL` and the next full read still
    returns the result.
12. A waiting read flushed with `Tflush` leaves the result to be read later,
    once.
13. A read with nothing outstanding returns zero bytes; after a flushed
    write that was accepted, the read returns its result and the record was
    applied once, not twice.
14. Clunking the writing fid before the outcome: the effect still commits
    once, the journal has the outcome, no other fid receives it, and the
    injector's next write is accepted only after the outcome is terminal.
15. A driver that never reads holds one cell: a second driver and scripted
    physical input proceed, and revocation of the first completes.

Commit owner:

16. Accept a key, move focus to another window, commit: cancelled as not
    targetable, nothing delivered to either window.
17. Accept a press, present a frame that covers the point, commit: cancelled.
18. Accept a key, start a grab that directs keys elsewhere, commit:
    cancelled.
19. Accept a record, advance the control epoch, commit: cancelled; nothing
    reports applied in the new epoch.
20. Accept a record, revoke the grant, commit: cancelled, the journal says
    so, and the driver's waiting read ends `ESTALE` without the result.
21. Accept a record, destroy the window, commit: cancelled; the window's
    fids are `ESTALE` and its name is not reissued.
22. A press completing the reserved chord is cancelled as a protected action.
23. Accept a record and stall the routed queue past the deadline, then
    schedule commit after the deadline but before the timer is serviced:
    commit cancels the record as expired and the late timer does nothing.
    The outcome is cancelled, expired, once; the pending request is released with no
    reader; a second write is refused only by the unread result and is
    accepted after that is read; when the queue is serviced late the record
    applies nothing.

Two namespaces:

24. The table under *Holds and provenance*, row by row, with a physical key
    source scripted alongside the driver: B receives no altered key, no
    repeat, no shortcut effect, no pointer grab and no cleanup event.
25. An injected Shift held in `a` does not complete a Session or
    window-manager shortcut with a physical key.
26. An injected button held in `a` does not capture the physical pointer; a
    physical click in `b` is delivered to `b` unchanged.

Revoke, lock and cleanup:

27. Closing the namespace switch ends an X caller and a 9P driver in the
    same turn.
28. A reconnected driver, and a reissued grant on the same connection, see
    no earlier result and hold nothing.
29. A write while locked is `EACCES`, nothing is enqueued and the cell is
    free.
30. Holds at lock are retired; after unlock nothing is replayed and a new
    write is accepted.
31. Physical and injected holds of one key in one window: retiring the
    driver leaves the physical hold and delivers no release.
32. Two drivers holding one key in one window: retiring one leaves the
    other.
33. A sole injected hold retired by revocation, by disconnect and by focus
    replacement delivers one release to the original window each time.
34. Cleanup of a revoked driver's holds succeeds with the routed queue full
    and with no reader.
35. A held injected key repeats to its window only and stops at retirement.

Records:

36. The journal names driver, generation, namespace, window, kind and
    terminal outcome for the accepted records of cases 1, 16, 20 and 23, and
    contains no keycode or coordinate.
37. The locked write of case 29 is journaled as a refusal with no sequence.
    It is distinguishable from case 19, an accepted record cancelled after
    the epoch advanced.
38. The X injector and the 9P export report the same refusal cause for a
    locked seat and for a closed switch.
39. (file, one wire test) On one connection: a write is accepted; two reads
    are sent and one is flushed while waiting; the outcome arrives; exactly
    one read returns the result and the other returns zero bytes or was
    flushed; a third read returns zero bytes; the fid is clunked and its
    number reused by a new open, whose read returns zero bytes. Repeated
    with the transport taking a short write of the result and the grant
    revoked before the retry: the server closes the connection, the journal
    holds the outcome once and nothing is applied twice.

## Plan 9 applications and application services

The goal includes applications built around ordinary file operations and
composable services. It does not establish compatibility with unmodified Acme,
Sam, Rio or plan9port. Their dialects, runtime assumptions, graphics and input
protocols need separate implementation and independent-client evidence.

Plan 9's [draw interface](https://9p.io/magic/man2html/3/draw) carries a specific
graphics protocol inside files. [Rio](https://9p.io/magic/man2html/4/rio) exports
window services. They are references for API design, not interchangeable APIs
obtained by implementing 9P2000.L. Classic 9P2000 is a later portability
target requiring explicit operation adapters and interoperability tests.

An application could separately export its own domain services: for example,
an editor's buffers and commands, following the
[Acme model](https://9p.io/magic/man2html/4/acme). Those semantics belong to that
application. Sophia's role is to mediate explicitly granted access, with service
discovery, delegation and revocation still to be designed.

A nested desktop would be an ordinary application whose internal children do
not gain control of other Sophia applications. A system-wide WM must instead be
explicitly admitted to the WM role. No permanent policy-serving bridge or
automatic authority handover is part of this design; any migration adapter
would require its own reviewed ownership and retirement criteria.

## Performance and storage

Synthetic content files do not require persistent file backing. That does not
prove zero host disk activity, zero copying or equal overhead to current IPC.
Direct 9P and mounted v9fs paths need separate measurements, with caching chosen
to preserve snapshot and event semantics.

Measure bounded uploads, input-to-presentation latency, slow readers, idle
wakeups, memory usage and retirement under load against equivalent existing
owner paths. Keep application transport costs separate from rendering and
scanout costs. Neither a generic filesystem client nor a small protocol parser
establishes a production graphics performance claim.

## Contract and acceptance work

The shared [migration criteria](sophia-9p-control-bus.md#migration-and-evidence)
apply. Application acceptance additionally needs a real independent client
creating content, responding to routed input, resizing, disconnecting and
reconnecting through the production owners. Negative controls must establish
namespace exclusion, stale-identity refusal and resource retirement.

For version 1, Session assigns window identities on application request.
Start with top-level windows, resize, focus and close. Send raw key
codes with a stated keymap. The
[application design](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#4-input-encoding)
proposes pointer, focus, repeat and cancellation rules. Child windows,
cursor images, clipboard, drag and drop and menus follow later.
The first pixel format awaits measurement. A
[draft file contract](native-application-files.md) proposes the records
and uses the existing 9P operations. It is unreviewed and leaves its
open choices marked.
