# Sophia 9P application frontend (`sophia-9p-authority`)

**Role:** application frontend design under the accepted public 9P direction.

**Status:** target architecture; application API and integration remain
unimplemented. The checked-in crate is a scaffold, not conformance evidence.
See the [public interface design](sophia-9p-control-bus.md) and its
[accepted direction](notes/decisions/1uoozfl8-adopt-9p2000-l-as-the-target-public-interface-while-preserving-authority-boundaries.md).
The admitted [Hagia-first implementation](notes/plans/80blhke8-migrate-the-hagia-wm-role-to-admitted-9p2000-l-files.md)
builds shared transport and the WM role; this application frontend remains a
later milestone and is not activated by that work.

The [one-core decision accepted on 2026-10-09](notes/decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
requires this frontend to use the shared `sophia-9p` core as an export. The
checked-in crate now does: it has no codec of its own and attaches through the
core's `Export` trait. It serves one empty, read-only root for each connection
the owner has admitted, refuses a connection without an admission, and stops
serving attached fids when the admission is revoked. No application API,
content format or input contract exists in it, and nothing in Session listens
for it. An operator screenshot does not depend on this frontend: its
recipient can be a generic client of the portal export.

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

Two exchanges are not yet named there. Synthetic input injection still uses
the X authority's own policy types, and its 9P form is t320's design. Routed
key events are built with the X core keyboard mapper and an XKB keymap
snapshot; a protocol-neutral keymap record is undecided.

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

Client disconnect or explicit object removal revokes future use promptly.
Already queued, rendered, copied or submitted work retains its resources until
the existing consumers retire. Closing a 9P handle does not prove those consumers
have stopped. Reconnect creates fresh authority and cannot revive an old object,
input target, transaction or completion.

Frontend failure must be contained without claiming recovery behavior before
the joined owner transitions are demonstrated. Physical presentation evidence
remains distinct from headless tests with simulated completion.

## Injected input (target)

This section is target text for t320. It is a reviewed design, not an
implementation: the crate serves no input file, the Session issues no driver
grant, and nothing here is evidence. The
[seam decision](notes/decisions/0rtfm04h-injected-input-for-9p-applications-enters-the-routed-synthetic-ingress.md)
is proposed, and the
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

The grant draws on the namespace's single injection permission, which the
Session owns. An X client admitted into that namespace with XTEST and a 9P
driver granted it are callers under the same record: one enable, one
generation, one revocation, and one injector limit per seat that counts both.
The global enable is necessary and authorizes nobody by itself. Capture,
clipboard and administration are separate grants and are not implied.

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

The injected record is the event body of the application authority's
routed-input encoding, which is not yet designed. When it is, a key, button
or motion delivered to an application and the record a driver writes use the
same kind numbers and body layout, so one description serves both. The
routed encoding adds what delivery needs and the driver may not set. Nothing
in an application's events says whether an event was injected.

The keycode is the one `InputEventKind::Key` carries. Its keymap is the open
keymap item of t321 and is not decided here.

### Acceptance and completion

A successful write means the record was accepted into the authority's order,
not that it took effect. The driver then reads the same fid for one completion
record: the record's sequence and whether it was applied or cancelled, with
the cause. The read waits until the completion exists. This is the X path's
split between acceptance and the completion barrier, in file terms.

Each fid has one completion cell. A write while the previous record's
completion is unread is refused with `EAGAIN`, and becomes possible when that
completion is read. A driver that never reads therefore stops only itself:
it holds one cell, no queue grows behind it, and physical input, other
drivers, revocation and cleanup do not wait for it. The authority never
blocks a write waiting for room.

An accepted record that cannot be applied before its deadline is cancelled
and says so in its completion. The deadline and the per-turn service budget
are the routed ingress's existing bounds; any new number is chosen at
implementation review from measurement, not here. XTEST's delay field has no
counterpart: a driver paces itself.

### Target validation

A record is applied only if the named window is what presented state would
deliver that event to at the commit boundary:

- a key, if the window holds committed keyboard focus and no grab directs
  keys elsewhere;
- a button press or a motion, if Engine's hit test at that point, against the
  last presented frame, resolves to the window;
- a motion or a release while an injected button is held, to the window the
  press landed on, as a physical press's lease would.

Otherwise the completion reports the record cancelled as not targetable and
nothing is delivered to any window. Injection does not raise, focus or map a
window. Those are the window manager's and the operator's acts.

### Refusals

| Condition | Answer |
| --- | --- |
| No grant, or the permission is disabled | the `inject` tree does not exist: `ENOENT` |
| Grant revoked, generation replaced, driver disconnected | `ESTALE` on every fid, from the next operation |
| Window destroyed or its admission ended | `ESTALE` on that window's fids |
| Seat locked or inactive | write refused `EACCES`; nothing is queued |
| Completion cell held | `EAGAIN` |
| Malformed or missized record | `EINVAL` |
| Reserved chord, VT switch, authentication or unlock | completion: cancelled, protected action |
| Not targetable | completion: cancelled, not targetable |
| Ingress unreachable | `EIO`; no decision was made on the record's terms |

The Session's journal keeps the precise cause, so an intentional denial is
distinguishable from a missing implementation and from a fault.

### Lock and revocation

The Session closes synthetic admission before a lock advances the control
epoch. From that point a write is refused. A record accepted earlier and not
yet applied does not run: it is cancelled at the commit boundary, its
completion says so, and nothing completes after the lock that was in flight
before it. Effects already delivered are not undone. Every injected hold is
retired with the rest of the seat's unlocked state. After unlock the grant
may be used again; nothing pending is replayed.

Revocation shares that commit boundary. Cleanup of a revoked or disconnected
driver's holds does not use the injection path, keeps reserved capacity, and
succeeds when the ordinary queue is full. A reconnected driver attaches under
a new epoch and inherits no pending record, completion or hold.

### Provenance and held state

An injected record enters routing with origin synthetic and the session's
synthetic device, never a seat device's identity. The authority keeps each
driver's contribution to a key or button apart from physical contributions
and from other drivers'. Retiring a driver removes its contributions. If it
was the last holder the authority delivers the release to the recipient that
saw the press; it never issues a seat-wide release and never retargets the
release to whatever is focused now.

The journal records, for each record, the driver's admission and grant
generation, the target namespace and window, the kind, and the outcome. It
does not record keycodes or coordinates.

### Keys, repeat and text

A driver injects key transitions: press and release. It does not inject
repeat. Repeat is produced for a held key by the same owner that produces it
for a physical key, and stops when the hold is retired. Modifier state
follows from the transitions each source holds; an injected Shift and a
physical Shift are separate contributions to one logical modifier.

When focus is replaced while an injected key is held, the hold is retired as
above: the old recipient receives its release, the new one receives no press,
and the driver's next key to the old window is not targetable. Cancellation
and lock retire holds the same way.

The Kitty keyboard protocol reports press, repeat and release as event types
and may attach the text a key produced. That is a terminal's encoding of what
it received, and none of it is imported: the injected record has no event
type beyond pressed, no repeat and no text. Text commits are not key events.
They belong to the text boundary t111 will define and are not carried by this
file; when that boundary exists, injecting text is a separate question with
its own grant and is not authorized by this design.

### Device-free tests

Each case runs the export through the `sophia-9p` core over a socket pair
with a supplied Session permission and a recorded routed ingress. None needs
a device, a display or a live session.

Accept:

1. A granted driver walks `inject`, sees exactly the windows of its
   namespace, writes a key to the focused window and reads `applied`; the
   ingress received one record with origin synthetic and the synthetic device.
2. A button press, motions outside the window's geometry and a release all
   reach the window the press landed on.
3. Byte-for-byte, the application's events for an injected key and for the
   same physical key are identical.

Refuse:

4. Without a grant, and with the permission disabled, `inject` does not exist.
5. A window of another namespace is `ENOENT`, as is a name never issued.
6. Nothing a driver says at attach selects another namespace's tree.
7. A key to an unfocused window, and a press on a point another surface
   covers, complete as not targetable, and the ingress received nothing.
8. A short, long or unparseable write is `EINVAL` and the ingress received
   nothing.
9. A second write before the completion is read is `EAGAIN`; after the read
   it succeeds.
10. A press completing the reserved chord completes as a protected action.
11. A driver that never reads holds one cell: a second driver and recorded
    physical input proceed, and revocation of the first still completes.

Revoke:

12. Revocation between acceptance and application: the record does not run
    and its completion says cancelled.
13. After revocation every fid of that driver answers `ESTALE`, including an
    open one, and a read that was waiting ends.
14. Disabling the namespace permission ends an X caller and a 9P driver in
    the same turn.
15. A reconnected driver, and a reissued grant on the same connection, see no
    earlier completion and hold nothing.
16. A destroyed window's fids answer `ESTALE`; its name is not reissued.
17. Cleanup of a revoked driver's holds succeeds with the ordinary queue full.

Lock:

18. A write while locked is `EACCES` and the ingress received nothing.
19. A record accepted before the lock and not applied is cancelled; no
    completion reports `applied` with an epoch at or after the lock.
20. Holds at lock are retired; after unlock nothing is replayed and a new
    write succeeds.

Provenance and holds:

21. Physical and injected holds of one key: retiring the driver leaves the
    physical hold and delivers no release.
22. Two drivers holding one key: retiring one leaves the other.
23. A sole injected hold retired by revocation, disconnect and focus
    replacement each deliver one release to the original recipient and none
    to the new focus.
24. A held injected key repeats through the ordinary repeat owner and stops
    at retirement; a written repeat record does not exist to be accepted.
25. The journal names driver, generation, namespace, window, kind and outcome
    for cases 1, 7, 12 and 18, and contains no keycode or coordinate.
26. The X injector and the 9P export report the same refusal cause for a
    locked seat and for a revoked grant.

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

The first content format, required 9P operation subset, object allocation API,
input encoding and compatibility scope remain design questions. They are not
an implementation schedule or a second task queue.
