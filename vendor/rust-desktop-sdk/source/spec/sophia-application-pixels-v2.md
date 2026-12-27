# Application pixels, version 2

**An application that opts in accepts both risks. A fault in the application
can stall the desktop or end the desktop session.** This can affect everyone
using that session. An application that cannot accept both risks must leave
version 2 off.

This contract changes the application image path in the
[shared pixel memory contract, version 1](sophia-shared-pixel-memory.md).
It changes which launches Session may admit, when an application may create
a window, the version markers and which storage guarantees Session may
promise. All other version 1 rules still apply. In particular, Session still
copies the image into private memory. Publishing these records grants no
access and qualifies no host.

## Who can use it

Only two programs are eligible on the **Crunch Linux desktop** under this
policy. They are the installed colour client and the installed focus demo,
`sophia-focus-demo`. The demo takes no text or credentials. A real credential
prompt is outside this policy.

Session must identify the launch from its own trusted record and check the
installed file and its SHA-256 against the reviewed build list for that
desktop. Approval applies to the exact build. A name, label, argument,
environment variable or request from a client cannot select that identity.
Session must also check the authenticated application connection, the
pinned peer, the live image grant and the selected host path. If Session
cannot bind these checks to the same launch, it must refuse. An empty list
admits nobody. Every other launch is refused, even if it asks for version 2
and every guarantee bit is set.

Only this policy may admit a client to a path with fewer guarantees than
version 1 requires. The rule applies to the application role alone. It
changes no shell or lock protocol and gives no other application access to
a window, source or input lease.

## How the application agrees

1. Start each connection with the choice off. Before opening
   `pixel-channel-v2`, explicitly accept both a possible desktop stall and
   the possible end of the desktop session for this connection. A client
   library must name both risks in the choice it offers. Never select this
   version by default, from a role revision, after a failed open or on
   reconnect. A change in what the choice covers needs a new version.
2. Read Channel from the root file `pixel-channel-v2`. This read-only file
   allows one open. Resolve its single endpoint name beside the advertised
   application socket in the same pinned namespace. Open the separate
   image channel and send one version 2 Hello with no handle. Keep pixels
   and handles off the 9P stream.
3. Session checks the peer before it accepts Hello. A different peer
   changes no state. The deadline starts at acceptance of the image
   connection. A wrong Hello from the pinned peer closes the channel with
   reason 2. Expiry closes it with reason 3. Session checks that the
   application connection and grant are still live. Only a valid Hello
   from the pinned peer commits the choice. A file open, read or Create
   alone cannot do so.
4. Wait for Ready with the matching channel generation before sending
   Create on `app-v1`. Session tests whether it has accepted Hello. It
   must allow an otherwise valid Create after that point even if the
   client has yet to read Ready. Where the path exists but the launch,
   grant or consent is missing, Create answers NotPermitted (3). Where
   there is no image path it answers NoPixelPath (4). Neither refusal
   reserves a window or sends a source.
5. Use `windows/<name>/pixel-ring-v2` for each live window, with one
   read-write open. The settings and ring files always use the same
   version. Session serves at most one version on a connection. The
   absent version answers `ENOENT`. On a live ring file, RingRequest
   before Hello answers `EAGAIN` and after Closed answers `ESTALE`.
   Channel epochs, one channel per generation, final Closed and the
   lifetime of an unread Closed follow version 1.

A choice covers only the risks and minimum it names. An older choice cannot
authorize a lower minimum. Hello identifies a protocol version. It cannot
prove which risks a build accepts. Session must exclude any build that
does not make the full choice, even if it can send the same bytes.

## What Session promises

RingGranted reports the guarantees proved for the selected adapter, kernel
and read path. **The current Linux path reports `0x00`.** No bit is proved
there today. Neither the operating system name nor an SDK capability is
evidence. A cleared bit gives the application no promise for that property.

