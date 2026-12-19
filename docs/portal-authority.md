# Portal authority and protocol adapters

A portal authorizes one bounded action across namespaces. It does not merge
the namespaces or let the recipient browse the source. One common owner decides
whether the action may happen; protocol adapters collect the source and install
the result in the recipient's own protocol.

This overview explains the architecture. The
[portal file contract](sophia-portal-files.md) defines wire formats, admission,
credit and custody. The [decision](notes/decisions/bdxxcof6-unify-portal-transfer-authority-across-protocol-adapters.md)
records why the owner is shared.

## Who owns what

```text
                  Trusted Session owner
               registers and selects adapters
                  |                 |
          namespace facts       exact-pair policy
                  |                 |
                  v                 v
  +-----------------------------------------------------------+
  | sophia-portal: common transfer authority                   |
  |                                                           |
  | admission -> policy -> grant -> custody -> terminal outcome|
  |                                                           |
  | bounds, replay, deadline, cancellation, security fence     |
  | family handler: supported operation + payload validation   |
  +-----------------------------------------------------------+
             |                                    |
      collect only after grant             execute only after
             |                             final grant checks
             v                                    v
  +------------------------+          +------------------------+
  | Source protocol owner  |          | Recipient protocol owner|
  | X selection / 9P object| --bytes-> | X property / 9P binding |
  | owns source identity   |          | owns target identity    |
  +------------------------+          +------------------------+

  Engine: no portal policy, XIDs, fids or payload custody
  WM:     no portal decisions, payloads or protocol identities
```

The common owner sees namespace IDs, transfer kind, MIME/size metadata,
generation and deadline. X window IDs, selection atoms, properties and event
routing remain with X authority. A 9P recipient owns its names, Qids and fids.
An adapter cannot turn a decoded grant into a retained read lease: only the
common handoff creates that authority.

Participation capabilities are necessary but insufficient. If policy allows
A to B and B to C, it does **not** allow A to C. Reverse transfers also need an
explicit rule. The ordinary rule set is empty.

## Deciding one request

An operator can [choose one clipboard direction](namespaces-and-portals.md#configuring-confined-application-groups)
for the [policy provider trial](portal-policy-files.md). Session ties a
private provider file to an issuer grant and the current presented edge.
The provider sees namespace numbers from admission. It never receives a
program's label, clipboard contents or credentials.

While the provider decides, one question can wait up to 30 seconds
outside the transfer worker. An unrelated rule can still run. A second
question meets backpressure. A denial or a lost provider ends the wait
without asking the source for bytes.

Allowing the paste releases the original request once. The usual 9P
owner checks the direction, rights, source generation and original lock
interval again. It issues any grant under the usual transfer deadline.
The provider cannot change the request or issue a grant of its own.

## One transport and custody path

The in-process coordinator runs off the Session input/render thread. It uses
the real portal/files client and the shared 9P2000.L server, even though both
ends currently run in Session.

```text
  Session registers an authority
       |
       +-- private socketpair, no public pathname
                  |
     requester    |   9P2000.L       portal/files owner
        |         |                       |
        +---------+-- Negotiate ---------->
        |            TransferRequest -----> policy + live facts
        |       <--- Decision(grant/deny) --+
        |
        +-- granted source collection
        |
        +------------ PayloadBegin -------> bounded upload custody
        +------------ payload writes -----> complete bytes, not execution
        +------------ PayloadEnd ---------> validate; queue handoff
        |                                      |
        |                             recheck under security fence
        |                                      |
        |                              recipient's actual effect
        |                                      |
        +<----------- TransferOutcome ---------+

  A write reply or Submitted is not a successful recipient effect.
```

One private connection admits one exact namespace pair and epoch. Successor
connections do not reset transfer history, Qids or issued execution custody.
The registration is selected by Session, never by an attach name or a peer's
claimed UID. Out-of-process requesters still need their separate protected
admission; this private path is not an authentication shortcut for applications.

## Four protocol pairings

```text
  Source adapter          SAME portal authority       Recipient adapter

  X11 selection ----------> grant/custody -----------> X11 property + notify
  X11 selection ----------> grant/custody -----------> 9P bound object
  9P object --------------> grant/custody -----------> X11 property + notify
  9P object --------------> grant/custody -----------> 9P bound object
```

For X sources, a temporary requestor receives the selection bytes. It answers
GetWindowAttributes, GetGeometry and QueryTree consistently, but is not a client
scene window or drawable. Only the captured owner connection may use its
assigned property and exact SelectionNotify tuple. Capture, refusal and timeout
retire its property and subscriptions. CLIPBOARD and PRIMARY share this path.

For an external source feeding X, the trusted owner registers a source offer.
No fake X owner window is created. A real X ConvertSelection creates the
recipient's retained request; the common owner checks the external source's
generation and policy before the X adapter installs its property.

The production application frontend is still X11. The 9P joins use supplied
admission and generic object exports through the production shared core. They
exercise the adapter contract; they do not claim a finished 9P application
frontend, namespace compiler, discovery UI or an installed 9P desktop.

## Completion and continued access are different lifetimes

```text
  Transfer: Pending -> Allowed -> upload -> executor -> Completed
                       |          |           |
                       +----------+-----------+----> Revoked / Expired

  Successful bound-object installation:

      fresh Qid + original grant lease
                    |
           readable through retained fids
                    |
       each access checks original deadline,
       source generation, namespace rights,
       exact pair and security interval
                    |
        revocation / expiry / replacement
                    |
              old fids: ESTALE
              waiting reads: ESTALE
              replacement: fresh Qid
```

Completed means that installation succeeded once. It neither revokes access
immediately nor grants permanent access. The lease cannot renew the original
deadline. Lock/unlock advances the security interval, so unlocking cannot revive
old work. A replacement under the same pathname cannot retarget an old fid.
The recipient's unrelated objects remain usable.

Revocation prevents future authorized reads or effects; it cannot retract bytes
an application has already read. X property delivery is a copied effect, not a
promise to erase the application's memory later.

## What Session can deliver

Clipboard, drag-and-drop, file handoff, screen capture, screen recording, URI
open and notification share the request/grant lifecycle and custody rules.
Family handlers own semantic validation and supported execution forms.

Session supports these delivery paths.

* The [X clipboard](namespaces-and-portals.md#x11-clipboard-and-primary-reference-flow)
  handles `TARGETS` and up to 64 KiB of text or binary data by default.
  With `--clipboard-v2`, both X adapters can negotiate up to 1 MiB.
  Either end can use `INCR`.
* [Xdnd copy](namespaces-and-portals.md#cross-namespace-xdnd-copy)
  uses the same 9P coordinator. An explicit rule allows one direction.
  Each `DragAndDrop` grant covers one drop of up to 64 KiB.
  The receiving client selects one type from the ordered offer.
* An [approved observer](portal-client-files.md#output-capture-bindings)
  can request a completed output image. The coordinator validates a
  64-byte description. The recipient reads the separately retained RGBA
  frame under the same grant, up to 64 MiB.
* The [handoff trial](portal-handoff-files.md) admits one open, save or
  URI delivery on a dedicated connection. The issuer chooses a local
  object or a handler. The recipient can choose an offered type.
  Files use an independently verified descriptor channel. Descriptors
  never travel on the 9P stream.
* The [notification trial](portal-notification-files.md) admits a sender
  and a presenter on separate 9P connections. Session attributes the
  notice to its sender's namespace. An action takes effect only after
  the edge acknowledges a click on the same presented target in time.
  The sender receives an action index or a terminal status. No label
  can run a command or answer a policy question.

Screen recording still needs its own path.
Approving a clipboard request grants no other rights.

## Evidence and limits

The [December 19 software guest](notes/investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md)
tested X to 9P and 9P to X, independent C and Rust providers, socket
delivery and the ring trial. The guest supplied display completion and
the capture images. The new provider workflows await an installed run.

The [installed clipboard check](notes/milestones/5ux6kxmj-t142-confined-group-portal-acceptance-on-the-installed-v4-session.md)
passed for confined Firefox to shared Kitty using both `CLIPBOARD` and
`PRIMARY`. The reverse `CLIPBOARD` transfer failed as intended. This
check predates [incremental receipt](notes/plans/queue-16-portals-and-confined-applications.md#bounded-text-from-an-x-source-december-18),
which has wire and coordinator tests only.

The [installed mirror check](notes/investigations/hok3zvgt-deliver-the-admitted-observer-output-status-and-capture-path.md#current-resumption)
completed 32 captures of the 2560×1440 primary. The session ran for
just over five minutes. Sustained recording remains untested.

The [requester test](../crates/sophia-portal/tests/support/requester_sdk.rs)
exercises the production file export with a supplied policy. Both
the C and Rust SDKs passed 13 cases each on December 18. They include
partial upload cancellation and a disconnect after execution starts.
The latter checks that the requester reports the missing outcome
and the owner executes the transfer only once. This test supplies
the recipient effect. It cannot establish delivery to a desktop app.

The separate [Session tests](../crates/sophia-session/tests/support/namespace_portal_dispatch.rs)
ran with independently built peers from the pinned C and Rust SDKs on
December 18. Each passed 22 cases, including lock cancellation of queued
and active captures and revocation during a read. The capture CLI also
read a supplied 3840×2160 frame within the grant deadline. These tests
ran without access to the desktop or a physical display.

## Private requester transport trial, December 18

With Session's `portal-transport` feature, the live X clipboard policy
shares the Session mapping pool with inspection. The service creates
both socketpairs for one registered requester and binds the side
channel to its admission. After file negotiation the worker attempts
the [standard switch](local-9p-transport-trial.md) before requesting
a grant. It keeps the original deadline and journal. A full pool or
missing kernel support leaves the socket usable. A failed switch
retires the connection. A later connection cannot reuse a transfer ID.

The [requester tests](../crates/sophia-portal/tests/support/portal_transport.rs)
exercise both transports, revocation before use and during an active
grant, an unused offer, saturation of all 32 slots and recovery. All
18 X clipboard file tests passed with a temporary fixture supplying
the pool and asserting ring selection inside the coordinator.

In 35 device-hidden debug runs on crunch, median time from connect
through settlement for 32 bytes was 0.92 ms on sockets and 1.36 ms
on rings. For 64 KiB the medians were 4.76 and 6.34 ms respectively.
In 35 more pairs with an optimized build, the socket and ring medians
were 0.70 and 0.96 ms for 32 bytes, and 3.63 and 3.73 ms for 64 KiB.
Sockets ran first in every pair. The fixture diff and logs, including
`optbenchlog`, are in `~/.local/state/t331/t358-3eyI8skX/`.
These are development checks. See the
[idle and journal checks](#idle-workers-and-pending-reads-december-18)
for the two rollout decisions.

## Authenticated recipient transport trial, December 18

For an independent observer grant, the same feature lets the recipient
and inspection roles share the directory's descriptor listener. One
worker services both endpoints under the grant revocation guard. Each
stream still needs its own authenticated root and matching channel.
The worker checks the exact endpoint, namespace, live admission and
audience (4 for portal, 5 for inspection). Each connection that switches
uses its own pair of queues. The existing object lease guards each
frame read, including delivery. A client may stay on the socket.

The [Session test](../crates/sophia-session/tests/support/independent_observer.rs)
uses the Rust SDK at `3eda0be8548b8d62cfb244c16970d02b1480b074`. It
requests a supplied 3840×2160 frame, checks all 33,177,600 bytes and EOF,
then starts another read with a watch pending. Revoking the grant
ends the watch and denies the next read. Inspection has its own pending
read. A portal client cannot walk to the inspection snapshot.
Substituting the inspection grant for the portal grant in a temporary
build prevented the recipient switch. The same test passed again
with the correct grant.

An independent peer built against the C SDK at
`3d162431f9f4b620e0fa0875a754a906d534afa8` checked the frame and EOF
in six alternating pairs on crunch. From the capture write reply
through status, open and verified EOF, the median was 194 ms over
sockets and 362 ms over rings. In every run the peer serviced its
pending watch twice in 250 ms, with no reply. It lost access on
revocation. The peer diff, binary hashes and logs are in
`~/.local/state/t331/t358-3eyI8skX/` (`pair.diff` and `pairlog`).

Those figures used a debug server. With an optimized server and
the same C peer, six more alternating pairs gave medians of 23.5 ms
over sockets and 51 ms over rings (`optimized`). The watch and
revocation checks passed in all twelve runs.

Those measurements used low-level calls, explicit transport selection
and supplied pixels. They measure neither idle CPU cost nor capture
time on a physical display.

## Automatic recipient openers, December 18

Rust `88dc2c780c319aebdd41cf530bda6ea848eebbfc` and C
`479f5a0a3d0de483d94494370936c48dead4b208` open the recipient's
read-only `api` file and negotiate on the same stream. See the
[opener contract](local-9p-transport-trial.md#eligibility-and-discovery).
The caller keeps the launch relay alive. A missing discovery file
keeps the socket. Permission denial ends the attempt. The separate
caller-driven metadata reader still starts on a fresh root.

Both independent provision peers authenticated, read their files
and lost access on revocation in each Session build.

| Session features with `native-session` | Inspection | Portal recipient |
| --- | --- | --- |
| No transport features | Socket | Socket |
| `observer-transport` (default) | Ring | Socket |
| `portal-transport` (trial) | Ring | Ring |

The [Session fixture](../crates/sophia-session/tests/support/independent_observer.rs)
now uses the Rust opener for the 4K read. A separate C peer used
the C opener to verify all 33,177,600 supplied bytes and EOF. The
two previous SDK pins (`3eda0be`, `3d16243`) and both new pins each
passed the 22 authenticated recipient tests using the existing
socket clients. The [requester test](../crates/sophia-portal/tests/support/portal_transport.rs)
also stalls after Prepare with the side channel open. Session
retires the connection at the setup deadline, releases the reservation
and lets a fresh requester negotiate.

After the frame read, a C recipient held a watch open for 250 ms in
six alternating pairs. Every run took two service calls and received
no reply before revocation. Median client process CPU time during
that interval was 8.3 µs on sockets and 11.8 µs on rings. The ranges
overlapped. This small sample excludes Session CPU and does not
establish a performance advantage.

Logs, peer hashes and the C fixture are in
`~/.local/state/t331/t358-sdk-N6A2p7cn/`. These checks used isolated
builds. The ordinary Session build still offers sockets for portals.

## Idle workers and pending reads, December 18

The private requester could wait until its deadline even though the
owner had recorded the outcome. A 9P poll timeout alone does not retry
a pending read. Since `68cc16fb9`, settlement or revocation tells the
worker to retry readers through the shared server before it waits again.
This also covers expiry during a ring admission check. The worker
skips the flush when no outcome or revocation needs it.

The [requester tests](../crates/sophia-portal/tests/support/portal_journal.rs)
withhold the decision ACK and fill the journal by record count or by
bytes. On each transport, a second submission gets `EAGAIN`. The first
grant expires before or after the reader arms its wait. Its reserved
outcome arrives without another request. After the ACK, the identical
submission succeeds. Revocation also ends a read on an empty journal.
Removing the fix lost the expiry wake on both transports and left a
revoked socket read waiting. Removing one terminal credit broke the
pressure check.

On crunch, six alternating pairs per role gave these medians for a
200 ms idle interval in optimized, device-hidden builds. The private
worker held a grant before upload. The Session dispatch worker served
an independent C recipient with a watch pending after a 4K frame read.

| Worker | Socket CPU | Ring CPU | Times scheduled, socket / ring |
| --- | ---: | ---: | ---: |
| Private requester service | 444 µs | 420 µs | 40 / 40 |
| Recipient dispatch | 200 µs | 196 µs | 10 / 10 |

These are per-thread Linux `schedstat` observations. The CPU ranges
overlapped in both comparisons. Counts include timer checks and say
nothing about total desktop CPU. Each C run verified all 33,177,600
bytes and EOF. Median read time was 23.5 ms on sockets and 50.5 ms on
rings. The interval included the status check and frame open through
verified EOF. Revocation ended the watch in every run.

In three repeated runs per fixture, the requester process and the
recipient's Session host each returned to four open descriptors and
zero memfd mappings. Counts include the descriptor used to enumerate
`/proc/self/fd`. The first Session check sampled too soon. Four extra
descriptors were still open when the launch slot became available.
All three reruns reached baseline within a millisecond of that sample.
This checks eventual cleanup and sets no timing requirement.

Keep sockets as the default for both portal connections. The private
requester pays setup cost on each short transfer. For the recipient,
the 4K read took over twice as long on rings. Neither comparison showed
an idle saving that warrants the change. Both pairs remain available
under `portal-transport`. Inspection keeps its own automatic selection.

The C peer, temporary test patches, commands, hashes and logs are in
`~/.local/state/t331/t358-qual-ABB0zPhZ/`.

## Typed transfers and first reads, December 18

An adapter can register a typed clipboard or copy handler with the
coordinator. The handler looks up the source's ordered offer for the
exact request. The owner retains that offer with the grant until it
hands the selected bytes to the recipient. The selected type must
match an offered type exactly. The handler admits at most 16 concrete
media types, accepts only UTF-8 for text and checks the byte count.
Version 1 still carries one selection and at most 64 KiB. The X
adapter learns the size at conversion. The upload declares the exact
length at PayloadBegin and the owner verifies it at PayloadEnd.

The [coordinator tests](../crates/sophia-portal/tests/support/typed_offer.rs)
use supplied adapters and the real 9P owner. They deliver the second
of three types, including zeros and non-UTF-8 binary bytes. Refused,
stale and incomplete replacements leave the previous object intact.
A recipient that sees an installation notice early now waits on the
same fence as the effect before checking acceptance. The tests fail
if the owner discards the offer or checks acceptance before the fence.

The [X wire tests](../crates/sophia-x-authority/tests/x11_wire/clipboard_files.rs)
now ask the source for its offer under a separate grant and choose the
second MIME type on both selections. The
[INCR tests](../crates/sophia-x-authority/tests/x11_wire/clipboard_recipient_incr.rs)
send every byte value through both ends with opposite byte orders.
They also cover a foreign client naming the same window, replay,
replacement, lock and a refused refresh. The recipient threshold is
lowered only for tests.

## Independent clipboard peers, December 18

The [requester tests](../crates/sophia-portal/tests/support/requester_sdk.rs)
admit an independently built C or Rust program on one private socket.
The host supplies an ordered offer of `text/plain`,
`application/octet-stream` and `image/png`. The requester names the
second type. At execution the host checks the exact choice, the full
offer in order and every byte. The requester cannot add a type by
naming it. Both programs saw a denial for `image/jpeg` even with
policy set to allow. Adding JPEG to the offer broke that check.

The [recipient tests](../crates/sophia-session/tests/support/namespace_portal_dispatch.rs)
run separately. Session authenticates the program at launch. The
coordinator installs bytes from a supplied source, and the program
reads the `transfer` file through EOF. Both programs detected a
changed final byte at 65,536 bytes. When the test locked and unlocked
after a partial read, both received `ESTALE` and exposed no completed
result. The recipient has no access to the private requester export.

Each SDK ran 28 requester cases and 24 recipient cases. The two
boundary cases distinguish a denied 65,537-byte request for an offered
type from a refusal to negotiate revision 2 alone. A transport error
fails the latter check. No SDK operation or wire record changed.
## Negotiated clipboard delivery, December 18

The [requester](sophia-portal-files.md#opt-in-clipboard-revision-2)
and [recipient](portal-client-files.md#opt-in-clipboard-revision-2)
can now opt in to revision 2. The owner still checks the direction,
offer, exact choice, generations, lock revision and deadline. Only
the clipboard profile changes. No flag selects a transport or adds
a grant. The SDK tests use an explicitly registered native recipient.
An ordinary application cannot subscribe to clipboard history.

Each execution fence has eight credits. One credit covers a paste
from grant through the last lease. An idle recipient can retain at
most 1 MiB per credit. During handoff the coordinator can hold the
source vector, the upload buffer and a copy at the recipient at once.
The owner moves the upload buffer into execution. A replacement
reserves another credit while the old object is still readable.
Thus eight simultaneous handoffs can account for 24 MiB of logical
payload in those three stages. The X frontend limits its share of
retained INCR data to 4 MiB. Its assembling proxy also handles one
property of up to 256 KiB at a time. Transport buffers, allocator
overhead, application storage, ordinary X properties and v1 traffic
have separate bounds. The credit count does not bound process RSS.

The [t359 checks](notes/plans/queue-16-portals-and-confined-applications.md#t359)
cover independent SDKs and both ends of X INCR. A live drag belongs
to [t361](notes/plans/queue-16-portals-and-confined-applications.md#t361).