| Bit | Promise when set |
| ---: | --- |
| 0 | SIZE_FIXED. The client cannot shrink the readable extent. |
| 1 | PAGES_FIXED. The backing and contents meet the version 1 rules. |
| 2 | READ_CANNOT_FAULT. The client cannot cause a read fault in Session. |
| 3 | PEER_CANNOT_BLOCK. The client cannot hold up Session's read. |
| 4 | READER_CANNOT_WRITE. Session cannot make its read view writable. |

The precise meanings, proof requirements and duration are those of
[section 3](sophia-shared-pixel-memory.md#3-host-storage-guarantees).
For a mapped read, a claim of bit 2 or 3 also requires bit 1. Session must
have evidence before advertising a bit. It rechecks eligibility before
sending a handle, completes Secure and checks the actual source before
RingReady. A promised property must hold from Session's first mapping or
read until it drops the last view. Session cannot weaken a live grant.

The two changes to version 1 are explicit.

- **At decode**, preserve the entire unsigned 64-bit word. Accept values
  0 through 31 and reject any set bit from 5 through 63 before narrowing.
  A valid record establishes neither permission nor a host guarantee.
- **At admission**, Session and the client separately require
  `(reported & minimum) == minimum`. The minimum is `0x00` only for the two
  eligible programs under the policy and choice above. All other launches
  are ineligible regardless of this calculation. A client may require more.
  Version 1 still requires bits 0 through 3 and decodes only 15 or 31.

These rules replace the unconditional storage assurances in section 2
and the four-bit prerequisites for advertising, granting and accepting a
ring in version 1. They do not waive checks of size, backing, protection,
generation or budgets. The application must cooperate throughout the
source's lifetime. It must preserve the storage and respect slot custody.

## From grant to presentation

Check the grant against the request and match RingSource to it before
mapping. Keep an early handle unopened under the original deadline.
Reject an invalid or insufficient grant, close any handle, end the image
channel and send neither RingMapped nor an Offer. Never fall back to
another version or transport. A fresh source gets one writable shared
mapping of the whole extent. Close the handle before RingMapped. Wait
for RingReady before drawing. The existing return and reuse rules apply.

Session keeps the version 1 validation, copy and failure rules. A failed
protection or backing check refuses a pending ring with Storage (4).
Session must never accept or display a partial copy. If a read reports a
host error and Session can still run, it follows the version 1 host failure
rules, including revocation and the ban on crediting invalid slots with
Released. The last accepted picture follows the same lifetime rules as
before. A stall or loss of the session can prevent any further reply.

Engine receives a private image. Acceptance, release of a particular
slot generation and presentation remain separate events. Input, Configure,
damage, Ack, presentation order and retirement keep their existing
contracts. No per-frame handshake is added.

The limits are 512 MiB per launch account and 1 GiB across all applications.
The grant may set a lower limit. Keep the version 1 rounding, source counts,
live resource limits and charges until the last reader is done. A disconnect
or process exit gives no credit. Without proof of release a source remains
charged until Session ends.

## Byte contract

All integers are little-endian. Select the decoder from the connection
and carrier. Never try a second version to make a packet parse.

| Carrier | Version 2 |
| --- | --- |
| `pixel-channel-v2` | Channel, Ready and Closed retain their 160-byte SAW1 layouts. |
| Image socket, application to Session | Hello is 40 bytes. The version at offset 4 is 2, kind 1, role 3. The descriptor count, reserved bytes and offer ID are zero. Use the connection epoch and channel generation from Channel. |
| Image socket, Session to application | RingSource is 72 bytes with PXF2 at offset 4 and exactly one handle. |
| `pixel-ring-v2` | Control uses PXC2 and events use PXE2 at offset 4. The guarantee word in the 120-byte RingGranted starts at offset 96. |
| `app-v1`, window events and `frames` | The same files and SAW1 bytes as before. No version field is added. |

The schema is `sophia-application-pixels-v2.kdl`. Its record vectors are
`golden/sophia-application-pixels-v2.tsv`. The application rows of the
version 1 layout and admission tables still apply. The version 1 schema
and all its tables stay frozen. Any further change to these bytes or to
the meaning of consent needs a new version.
