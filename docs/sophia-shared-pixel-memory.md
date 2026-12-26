# Shared pixel memory contract, version 1

**Accepted, version 1, on 2026-12-26.** The byte contract, that is record
sizes, codes and byte vectors, stays a draft until the SDK pin move, which is
item 10 of the [list of open items](#moved-to-other-tasks). No host is
qualified, nothing here is implemented or switched on, and no host may offer a
ring under it yet. The decisions, and the evidence behind the observations
below, are in the [decision
note](notes/decisions/mywfw51i-give-shared-pixel-memory-one-contract-with-a-storage-guarantee-proved-on-each-host.md).
What is not decided is marked **Open** in place and collected under [Still
open](#still-open).

This is the normative contract for moving CPU pixels from a native 9P client
into Sophia through a pixel ring. It covers what Session may rely on, what a
host must prove, how a ring is granted, laid out, published, copied and
released, and how it ends. Immutability comes from a private copy that Session
makes. The source stays mutable, and neither a generation check nor the copy
authenticates pixels.

## 1. Scope, roles and terms

| Role | Position |
| --- | --- |
| Application | In scope. Pixel rings belong to its windows, under the application's own image grant and limits, never the shell's |
| Shell | In scope. Revision 10 keeps [its shipping contract](sophia-owned-ring.md) until the steps in [Migration](#11-migration) are complete |
| Lock provider | **Out of scope.** It keeps its [sealed source](sophia-image-channel.md#immutable-shared-buffers-isb), budget and codecs |
| Metadata-only roles | Unaffected. They need no ring and no host guarantee |

GPU buffers that a client supplies, such as its own DMA-BUF, pixels carried in
9P writes, and drawing commands are out of scope. A host adapter may still use
such a kind of buffer as its own handle type, for memory that Session creates.
It then proves the same guarantees as any other source.

| Term | Meaning |
| --- | --- |
| Pixel ring | One source divided into equal slots, with one identity |
| Source | The memory object behind a pixel ring. The client can write it |
| Slot | One header page and room for one whole image |
| Generation | The 64-bit word at the start of a slot |
| Offer | A client record saying that one slot holds one complete image |
| Accepted image | Session's private copy, after every check has passed |
| Application | One admitted client, with its connection and the image grant it holds |
| Launch account | The account in Session that carries the charges of one launch entry of its policy. See [Launch accounts](#launch-accounts) |
| Returned, revoked | The two ways a ring that was ready ends. Only returned memory can be used again, and only an application has any. See [Returned and revoked](#returned-and-revoked) |
| Release proof | A tested sign from the host that the memory of one source is back with it: no handle, no mapping and no kernel use of any of its pages is left. The end of the object alone is not enough. The only thing that ends a source's charge. No host has one. See [Old sources](#old-sources) |
| Settled | Said of an offer: its slot was released, or was invalidated for good. See [Terminal invalidation](#terminal-invalidation) |
| Handle | What gives a process access to the source: a descriptor, a Mach send right, or a host equivalent |
| Host adapter | The only code that names an operating system. It creates, passes, maps and retires a source |

Wire names and values that contain `owned_ring`, `owned-ring-v1`,
`OWNED_RING` or `sealed` keep their spelling and their meaning.

## 2. What Session may rely on

1. The client can never cause a fatal fault in Session by what it does to the
   backing of the source, and can never make Session's read block under its
   control. The source cannot shrink while Session can read it. This holds on
   every host that offers a pixel ring, so that Session may map the source and
   copy at memory speed.
2. Session samples each header field it decides on once, into private memory,
   and trusts only that copy. A second look at the generation after the copy is
   for coherence only.
3. Pixels are copied once, at acceptance. Nothing the client does afterwards
   reaches the accepted image.
4. The client may write at any time. A change during the copy affects only its
   own window. The generation check detects an honest client caught mid-write,
   so that Session keeps the last valid image. It does so only because the
   client must store an odd generation before it writes
   ([Generation](#generation)). It is not a security boundary.

Session may rely on nothing else about the source. In particular it must not
rely on the content of a slot, on the client's count of free slots, or on any
capability a client or an SDK reports about itself.

These statements, and the guarantees in section 3, are about loss of backing,
faults and stalls that the **client** can cause or prolong. They do not claim
that Session never takes an ordinary minor fault, that the kernel never
reclaims a page and brings it back under normal memory pressure, or that a copy
never stalls.

## 3. Host storage guarantees

### The list

A host adapter states which of these guarantees it holds. The list is fixed
for version 1. Shared code selects behaviour from it and never from the name
of the operating system.

| Bit | Guarantee | Required | Precise meaning |
| ---: | --- | --- | --- |
| 0 | `SIZE_FIXED` | Yes | The source cannot shrink. No operation available to a holder of the client's handle or mapping reduces the extent that Session can read |
| 1 | `PAGES_FIXED` | Yes | The client cannot lose, remove or change what Session reads, except by writing pixels. No operation available to such a holder leaves a page inside the extent without backing, or gives it content that nobody wrote there. The kernel may move unchanged content to other pages, even at the client's request, on a host that proves [what that needs](#when-the-kernel-can-replace-pages). A call that only drops the client's own page-table entries is allowed |
| 2 | `READ_CANNOT_FAULT` | Yes | No operation available to the client turns a load inside the extent into a signal, exception or error in Session. This includes protecting or dropping the client's own view, closing the handle and exiting |
| 3 | `PEER_CANNOT_BLOCK` | Yes | No operation available to the client makes Session's read wait for the client, or for work the client can repeat without limit. This includes any request that the client's own process would serve |
| 4 | `READER_CANNOT_WRITE` | No | The view Session reads through cannot be made writable. It protects a client's pixels from a fault in Session. No Session decision depends on it |

Bits 5 to 63 are zero. Bits 0 to 3 must hold from the moment Session first maps
or reads the source until it drops its last view. A host that lacks any of them
offers no pixel ring.

`SIZE_FIXED` does not imply `PAGES_FIXED`. An object of fixed size can still
lose a page. A mapped read must then allocate one, which can fail, and which
the client can make happen again and again. Bits 2 and 3 therefore depend on
bit 1 for a mapped read.

The guarantees describe a **read path** as well as an object. A host states
them separately for each implementation it uses:

| Read path | Rule |
| --- | --- |
| Mapped copy | The normal path. Needs bits 0 to 3 for loads through Session's mapping |
| Positioned read, or a kernel copy call | Permitted only as a separately proven implementation. Needs the same guarantees for the call, exact copies with no short read, and a recorded cost per frame. It is never a fallback chosen at run time because the mapped path failed |

### When the kernel can replace pages

Some kernels can move the content of a page to another page, and some let the
client ask for it. That keeps the content at rest. It does not by itself show
that Session can read throughout. A host whose kernel can do this must prove,
while pages are being replaced:

1. The full range stays readable, from before the replacement until after it.
2. Writes made at the same time keep this contract. None is lost, and the
   ordered stores and loads of the [generation](#generation) mean what they mean
   without a replacement.
3. No refill at read time depends on the client, or on an allocation that can
   fail.
4. The host's recorded limit for a copy holds while replacement is repeated.

A host that can swap must show the same with swap in use.

### Proof

A guarantee is proved on a host only by a named test that passed on that host,
next to a control that must fail there. A build, a man page, a source reading,
a capability bit or a written claim is not proof. A control that does not fail
makes the test void.

| Test | It must show | Control that must fail |
| --- | --- | --- |
| `storage-size-fixed` | A second process with the client's handle and mapping tries every resizing operation the host has. All are refused, and Session reads the last byte afterwards | The same reader over an object without size protection, shrunk while mapped. The reader must die or get the host's error |
| `storage-pages-fixed` | The second process tries every operation that removes or replaces pages, through the handle and through its mapping. Each is refused or leaves the object's backing complete, as the host reports it. Each page keeps the last value written, and the client's mapping still writes. Where the kernel can replace pages, conditions 1 to 3 [above](#when-the-kernel-can-replace-pages) hold while replacement is repeated: Session reads the whole extent, and the client writes pixels and generations, all the while | The same operations on an object with size protection only. At least one must succeed, and the reader must see the page lost |
| `storage-read-no-fault` | The second process protects, unmaps, closes and exits, before, during and after a copy. Every load by the reader completes, and the source's reported backing stays complete | An object whose pages or size can be taken away. The reader must fault or get an error |
| `storage-peer-cannot-block` | The second process repeats all of the above in a tight loop, then stops itself, while the reader makes full-frame copies at both sizes in this contract. Copy time stays within the host's recorded limit, and reader faults do not grow with the loop. Where the kernel can replace pages, the loop also has it replace them again and again, and the same limit holds | The same loop with size protection only. Copy time or reader faults must pass the limit |
| `storage-reader-cannot-write` | Every attempt to write through, or to raise, Session's view is refused | A view mapped writable accepts the write |

A sixth test, `storage-release`, belongs to accounting and not to the four
guarantees. It is under [Old sources](#old-sources).

Each test uses two processes, a real handle passed by the host's production
route, and a hostile peer. A cooperating producer proves function only. The
limit for `storage-peer-cannot-block` is recorded before the control is run.

A pass shows that the listed operations, tried by a client on that host and
release, did not take backing away or hold the reader up. It does not show that
no other operation exists, that a copy has an upper time bound under memory
pressure, or that the pixels are coherent.

On Linux the control for `storage-pages-fixed` is an object with the grow and
shrink seals only: removing a page with `fallocate` must succeed on it, and
must be refused once the future-write seal is present.

Limits of the Linux mechanism:

- **Writing goes on after the last seal.** No fresh writable `mmap` can be made
  from the original handle. A writable mapping made before the seal survives,
  and its holder can duplicate it with `mremap` and an old size of zero. So the
  seals bound neither the number of writable mappings nor how long they last.
- **A block count alone does not prove that the whole extent is backed.** It
  counts pages of the object, not which ones, and it can include pages past the
  end. A count below the extent shows that something is missing. A count at or
  above it shows nothing by itself. What establishes the backing is an
  allocation of the whole extent that succeeds after the last seal. A test of
  complete backing looks at every page.

**A handle made from the original is a separate thing on Linux.** The seals say
what can be done with the original handle. They are not a statement about every
way to map the memory:

- A DMA-BUF that the client made from the object with `udmabuf` before the last
  seal still gives fresh writable mappings after it. Observed on Linux 6.18.
- After the last seal the kernel refuses to make one, with `EINVAL`.
- Session cannot see whether one exists. Every guarantee must therefore hold
  against mappings made from it as well, and the tests must try them.
- A DMA-BUF also keeps pages alive after the object has ended. See
  [Old sources](#old-sources).

### Reporting

- Session holds the guarantee word in the host adapter's result. It must not
  derive it from the operating system name, a kernel version string, or
  anything a client sends.
- Session advertises the source kind of this contract only when bits 0 to 3 are
  proved for the read path in use. Its absence means that no guarantee is
  offered, for whatever reason.
- RingGranted carries the guarantee word to the client. The word is Session's
  statement about Session's host. A client must refuse a grant that has any of
  bits 0 to 3 clear or any unassigned bit set, and sends nothing back about its
  own host.
- `capabilities()` in the Rust SDK and `sophia_sm_capabilities()` in the C SDK
  name compiled features. They must never select a read path, enable a ring or
  be sent to Session as evidence.

A guarantee is established by both of these:

1. A recorded pass of its named test, with the control failing, for the host
   adapter and the kernel release line in use.
2. A self-check once at each Session start. It repeats the refusals on a small
   object. If the host allows any of them, Session withdraws the ring.

### Hosts

Each cell keeps two things apart:

- **Observed** is what a run on that host showed, with its limits. `Read` means
  that a mechanism was only read in source or documentation. `None` means that
  no evidence file names one.
- **Qualified** means that the named test of this contract passed on that host
  with its control failing. An observation is never a qualification, however
  clear it looks.

**Nothing is qualified yet, for any guarantee on any host.** Every cell below
is therefore an observation or less. OpenBSD, NetBSD, DragonFly and Redox were
not run at all.

| Host | Mechanism | `SIZE_FIXED` | `PAGES_FIXED` | `READ_CANNOT_FAULT` | `PEER_CANNOT_BLOCK` |
| --- | --- | --- | --- | --- | --- |
| Linux | memfd: grow and shrink seals at creation, future-write seal after the client has mapped | Observed, with a failing control. Not qualified | Observed inside one process, with a failing control. Not qualified | Observed for shrinking only. Not qualified | Observed to **fail** with the size seals alone. **Not held** with all four seals either, as below. Not qualified |
| FreeBSD | memfd with grow and shrink seals. It has no future-write seal | Observed in a 15.2 guest, with a failing control. Not qualified | None. Not qualified | Observed for shrinking only. Not qualified | None. Not qualified |
| macOS | Named memory entry created by Session, mapped read-only by Session | Read. Not qualified | **Not met.** Observed: the client's free calls are accepted and clear the dirty state. No page loss was seen. Not qualified | Observed only for a client that protects and unmaps its own view. Not qualified | None. Not qualified |
| PureDarwin | As macOS | Read. Not qualified | Observed to **fail**, on a debug kernel. Not qualified | Observed only for a client that protects and unmaps its own view. Not qualified | None. Not qualified |
| OpenBSD | SysV shared memory for a fixed size. `__MAP_NOFAULT` avoids the signal on an object that can still shrink | Read. Not qualified | None. Not qualified | Read. Not qualified | None. Not qualified |
| NetBSD | memfd with seals, from 11.0 | Read. Not qualified | Read. Not qualified | Read. Not qualified | None. Not qualified |
| DragonFly | SysV shared memory for a fixed size | Read. Not qualified | None. Not qualified | None. Not qualified | None. Not qualified |
| Redox | Session is a scheme and shares its own memory | Read. Not qualified | Read. Not qualified | Read. Not qualified | None. Not qualified |

**Linux stays unqualified, also with the wording of `PAGES_FIXED` above.** With
all four seals in place a client can still call `MADV_COLLAPSE`, which has the
kernel replace backing pages with a huge page. Observed on one Linux 6.18 host:

- The backing grew to the next 2 MiB boundary and never further.
- The content never differed.
- The slowest copy during the loop took 3.2 ms for 8,294,400 bytes and 15.4 ms
  for 33,177,600 bytes.
- With frames written meanwhile, every load completed and no accepted copy mixed
  two frames: 13,019 accepted copies. Without the odd generation 13,979 did.

**`PEER_CANNOT_BLOCK` does not hold there.** A collapse that succeeds was not
found to be repeatable. One that is made to fail is, without limit, on a fully
sealed source: the client watches the last, partial 2 MiB with `userfaultfd`,
and the kernel gives up only after it has unmapped and locked the pages that
Session reads. Session's copy then faults for as long as the client goes on. The
slowest copy took 27 ms, against 7.9 ms in quiet. A separate probe whose client
had 60,000 mappings stopped Session once for 1.49 s. No copy failed and none
ended with a signal.

- From reading the 6.18 source: such a fault needs no new data page, but it can
  need a new page table. Failing to get one means waiting, not a signal. So
  condition 3 above is not met either.
- Session collapsing the whole extent itself in Secure stopped this attack in
  most runs. It needs free huge pages, which a host may not have, and one run in
  20 failed with faults that are not explained.
- **Explained:** the slow copies of 33,177,600 bytes, about 6.5 ms instead of 1.2
  to 1.7, also occur without any client. The C library picks its way of copying
  by the size of the cache of the core where the program started, and one way is
  slow when the target starts 16 to 64 bytes past a page. A page-aligned target
  avoids it.
- **Not tested:** swap, because that host has none.

**macOS and PureDarwin are off.** Both were run by the other SDK owner on those
hosts: macOS 27.2.1 (release kernel) and PureDarwin 25.5.0 (debug kernel).

- On PureDarwin, in three runs, the client closed its handle before Session
  mapped. `MADV_FREE` and then a forced page-out of the last 63 pages left
  those 1,032,192 bytes reading as zero. The first page, left out of the
  page-out, kept its content.
- On macOS the forced page-out was refused. `MADV_FREE` succeeded and cleared
  the dirty state of all 64 pages. The content was still there. That the kernel
  may drop such pages later is what the call means, and is not something the
  runs showed.
- No fatal fault was seen on either.
- In a separate test, the receiver locked its read-only mapping of a named
  entry. On PureDarwin the control lost 63 pages and the locked view kept their
  contents. On macOS the control could not force page-out. Neither test
  qualifies the host. The measured allocation unit on these two builds was 16
  KiB for the whole source. The bound on retained pages and a release sign are
  still open.

Neither host may offer a ring until a mechanism that prevents this is found and
passes `storage-pages-fixed`.

**Open: FreeBSD, OpenBSD, NetBSD and DragonFly.** Whether a client can discard
pages through its handle or its mapping has not been tested on any of them. No
answer may be assumed.

`READER_CANNOT_WRITE` is optional. It was observed on FreeBSD (one probe with a
control, not kept, recorded in
[the side channel investigation](notes/investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md)),
only read on Linux, NetBSD, macOS and PureDarwin, and has no mechanism named
elsewhere. It is qualified nowhere.

**No host has any of the four required guarantees qualified, so no host may
offer a pixel ring under this contract yet.**

OpenBSD's default SysV limit is 33,554,432 bytes per segment and in total,
below any 3840x2160 ring of two slots. A SysV object is named by an integer
that any process of the same user may attach, so it does not isolate one client
from another.

## 4. Grant, allocation and handoff

Session creates the source. The client never supplies backing, a size, an
offset or a stride.

Session creates fresh backing for each grant and configuration, sends one
writable handle bound to the authenticated client, and maps the source
read-only itself. The one exception to fresh backing is an application's own
returned memory, under [Reuse of returned memory](#reuse-of-returned-memory).
Backing is never lent to another client and never reused after revocation.

### Sequence

| Step | Sender | Carrier | Record | Bytes | Meaning |
| ---: | --- | --- | --- | ---: | --- |
| 1 | Both | 9P | Role negotiation and discovery | existing | The capability and source kind of this contract are granted |
| 2 | Client | Image channel | Hello | 40 | Existing record. No handle |
| 3 | Session | 9P | ChannelReady | existing | Existing record |
| 4 | Client | Ring file | RingRequest | 96 | Asks for slots, capacity and format. Carries no storage. May name returned memory |
| 5 | Session | none | **Create** | | Checks limits. Reserves everything the ring needs, [in one step](#reserving-before-creating). Creates the source, allocates its whole extent and fixes its size. Does not map it |
| 6 | Session | Ring events | RingGranted | 120 | Names the ring and its exact geometry. The budget is held |
| 7 | Session | Image channel | RingSource and one handle | 72 | Same identity and geometry. The handle allows writing |
| 8 | Client | Ring file | RingMapped | 56 | The client has made its one writable mapping and closed the handle |
| 9 | Session | none | **Secure** | | Fixes the pages, checks the protection, re-establishes and checks complete backing, and only then maps the source read-only |
| 10 | Session | Ring events | RingReady | 120 | Offers may begin |
| 11 | Client | Offer file | Offer | 152 or 80 | The first frame |

Steps 1 to 3 are the shell's. An application negotiates nothing. It has these
steps instead, through [its settings file](#the-settings-file-of-an-application):

| Step | Sender | Carrier | Record | Bytes | Meaning |
| ---: | --- | --- | --- | ---: | --- |
| 1 | Session | `pixel-channel-v1` | Channel | 160 | The three identity words, the endpoint and the grant's limits |
| 2 | Client | Image channel | Hello | 40 | Existing record, with role 3. No handle |
| 3 | Session | `pixel-channel-v1` | Ready | 160 | RingRequest may follow |

Session must not map or read the source before step 9 has succeeded. This rule
is the same on every host, including one where step 9 only maps.

The client may have removed pages at any time before step 9. Checking the
protection shows only that later removal is refused. It does not bring back a
page that is already gone. Session must therefore re-establish the
complete backing after the protection is in place and before any read, or refuse
the ring. The grant pays for that backing in full: the charge made at step 5
covers the whole extent, whatever the client removed, before the first frame.
It does not cover removed pages that the client keeps alive by other means. See
[What is charged](#what-is-charged).

The client consumes ChannelReady, or an application Ready, before RingRequest,
RingGranted before it uses a received RingSource, and RingReady before its first
Offer. Order on one stream says nothing about delivery on the other, so a
RingSource that arrives first is held until its RingGranted is read. One
[deadline](#deadlines), set when RingRequest is accepted, bounds steps 4 to 10.
No later record or retry extends it.

Immediately before RingReady, Session checks again that the connection, the
image grant, the channel and the window are live and unchanged. If they are
not, it refuses the ring.

A refusal at any step publishes RingRefused with a nonzero reason, drops
Session's view and handle, and settles the charge under the
[accounting rules](#7-limits-and-accounting). A second live request for the
same window answers `EAGAIN`.

### Reserving before creating

1. **The answer first.** Before Session accepts a RingRequest, it reserves the
   place for the record that answers it, RingGranted or RingRefused. If that
   place is not free, the write answers `EAGAIN`. The request number is not
   spent and no deadline starts. Session never promises a record that it has no
   room for.
2. **Everything else in one step.** Before Create, or before Session claims
   returned memory, it reserves all the rest: the source's bytes and its place
   in the counts, both private images, all other records and queue places, and
   the [live resources](#live-resources). Either all of it is reserved or none.
   Nothing is created, and no claim is made, for a part.

A request that does not fit now may wait for memory, until its original
deadline and no longer. While it waits it holds its answer place and nothing
else. It holds no worker, and Session's owner thread does not wait with it. If
it turns out that it can never fit, Session refuses it at once.

**A refusal changes nothing else.** The ready ring, the image on screen,
returned memory and every record that Session owes stay as they were.

### Deadlines

Two deadlines belong to this contract. Both have the length of
`validation_timeout_ms`. An application reads it in
[Channel](#the-settings-file-of-an-application). The shell reads it in its
[ImageLimits](sophia-image-channel.md#image-limits-136-bytes), and its length
is the smaller of that and its `transfer_timeout_ms`, as today.

| Deadline | Starts | Bounds |
| --- | --- | --- |
| Ring | When Session accepts the RingRequest | Everything up to RingReady, a wait for memory included |
| Copy | Shell: when Session admits the Offer, as today. Application: when a worker takes the offer | The copy and its checks, up to acceptance |

- They are two clocks. Neither starts, stops or lengthens the other, and
  nothing starts one again.
- Time is monotonic. A deadline has passed when the time since its start is
  **equal to or more than** its length.
- Session checks the ring deadline once more just before it queues RingReady,
  and the copy deadline just before it accepts the image. A result that comes
  too late is a refusal, even if the work succeeded.

**Open, left to t379:** the number that Session's policy puts there for an
application. The shell's own value is not a decision about it.

### Create and Secure on each kind of host

**The Linux steps here are being replaced under t444.** They describe the memfd
that was tested, which does not hold `PEER_CANNOT_BLOCK`. Nothing is promised
about what replaces them, and Linux stays "not held" until its tests pass.

| | Linux | Mach hosts | Others |
| --- | --- | --- | --- |
| Create | Make a sealable memfd, allocate its whole extent, add the grow and shrink seals. Add neither the future-write seal, which would refuse the client's first writable mapping, nor the seal seal, which would refuse step 9 | Make a named entry of the rounded extent with no parent and no purgeable flag | The adapter's equivalent, as proved |
| Secure | In this order: add the future-write and seal seals; read the seals back with `F_GET_SEALS` and require all four; `fallocate` the whole extent with mode 0 and require success; refuse a block count below the extent, without taking a sufficient count as proof; map read-only; populate the mapping | Map with read-only current and maximum protection and no inheritance. Locking the pages of that mapping, Session's own, is a candidate for fixing them, [under test](#hosts) in t446. It is proved on neither host, so these hosts are off | The adapter's equivalent, as proved |

- On Linux the seals belong to the object, not to a descriptor. Any holder may
  add one, and Session cannot keep that right to itself. A client that adds the
  seal seal first makes Session's add fail.
- On Linux `fallocate` with mode 0 works under all of these seals. If memory is
  not available it returns an error, which is a refusal and not a later fault.
  A page the client had removed comes back as zeros.
- Session must treat a failed add, a missing seal, a failed allocation or a
  failed populate as a refusal of the ring. It must not map, read or retry.
- Populating the source takes time that grows with its size. It must not run on
  the input or lock owner's turn.
- The client's mapping made before step 9 keeps working. On Linux no fresh
  writable mapping can be made from the original handle after step 9. That says
  nothing about [a handle made from it](#proof) earlier. A client that has
  unmapped its last writable mapping has lost the ring and cannot use that
  memory again: it sends RingDiscard and asks for fresh memory.
- Fresh backing is made only for a RingRequest. A Configure that fits the ready
  ring allocates nothing.

### Handle rules

- One handle, sent once, over the image channel already joined to the
  authenticated 9P connection. Session rechecks the peer, the admission and the
  grant immediately before sending.
- The client receives it close-on-exec, or the host's equivalent, and refuses
  any packet with another handle count, extra data or truncated control data.
- The client makes exactly one writable mapping, excludes it from fork where
  the host can, and closes the handle before RingMapped. Session's guarantees
  must hold for a client that does not.
- A handle is never sent to another connection, never sent twice, and never
  named by a number in a record.
- Holding a handle grants no authority. A copy of the handle or mapping in
  another process can read this client's pixels and spoil them, for as long as
  the memory is in use. It reaches no other application's.

**Open, left to t378:** the carrier for the handle on hosts without
`SOCK_SEQPACKET` (macOS, PureDarwin and Redox). It must keep whole records and
attach exactly one handle to RingSource. It is decided before such a host is
admitted, and it does not change any record here.

### Returned and revoked

A ring that was ready ends in one of two ways. Both are final for its identity.
A ring that was granted but never ready is always revoked.

**Only an application can return memory.** The shell has no RingReturn, no
returned memory and no reuse. It closes a ring with
[RingDiscard](#discarding-memory), so a shell ring always ends revoked.

| | Returned | Revoked |
| --- | --- | --- |
| Cause | The client sent RingReturn for a **ready** ring while its connection, image grant and image channel were live | Everything else: the grant, channel or connection ended; the host broke a guarantee; the request was refused after Create; the window closed before the return was complete; the client discarded the memory; or Session closed the ring for its own reason |
| Complete when | Every live offer is settled, no copy job refers to the source, and Session has published RingClosed with reason 1 | At once for new records. Session drops its view and handle after the last running copy |
| Session keeps | Its handle. It drops its view | Only the charge, and what the release proof needs |
| Memory may be used again | Yes, by the same live connection, as below | Never |
| Charge | Stays | Stays, until there is a [release proof](#old-sources) |

- From the moment Session accepts RingReturn, the ring takes no new offer.
- If a revocation arrives before the return is complete, the ring is revoked.
- Session counts the returned sources of the connection when a return completes,
  not when it accepts RingReturn. If [32](#7-limits-and-accounting) are there,
  claimed ones included, the ring is revoked, with RingClosed reason 5.
- Returned memory becomes revoked when its connection, image grant or image
  channel ends.
- Returned memory belongs to the connection. Closing its window later does not
  revoke it. A client that wants to use a window's memory again must complete
  the return **before** it writes Retire. See
  [Closing a window](#closing-a-window).
- Returned memory outlives the application's last window. With no window left
  there is no file to write to, so it stays returned, inside the limit of 32,
  for as long as its connection, image grant and channel live. A later window
  can use or discard it. Their end revokes it. Session does not discard it
  because no window is left, and keeps no file open for the purpose. A client
  that does not want it should discard it before it retires the last window.
- [RingDiscard](#discarding-memory) says that the client will not use the memory
  again.
- Both are statements by the client. Neither is proof that the client, or
  any other process, has dropped its mapping.

### Discarding memory

RingDiscard names a ring by its own identity. What it does depends on what that
identity names:

| The identity names | Effect | Memory | Record |
| --- | --- | --- | --- |
| A ready ring of this window, or a ready shell ring | It takes no new offer. Its live offers settle, and RingClosed follows when no copy job refers to the source | Revoked | RingClosed reason 4 |
| A ring of this window whose RingReturn is still settling | `EAGAIN`. The return goes on, and no deadline is reset | Unchanged | None |
| A ring of this window that was granted and is not ready | The request is cancelled | Revoked, and so is returned memory that the request had claimed | RingRefused reason 5, if it can be delivered |
| Returned memory of this connection, image grant and channel, whichever window it came from | It leaves the returned list | Revoked | None. The reply to the write is the whole answer, and no second RingClosed follows |
| Returned memory that a request has claimed | `EAGAIN` | Unchanged | None |
| Anything else, including a ring that was never granted, one that was revoked, and another window's ring whose return is still settling | `ESTALE` | Unchanged | None |

- **Returned memory can be discarded through the ring file of any live window**
  of the connection, also after its own window has retired. The file itself must
  be live: a stale file answers `ESTALE` whatever the record names.
- **A discard that met a settling return can be sent again.** Once the return is
  complete the memory is returned, and the discard succeeds, with no further
  event. If the ring was revoked instead, the answer is `ESTALE`.
- **There is no ring to name before RingGranted.** Until Session queues that
  record, an identity that a client guesses answers `ESTALE`, even if Session
  has already chosen it. A client cannot cancel a request before then. It waits
  for RingGranted, RingRefused or the deadline. A RingSource that it reads first
  gives it nothing to discard: it reads RingGranted before it uses the identity.
- **A discard that succeeds uses up the identity at once**, for every later
  control record. The same discard sent again answers `ESTALE`, through the same
  open or another. A client treats success and `ESTALE` alike and stops using
  the memory. Session keeps the identity internally to settle what it still
  owes.
- **A discard that fails changes nothing.** It spends no request number, and it
  does not become the last accepted record.
- After a discard Session drops the handle it kept, once the last reader of the
  source is done. It keeps only what a release proof needs. Neither the discard
  nor the dropped handle credits any bytes.

**A discard and a reuse of the same memory** are put in one order, on the owner
thread, and one of them wins:

| First | The other then gets |
| --- | --- |
| The reuse claims the memory | A discard of the old identity: `EAGAIN` while it is claimed, `ESTALE` from RingReady on. If the claim is rolled back to returned, a discard can succeed again. If the memory was revoked, `ESTALE` |
| The discard | A new request that names the memory: `ESTALE` |

The one that fails leaves the winner and its deadline alone.

### Reuse of returned memory

Reuse is for applications only. A live application connection may ask to use its
own returned memory again, for the same window or another of its windows. The
client asks. Session never substitutes
returned memory for a request that did not name it, or fresh memory for one
that did.

**Reuse is by the mapping the client kept, and only that.** No second handle is
sent and no new mapping is made. After Secure a host may refuse one: on Linux
the future-write seal does, for the original handle. A client that has unmapped
must ask for fresh memory.

Reuse never leaves one **disclosure domain**. Whoever still holds the old
mapping or handle can read every pixel drawn later in that memory. In version 1
the domain is one admission: the same live connection, image grant epoch and
channel generation. Session enforces that. It cannot see whom the application
gave a handle to. An application that shared one with a process that must not
see the next window's pixels must not name that memory again.

1. Before RingReturn, the client stops every writer it has to the ring. It
   keeps the mapping.
2. It reads RingClosed with reason 1.
3. It sends RingRequest naming the old ring id and ring generation. Slots
   wanted must equal the old slot count. Capacity wanted must be at most the
   old capacity. The format may differ.
4. In one step on the owner thread, Session finds the returned memory in the
   connection, checks it, and **claims** it for this request. A claim is
   exclusive across all windows of the connection. Session
   [reserves](#reserving-before-creating) the new private images, records and
   live resources before the claim, in the same step. The live resources are
   only those that the returned memory does not already hold: its kept handle
   is charged once. The source is already charged and counted, and adds
   nothing.
5. Session publishes RingGranted with a **fresh ring id and ring generation**,
   the old slot count, the old capacity, and `reused` set to 1. There is no
   RingSource and no RingMapped.
6. Session runs Secure again: it reads the protection back and requires all of
   it, re-establishes and checks complete backing, and maps the source
   read-only. On Linux nothing is added, because the seals are permanent.
7. Session checks again that the connection, grant, channel and window are
   live, then publishes RingReady. Until then the claim keeps the old identity
   known, so that a discard of it is answered as claimed. Only now does the old
   identity stop naming the memory. Offers may begin, under the new identity
   only.

**A claimed source keeps its place among the 32 returned ones** until RingReady.
If the claim is rolled back, there is always room for the memory to return to.

**A request that waits has claimed nothing yet.** The memory it names stays
returned. Another RingRequest that names it answers `EAGAIN`. A discard of it
succeeds, and the waiting request is then refused with reason 5.

**Geometry and charge are those of the memory, not of the request.** Slot
count, capacity, stride and the rounded charge stay exactly as they were, even
when less was asked. The whole old extent and the old capacity are checked
against the limits in force now, and the private images are charged at the old
capacity, because an offer may use all of it.

| Request that names memory | Answer | The memory |
| --- | --- | --- |
| A ring of the connection that was granted or is ready, and was not returned | `EAGAIN` | Unchanged |
| Return not yet complete, or claimed by another request, or named by one that waits | `EAGAIN` | Unchanged |
| Unknown, revoked, already in use again, or another connection's | `ESTALE` | Unchanged |
| Slot count differs, or capacity asked is larger | `EINVAL` | Stays returned |
| Old extent or capacity is above the limits in force | RingRefused reason 2 | Stays returned |
| Images, records or live resources cannot be reserved | It may wait. Then RingRefused reason 1, 2 or 3 | Stays returned |
| Window closes before RingReady, while the connection, grant and channel live and the backing is still good | None can be delivered | Back to returned |
| The deadline passes after the claim, and Secure itself did not fail | RingRefused reason 3 | Back to returned |
| The client discards the **new** ring before RingReady | RingRefused reason 5 | Revoked |
| Secure itself fails, also after the deadline | RingRefused reason 4 | Revoked |
| The grant, channel or connection ends | RingRefused reason 5, if it can be delivered | Revoked |

**Only a failure of Secure costs the client memory that was good.** If the
deadline passes while Secure runs, Session sends the refusal when Secure has
stopped, so that the reason says which of the two it was. Before memory goes
back to returned, Session drops the view that it made for the claim.

**Generations continue across a reuse, for each physical slot.** Session keeps
the last offered generation, and the first offer under the new identity must be
above it. The client must also start above any value it stored itself, including
the odd or even value of a frame it abandoned. This is an aid to honest
clients. It is not a credential, and it does not keep an old writer out:
whoever holds the memory can store any value, including the one that matches a
new offer. Memory whose generations are exhausted is not used again.

What is left over from the old identity:

| Left over | Can | Cannot |
| --- | --- | --- |
| A record whose own identity is the old ring | Nothing. `ESTALE`, once the memory is in use again | Reach the new ring. Ring ids are never reused within a connection |
| Outcome, Released, Presented or RingClosed not yet read | Be read as usual, in its own window's files, while that window lives. It names the old frame or ring | Free a slot of the new ring, or say anything about it |
| A holder of the old mapping or handle: a thread, a child, or another process | Read every pixel drawn in the new ring. Change pixels and generation words in it, unseen by the generation check | Change an accepted image, a size, an identity or a bound, remove a page, delay Session, or reach another application |
| Old pixels in the slots | Appear, if the client offers a slot that it did not redraw | Show another application's pixels. Only this one has ever held the memory |
| A copy for the old ring | Nothing. None was running when the return completed | Read the new ring's frame |

### Records

The framing is that of the shipping ring: a `u32` total length, four ASCII
magic bytes, then little-endian `u64` words. Unknown kinds, inexact lengths,
nonzero reserved words and zero identity words are refused, except where a
table below allows zero. Parsing proves shape only.

**Shape comes before state.** Decoding refuses what no grant could allow. The
largest capacity for the role, 33,177,600 bytes for an application and
4,194,304 for the shell, is checked there for RingRequest, RingGranted and
RingSource. So are a slot count outside 2 to 4, a slot above 3, and an
application's ring id that does not fit 32 bits, a returned one included. For
the shell so are a RingRequest whose returned pair is not zero, a RingGranted
with `reused` set, a RingReturn, and a RingClosed with reason 1.
Everything that depends on the grant, the window, the ring, a sequence or an
earlier generation is checked afterwards.

Magics are `PXC1` for client control, `PXF1` for the handoff packet and `PXE1`
for Session events. They are proposed names; none occurs in the tree. Neither
they nor today's `D4` magics can be read as the `u16` channel version 1 at
bytes 4 and 5.

The five **identity words** are connection epoch, content grant epoch, channel
generation, ring id and ring generation. Session assigns the last two. They are
nonzero and never reused within a connection.

| RingRequest, 96 bytes, `PXC1` | Offset | Rule |
| --- | ---: | --- |
| Kind | 8 | 1 |
| Connection epoch, content grant epoch, channel generation | 16, 24, 32 | Current values |
| Request number | 40 | Nonzero, and above every earlier one in this file. It has no meaning in another window's file |
| Target | 48 | Application: the window, as below. Shell: zero |
| Slots wanted | 56 | 2 to 4. A preference: the grant may hold fewer |
| Capacity wanted | 64 | Bytes per slot, nonzero, a multiple of four, at most the role's largest. A grant may set a lower limit, checked with the state |
| Format | 72 | See [Layout](#5-layout) |
| Returned ring id, returned ring generation | 80, 88 | Both zero for fresh memory. Both nonzero to reuse returned memory. Looked up in the connection, not in the window. Shell: always both zero |

**A window name as a number.** The 16 lowercase hexadecimal digits are read as
one number, first digit most significant. That number is stored as a
little-endian `u64`. The name `00000000000000a1` is 161, stored as the bytes
`a1 00 00 00 00 00 00 00`. RingRequest is the only record that carries it, and
it must name the window whose file it was written to, or the answer is
`EINVAL`.

| RingMapped, RingReturn and RingDiscard, 56 bytes, `PXC1` | Offset | Rule |
| --- | ---: | --- |
| Kind | 8 | 3 RingMapped, 4 RingReturn, for applications only, 5 RingDiscard. Kind 2 is the shell Offer |
| Identity | 16 to 48 | The five identity words. The ring must belong to the window whose file it was written to, or the answer is `ESTALE`. One exception: a RingDiscard may name returned memory of any window, as under [Discarding memory](#discarding-memory) |

| RingSource, 72 bytes, `PXF1`, one handle | Offset | Rule |
| --- | ---: | --- |
| Kind | 8 | 1 |
| Identity | 16 to 48 | As RingGranted |
| Slots, capacity | 56, 64 | As RingGranted |

| Event, 120 bytes, `PXE1` | Offset | RingGranted | RingReady | RingRefused | SlotReleased | RingClosed |
| --- | ---: | --- | --- | --- | --- | --- |
| Kind | 8 | 1 | 2 | 3 | 4 | 5 |
| Identity | 16 to 48 | set | set | ring words zero if none was granted | set | set |
| Sequence | 56 | set | set | set | set | set |
| Word A | 64 | request number | request number | request number | offer id | 0 |
| Word B | 72 | slots | 0 | 0 | slot | 0 |
| Word C | 80 | capacity | 0 | 0 | slot generation | 0 |
| Word D | 88 | format | 0 | 0 | resource id | 0 |
| Word E | 96 | guarantee word | 0 | 0 | resource generation | 0 |
| Reason | 104 | 0 | 0 | nonzero, below | 0 to 65,535, nonzero if `changed_generation` is 1 | nonzero, below |
| Flag | 112 | `reused`, 0 or 1. Shell: 0 | 0 | 0 | `changed_generation`, 0 or 1 | 0 |

For fresh memory the slot count asked is a preference. Session grants the
smaller of that count and the grant's own, and never fewer than two. It grants
exactly the capacity asked and never shrinks it. **A shortage of memory never
lowers either.** Fewer slots come only from the grant's own count, which is
known beforehand, and RingGranted states them. For reused memory the granted
geometry is that of the returned ring. A client must use the granted values,
and must work with two slots.

**A fresh request for more bytes per slot than the live grant allows**, but no
more than the role's largest, answers `EINVAL` at the state check. Nothing is
admitted or charged, no event follows, and the request number is not spent. This
is not a RingRefused: reason 1 is a budget that may clear, and reason 2 is one
that cannot clear before Session ends.

| Value | RingRefused reason | RingClosed reason |
| ---: | --- | --- |
| 1 | A limit is reached now, and some of what fills it can end. A later request may succeed | Returned. The memory may be named again. Applications only |
| 2 | A limit cannot admit this request **before Session ends**: once every charge that can end has ended, those that remain, plus this request alone, still exceed it. Asking again does not help | The image grant or channel ended |
| 3 | The deadline passed, also while the request waited for memory. It does not say that the request can never fit. The client may ask again | The host broke a guarantee |
| 4 | The host could not create, protect or fully back the source | The client discarded the memory |
| 5 | The request was cancelled: by RingDiscard, or because the grant or channel ended | Session closed the ring for another reason |

Every RingClosed reason except 1 means revoked. Version 1 names one use of
RingClosed reason 5: a ring returned [above the limit of
32](#returned-and-revoked). If Session ever closes a ring for another reason of
its own, offers still unread or being copied end as they do for an ended grant.
Accepted images go on as usual, because the grant lives.

A limit in reasons 1 and 2 is any that applies: the bytes and the count of
sources of the launch account and of all applications, the bytes of the image
grant, the private images of the window, and the live resources. A limit of the
grant is judged for as long as that grant lives. Reason 2 counts only charges
that are certain to last, which are the sources already sent on a host without a
[release proof](#old-sources). If a limit is full for any other reason, even in
part, the reason is 1. A window that closes gets neither record, because its
files are stale.

`app-v1` Refused says the same of a window: cause 2 where a limit may clear, and
cause 5 where it cannot before Session ends.

**Order of checks.** Every control record is checked in this order, and the
first failure is the answer. An application's Offer is not a control record. It
has [a table of its own](#the-offer-of-an-application) with the same first
steps.

1. Shape, length, reserved words and target: `EINVAL`.
2. A live file, then the record's own identity: epochs, channel generation and,
   for a record that carries one, its ring and that ring's window: `ESTALE`. A
   RingDiscard may instead name returned memory of the same connection, image
   grant and channel, whichever window it came from. Memory that is claimed
   still counts as returned here, and fails at step 5.
3. Exact repeat: the same bytes as the last record accepted through this same
   open of this file. Success. Nothing is done again, no event is sent again
   and no deadline is renewed.
4. Request number, or the offer number of a shell Offer: `EALREADY`.
5. The returned ring that a RingRequest names as an argument, then state,
   limits and room.

What step 5 answers when a ring is in the wrong state:

| Record that is not an exact repeat | State of the ring | Answer |
| --- | --- | --- |
| RingMapped | Granted, and Session has not sent its RingSource yet | `EAGAIN` |
| RingMapped | Granted or ready, and no longer waiting for one. A reused ring never waits for one | `EALREADY` |
| RingMapped | Its RingReturn is still settling, or its memory sits returned or is claimed | `EALREADY` |
| RingReturn | Granted and not ready | `EAGAIN` |
| RingReturn | An earlier RingReturn is still settling | `EAGAIN` |
| RingReturn | Its memory sits returned, or a request has claimed it and the new ring is not ready yet. Also through a new open of the file | `EALREADY` |
| Either | Ended in any other way, or a ring of another window | `ESTALE`, from step 2 |

For step 2 Session keeps the old identity of returned memory, and the window it
came from, until a new ring in that memory is ready or the memory is revoked.
Only RingDiscard may name it through another window.

So a stale identity is refused before a repeat is recognised, and a repeat is
recognised before the returned ring is looked up. An exact repeat of RingReturn
succeeds while its memory sits returned or is only claimed. It answers `ESTALE`
once a new ring in that memory is ready, or the memory was discarded or
revoked. A repeated RingDiscard
always answers `ESTALE`, because the first one used up the identity. A repeated
RingRequest that named returned memory succeeds although that memory is now in
use, because the request itself is what put it there: a client that lost the
reply must be able to ask again. A file that was closed and opened again
recognises no repeat.

The shell keeps its Offer body, 152 bytes with the fields and offsets
of the shipping record, under the new magic. The application uses its own
80-byte Offer in `frames`.

### Shell files

This belongs to shell revision 14. The rule is the one that revision 10
has today:

- The shell's `pixel-ring-v1` is write only. It takes the control records.
- The shell reads the ring events from its `events` file. They are part of the
  one shell journal and share its sequence, its acknowledgement and its custody.
  A reader looks at their magic before it decodes the ordinary shell header, and
  only on a connection that has the capability.
- The final ResourceStatus of an offer comes before its SlotReleased.
- An acknowledgement only ends Session's duty to keep a record. A slot may be
  used again after its exact SlotReleased, not after an acknowledgement.

An application reads its ring events from its own ring file, below, and the
sequence there belongs to that file.

### Application files

An application's ring records live in one file per window,
`windows/<name>/pixel-ring-v1`, with one open. It takes the control records and
returns every ring event except SlotReleased. RingRequest binds the ring to the
window of the file. Every later record in that file must name a ring of that
window, except a RingDiscard of returned memory.

**The records are not framed like the application's others.** Those start with
the 16-byte `SAW1` header. Records in `pixel-ring-v1` do not: they start with
their total length and a `PXC1` or `PXE1` magic, so that the shell and
applications share one codec. The other rules hold: one whole record a write at
offset zero, one whole record a read or the read waits, and `EINVAL` for a
wrong length, kind or reserved word. The `frames` records keep the `SAW1`
header and their 80 bytes.

**Closing a file loses no record.** `frames` and `pixel-ring-v1` can each be
closed and opened again while the window lives. Records not yet read are still
there, in order. A read that is flushed before its reply was sent has returned
nothing, and its record is still the next one.

The 16-byte source field of `frames` records is `u32` ring id at 0, `u32` slot
at 4 and `u64` slot generation at 8. It names one exact use of a slot, so a late
release cannot free a newer one.

An application's ring ids therefore fit in 32 bits.
Released carries the same 16 bytes and replaces SlotReleased for that role.

An application's image channel is a new role on the existing checked path:
channel role code 3, and a Hello joined to the verified afid connection and the
pinned peer process exactly as for the shell. It has its own image grant and
limits. Possession of a socket or handle inherited at launch is not a
credential. Only the path that serves applications accepts role 3. The readers
of the shell and of the lock go on refusing it.

### The settings file of an application

An application learns what it needs for its image channel from one file in its
root, `pixel-channel-v1`. niltempus chose this on 2026-12-26. The file is read
only and has one open at a time: a second open answers `EBUSY`, and a write or
an open for writing `EACCES`. The application asks for nothing and chooses
nothing in it. A shell or lock connection never has this file, and no server
offers it today.

**The file exists only where the host has a proved pixel path** and the
connection was admitted with an image grant. Otherwise the first lookup of the
name answers `ENOENT`, and the application has no image path. Its Create is then
refused: with cause 4 where the host has no pixel path, and otherwise with
cause 3, not permitted, because the connection has no image grant.

Every record is 160 bytes with the 16-byte `SAW1` header. Flags, unused bytes
and the tail are zero.

| Kind | Name | Field | Offset | Rule |
| ---: | --- | --- | ---: | --- |
| 1 to 3 | All | `u64` serial | 8 | Nonzero |
| 1 | Channel | `u64` connection epoch, content grant epoch, channel generation | 16, 24, 32 | Nonzero. The "current values" of every record that carries them |
| | | `u64` largest bytes per slot | 40 | A multiple of four, 4 to 33,177,600 |
| | | `u64` bytes of the image grant | 48 | Nonzero. Sources and private images together, as [charged](#what-is-charged) |
| | | `u32` largest width, height | 56, 60 | Nonzero, in buffer pixels |
| | | `u32` largest slots | 64 | 2 to 4 |
| | | `u32` `hello_timeout_ms`, `validation_timeout_ms` | 68, 72 | Nonzero |
| | | `u32` length of the endpoint name | 76 | 1 to 64 |
| | | Endpoint name | 80 | 64 bytes. Letters, digits, `_`, `-` and `.`, but not `.` or `..`. Zero after its length |
| 2 | Ready | `u64` channel generation | 16 | Nonzero. Hello was accepted |
| 3 | Closed | `u64` channel generation | 16 | Nonzero. No channel for the rest of this connection |
| | | `u32` reason | 24 | 1 peer disconnected, 2 protocol fault, 3 Hello timeout, 4 image grant ended. The reasons of ChannelClosed |

**The limits are ceilings, fixed for the connection.** They are those of its
image grant and of nothing else. They do not say how much of the grant is free,
and the file tells nothing about a launch account, the total for all
applications or what is left of either. A request inside the ceilings can still
be refused. Session checks each request against its own copy, never against
what the client says it read.

**What a read returns:**

- One whole record, or it waits. A read with room for fewer than 160 bytes
  answers `EINVAL` and uses up nothing.
- The first record of every open is Channel. It is a snapshot that Session can
  make again at any time, the same each time but for its serial.
- After Channel comes the state of the channel **now**. The read waits until
  Hello is accepted or the channel has ended, whichever is first. An image grant
  that ends before Hello gives Closed reason 4. While the channel is open it is
  Ready, once in each open. Once the channel has ended it is Closed, and never Ready, also when
  Ready was not read before.
- After Closed, every further read of that open returns no bytes. A new open
  gives Channel and Closed again.
- Serials increase within the file, across opens, and are never used twice.
  They may skip values.
- A read that is flushed before its reply was sent has returned nothing. The
  next read gives that record again, or the newer state.

**Opening, closing and flushing change nothing else.** They start and extend no
time limit, give no new channel generation and need no second Hello. An
application may close the file after Ready and go on using its rings.

**The file costs no work for each frame.** Nothing in it is read, written or
checked when a frame is drawn, offered, copied or shown.

**Hello and its time limit.** The endpoint is one name, resolved only in the
directory of the 9P socket, as for the shell. Session first checks that whoever
connects there is the process pinned for this 9P connection, and that the
connection and its image grant are live. Anyone else is dropped, and changes
nothing. `hello_timeout_ms` starts when Session has accepted that connection,
and not at any read of the file. Within it a Hello must arrive with role 3 and
the connection epoch and channel generation of Channel. If it does not, the channel
has ended: Closed reason 3, or reason 2 for a wrong Hello. A Hello that comes
later is not read. The generation has one channel, so a second connection is
dropped while the first is live and after it has ended.

A RingRequest before Hello was accepted answers `EAGAIN`. After Closed it
answers `ESTALE`.

**Closed outlives the image grant.** Session reserves two event places for the
file, one for Ready and one for Closed, when it admits the connection. They
belong to the connection and not to the grant. So Closed can be read after the
grant is gone, for as long as the 9P connection lives. If that ends, nothing can
be delivered. Another image grant needs a new connection.

If the host breaks a guarantee, the channel stays as it is, and a RingRequest is
refused as under [Failures](#failures). Connections admitted after that do not
have the file.

### What changes from today

Today the client registers, receives RingAdmitted, creates and seals the
source, sends it to Session, and receives RingReady
(`docs/sophia-owned-ring.md:40-68`). Here Session creates it after RingRequest
and the handle travels the other way. The client answers with RingMapped, and
Session applies the last protection after that. RingAdmitted has no exact
equivalent: RingGranted states that the budget is held **and** that storage was
created.

| Existing record or object | Change |
| --- | --- |
| `Register`, D4C1 kind 1, 72 bytes | Replaced by RingRequest. The client no longer chooses the ring id or generation |
| `Source`, D4F1, 72 bytes | Replaced by RingSource with the same words. The direction reverses |
| `Offer`, D4C1 kind 2, 152 bytes | Fields and offsets kept, new magic. Shell only |
| `Event`, D4E1, 120 bytes | Same size and identity words. RingAdmitted becomes RingGranted with geometry and guarantees. RingRefused and RingReady gain the request number. RingClosed is new. SlotReleased is unchanged. Offset 112 also carries `reused` in RingGranted |
| `owned-ring-v1` file | Kept for shell revision 10. A new shell revision uses `pixel-ring-v1` |
| `image-channel` discovery, version 1 | Field set and order kept. `source_kinds` gains bit 3 (value 8) for this contract, shown only to a connection that negotiated it, because today's decoder refuses an unknown bit |
| ChannelReady granted mask | Gains the same bit. Shell only, like the discovery file above |
| ImageLimits | Layout kept, reserved word stays zero. `max_sealed_backing_bytes` covers source extents and private images for this source kind. Shell only |
| `pixel-channel-v1` | New. An application reads there what the shell reads in the three rows above and in its content limits |
| Channel packet header role | Gains 3, application, in the reader for applications only |
| `frames` Offer and Released | The 16-byte source gets a layout. Outcome gets the results in [section 6](#outcomes-and-release) |
| `app-v1` Refused | Gains cause 4, this host has no pixel path, and cause 5, a limit cannot admit the window before Session ends, with the meaning of RingRefused reason 2. Cause 2 stays for a budget that may clear. The last 20 bytes of its body stay zero, and a reader refuses a record where they are not |
| `app-v1` Retire and Retired, and End on `events` | Unchanged. The window's `frames` and `pixel-ring-v1` are stale at once |

## 5. Layout

The byte layout of the shipping pixel ring is kept without change.

Line numbers are of Sophia `623a0bbb4` and Rust SDK `548651897`.

| Item | Value | Source |
| --- | --- | --- |
| Header bytes per slot | 4096 | `vendor/rust-desktop-sdk/source/crates/sophia-shell-protocol/src/shell_files/owned_ring.rs:27`; SDK `crates/sophia-shared-memory/src/ring.rs:4` |
| Generation | Offset 0 of the slot, 8 bytes, little endian | `protocol/sophia-owned-ring-v1.kdl:21-22`; `crates/sophia-runtime/src/shell_content/owned_ring.rs:248-256` |
| Bytes 8 to 4095 | Reserved. Session never reads them | `docs/sophia-owned-ring.md:43-44` fixes only the generation and pixel offsets |
| Pixels | Offset 4096 of the slot | `shell_content/owned_ring.rs:272`; SDK `ring.rs:145` |
| Slot extent | `4096 + round_up(capacity, 4096)` | `shell_content/owned_ring.rs:40`; SDK `ring.rs:23` |
| Slot `n` | Offset `n * extent`, from 0 | `shell_content/owned_ring.rs:248`; SDK `ring.rs:45` |
| Source length | `slots * extent` | `shell_content/owned_ring.rs:43-45`; SDK `ring.rs:32-34` |
| Capacity | Nonzero, a multiple of four | `shell_content/owned_ring.rs:27-31`; SDK `ring.rs:16` |
| Slots | 1 to 4 today. **2 to 4 here** | `shell_content/owned_ring.rs:12,27`; SDK `lib.rs:24` |
| Largest capacity | 4,194,304 today. **Per grant here, at most 33,177,600** | `shell_files/owned_ring.rs:29`; SDK `lib.rs:23` |

The 4096 is a wire constant, not a page size. A host with larger pages rounds
the whole source up to its own unit when it allocates and maps, charges the
rounded size, and leaves every offset unchanged. All sizes and offsets are
computed with checked 64-bit arithmetic, then checked against the host's
pointer range.

An image is tightly packed: `width * 4` bytes per row, `width * height * 4` in
all, first row first. Capacity beyond the image is never read, copied, charged
as an image or reported.

| Format | Meaning |
| ---: | --- |
| 1 | Premultiplied BGRA, 8 bits each: bytes B, G, R, A. The value the image channel already uses |
| 2 | Opaque BGRX: the fourth byte is ignored and treated as 255 |

The format is chosen in RingRequest, confirmed in RingGranted, fixed for the
life of the ring identity and not repeated in an Offer or in the slot.

For format 2 Session writes 255 into the fourth byte of every pixel of its
private copy. It never trusts or reports the client's fourth byte.

### Generation

- A slot's generation starts at zero, which is never offered.
- An offered generation is nonzero, even, and greater than every generation
  offered before in that slot of that ring.
- An odd value means that the client is writing. Before its first write to a
  slot the client stores the next odd value, ordered before its pixel writes.
  After its last pixel write it stores the even value with release ordering,
  then writes the Offer.
- The word is loaded and stored as one aligned 64-bit access.
- At exhaustion the client discards the ring and asks for fresh memory. It
  never wraps.

Without the odd store, a client that starts to redraw a slot too early passes
both readings until it finishes. The store is a rule for honest clients and not
a security control. Session refuses the frame and keeps the last valid image if
either reading is odd or differs from the offered value.

The odd value is never sent in a record. Records that carry one stay malformed,
as today.

## 6. Publication, acceptance copy and release

### Client

1. Take a slot that has no unreleased offer.
2. Store the odd generation, then write every pixel of the image.
3. Store the even generation with release ordering.
4. Write the Offer. Do not touch the slot again until its exact release.

A client that must abandon a slot writes no Offer. A later use takes a later
generation.

### Session, on the owner thread

Session reads nothing from shared memory here. It does the following. The
shell's Offer is checked in the order of [control records](#records), and an
application's in the order of [its own table](#the-offer-of-an-application).

1. Take the whole record into private memory and check its shape.
2. Match the identity in the record against Session's own state: the ring, and
   for the shell also the epochs, the channel generation and the ring
   generation. The ring must be ready.
3. Check the window or allocation, the output and topology where the role has
   them, and the configuration.
4. Check the slot against the granted count; the offer number against the
   highest one accepted; the generation as even, nonzero and above the slot's
   last; and that Session's own record shows the slot free.
5. Check `width * height * 4` with checked arithmetic against the ring's actual
   capacity, the image's sides against the largest width and height of the
   role's ImageLimits or of Channel, and, for an application, its Configure and
   its [damage](#damage).
6. Shell: reserve the final status, the release, one copy job and one private
   image. If any is unavailable, answer `EAGAIN` and change nothing.
   Application: the ring already holds a queue place and records for every
   slot, so an offer whose slot is free always has room.
7. Record the offer number, slot and generation as spent, and queue the offer.

An application's offer is admitted, and its slot spent, **before** any wait for
a private image. It then waits unread. No worker, thread or lock is held while
it waits.

The size and position of the copy come only from these private values. No
length, offset or format is ever read from the slot.

### The Offer of an application

Every Offer written to `frames` is checked in this order. The first failure is
the answer, and then nothing is admitted, spent or changed.

| | Check | If it fails |
| ---: | --- | --- |
| 1 | Shape: length, kind, reserved bytes, nonzero frame number, serial, width, height and ring id, a slot from 0 to 3, a nonzero even generation | `EINVAL` |
| 2 | The window's file is live, and the ring id names a ring of this window that was granted and has not ended. A ring ends when Session queues its RingClosed or RingRefused | `ESTALE` |
| 3 | Not an exact repeat, that is, the same bytes as the last Offer admitted through this same open of the file | Success. Nothing is done again |
| 4 | The frame number is above every one admitted for this window | `EALREADY` |
| 5 | The ring is ready | `EAGAIN` |
| 6 | The ring still takes offers: it was not returned, discarded or revoked, and no newer ring of the window has become ready, whatever happened to that one later | `ESTALE` |
| 7 | The slot is below the granted count | `EINVAL` |
| 8 | The generation is above the last one offered in the slot | `EALREADY` |
| 9 | The serial is not above the highest one that Session has sent in the window's `events` | `EINVAL` |
| 10 | It is the serial of a [live Configure](#live-configures) | `ESTALE` |
| 11 | The size is [that of the Configure](#size-in-pixels), inside the grant's largest width and height, and `width * height * 4` does not wrap and is inside the ring's capacity | `EINVAL` |
| 12 | The [damage](#damage) lies inside the image, and covers it where that is required | `EINVAL` |
| 13 | The slot is free | `EAGAIN` |

- **For an application this table replaces steps 1 to 5** of the [owner
  thread](#session-on-the-owner-thread). Where the two differ, the table holds.
- **A write that fails spends nothing**: not its frame number, not its
  generation, and its damage is not added.
- A slot that is not free answers by its generation: `EALREADY` from check 8 if
  the generation is not above the last, `EAGAIN` from check 13 if it is.
- **An exact repeat is treated as for a control record.** It succeeds while its
  ring has not ended, also when the ring no longer takes offers. After that it
  answers `ESTALE`. A client that lost a reply can always ask again.
- **Frame numbers belong to the window.** They go on across rings, and across
  closing and opening the file.
- **A slot is free again when a read has returned its Released**, and not when
  Session queues that record. A client that offers without reading gets
  `EAGAIN`, and Session never owes it more records than it has reserved.
- What can pass by itself is checked last, so `EAGAIN` for a slot means that the
  same Offer is otherwise good.

#### Live Configures

A new Offer may answer only a live Configure. A window has at most three:

| Place | Holds | Until |
| --- | --- | --- |
| Last answered | The Configure of the newest accepted frame | A frame that answers a newer Configure is accepted |
| Oldest unanswered | The first one sent after it that is still live | A frame that answers it, or a newer one, is accepted |
| Newest | The last one sent, if that is another one | A newer one is sent, or it moves to one of the places above |

Session keeps the serial and the size of each, and the highest serial that it
has sent in the window's `events`. It keeps no history. Zero, or a serial above
that highest one, answers `EINVAL`. Every other serial that is not live answers
`ESTALE`: a retired one, one that belonged to a Focus or an Input, because every
kind of event shares these serials, and one that Session skipped and never sent.

- **A Configure is sent when Session sends the reply to the read that returns
  it**, and not before. It counts once, also when it is read again before its
  Ack. Until then a newer size replaces the unsent one in place. At most one is
  unsent, it has no serial yet, and it retires nothing.
- **When a Configure is sent and the oldest unanswered place is taken**, it
  takes the newest place. The one that was there is **retired**.
- **When a frame is accepted for a Configure newer than the last answered one**,
  that Configure becomes the last answered, and the older ones retire. **If the
  oldest place is then empty**, the newest, if it is newer still, takes it
  before any other is sent. If it is not empty, nothing moves.
- **A retired Configure does not come back**, except through an offer that was
  admitted before.

**An admitted offer keeps the serial and size that it needs.** Its Configure may
retire while it waits, and that alone does not end it. It loses its Configure in
one case only: a frame that answers a newer one was accepted first. Then it is
refused with cause 4. An example, with A last answered, B oldest and C newest:

1. An offer for C is admitted. D is sent and takes C's place. A new Offer for C
   answers `ESTALE`. An exact repeat of the admitted one succeeds, by check 3.
2. If the offer for C is accepted, C becomes the last answered, B retires, and D
   becomes the oldest unanswered. An offer for B that waits behind it is refused
   with cause 4. New offers for C are good again.
3. If it is refused instead, A, B and D stay where they are, and C is gone.

The [rule for an outdated first answer](#the-first-answer-to-a-configure) uses
the same moment. It looks at the frames accepted, not at the three places.

**What the client can rely on.** The size it last answered stays good, so a
client whose RingRequest was refused can go on drawing at it. If no ring of the
window takes offers any more, it first needs one for that size. The oldest
unanswered one also stays good until it is answered or passed over, however
often the size changes. The newest does not: a client that always draws for the
newest can meet `ESTALE` each time. No record names the oldest. The client finds
it by taking the Configures that it read after the last one accepted, oldest
first, and going on to the next at `ESTALE`. It may also skip to the newest, for
example when a ring for the oldest was refused, and is accepted if no newer one
was sent before its Offer.

**What the client needs to remember.** Two things: the few Configures that it
may still draw for, and the serial and size of each frame in flight, by frame
number. An accepted Outcome names the frame, and so the Configure that was
answered. The client then drops every older one, and it drops one that answered
`ESTALE`. It must not keep a list that grows with every size it reads. If its
short list has lost the oldest, it may meet `ESTALE` until the sizes stop. It
keeps an accepted frame until it reads that frame's Presented. That does not
depend on the slot, which is free earlier, and the Presented can also come after
the ring's RingClosed.

**This promises a serial that stays and not that a client gets on.** If the
oldest needs a ring that the client cannot get, and sizes that it could draw go
on replacing each other, each of its offers can come too late. The size it last
answered still works, and when the changes stop the newest does too.

#### Size in pixels

An Offer gives its size in buffer pixels. Configure gives logical pixels and a
scale in 120ths. For each side, in checked 64-bit integers:

`buffer = max(1, floor((logical * scale + 60) / 120))`

That rounds to the nearest pixel, once for each side, and a half goes up. 1,001
logical pixels at a scale of 150 are 1,251. Session and both SDKs use this rule.
Codex confirmed it on 2026-12-26, in C and in Rust, with 65,792 cases each.

- `logical` and `scale` are 32 bits wide and not zero. Both are widened to 64
  bits **before** they are multiplied. The largest sum,
  18,446,744,065,119,617,085, fits.
- **The result need not fit 32 bits.** The largest is 153,722,867,209,330,142.
  It stays 64 bits wide until it has been checked, and is never cut off.
- Session sends no Configure whose size in buffer pixels does not fit the
  fields of an Offer, or is above the largest width, height or bytes per slot
  of the connection's image grant.
- An Offer with another size, one that is too large, or one whose byte count
  wraps answers `EINVAL`, by check 11.

### Session, on the copy worker

1. Recheck cancellation and the [copy deadline](#deadlines). For an application
   a worker takes the offer, and so starts that deadline, only when a private
   image of the ring is free.
2. Load the generation once, with acquire ordering, into private memory. If it
   differs from the offered value, stop: the generation changed.
3. Copy the image once, from slot offset 4096 into the private image, in
   ascending units of at most 1 MiB. Check cancellation and the deadline
   between units.
4. Order all pixel loads before the next step with an acquire fence.
5. Load the generation a second time. If it differs from the offered value,
   discard the copy: the generation changed.
6. Check the private pixels for the format's rules. Format 1 requires each
   colour component to be at most the alpha.
7. Recheck cancellation and the deadline, then return the image to the owner,
   which rechecks authority before it accepts.

Step 6 may run unit by unit behind the copy, on private bytes only. Its result
counts only after step 5 has passed. A failure is never repaired by copying
again.

The source is memory that another process writes. An implementation must read it
through a routine that is defined for such memory, and must never form a
language-level shared reference or slice over it.

The private image comes from storage reserved before the job is queued. It is
reused, not allocated for each frame. Reused storage belongs to one client, is
wholly overwritten before it can be exposed, and is never reused while a
consumer holds it. After any failure it goes back without becoming an image.

A positioned read, where it is proved, replaces steps 2, 3 and 5 with calls
that return exactly the requested bytes. A short read fails the offer. A call
longer than 1 MiB must be split so that the checks in step 3 still run.

**Order within a window.** Copies of different windows may run in parallel. One
window has at most one copy running, taken in the order of admission. Images
are therefore accepted in that order, handed to Engine in that order, and
reported in that order, without any sorting of late results. One report can come
late: the Presented of a [withdrawn](#the-first-answer-to-a-configure) frame.

There is one copy per frame. Statement 1 is what keeps a client from holding
the worker. A job of one client must also not consume a job or an image
reserved for another.

### Failures

| Event | Shell result | Application Outcome | Slot | Image on screen |
| --- | --- | --- | --- | --- |
| Malformed record, wrong identity, spent number or slot in use | Errno, nothing admitted | Errno, nothing admitted | Unchanged | Kept |
| No room for a record or job, or for an image | `EAGAIN`, nothing admitted | Cannot happen for a record or job. For an image the offer is admitted and waits | Unchanged, or spent | Kept |
| Generation differs at step 2 or 5 | ResourceStatus 3, then SlotReleased with a reason and `changed_generation` 1 | Refused, cause 1 | Released | Kept |
| Pixels break the format's rules | ResourceStatus 3, then SlotReleased | Refused, cause 2 | Released | Kept |
| Deadline passed | ResourceStatus 3, then SlotReleased | Refused, cause 3 | Released after the copy has stopped | Kept |
| Cancelled, or a frame for a newer Configure [was accepted first](#live-configures) | ResourceStatus 4, then SlotReleased | Refused, cause 4 | Released after the copy has stopped | Kept |
| Newer offer replaced it unread | Not used by the shell | Superseded | Released | Kept until the newer image is accepted |
| Host reports an error on a proved read path | ResourceStatus 3, then RingClosed reason 3 | Refused, cause 5, then RingClosed reason 3 | Invalidated for good by RingClosed. No SlotReleased or Released | Kept |
| Image grant or channel ends, connection live | ResourceStatus 4, then RingClosed reason 2 | Refused, cause 4, then RingClosed reason 2 | Invalidated for good by RingClosed. No SlotReleased or Released | Application: kept until its window ends. Shell: by its resource rules, which this contract does not change |
| Window closed, admission revoked, or connection lost | None can be delivered | None can be delivered | Invalidated for good | Removed with the window |

SlotReleased carries the reason of the ResourceStatus before it, and zero after
an acceptance.

**An error on a proved read path is a broken guarantee, and it ends every pixel
ring on that host.** The guarantees are the host's, not one ring's. In one step
Session:

- closes **every** ring under this contract, of every client and role, with
  RingClosed reason 3. That includes rings that are being returned;
- refuses every request in progress with RingRefused reason 4, waiting ones
  included;
- revokes all returned memory;
- stops every running copy at its next check, and starts none.

It offers no ring until it has restarted and its self-check has passed. Until
then a RingRequest in a file that is still open gets RingRefused reason 4. A
Create gets Refused cause 4, as on a host without the guarantees. Accepted
images are private to Session and stay.

### Damage

These rules apply to applications. The client states at least what changed since
the last Offer that it had admitted. It need not know what became of that one.

- The rectangle must lie inside the image, computed without wrapping. An offer
  that breaks this answers `EINVAL`, and nothing is admitted.
- An empty rectangle inside the image means that nothing changed. The offer is
  otherwise like any other: it is admitted, settled and reported.
- **Until a frame that answers a Configure has been accepted, each Offer that
  answers it must cover the whole image.** An empty rectangle does not. This is
  what "first frame after a Configure" means here. An Offer that was only
  written, admitted or refused does not end it.
- Session adds the damage of every offer that was **superseded or refused**
  since the last accepted image. If one of those had another size, the damage
  is the whole image.

**A withdrawn frame forces full damage.** Its changes were accepted, so the
client will not state them again, and they were never shown. **Engine alone
decides this damage**, in its own order. It does not wait for Session to hear of
the withdrawal. Session passes on the damage of each frame relative to the last
accepted one, withdrawn or not.

- **In the step that removes a waiting image, Engine marks the next accepted
  image after it that is left**, also one that already waits. A marked image
  gets full-window damage when it is used, before it is rendered, whatever
  damage it came with.
- If no later image waits, Engine keeps the mark for the next one accepted. If a
  marked image is removed too, its mark passes on in the same way.
- **Every gap has its own mark.** If X and Z are removed from X, Y, Z, then Y is
  full, and so is the next image after Z. A frame that waited before the gap
  does not use up the mark behind it. One mark for each waiting image and one
  for the next accepted are enough.
- The duty ends only when a later frame than the removed one is **shown** with
  full damage. A failed copy, a superseded offer or the report of an older frame
  does not end it.
- If the use came first, nothing was removed. That frame is shown, and the next
  one keeps its own damage. So does every frame with no removed one before it.

The result can be checked with one comparison: an image needs full damage if the
accepted frame that its damage is relative to is not the frame that this Engine
last showed in the window.

Nothing is copied again and no waiting image is written to: an accepted image is
always complete. No record carries any of this, and no message is added for each
frame.

**What Session does with a withdrawal** concerns later copies only. In its
internal report that a frame was shown, Engine also says whether the damage was
full. From a confirmed withdrawal until a later frame than the withdrawn one was
shown full, Session copies whole images. If such a frame was already shown when
the confirmation arrives, nothing begins. A late confirmation never ends what
another withdrawal still needs.

### Supersession

These rules apply to applications. The newest frame wins.

- Only an **unread** offer may be superseded: no worker has started on it.
- The newer offer must be for the same live window, grant, ring, size and
  configuration. An offer for one Configure never supersedes an offer for
  another.
- **The first offer that answers a Configure is never skipped while it is
  unread**, also not by a newer one for the same Configure. "First" means the
  earliest admitted, while no frame for that Configure has been accepted. If it
  is refused, the next one takes its place. Only once it is accepted can it be
  dropped, by [one exception](#the-first-answer-to-a-configure).
- **Supersession takes effect when the newer offer is admitted.** If its write
  is refused with an errno, the older one stands. Once it is admitted, the
  older one is released, and nothing brings it back. If the newer copy then
  fails, the image on screen stays.
- A superseded offer never waits for a private image.
- Damage accumulates over superseded and refused offers from the last accepted
  image. A whole-image copy already contains the pixels, but Engine must still
  be told the whole union. A partial copy must cover the union of every skipped
  change, or Session copies the whole image. A withdrawal has [rules of its
  own](#damage).
- The older offer gets its Outcome, superseded, before its release.
- A slot that a worker has taken is never reclaimed.

A copy of damage alone is an optimisation within this contract. It needs a
private image that already holds the accepted baseline of the same size.

### Outcomes and release

- Each admitted offer gets exactly one final outcome, before its release.
- Each admitted offer is then **settled** in exactly one of two ways: by its
  release, or by [terminal invalidation](#terminal-invalidation).
- A slot is released at acceptance: after the copy, the checks and the
  outcome, and without waiting for the frame to be shown.
- A release names the ring, slot and generation exactly. The client may reuse
  the slot only after that release. A stale, repeated or wrong-window release
  is refused by the client and never issued by Session.
- Session releases a slot when it has stopped reading it, whether or not the
  client offers again. Nothing releases a slot that a worker is still reading.
- Release says nothing about the accepted image. That has its own lifetime and
  its own charge, until its last consumer has finished.

For the shell the outcome is ResourceStatus, 2 accepted, 3 rejected or 4
cancelled, and the rules of `docs/sophia-owned-ring.md:114-129` hold.

For an application the records are in `frames`, in this order:

| Record | Kind | When | Body |
| --- | ---: | --- | --- |
| Outcome | 2 | Once for each admitted offer | As today, with results 2 superseded, 3 refused and 4 accepted. Result 1 is no longer used. Cause is zero except for refused, below. Time and refresh count are zero |
| Released | 3 | After the Outcome, once for each offer settled by release | The 16-byte source |
| Presented | 4 | After the Released, once for each **accepted** offer | `u64` frame number, `u32` result, `u32` cause, `u64` time, `u64` refresh count, as in Outcome. Result 1 shown, cause zero, with its time and refresh count. Result 2 never shown, with a cause, and time and refresh count zero |

Bytes of a body that a kind does not use are zero, and a reader refuses a
record where they are not: the last 16 of an Offer, the last 32 of an Outcome
or a Presented, and the last 48 of a Released. The time and refresh count of a
shown frame may be zero: a reader does not refuse them.

| Cause | Outcome refused | Presented, never shown |
| ---: | --- | --- |
| 1 | The generation changed | Withdrawn, for one of two reasons: a newer offer needed its memory, or a frame for a newer Configure had been accepted. The record does not say which. In the first case that offer may still fail, so this does not say that a newer image was accepted |
| 2 | The pixels break the format's rules | Engine ended while it had the image |
| 3 | The deadline passed | The window may no longer be shown |
| 4 | Cancelled, the grant ended, or a frame for a newer Configure [was accepted first](#live-configures) | Not used |
| 5 | The host broke a guarantee | Not used |

A superseded or refused offer has no Presented. A client that draws once per
refresh waits for Presented, not for Outcome.

**Unread records stay bounded.** With each ring of N slots Session reserves N
queue places, N Outcome, N Released and N + 2 Presented records, and its
RingGranted or RingRefused, RingReady and RingClosed. The place for RingGranted
or RingRefused is reserved before the request is accepted, the others [before
Create or the claim](#reserving-before-creating). A ring that is refused after
its RingGranted sends RingRefused in the place of its RingReady, which then
never comes. The places stay reserved until each record is delivered or can no
longer be, as when the window closes. A window holds reserved or unread records
for at most two rings. A third RingRequest answers `EAGAIN` until the client has
read what the oldest one left. No client can fill more than this, because a slot
is [free again](#the-offer-of-an-application) only when its Released has been
read. This bounds records and nothing else. Private images have [a bound of
their own](#private-images-are-counted-by-themselves).

**A pending presentation is bounded in number, not in time.** Both private
images of a ring can be held: one in use, and one accepted next. While a
window is not being drawn, the second may wait for as long as that lasts. The
client holds up only itself. When a newer offer waits for it, Session asks
Engine to give the second image back, unless that is [the first answer to a
Configure](#the-first-answer-to-a-configure).

**Engine decides once between using an image and giving it back.** What counts
as use is under
[Handing the accepted image to Engine](#handing-the-accepted-image-to-engine).

- Until Engine confirms that the withdrawal came before any use, Session keeps
  the image and its charge.
- If the use came first, the frame goes its normal way, and Session waits for
  its normal release, or for the release of the window's other image, whichever
  comes first.
- A confirmed withdrawal is final. Session reports one Presented, result 2 cause
  1, after that frame's Outcome and Released, if it can still be delivered. If
  it asked because a newer offer needs the storage, only then does it copy that
  offer into it.
- If that copy fails, the withdrawn image does not come back, and the image on
  screen, if there is one, stays. The next frame that is left has
  [full damage](#damage).

**If Engine ends before it answers, that is Engine ending, not a withdrawal.**
Session never assumes that the withdrawal won.

- It keeps the image and its charge until it is proved that the old Engine can
  no longer use the image.
- Then the Engine column of [Cancellation](#cancellation) applies. Exactly one
  image goes to the next Engine, with full-window damage: the newest accepted
  one that has no confirmed withdrawal, shown or not. An unshown image that a
  newer one has displaced is settled once, as Presented result 2 cause 2.
- **A duty of [full damage](#damage) that was open is not lost.** If the image
  handed over is older than a withdrawn one, showing it does not end the duty:
  Session hands the mark over with it, for the next accepted frame.
- A late answer from the old Engine is ignored.
- If the frame was already reported as shown, that report stands.

#### The first answer to a Configure

The first accepted frame that answers a Configure is not withdrawn to make room.
niltempus allowed one exception on 2026-12-26: **once a frame that answers a
strictly newer Configure of the same live window has been accepted, that first
answer is outdated.** Session then asks Engine to give it back, once.

- **Nothing earlier permits it:** not sending a newer Configure, not a new
  RingReady, not the admission of an offer, not a copy that failed, and not
  another frame for the same Configure.
- Engine decides as always. If it has used the outdated image, that image is
  shown in the normal way before the newer one, and Session does not ask again.
- If the withdrawal is confirmed, the frame gets its one Presented, result 2
  cause 1, like any withdrawn frame. Its storage and charge are free, or end if
  its ring has ended.
- Nothing has to be copied for this. The newer image is already accepted, whole,
  in storage of its own.
- **The next frame shown need not be the one that answers the newer Configure.**
  Another frame for the older one may wait between them, with only its own
  damage. Engine marks it for [full damage](#damage) when it removes the
  outdated image, before Session hears of the removal.
- **The confirmation may reach Session after the newer frame was shown.** The
  Presented of the outdated frame then comes after that of the newer one. It
  still gets exactly one, and the picture on screen does not change.

**This does not end a wait inside one ring.** If the newer Configure's offer
waits for a private image in the ring that holds the first answer, that offer
is not accepted, so nothing is outdated. It waits until Engine uses an image,
as long as the window is not drawn. It also holds back every later offer of the
window, in any ring, because copies run [in the order of
admission](#session-on-the-copy-worker). A client that wants to use another ring
instead does so before it writes that offer, if the window's bounds have room.

### Cancellation

| Offer is | Engine ends | Host breaks a guarantee: every ring on it | Image grant or channel ends | Window closed, admission revoked or connection lost |
| --- | --- | --- | --- | --- |
| Waiting unread | Keeps waiting | Refused 5, invalidated | Refused 4, invalidated | Invalidated. Nothing delivered |
| Being copied | The copy finishes. The image is kept for the next Engine | The copy stops. Refused 5, invalidated | The copy stops. Refused 4, invalidated | The copy stops. Invalidated. Nothing delivered |
| Accepted, not shown | The newest is offered to the next Engine with full-window damage, and reported when shown. A withdrawal not yet answered changes nothing here. An older one gets Presented 2, cause 2 | Shown as usual. It is private | Not used: Presented 2, cause 3. Used: as on screen, and reported when shown | Discarded. Nothing delivered |
| On screen | Offered to the next Engine if no newer accepted image is left. A newer one whose withdrawal was confirmed does not count. No second Presented | Stays | Stays until its window ends | Removed at once |

**A ring that is already being discarded keeps its reason.** If the grant ends
or the host breaks a guarantee while its offers settle, its RingClosed still
says reason 4. Offers not yet settled follow the table above, and are
invalidated instead of released. A ring that is being **returned** is different:
it is revoked, and its RingClosed gives the reason of the revocation.

The Engine column follows the rule for
[Engine's references](#handing-the-accepted-image-to-engine), which also says
when an image counts as used.
Session gives back a copy job, an image and a record exactly once in every
cell, whether or not anything can be delivered. A running copy is counted as
stopped only after its last read of the source.

### Terminal invalidation

Released means: Session has finished with this use of the slot, and the client
may draw in it again. Terminal invalidation means: this slot will never be
released, and must never be offered or drawn in again under this identity. The
client learns it from one of these, and from nothing else:

| Sign | Covers |
| --- | --- |
| RingClosed with any reason except 1 | Every unreleased slot of that ring |
| Retired for the window, End on its `events`, or a **read** of one of its files that answers `ESTALE` | Every ring of the window whose return was not complete |
| The end of the connection | Everything on it |

`ESTALE` in answer to a record is not such a sign. It says only that this
record named something stale: an old ring, another window's ring or an old
epoch. The window's other rings may be ready and well.

Invalidation does not end the charge of the source, and does not say that
Session has stopped reading it.

### Order across files

Session decides one order for everything it does. Each file delivers its own
records in that order. **Nothing is promised about the order in which records
of two files arrive.**

- For one offer, Outcome, Released and Presented are in `frames`, and arrive in
  that order.
- Session queues every Released it will send for a ring before it queues that
  ring's RingClosed. They are in different files, so the client may read
  RingClosed first and a Released afterwards.
- The client reads such a late record and ignores it for the closed ring. It
  matches a Released by ring id, slot and generation, and never frees a slot of
  a newer ring with it.
- After RingClosed the window still lives, so Outcomes and Presented already
  queued can still be read from `frames`. After the window's files are stale,
  nothing more can be read.

### Handing the accepted image to Engine

Engine receives a reference to Session's private image, with the image's
identity, damage and release. It never receives the source, and no second copy
of the image is made to hand it over.

**Engine may read an accepted image for as long as it holds a reference to
it.** Session creates one reference when it accepts the image. The reference
names the Engine instance, window, accepted frame, image generation, size,
stride, format, damage and the accepted frame that the damage is relative to.
Engine may copy the reference into its frames. It gives none to anyone else.

An image generation is never used twice, also when the storage is.

Session writes to the storage again, or frees it, only when no reference of
Engine's is left. A page flip, a Presented record, a deadline, a stalled
renderer, a lock or a closed window does not end a reference. Time alone never
frees an image.

**Engine uses an image or gives it back, once.** An accepted image waits until
Engine takes it into a frame. Engine takes it only if the window may be shown
at that moment. That is its use. From then on it cannot be withdrawn, whether
or not that frame is shown. A withdrawal that comes first removes the image
from the waiting ones, and its reference ends with it. Engine makes both
changes in one place and in one order, and answers without waiting for the
renderer or the display. A removal marks the next image for [full
damage](#damage) in the same step.

**A window has at most one image that is used and not yet shown.** Engine does
not use the next one before that. When it uses an image it ends its own
reference to the one before. Frames that contain the older image keep theirs
until they have finished reading.

**A used image may outlive the image grant.** If the image grant or channel
ends after Engine has used an image and before it is shown, the image may still
appear and stay, and is reported when shown. An image still waiting is not used
any more. Closing the window or revoking the application removes a used image
too.

**When Engine ends, its references end only with proof.** Within one process
the proof is that every reference has been dropped. For an Engine in a process
of its own, it is that the process has ended and that nothing else holds its
mapping or handle. Each host states how it proves this. Without proof the
storage is not reused, and stays charged.

**A reference that does not return holds up only its own window.** Its image
stays charged to the launch account, also after the window has closed. It also
counts in the window's
[bound of four](#private-images-are-counted-by-themselves), which covers every
outstanding image and reservation, those of older rings included. A further
replacement that would pass the bound waits, or is refused, until a reader has
finished. Session's owner thread, other windows and the lock do not wait for
it.

**Version 1 keeps Engine and Session in one process.** An Engine in a process
of its own first needs, on each host, a tested proof that an ended Engine can
no longer read. No host has one.

The rule has to meet these eleven constraints. It has been checked against them
on paper only:

1. A reference names one image exactly: window, accepted frame and image
   generation, with its size, format and damage, and the earlier accepted image
   that the damage is relative to.
2. Engine can read the image and cannot write it. Neither can the application.
3. Session does not overwrite, reuse or free the storage while Engine may read
   it. A deadline alone never ends that.
4. Every reference is released exactly once. A late or repeated release cannot
   free a newer image in the same storage.
5. Revoking the application or closing its window stops new use of the image,
   but does not pull the memory from under a read or a submitted frame.
6. If Engine ends or restarts, its references end with it. Session reuses the
   storage only when the old Engine can no longer read it.
7. References per window are bounded by its private images. An Engine that is
   slow to release one cannot block Session's owner thread, another window or
   the lock.
8. The image is charged once, to the launch account, until its last consumer has
   finished.
9. Engine rechecks that the window may be shown at the time it is used. The
   reference is not a permission, least of all while the session is locked.
10. An accepted image that Engine never shows still ends in one Presented with
    result 2, unless terminal invalidation comes first.
11. Session can withdraw a reference that Engine has not begun to use. The
    answer says which of the two happened first, without waiting for the
    display. If Engine ends first, the withdrawal has not won.

## 7. Limits and accounting

| Limit | Version 1 value |
| --- | --- |
| Image | Whole, tightly packed. No bands |
| Capacity per slot | Set per grant. At most 33,177,600 bytes, one 3840x2160 frame |
| Shell capacity | 4,194,304 bytes, unchanged. Nothing here raises it |
| Slots per ring | 2 to 4 on the wire. An application asks for 3 by default. Session grants at most what the grant holds, which may be 2, never fewer because memory is short, and a client must work with 2 |
| Private images | 2 for each ring, each of the ring's capacity: one in use, one accepted next. A window has at most 4 outstanding, [whichever rings](#private-images-are-counted-by-themselves) they came from |
| Live offers per ring | At most the granted slots, and at most 4 |
| Rings per window | One ready, plus one during replacement |
| Returned sources kept for reuse | At most 32 per connection, claimed ones included, a starting value. Counted when a return completes. A ring above that is revoked, with RingClosed reason 5 |
| Charged sources, for one launch account | A limit is required. Its number is policy. See [Counting sources](#counting-sources) |
| Charged sources, for all applications | The same |
| Live resources | A budget is required, from the host's real limits. See [Live resources](#live-resources) |
| Total bytes for one launch account | A limit is required. **Open:** its number. See [What each total admits](#what-each-total-admits) |
| Total bytes for all applications | The same. Apart from the shell's 64 MiB store |
| Copy unit | At most 1 MiB between deadline checks |
| Time from RingRequest to RingReady, and time for one copy | `validation_timeout_ms` of ImageLimits or of Channel. See [Deadlines](#deadlines) |
| Records of `pixel-channel-v1` that are owed | Two places for a connection, Ready and Closed. Channel is made when it is read and needs none |

A larger capacity than 4 MiB exists only where a grant states it. It is an
opt-in by Session's policy for that role, never a default that follows from a
revision, an output size or a client's request.

The limit of 32 bounds one thing: how many returned sources Session keeps ready
for reuse, with their handles. It does not bound bytes, and it does not bound
revoked memory, which is where a ring goes when the 32 are full. Bytes are
bounded by the totals. The number of sources has its own limits, because the
smallest source is 16,384 bytes. At a unit of 4 KiB, 256 MiB would admit 16,384
of them, each with bookkeeping. At 2 MiB it admits 128.

An application cannot show a window larger than its granted capacity, such as
5120x2880, at full size in version 1. There are no bands.

### What is charged

| Charge | Amount | From | Until |
| --- | --- | --- | --- |
| Source | The whole extent, rounded to the host's allocation unit. The host adapter states the unit. On the Linux configuration measured it is 2 MiB, below | Before the source is created | There is a [release proof](#old-sources) for it |
| Private images | Two for each ring, each the ring's capacity rounded to the host's ordinary unit. Spare images count | Before the source is created | For each image alone: its ring takes no more offers, no admitted offer of the ring still needs it, and its last consumer has finished |
| Queue places, records and events | All that the ring can owe, as listed in [section 6](#outcomes-and-release) | The place for RingGranted or RingRefused before the request is accepted. All others before Create or the claim | Each is delivered, or can no longer be. A replaced or closed ring keeps its own until then |
| Live resources | The handles, mappings, proof state and queue places that the ring needs on this host | Before Create or the claim | Each is closed, unmapped or given back |

The charge is made in full before anything is created, with checked sums,
against the image grant, the launch account and the total for all applications.
All of them must have room. If one has not, nothing is created. A request may
[wait](#reserving-before-creating) inside its original deadline. A client can
never make Session borrow from the shell, the lock or another application, and
Session never takes memory from one client to admit another. An accepted image
is charged once when it moves from Session to a consumer.

**Nothing but its own end gives a charge back.** Reading a record, closing a
window, returning a ring, using memory again under a new identity, or the exit
of a program frees neither bytes nor a count.

**The unit for a source belongs to the host. It is not a constant of this
contract.** On the Linux configuration measured, `MADV_COLLAPSE` can grow the
backing of a source to the next 2 MiB boundary, so each source is charged
rounded up to 2 MiB there. **That is an example of one configuration.** Every
adapter, and every new way of making a source, establishes three things again:
its unit, the pages that a pin can keep, and how it learns of release. Private
images are Session's own memory, which no client can grow, and keep the
ordinary unit.

**That charge counts current backing. It is not a bound on all the memory that a
client can hold.** Before the last seal a client can pin pages, for example with
`vmsplice`, `io_uring` or `udmabuf`, and then remove them from the object.
Session refills the object, and the pinned pages stay alive beside the refill.
Observed on Linux 6.18 for one page and one round. Nothing was found that limits
it to one round.

- No Sophia account counts those pages.
- Which memory cgroup pays was only read in the Linux 6.18 source, not tested.
  A page is charged to the group of the process whose call or access brought it
  in, until the page is freed. Pages that Session allocated in Create would then
  stay on Session's group while the client pins them, and so would the refill.
  Pages that the client brought back itself would be on the client's group.
- Whether the pages kept this way have any limit in total is not known.
- While a page is replaced, the old and the new one can exist together. That
  overlap is not counted either.

This is [open](#moved-to-other-tasks). The kept pages must be bounded, charged
or ruled out before any charge here is called a total bound.

### Counting sources

Bytes alone do not bound the number of sources, and each one costs bookkeeping.
Two limits on their number are therefore required: one for each launch account,
and one for all applications together.

- One distinct source counts once, from its reservation before Create until its
  charge ends, by a [release proof](#old-sources) or because its handle was
  never sent. Its state does not matter: a revoked source counts like a ready
  one.
- Reuse counts nothing more. It is the same source.
- The numbers are Session's policy and not part of this contract. Tests may
  start with 256 for one launch account and 1,024 for all. Neither is measured.

### Live resources

Some costs end with use and not with a release proof: descriptors or Mach
rights, mappings, what the adapter keeps for a proof, and queue places. They
have a budget of their own, apart from the counts above. The host adapter reads
the real limits of the host and of its process, and leaves room for everything
else that Session does. A full budget is a limit like any other: it refuses the
request before anything is created, and never shows itself as a failed call
halfway.

An adapter that locks pages also reserves a budget of locked bytes, before
Create or the claim. The host may still refuse the lock. That is a refusal of
Secure.

### The smallest usable window

Session offers an application a window size only if the smallest usable window
of that size fits an image grant with nothing else in it, and the limits that
apply. That is one ring of two slots, its two private images, and their live
resources. A size above that is never put in a Configure. This does not promise
that a resize or a second window will fit later.

### Launch accounts

- Every charge goes to one launch account and to the total for all applications,
  from its reservation on. Closing, revocation and exit move nothing.
- The account belongs to the launch entry in Session's policy. It is never named
  by a process number, a path or a window name.
- Instances and restarts of one entry, within one Session, share its account.
  They never share memory, rights or replies. The account says who pays, and
  gives access to nothing.
- A program started from a terminal, or by another program, counts against the
  account of its launcher.
- A program with no established launcher uses one small account that all such
  programs of the same user share.
- A restart, a new name, a new connection or a new image grant gives no fresh
  allowance.
- A Session that restarts begins with empty accounts. That [proves
  nothing](#old-sources) about the memory of the one before.

### Private images are counted by themselves

Session counts every private image of a window that is reserved, held or still
being read, whichever ring it was made for. It does not derive the number from
rings, records or sources. A window has at most four, and each stays charged
until its own last reader has finished.

An example, for a window that grows twice:

| Step | Outstanding images |
| --- | ---: |
| A is on screen. Its ring was replaced and closed, and every record about it was read | 1 |
| B's ring is ready, and nothing was accepted from it yet | 1 + 2 = 3 |
| The size changes again. C's ring would need two more | 3 + 2 = 5, so it does not fit |

Counting rings would admit C: only B's is left. C waits inside its deadline, or
is refused with reason 1. A is not taken from Engine, however long it has been
there.

**The client makes room by ending B's ring**, which no longer fits the window
anyway. B's unused images end with it, if no offer of B is waiting:
1 + 2 = 3, and C fits. If one image of B was already accepted, it is
1 + 1 + 2 = 4, and C fits as well. An offer of B that is admitted and still
waits keeps the image that it needs until it has settled. Waiting alone need not
help, because A stays until a newer image is used.

**A hidden window can go on in this way through any number of sizes.** Engine
uses none of its waiting images. A is on screen or was last there:

| Step | Outstanding images |
| --- | ---: |
| B's first frame is accepted, and B's ring is ended | 1 + 1 = 2 |
| C's ring is granted | 2 + 2 = 4 |
| C's first frame is accepted. B's image is now [outdated](#the-first-answer-to-a-configure), and Engine gives it back | 4 - 1 = 3 |
| C's ring is ended, and with it C's unused image | 3 - 1 = 2 |
| D's ring is granted | 2 + 2 = 4 |

If B's first answer had to stay, D's step would need five. **This shows progress
for the bound of four images and for nothing else.** It assumes one accepted
frame at each size, the first answer, and no earlier offer that still waits for
an image. It also assumes that the bytes
and counts of sources, the grant's bytes, the records and the live resources
have room each time, that the client reads its records, that its frames are
accepted, and that Engine answers. Each ended ring stays charged as an [old
source](#old-sources), so on a host without a release proof the source budget
ends this after some number of sizes.

#### The limit for a hidden window

While a window is hidden, even a client that reads every record it can read may
run out of room for its next ring. Version 1 has this limit on purpose, and
niltempus agreed to it on 2026-12-26. Two bounds cause it, each by itself:

- **Places for records.** A Presented that cannot be read yet still holds its
  place. If two rings have records [reserved or
  unread](#outcomes-and-release), a third RingRequest answers `EAGAIN`. That
  spends no number, starts no deadline, withdraws nothing and changes nothing.
  Closing the rings does not help.
- **The bound of four.** If the request is accepted, its two private images may
  take the window above four. It then waits or is refused with reason 1, and
  with reason 3 at its deadline. Engine is not asked for an image because a
  RingRequest waits.

What a client can do:

- Read `frames` and `pixel-ring-v1` as records arrive, and return or discard a
  ring that no longer fits.
- After an accepted frame, wait for its Presented before it draws again **for
  the same Configure**. Go on reading events, and answer a newer Configure when
  there is room.
- Expect no later offer, in any ring, to pass one that already waits for an
  image. Returning or discarding the ring does not remove that offer.

This lowers the risk and does not remove it. The client may have to wait until
the window is drawn and it has read the records that follow.

When a window closes, its images stay charged to the launch account and to the
total for all until their last reader has finished.

### Old sources

A client keeps its mapping after Session has dropped its own, and a handle can
be passed on. So neither a RingReturn, nor the end of the connection, nor the
exit of the client's process shows that the memory is free.

**The charge of a source ends only on a release proof**: a tested sign from the
host that the memory is back with it. That needs three things: no handle to
that one object is left in any process or in transit, no mapping of it is left,
and **no kernel use of any of its pages is left**. The end of the object is not
enough, because the kernel can keep its pages after the object is gone. Until
then the whole charge stays, across return, revocation, window close, exit and
reconnection.

One case needs no proof: a source whose handle was **never sent**. Its charge
ends when Session has dropped every handle and view of its own, and nothing
that the adapter or the kernel holds for Session is left either. If a send is
queued, or was started and its result is not certain, the handle counts as
sent. Every source that was sent needs the proof.

An adapter may close its own handle early to save live resources. It then loses
every proof that needs that handle.

A host adapter may claim a release proof only after `storage-release` has
passed on that host:

| `storage-release` must show | |
| --- | --- |
| No credit while any one of these is the last holder | Session's handle or view; the client's handle; the client's mapping with its handle closed; a child after the client has exited; an unrelated process that was sent the handle; a handle still in a socket queue, unread; each kind of kernel use that can outlive the handles and mappings, taken before Session's last protection step, held across it, and taken after it where the host allows that. On Linux these include a pipe filled by `vmsplice`, a buffer registered with `io_uring` and a DMA-BUF made by `udmabuf` |
| Credit once, when the last of them is gone | And the memory is back with the host, not only the object |
| Each sign belongs to one source | Two sources released in either order, and a source created after another was freed, are never confused |
| A lost or uncertain sign never credits | A notice that was dropped, could not be asked for, was asked for only after the handle was sent, or whose receiver restarted |
| Control that must fail | A build that credits on client exit, one that credits on any event without checking whose it is, and one that credits when the object is gone while the kernel still holds a page of it |

| Host | Release proof |
| --- | --- |
| Linux | None. A watch for the deletion of the object (`IN_DELETE_SELF`) was tried on Linux 6.18 and **failed**. A page pinned by a `vmsplice` pipe or a registered `io_uring` buffer outlived the end of the object, whether the pin was taken before Session's last seal, held across it or taken after it. A page held by a `udmabuf` DMA-BUF did so when the DMA-BUF was made before the last seal. After that seal the kernel refuses to make one, with `EINVAL`. The watch shows that the object is gone, not that the memory is back, and must never be credited |
| macOS, PureDarwin | None. The kernel refuses a no-senders notice for a named entry, and even that would say nothing about a mapping. The page reference count is approximate by the kernel's own source, and must never be credited |
| Others | None named |

**No host has a release proof today.** On a host without one, a source stays
charged until Session ends, and the totals and counts are the stated limit. When
one is reached, the application is told so. Where nothing can clear before
Session ends, that is RingRefused reason 2 for a ring and `app-v1` Refused
cause 5 for a window. Nothing else fails, and what is on screen stays.

- The charge that an ended application leaves behind stays on its
  [launch account](#launch-accounts) and in the total for all applications.
- **A restart of Session proves nothing.** The new Session starts its own
  accounts at zero, but a process that outlived the old one may still hold its
  memory. The totals count the current backing that one Session has handed
  out, not what the machine still holds from an earlier one.
- **Returned memory cannot be credited**, on any host, even if the client has
  unmapped it. Session still has a handle to it, so a release proof cannot come.
  When its connection, grant or channel ends, or when the client sends
  RingDiscard, Session drops that handle. **That ends the handle, not the
  charge.** It only makes a release proof possible.
- RingDiscard credits nothing by itself. The charge still waits for the release
  proof, and so for the client to unmap and for every kernel use to end.
- On reuse the charge moves to the new ring identity. It is never dropped and
  taken again, and never counted twice.
- Taking memory off the returned list, for whatever reason, never credits it.

Reuse helps only when the new image fits. Returned memory that is too small for
any window of the application stays charged and idle. A client should therefore
ask for the largest capacity its window is likely to reach, and discard memory
that it will not use again.

### Worked sizes

| | 1920x1080 | 3840x2160 |
| --- | ---: | ---: |
| Image | 8,294,400 | 33,177,600 |
| Slot | 8,298,496 | 33,181,696 |
| Source, 2 slots | 16,596,992 | 66,363,392 |
| Source, 2 slots, charged at 2 MiB | 16,777,216 | 67,108,864 |
| Source, 3 slots | 24,895,488 | 99,545,088 |
| Source, 3 slots, charged at 2 MiB | 25,165,824 | 100,663,296 |
| Two private images | 16,588,800 | 66,355,200 |
| **Window, 2 slots** | **33,366,016 (33.4 MB)** | **133,464,064 (133.5 MB)** |
| **Window, 3 slots** | **41,754,624 (41.8 MB)** | **167,018,496 (167.0 MB)** |
| Window, 3 slots, on a host that rounds all to 16 KiB | 41,517,056 | 165,904,384 |

The windows use the 2 MiB charge of the Linux configuration measured. They count
current backing only. Bookkeeping is not included.

**Replacing a ring that is too small holds two sources and four images.** The
new images are larger, so the old pair can never serve the new ring. The old
pair is still in use, or may be, until its last consumer has finished. With
three slots, and sources charged at 2 MiB:

| | 1920x1079 to 1920x1080 | 3840x2159 to 3840x2160 |
| --- | ---: | ---: |
| Old source | 25,165,824 | 100,663,296 |
| New source | 25,165,824 | 100,663,296 |
| Old pair of images | 16,573,440 | 66,324,480 |
| New pair of images | 16,588,800 | 66,355,200 |
| **Peak** | **83,493,888** | **334,006,272** |
| Peak, images rounded to 4 KiB | 83,501,056 | 334,012,416 |
| Peak, on a host that rounds all to 16 KiB | 82,984,960 | 331,776,000 |

After the change the old images are credited, and the old source only if it is
discarded and there is a release proof. Without one, the window stays at
267,681,792 bytes at 3840x2160.

### What each total admits

Three slots, sources charged at 2 MiB as on the Linux configuration measured.
This is arithmetic on current backing, not measurement, and no total here
bounds the pages that a [pin keeps alive](#what-is-charged). **No total is
approved.** 512 MiB for one launch account and 1 GiB for all are suggestions
that [wait](#moved-to-other-tasks) for the Linux release tests.

| Total | Steady 3840x2160 windows | Steady 1920x1080 windows | The 3840x2160 replacement above | The same, with one more old 3840x2160 source charged | Runs of one 3840x2160 program without a release proof |
| ---: | ---: | ---: | --- | --- | ---: |
| 256 MiB | 1 | 6 | **Refused** | Refused | 2 |
| 384 MiB | 2 | 9 | Fits, and one 1920x1080 window beside it | Refused | 3 |
| 512 MiB | 3 | 12 | Fits, and four beside it | Fits | 4 |
| 1 GiB | 6 | 25 | Fits | Fits | 10 |
| 2 GiB | 12 | 51 | Fits | Fits | 20 |

The last column is how many times a program that opens one such window and
exits can run in one Session before it is refused. For 1920x1080 it is 10, 15,
20, 42 and 84. With two slots, 512 MiB and 1 GiB allow 7 and 15 runs at
3840x2160, and 31 and 63 at 1920x1080. These numbers assume one window, nothing
else charged, and every earlier private image finished.

If a total cannot hold the peak, the request is refused, or waits inside its
deadline for the old images to be credited. Whether 256 MiB, which is
268,435,456 bytes, holds the 3840x2160 replacement depends on the slots of
**both** rings. With images rounded to 4 KiB:

| Old ring | New ring | Peak | Fits 256 MiB |
| --- | --- | ---: | --- |
| 3 slots | 3 slots | 334,012,416 | No |
| 3 slots | 2 slots | 300,457,984 | No |
| 2 slots | 2 slots | 266,903,552 | Yes, with nothing else charged |

The third slot lets one image be read, one wait and one be drawn. With two, a
client that draws faster than Session reads has to wait.

### Cost per frame

Mean receiver CPU for one copy, in microseconds, as stage observations from one
process pair. They are not limits.

| | 1080p burst | 1080p at 60 Hz | 4K burst | 4K at 60 Hz |
| --- | ---: | ---: | ---: | ---: |
| Linux, mapped | 139 | 298 to 364 | 1,567 to 1,577 | 1,495 to 1,748 |
| Linux, positioned read | 414 to 415 | 766 to 770 | 3,162 to 4,051 | 4,066 to 4,811 |
| macOS, mapped | 112 | 768 | 472 | 3,486 |
| macOS, kernel copy | 615 | 7,245 | 3,017 | 7,045 |

Allocating a new private image for each frame was seen to add 4.7 to 5.0
milliseconds at 4K, which is why the image comes from reserved storage.

## 8. Lifecycle

### Resize

1. Configure states the new size. If the image fits the ready ring's capacity,
   the ring stays and the next offer uses the new size.
2. Otherwise the client sends RingRequest. The ready ring stays usable and its
   offers finish normally.
3. When the new ring is ready, the old ring takes no new offers. Its live
   offers settle. An application then sends RingReturn, or RingDiscard if it
   will not use that memory again. The shell sends RingDiscard.
4. The old ring's memory stays charged after either. Returning it first
   makes no room by its source, only by its private images once they are
   unused. If the budget cannot hold both, the
   request is refused, the old ring stays usable for images that fit it, and
   the last accepted image stays on screen. The window has then not answered
   its Configure, and may ask again when memory is free.
5. A window that changes size again before it has drawn at the last one may meet
   its [bound on private images](#private-images-are-counted-by-themselves). The
   client then ends the ring that no longer fits before it asks for the next.
   From then on no ring of the window takes offers, because the older one
   stopped when that ring became ready. If the request is refused, the client
   first needs a ring for the size it last answered, to go on drawing at it.
   If it did draw at the last size and the window is hidden, that picture makes
   room once a [newer one is accepted](#the-first-answer-to-a-configure). A
   client that drew more than once at a size may have to wait until the window
   is drawn: see [the limit for a hidden
   window](#the-limit-for-a-hidden-window).

A ring is never resized. A smaller window does not shrink its ring.

Each window has its own ring. A second ring exists beside it only while one that
is too small is being replaced. A client may need a new ring for another reason:
it has unmapped the old one, the generations have run out, or it wants another
format. It then ends the old ring first. This is a rule for the client, and
Session's bounds hold without it. One stalled window never holds another's
slots. The replacement may be fresh memory, or returned memory that is large
enough.

### Closing a window

Closing a window is one step in Session's order, whether the application wrote
Retire or Session closed the window itself, and whatever the Retired cause. It
waits for nobody. In that step:

- The window leaves the screen, and its files are stale. Later operations
  answer `ESTALE`, as the [application draft](native-application-files.md) says.
- Every ring of the window whose return is not complete is revoked. A request
  that is not ready is cancelled.
- Records not yet read in `frames` and `pixel-ring-v1` are discarded, and
  nothing more is sent for the window except End on its `events`, as the
  application draft says, and Retired on `app-v1`, each if it can be delivered.
  The close wins over every pixel record already queued.
- A running copy stops at its next check. It keeps the source mapped until its
  last read, and is cleaned up afterwards. Neither it nor any other reader of
  the window's storage holds up the close.
- Nothing is credited by the close. Sources and private images stay on the
  launch account until each one's own end.

**A client that wants its memory back returns the ring before it writes
Retire:**

1. It stops drawing and offering, and sends RingReturn.
2. It reads until RingClosed with reason 1. It need not wait for any Presented.
   The image on screen is private to Session and stays meanwhile.
3. It writes Retire.

It may give up at any point and write Retire at once, for example when a slow
Engine holds the images that a waiting offer needs. It then loses that memory
and nothing else.

**Which came first is decided by Session's order.** A return is complete when
Session queues RingClosed with reason 1. If the window closes later, the memory
stays returned, under the same live connection and grant, even if the client
never read that record. If the window closes first, the ring is revoked. A
client that cannot tell may name the memory in a RingRequest for another
window: `ESTALE` means that it is gone.

When Session closes a window by policy or for budget, the client usually has no
chance to return the ring. That memory cannot be used again, and stays charged
like any other [old source](#old-sources). This cost was accepted on 2026-12-26.

### Revocation, disconnection and exit

| Event | Session must | The client may rely on |
| --- | --- | --- |
| Window closed | As under [Closing a window](#closing-a-window) | Retired. Every ring not completely returned is invalidated |
| Image grant revoked, connection live | Revoke its rings and its returned memory. Refuse every record naming the grant with `ESTALE`. Cancel queued offers. Drop its handles and views after the last running copy. An image that Engine has used [stays](#handing-the-accepted-image-to-engine) | Outcomes already owed, then RingClosed. No release follows. In its settings file an application reads Closed reason 4 |
| Admission revoked | The same, and end every window and the connection's rights at once | Nothing. Every slot is invalidated |
| Image channel lost | Disable image admission for that connection epoch, as today. Then as for a revoked image grant | ChannelClosed, or Closed for an application, and what is owed as above |
| 9P connection lost | As for a revoked admission. Discard records that cannot be delivered | Nothing. Every slot is invalidated |
| Client exits | As connection loss. Running copies finish on their own. The charge stays | Nothing |
| Client stops but lives | Nothing special. Its records and slots wait, within their bounds | As before, once it runs |
| Session exits | Nothing | Nothing. The client discards the ring. What it still holds stays held |

- An accepted image outlives its ring, grant, connection and client for as long
  as a consumer holds it, and stays charged until then.
- A running copy keeps the source mapped and charged until it stops. A stopped
  client cannot delay it.
- A reconnection is a new admission. No ring, slot, generation, offer or
  outcome crosses to it, and a late completion for the old grant cannot act on
  the new one.
- **Storage that a client could write is never lent again to another client,
  connection or principal.** A new grant gets fresh, zeroed backing. Only
  [returned memory](#reuse-of-returned-memory) is used again, and only by the
  live connection that returned it.

### Stale and replayed records

| Record | Answer |
| --- | --- |
| Any Offer of an application | As in [its table](#the-offer-of-an-application). The next four rows agree with it |
| Offer for another epoch, grant, channel, ring or ring generation | `ESTALE`. Nothing changes |
| Exact repeat of the last record accepted through the same open, its own identity still current | Success. Nothing is done again and no deadline is renewed |
| Offer number or slot generation not above the last, and not an exact repeat | `EALREADY` |
| Offer for a slot not yet released | `EAGAIN`, nothing changes |
| RingMapped or RingReturn, not an exact repeat, for a ring in the wrong state | As under [Records](#records). Secure never runs twice for one ring identity |
| Record whose own ring was returned and whose memory is in use again or was discarded, a repeat included | `ESTALE`. The new ring is unaffected |
| RingRequest that names memory now in use, and is not an exact repeat | `ESTALE`. The new ring is unaffected |
| Exact repeat of the RingRequest that put that memory in use | Success, as for any repeat |
| RingMapped or RingReturn naming a ring of another window | `ESTALE`. Neither ring changes |
| RingDiscard of returned memory, through any live window's ring file | As under [Discarding memory](#discarding-memory) |
| RingDiscard of a ring whose RingReturn is still settling | `EAGAIN` through its own window, `ESTALE` through another. The return goes on |
| RingReturn from the shell, or a shell RingRequest that names returned memory | `EINVAL`. Nothing changes |
| Exact repeat of a RingDiscard that succeeded | `ESTALE`. Nothing more happens |
| RingDiscard naming a ring before its RingGranted | `ESTALE`. The request goes on |
| RingSource after the client gave up on the request | The client closes the handle. Once it has read RingGranted, it sends RingDiscard, unless it has read RingRefused. The ring was never ready, so it is revoked |

## 9. Versioning and negotiation

- The version is in the file name, `pixel-ring-v1`, and in the magics. A change
  to a record, the slot layout, the generation rules or the meaning of a
  required guarantee needs a new version. A build or package version is never
  compared.
- A shell client must request the revision and the capability bit of this
  contract. Neither implies the other. They are shell revision 14 and shell
  capability bit 23, reserved on 2026-12-26 in the
  [allocation ledger](../protocol/sophia-shell-allocations.md). Nothing offers
  them yet.
- Revision 14 may also carry capability bits 21 (workspace wheel) and 22
  (focused label), with their meaning, records and conditions unchanged. Bits
  18 to 20 stay limited to revision 13, so a revision 14 connection has no
  frame transactions.
- An application opens the version it speaks. A version that Session does not
  serve is a file that does not exist, and answers `ENOENT`. `pixel-channel-v1`
  and `pixel-ring-v1` are one version and appear together. Reading a limit in
  the first is not negotiation.
- One connection uses one ring contract. A connection granted source kind 8 is
  not granted kind 4, and the reverse.

| Client | Session | Result |
| --- | --- | --- |
| Speaks only the shipping ring | Serves both | Shell revision 10 as today |
| Speaks only the shipping ring | Serves only this contract | Image capability refused. No image role |
| Speaks only this contract | Serves only the shipping ring | Capability or file absent. Image setup fails |
| Speaks both | Serves both | The client asks for this contract. If refused, it must make a new connection to ask for the other |
| Any | Host without the required guarantees | See below |

There is no transparent fallback between versions, read paths or source kinds,
and none to bytes in 9P or to sealed buffers.

On a host without the four required guarantees:

- The capability is denied, source kind 8 is absent, and `pixel-channel-v1` and
  `pixel-ring-v1` do not exist. No ring record is accepted.
- Shell roles that carry only metadata negotiate and work as contracted.
- An application's Create is refused with a cause that says there is no pixel
  path, because a window is never shown without an accepted frame.
- The lock's cover, unlock and sealed source are unaffected.
- A headless diagnostic and a private test producer may exist. They have no
  release entry in Session and advertise nothing.

## 10. Conformance

### Host

The five storage tests of [section 3](#proof) with their controls, on the real
host, for each read path in use. `storage-release` runs as well before any
charge may end on that host. `storage-reader-cannot-write` is needed only where
bit 4 is claimed. A guest proves function, not speed. The result records the
host release, the adapter's commit, the commands and the outcome of each
control.

On a host whose Create or Secure step applies protection, these also run:

| Case | Required result |
| --- | --- |
| Client removes every page between Create and Secure, then sends RingMapped | Backing is complete again before RingReady, or the ring is refused. The control is the same case with the protection checked and the backing not restored: it must show missing pages |
| Memory is not available when Session restores the backing | RingRefused. Session takes no fault |
| Client applies a protection first that blocks Session's (on Linux, the seal seal) | RingRefused. Session never maps the source |
| Session's read-back shows a protection missing | RingRefused. Session never maps the source |
| Client never sends RingMapped, or sends it without mapping | The deadline refuses the ring in the first case. In the second the ring is ready and useless to the client, and Session is unharmed |
| Client's mapping made before Secure | Still writes afterwards |
| Client makes a fresh writable mapping from the original handle after RingReady | Refused, where the host claims it. The claim covers that handle only |
| Client makes another handle to the memory before Secure (on Linux, a DMA-BUF), and maps that writable after RingReady | It may succeed. Every guarantee holds against that mapping too |
| Client tries to make such a handle after Secure | Refused, where the host claims it |
| Client has the kernel replace pages again and again while it writes and Session copies, where the kernel can | The four [conditions](#when-the-kernel-can-replace-pages) hold |
| Client duplicates the writable mapping it had before Secure | Allowed. Every guarantee still holds against both mappings |
| Client reuses returned memory through the mapping it kept | The protection is read back, the backing is complete, and new frames arrive exactly |

### Records and state

One corpus of vectors, with byte strings and expected refusals, is shared by
Sophia, the Rust SDK and the C SDK. It covers every record at its limits; both
worked sizes; capacity 33,177,604; zero, odd and wrapped generations; one, two,
four and five slots; a window name whose bytes differ in either order; every
reserved word and every unused body byte; overflow in width, height and extent;
and, for an application, the guarantee words 0 to 31, each unknown bit alone
added to the required four, and all bits set. A second table lists slots,
capacity and extent. A third lists the admission checks of an application's
offer: capacity, size, damage, first frame after a Configure, and generations.
For the shell the vectors also hold a RingRequest with either returned word
set, a RingGranted with `reused` set, a RingReturn and a RingClosed with reason
1. Each is refused.

The draft of this corpus is `protocol/golden/sophia-shared-pixel-memory-v1.tsv`
with the tables beside it, for [the byte
contract](../protocol/sophia-shared-pixel-memory-v1.kdl). The C and Rust codecs
match every row, on Linux, macOS and PureDarwin. Both are drafts as well.
Different authors wrote the two codecs independently. One author later added
`pixel-channel-v1` to both. The claim is limited to the 275 single faults
listed there, and none of them is in the records of `pixel-channel-v1`.

There is one Rust implementation of layout, records and copy, used by Sophia
and the Rust SDK. The C implementation is separate code and shares only
the vectors.

### Cross-language matrix

Every cell uses two processes started by exec, a real handle over the host's
production carrier, both worked sizes, and at least two generations of every
slot.

| Session side | Client side | Required |
| --- | --- | --- |
| Rust | Rust | Yes |
| Rust | C | Yes |
| C | Rust | Yes, as a fixture |
| C | C | Yes, as a fixture |

### Negative controls

Each is paired with the same case done correctly, which must pass.

| Case | Required result |
| --- | --- |
| Client changes pixels after acceptance | Accepted image unchanged |
| Client changes the generation during the copy | Refused as changed. The last image stays |
| Client changes pixels but not the generation during the copy | May be accepted. Only that client's image differs, and no size, identity or bound changes |
| Client resizes, removes pages, protects, unmaps, closes, stops or exits during a copy | The copy finishes inside the host's recorded limit |
| Second process of the same user without the handle | Cannot reach the source |
| Handle sent on another connection, twice, or with an extra handle | Refused. Every handle closed |
| Offer from an old epoch, grant or ring | `ESTALE`. A new ring is unaffected |
| Late or repeated release | The client refuses it. No slot is freed twice |
| Private image reused after a failed copy, or for a smaller image | No byte of the older frame is ever exposed |
| One client stalls, floods or fills its budget beside a panel, another window and the lock | Their frames, outcomes and unlock proceed |
| Client keeps a mapping after RingReturn | Its charge stays |
| Client returns a ring, reads RingClosed reason 1, retires, then asks for the memory in another window | It gets it, while its connection and grant live |
| Window closes after the return completed but before the client read RingClosed | The memory is still returned |
| Retire, or a close by policy, before the return completed | The ring is revoked, its charge stays, and no record of the window is delivered |
| Client gives up a return and retires while Engine holds both images | The window closes at once |
| Client discards a returned ring but keeps its mapping | The charge stays. It ends only after the client unmaps, on a host with a release proof |
| Client unmaps returned memory without a discard | The charge stays |
| Released is read after RingClosed of its ring | The client ignores it. No slot of a newer ring is freed |
| One Offer answers `ESTALE` while another ring of the window is ready | The client goes on using the ready ring |
| Revocation while the client is stopped | Session finishes without it |
| Client exits while a child, or a process it sent the handle to, keeps the memory | The charge stays, by `storage-release` |
| Request to reuse memory that is revoked, another connection's, still settling, or already reused | Refused as [listed](#reuse-of-returned-memory). No memory changes hands |
| Two windows ask for the same returned memory at once | Exactly one gets it. The other answers `EAGAIN`, then `ESTALE` |
| Reuse asked with a smaller capacity, then an offer at the old capacity | Accepted. The charge never changed |
| Reply to an accepted request that names returned memory is lost, and the request is sent again | Success without effect. One ring |
| An old holder reads and writes the memory after a reuse in the same connection | It succeeds, and changes only this application's pixels. The test records that nothing prevents it |
| Offer or release from the old identity after a reuse | No slot of the new ring is freed, and no old offer is accepted |
| Client that redraws a slot too early, storing the odd word first | Refused as changed, if the store lands between the two readings. A client that omits the odd store is the control: it must pass wrongly |
| Client granted two slots after asking for three | Draws, resizes and keeps up with no error |
| Accepted frame withdrawn for newer work, which then fails | One Outcome, one Released, one Presented with result 2 cause 1, in that order. The image on screen stays |
| Limit full, but only in part by charges that must last | RingRefused reason 1, never 2 |
| Newer offer is refused by errno while an older one waits | The older one is copied and shown |
| Newer offer is admitted, supersedes, then fails its copy | The older one is not brought back. The last image stays |
| Engine holds both images while the client goes on offering | Offers wait and supersede each other. No worker is held, and another window is not delayed |
| Each cell of the [cancellation table](#cancellation) | Exactly the records listed, and every reservation given back once |
| Changes in opposite corners, the first of them superseded; the same with the first refused | Both appear on screen, and Engine was told of both |
| Resize between two offers | Neither offer supersedes the other. The first answer to the older Configure stays until one to the newer is accepted |
| Host missing a required guarantee | No capability, no file, and a metadata-only role still works |
| SDK reports a capability that the host lacks | Nothing is enabled |

### State tests for discard, withdrawal and close

These run Session and Engine. A test of the byte parser establishes none of
them. Each asserts the exact count of every event, that nothing was credited,
and that no new handle was sent. Each case also runs with the fault in the last
column built in, and must then fail.

| Case | Required result | Control that must fail |
| --- | --- | --- |
| Reuse claims the memory, then a discard of the old identity from another window. Run it once with the old window live and once with it retired | `EAGAIN` before RingReady, `ESTALE` after. The new ring and its deadline are untouched | The discard revokes claimed memory |
| The discard first, then the reuse. Both ways, as above | The discard succeeds. The reuse answers `ESTALE` | The discard leaves the memory on the returned list |
| Reuse claims, the discard answers `EAGAIN`, the destination window closes before RingReady, and the discard is sent again | The claim rolls back to returned. The discard succeeds | A closed window leaves the claim in place |
| Reuse succeeds, then the exact RingRequest again through the same open | Success without effect, before and after RingReady | The returned ring looked up before the repeat is recognised |
| Discard with the identity of a request not yet granted, guessed | `ESTALE`. The request goes on to RingGranted | The identity made known when Session chooses it |
| RingSource arrives before the client has read RingGranted | The client reads RingGranted first. Only then can it discard | A client that uses the identity from RingSource |
| Discard of a granted ring that is not ready, fresh memory | RingRefused reason 5. The memory is revoked | RingClosed sent instead |
| The same for reused memory | RingRefused reason 5. The claimed memory is revoked, not returned | The claim rolled back to returned |
| Each kind of successful discard sent again, through the same open and after closing and opening the file, also while a copy still runs | `ESTALE` each time. One RingClosed reason 4 for a ready ring, none for returned memory | The repeat recognised before the identity is checked |
| A discard that fails, then the exact repeat of the last accepted record | The repeat still succeeds | A failed record stored as the last accepted one |
| Return a ring, retire the last window, create another | The memory is still returned. The new window can use it or discard it | Returned memory kept in the window |
| Return a ring, retire the last window, disconnect | The memory is revoked, and stays charged | The charge dropped with the connection |
| Discard, twice, through the same window while the ring's own return waits for a running copy | `EAGAIN` both times. No deadline moves. One RingClosed reason 1 when the copy has stopped. The same discard then succeeds, with no further event | The discard turns the return into a discard |
| The same, but the grant ends before the return completes | `ESTALE`. The memory is revoked, and stays charged | The return completes after the grant has ended |
| The same, through another live window | `ESTALE` while the return settles. Once it is complete, the discard succeeds | Settling rings looked up in the connection |
| The shell discards a ready ring with an offer still being copied | The offer settles, then one RingClosed reason 4. The memory is revoked, and stays charged | RingClosed sent while the copy runs |
| Fresh request for four slots under a grant of three | Three slots, and exactly the capacity asked | Four slots granted |
| Fresh request above the grant's bytes per slot and within the role's, then a smaller one with the same request number | `EINVAL`, with no charge and no event. The second is accepted | The number spent before the state is checked |
| Withdrawal against Engine's use of the image, both orders | Exactly one wins. If the use wins, the frame ends normally. If the withdrawal wins, one Presented result 2 cause 1 | The withdrawal always answered as won |
| Engine ends before it answers a withdrawal of the newest image | The image stays, charged, until the old Engine can no longer use it. The next Engine gets it with full-window damage. One Presented, when it is shown | Engine's end treated as a withdrawal |
| The same, for an unshown image that a newer one has displaced | One Presented result 2 cause 2, and never cause 1 | The same fault |
| The old Engine's answer arrives after that | Ignored. No second Presented, and no storage is freed twice | The answer matched without the Engine instance |
| The same, for a frame already reported as shown | The report stands. No second Presented | Every image of an ended Engine settled again |
| A is on screen, B is withdrawn, C and D fail their copies, E is shown, then F with partial damage | A stays until E. E has full-window damage. F may be partial. B never comes back | E passed on with the damage that the client stated |
| The same, with a report for A arriving after the withdrawal of B | A's report does not end the full damage | Any Presented ends the full damage |
| A is on screen. B1, the first answer to B, waits. B2 for B is accepted in a newer ring, once with empty and once with partial damage, then C1 for C. B1 changed one pixel outside B2's rectangle. Engine removes B1 and uses B2, while its answer to Session is held | Four images, never a fifth. B2 is rendered with full damage, then C1. The pixel is on screen with B2. The damage that the renderer got is checked too. Nothing is copied again | Full damage begun when Session hears of the withdrawal |
| The same, but Engine used B1 first | B1 is shown, then B2 with its own damage | Full damage for every frame after a question |
| Hidden, with nothing on screen yet. Ring R has X, first for B, and Y, partial for B. Ring S has Z, first for C, then W, first for D, which fits S. So X may be withdrawn after Z, and Z after W. X changed one pixel outside Y's rectangle. The use is held, and the two removals are delivered in both orders | Four images, never a fifth. Y is marked and rendered with full damage, though it is older than Z, and so is W. The pixel is on screen. The damage that the renderer got is checked too | Only the newest removed frame remembered, so that Y is passed over |
| Two waiting images in a row are removed, and a third with partial damage is left | The third is full. The one after it has its own damage | The mark dropped with the image that carried it |
| The only waiting image is removed. Later a frame with partial damage is accepted and shown, and then another | The first is full, the second partial | Only images that wait at the removal marked |
| The same, but the withdrawal is confirmed and Engine ends before the later frame is accepted | The image on screen goes to the next Engine with full damage. The later frame is full too, and the one after it partial | The duty ended by the image shown again; the image on screen not offered, because a newer one was accepted |
| The first answer to a Configure waits. Then, one at a time: a newer Configure is sent; its ring is ready; its offer is admitted; its copy fails; another frame for the same Configure is offered and accepted | Engine is not asked for the first answer | Each of the five in turn taken as the permission |
| An accepted frame waits. Its ring is returned and RingClosed is read, and a new ring in the same memory is ready. Then the frame is shown; the same, but it is withdrawn | One late Presented, which the client matches by window and frame number. It frees no slot of the new ring, credits no source, and leaves the last answered Configure as it was | The client forgets its frames at RingClosed; the Presented taken as a release |
| The first answer waits, and a frame for a newer Configure is accepted | Engine is asked once. Outcome, Released, then one Presented result 2 cause 1. The newer frame is shown with full damage | Never asked; asked again at the next accepted frame |
| The same, but Engine used the first answer before it was asked | Both frames are shown, in order, with result 1 each | The use undone |
| The same, but the confirmation is held until the newer frame was shown | One late Presented result 2 cause 1. The picture stays, and a next frame with partial damage goes on as partial. If another image was removed after the frame that was shown, the next one is full all the same | The report dropped as too old; full damage begun by the report, or ended by it |
| The same, but the grant ends, or Engine ends, before the answer | One Presented, with cause 3 or cause 2, and never two | The question counted as a withdrawal |
| A hidden window is resized three times and answers each, with a new ring each time | The ring for the third size is granted, and never more than four images are outstanding | The first answer never outdated |
| A hidden window whose ring holds one used image and one first answer, and an offer for a newer Configure in that same ring | The offer waits. Another window goes on | The first answer given back for an offer |
| Each withdrawal case again, with the window closed before its events are delivered | No record of `frames` or `pixel-ring-v1` is delivered. Only End and Retired are. The close waits for no reader | Queued records delivered after the close |
| Damage that is empty; that wraps or leaves the image; and that is empty or partial in the first frame after a Configure | In that order: admitted, refused, refused | An empty rectangle taken as the whole image |

### State tests for offers, requests and returned memory

These run in the same way, each with its control.

| Case | Required result | Control that must fail |
| --- | --- | --- |
| Three slots. One image of the ring is in use, one waits, and a third offer is admitted and unread. Then the client returns the ring; the same with a discard; the same with a new ring becoming ready. Another window asks for memory meanwhile | The third offer gets its image and settles. The ring then ends. No image that it still needs was credited | Images credited when the ring takes no more offers |
| A client offers each slot again and again and never reads `frames` | `EAGAIN` from the second use of each slot. Session's queue does not grow. After the client has read Released, the same Offer is admitted | The slot freed when Released is queued |
| `frames` closed with unread records and opened again; a read flushed before its reply | Every record is read once, in order | Records dropped with the open |
| An application's Offer that fails exactly one check of [its table](#the-offer-of-an-application), for each check | The answer in the table. Nothing is spent: the corrected Offer with the same number is admitted | Each check left out in turn |
| An Offer that fails two checks, for each neighbouring pair of the table that one record can fail | The answer of the earlier one | The two checks exchanged |
| The last Offer sent again: while it is copied, after its Outcome, after the ring was replaced, and after RingClosed | Success three times without effect, then `ESTALE` | The frame number checked before the repeat |
| Three offers for a new Configure, the first of them unread; the same with the first refused | The third supersedes the second, never the first. The first is copied, then the third | The first superseded like any other |
| A ring is ready and replaced, the new one is ended for a third size, and that request is refused. The client offers at its last size, then asks for a ring of that size | `ESTALE`, and once the ring is ready the frame is accepted | The older ring takes offers again |
| RingMapped sent again exactly, sent again after another record, and sent for a reused ring; not a repeat, for a ring whose return settles, whose memory sits returned, and whose memory is claimed | Success, then `EALREADY` each time. Secure runs once | Secure started by each RingMapped |
| RingReturn for a ring not ready; again through a new open while the first settles; and once more when it is complete | `EAGAIN`, `EAGAIN`, `EALREADY`. One RingClosed | The return started again |
| RingRequest that names a ring still ready | `EAGAIN`. The ready ring goes on | The ready ring claimed |
| A second RingRequest while one is in progress; a third ring while records of the oldest are unread | `EAGAIN` both times. No number is spent | A queue of requests |
| Secure is held until after the deadline, then succeeds; the same, but Secure then fails | RingRefused reason 3 and the memory is returned; RingRefused reason 4 and the memory is revoked | Every refusal after the claim revokes |
| A Configure is answered. A newer one is sent, its RingRequest is refused, and the client draws on at the old size | Every frame is accepted and shown | The older Configure ended when the newer one is sent |
| The client offers for the newer Configure, then for the older one, before either is read. The first is accepted; the same with the first refused | Refused cause 4; accepted | Only the check at admission |
| The first frame for a Configure is refused, and the next one states partial damage | `EINVAL`. The same frame with whole damage is admitted | "First" taken as the first offered |
| A silent client that reads no event, and a thousand sizes; the same with a client that reads each Configure and never draws | Session's memory for the window is the same after ten and after a thousand. The first gets only the last size. For the second three Configures are live at most | A list of all Configures sent |
| A slow client that draws for its oldest live Configure while a new size is sent during each drawing | Frame after frame is accepted, and each answers a newer Configure than the one before | Only the last one sent stays live: no frame for a new size is ever accepted |
| A last answered, B oldest, C newest. An offer for C is admitted and D is sent. Then the offer is accepted; the same with its copy refused; each with an offer for B behind it, and with the offer for C sent again | Accepted: a new Offer for B is `ESTALE`, B's waiting offer is refused cause 4, D is the oldest. Refused: B's offer is accepted, and a new Offer for C is `ESTALE`. The repeat succeeds in both while its ring lives and no later Offer was admitted | The three places looked at again when the copy ends |
| A last answered, B oldest, C newest. Offers for B and for C are admitted. D is sent, the offer for B is accepted, E is sent, and the offer for C is accepted | C is last answered, D is still the oldest and E the newest. An Offer for D is admitted | The newest always promoted |
| B is answered while D is newest, and E and F are sent at once | D stays until it is answered. E retires, and never comes back | E or F put in the oldest place |
| B needs a ring that is refused. The client asks for one that fits the newest, C, and no other size is sent | C is accepted, and B retires | Only the oldest can be answered |
| The same, but D, E and F are sent, each just before the client's Offer | `ESTALE` each time, and frames at A are accepted throughout. When the sizes stop, F is accepted | A retired |
| Offers with the serial of an Input, of a retired Configure, of a value below the highest that was skipped, zero, and of the last event sent plus one; one with the serial that a Configure would have had, whose read was flushed before its reply, with nothing sent since | `ESTALE` three times, then `EINVAL` three times | A Configure counted as sent when it is made |
| A Configure is read twice before its Ack | It takes one place, and retires nothing the second time | Each reply counted |
| An Offer for a Configure whose Ack was not written yet | Admitted | A Configure counted as sent at its Ack |
| A newer ring becomes ready and is discarded, then an Offer names the older one | `ESTALE` | Only the rings that are ready now compared |
| A busy slot, offered with an old generation and with a higher one | `EALREADY`; `EAGAIN` | The slot checked first |
| An Offer that fails at check 12 or 13, then a good one with the same number and generation and other damage | The second is admitted. Engine is told only its damage | Each of the three spent by the failed one |
| RingReturn, not a repeat, for returned memory: through its window, through a new open of it, while a request has claimed the memory, and through another window | `EALREADY` three times, then `ESTALE` | The old window forgotten at the return or at the claim |
| The last RingReturn sent again exactly: while the memory is returned, while it is claimed, after the new ring is ready, after a discard, and after a revocation | Success twice, then `ESTALE` three times | The repeat looked up before the identity |
| Each deadline one millisecond before its length, and at it, on a test clock, with repeats of the record and other records in between; with a shell whose `transfer_timeout_ms` is the smaller | Good; reason 3 or cause 3. Nothing moves either. The shell's length is the smaller one | More than, in place of equal or more; a clock started again |
| Secure and a copy that succeed just after their deadline | Refused, with reason 3 and cause 3 | The time checked only before the work |
| Fractional scales, with halves in both directions and a side that would round to zero | The size of [the formula](#size-in-pixels), in Session and in both SDKs | Rounding down |
| The largest logical side at the largest scale; sides whose byte count wraps 64 bits; a policy size above the grant | The 64-bit result, not cut off, and `EINVAL` for an Offer. Session sends no such Configure | The product in 32 bits; the result cut to 32 bits |
| Two windows of two clients, a request in progress, a waiting one and returned memory. One copy reports a host error | Both rings get RingClosed reason 3, both requests RingRefused reason 4, and the memory is revoked. No load follows from any source after its copy's next check. The next request is refused with reason 4 | Only the failing ring closed |
| A copy is running and is held. The image grant ends; the same with a broken guarantee. The client then offers in a free slot, before RingClosed is queued | `ESTALE`. Nothing is admitted | Only returned, discarded and replaced rings refused |
| The grant ends while a discarded ring settles; the same with a broken guarantee | One RingClosed reason 4. The offers are Refused 4 or 5 and invalidated, with no Released | The later event changes the reason |
| 32 returned sources and one more return, which completes; the same, but one of the 32 becomes ready first | RingClosed reason 5 and revoked; RingClosed reason 1 and returned | The count taken when RingReturn is accepted |
| The shell's image grant ends with one offer unread and one being copied | ResourceStatus 4 for each, then RingClosed reason 2. No SlotReleased | A SlotReleased for each |
| A ring returned with every offer settled; a ring whose grant ends | Every Released is queued before RingClosed; none is queued after the invalidation | RingClosed queued first |
| Format 2 with fourth bytes of 0, 1 and 254 | The private image holds 255 in each. Nothing is reported about them | The client's byte copied through |
| Format 1 with one colour component one above its alpha, in the first and in the last pixel | Refused cause 2. The last image stays | Only the first unit checked |
| Memory returned with format 1 and used again with format 2, and the reverse | Each frame follows the rules of the new format | The format kept with the memory |
| Reuse, then an offer at the old last generation of a slot, and one above it, for two slots with different last values | `EALREADY`, then admitted, for each slot by itself | Generations begun again; one value for the whole ring |
| A connection that asks for source kinds 4 and 8; a revision 14 connection that asks for bit 18, 19 or 20 | Never both kinds granted. The bits are refused | The bits granted by revision number |

### State tests for the settings file

These run in the same way, each with its control.

| Case | Required result | Control that must fail |
| --- | --- | --- |
| Open, Hello, Ready, close, open again | Channel, then Ready, with higher serials and all else equal. No second Hello, and the rings go on | A new generation for each open |
| Open, close before Hello, open again, then Hello | Channel each time, then a wait, then Ready | Ready queued at the open |
| Ready is owed and not read, and the channel ends; the same with a new open in between | Closed, and never Ready | A queue of events in place of the state |
| Read Closed, read again, open again | No bytes; then Channel and Closed | A read that waits for ever |
| A read is flushed before its reply: of Channel, of Ready, of Closed | The next read gives that record. After a flushed Ready it is Closed if the channel ended meanwhile | The record used up by the flush |
| A read with room for 159 bytes, then one with room for 160 | `EINVAL`, then the same record whole | A part of the record returned |
| A second open while the first is held; a write; an open for writing | `EBUSY`; `EACCES`; `EACCES` | A queue shared by two opens |
| The client connects to the endpoint and sends Hello just before and just after its time; the same with opens, closes and flushes in between | Ready; Closed reason 3. The file's use moves neither | A time limit that starts at a read |
| The client reads Channel and connects only much later | Ready. No time has run | A time limit that starts at the open |
| Another process connects first and sends a right Hello | Dropped. The client's own channel still opens | The generation used up by a stranger |
| Hello with role 1, with another epoch, with another generation | Closed reason 2 | Each check left out in turn |
| A Hello with role 3 to the shell's and to the lock's endpoint | Refused as today | Role 3 added to a shared list |
| The image grant is revoked while 9P lives: before Hello, with a read waiting; and after Ready, with both event places in use | Closed reason 4 can be read. The waiting read returns it | The place given back with the grant |
| RingRequest before Hello, and after Closed | `EAGAIN`; `ESTALE` | Only the epochs checked |
| A grant half used, and a launch account nearly full | Channel says what it said at first | Free bytes in place of the ceiling |
| A host without a proved pixel path; a shell connection; a lock connection | `ENOENT` at the first lookup | A file that exists and is empty |
| An application admitted without an image grant, on a host with a pixel path and on one without, writes Create | `ENOENT` for the file on both. Refused cause 3, then cause 4 | Cause 4 on both |

### State tests for Engine's references

Each runs without a display, with a renderer that the test can hold. The
control is a deliberate fault that must make the test fail.

| Test | Required result | Control that must fail |
| --- | --- | --- |
| `withdraw_before_use_returns_storage` | Given back, one Presented result 2 cause 1, and the storage is free at once | Always answer "used" |
| `use_before_withdraw_keeps_image` | The answer is "used", the frame goes on, one Presented result 1 | Let a withdrawal remove a used image |
| `withdraw_answers_while_renderer_is_held` | The answer comes with no renderer reply and no page flip | Answer only after the reply |
| `configure_answer_is_not_withdrawn` | The first answer to a Configure stays while no frame for a newer one was accepted | Leave out that check |
| `outdated_configure_answer_is_withdrawn` | It is given back once a frame for a newer Configure was accepted, if it was not used | Compare with the newest Configure sent |
| `reuse_waits_for_last_reader` | No write while a held frame has a reference, though the image's successor was shown | Reuse when the successor is shown |
| `reused_storage_has_new_generation` | The new picture is drawn | Keep the old generation |
| `stall_limit_does_not_free` | After the renderer's stall limit, on a test clock, bytes and charge remain | Free at the limit |
| `held_image_blocks_only_its_window` | Another window and the lock's cover go on | Wait for the reference on the owner thread |
| `close_during_read_keeps_bytes_and_charge` | The close returns at once. The charge ends when the last reference is dropped | Credit at the close |
| `locked_engine_uses_no_waiting_image` | The image stays waiting, and can be withdrawn | Take it without checking the window |
| `grant_end_keeps_only_a_used_image` | The grant ends with one image used and one waiting. The used one appears and stays, with one Presented result 1. The waiting one gets Presented result 2 cause 3. Closing the window removes the used one | Treat a used image as waiting |
| `old_engine_answer_is_ignored` | The new image in that storage is untouched | Match on storage alone |
| `engine_restart_offers_newest_once` | The newest is offered with full damage. The older one gets Presented result 2 cause 2 | Treat Engine's end as a withdrawal |
| `one_presented_for_each_accepted` | At most one Presented for each accepted image, and exactly one where it can be delivered, for every event in every order, up to three images | Let a second image be used before the first is shown |
| `references_stay_bounded` | Never more than four outstanding images and reservations in a window, those of older rings included, through repeated resizes with a held reader | Count two for each live ring |
| `session_end_collects_last` | Nothing is freed before the renderer and Engine are gone | Collect before Engine is dropped |
| `referenced_image_refuses_patch` | Refused, bytes unchanged | Allow a patch that copies |

### Limits and accounting

Each case also runs with the fault in the last column built in. The case must
then fail.

| Case | Required result | Control that must fail |
| --- | --- | --- |
| The growing window [above](#private-images-are-counted-by-themselves), with every record about A read | C waits or is refused with reason 1. A stays, and no fifth image is reserved | Images counted by rings, or by unread records |
| Hidden window. A5 is shown and its records are read. A6 of the same ring, not a first answer, waits. B1 is accepted. Both rings are closed, and all that can be read was read. C is asked for. Then A6 is shown and its Presented left unread, and then read; each time C is asked for again with the same number | `EAGAIN` twice, with no withdrawal, no number spent, no answer and no deadline. Then accepted, if its images fit | Only queued records counted; the places given up at RingClosed |
| Hidden window. A is shown and its records are read. B1 and B2 are accepted, and B's ring is ended. C is asked for | Only B's ring owes records, but the images would be 1 + 2 + 2 = 5. Reason 1, or a wait and reason 3 at the deadline. No fifth image, and no question to Engine. Once B1 is shown and A's last reader has finished, C fits | B1 dropped for B2; images counted by rings |
| Hidden window. A5 is used, A6, a first answer, waits, and A7 for the same Configure is admitted and unread. B1 is admitted behind it in a newer ring. Then ring A is returned; the same with a discard | B1 is not accepted, and A7 still waits. Nothing passes it, and no image is given back while Engine holds them. Another window goes on. If the client keeps A7 back instead, B1 is accepted and A6 is outdated | A7 passed over; A6 taken for it; the images of a settling ring credited |
| The growing window with B's ring ready and nothing accepted from it. B's ring is discarded and C asked for again | C is granted, with three images outstanding | B's unused images kept until C is ready |
| The same again, with a reader that never finishes and a clock moved past every limit | The bytes and the image stay charged. Another window is not delayed | An image freed when a time has passed |
| The source count of a launch account is filled by revoked sources, and bytes are left | Refused, with reason 2 on a host without a release proof | Only live rings counted |
| The source count for all applications is full, and the account's is not | Refused | Only the account checked |
| Reuse of returned memory while the count is full | Granted. Bytes and count of sources do not change | Reuse counted again |
| A program exits, starts again, connects again and changes its name | The old charge stays on the same account, and the allowance is not fresh | The account keyed by process, connection or name |
| Two instances of one launch entry, one naming the other's returned ring | They share one allowance. The naming answers `ESTALE` | Memory looked up in the account |
| A program started from a terminal; one with no established launcher; two such programs of one user | The terminal's account; the shared account of the user; the same one for both | A new account for each process |
| Each resource in turn is one short: grant, account and total bytes, both counts, images, records, live resources | Nothing is created, nothing stays reserved, and the old ring, image and records are unchanged | Reservation piece by piece, with no way back |
| No room for the answer to a RingRequest | `EAGAIN`. The same number is accepted later | The number spent before the place is reserved |
| Sizes whose sum or rounding passes 64 bits | Refused before any reservation | Unchecked sums |
| A request waits for memory while its client, another window and the lock go on | They are not delayed, and it holds no worker. Memory that comes free in time grants it. Otherwise reason 3 at the original deadline | The wait on the owner thread, or a deadline that starts again |
| A request for reuse waits, and the memory it names is discarded | The discard succeeds. RingRefused reason 5 | The memory claimed before all is reserved |
| Three slots asked, three granted by policy, and room for two only | It waits or is refused. It never becomes two | Slots lowered to fit |
| A claim is rolled back while the client has filled the other places of the 32 | The memory is returned again | The place given up at the claim |
| A window is closed while Engine reads its image | The image leaves the account at its last reader, not at the close | Credit at close |
| A source is discarded, or its connection ends | Session's handle is gone, and the charge stays | Credit when the handle is dropped |
| Create succeeds and the ring is refused: before any send; with a send queued; with a send whose result is unknown | The charge ends in the first case only, after Session's last handle and view | Credit whenever no send was confirmed |
| The host's limit on handles or mappings is set low | Refused by the budget before Create, and the rest of Session still opens files | Handles taken until the host refuses |
| A size whose smallest window does not fit an empty grant | It is in no Configure | Only the bytes of one image compared |

### Performance

Passing these tests admits nothing on speed. Each host records CPU per frame
for the copy, the client's fill, and the pixel check, at both sizes, in burst
and at 60 Hz. The application comparison follows its own
[frozen method](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#measurement-method-frozen-2026-12-24).

The scored comparison is the pixel ring against niri only. The sealed buffer is
not a candidate in it.

## 11. Migration

The shell's receiver today makes one positioned read of the whole image into a
newly allocated buffer for each frame
(`crates/sophia-runtime/src/shell_content/owned_ring.rs:261-277`), between two
positioned reads of the generation. It admits a source with the grow and shrink
seals (`shell_transport/files/export/owned_ring/setup.rs:49-56`).

Each step keeps the
[contracts that every candidate must retain](notes/plans/4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md#contracts-that-every-candidate-must-retain):
no change after acceptance; credits reserved at admission and settled exactly
once; exact identities, so that a stale completion cannot touch a new grant;
outcome before release, and charge until the last consumer; a fresh authority
check at admission and at service; no renewed deadline, lost wake, busy loop or
skipped cleanup.

| Step | Change | Wire | Gate |
| ---: | --- | --- | --- |
| 1 | Automate the shell workload: exact pixels, settlement, idle cost, CPU per frame, and a busy and a stalled neighbour beside a panel | None | The checks pass on today's code and fail on injected faults |
| 2 | Take the private image from reused storage. The positioned read stays | None | Step 1 passes. Reuse never exposes an old frame |
| 3 | Move layout, records and copy to the one Rust implementation, at 4 MiB | None | Today's corpus passes byte for byte |
| 4 | In the revision 10 receiver, require all four ring seals, restore complete backing, then copy through a mapping | Records unchanged. Admission is stricter | Storage tests pass for the mapped path. Step 1 passes unchanged |
| 5 | Remove the positioned read | None | Step 4 accepted |
| 6 | Add the application role under this contract, with its own budget | New | Sections 3 and 10 pass. The items marked **Open** that it needs are settled |
| 7 | Add a shell revision that uses this contract | New | Step 6 has passed. Step 1 passes beside revision 10. Both SDKs ready. **Open:** how many sources the shell may have is decided |
| 8 | Remove the revision 10 ring | Removal | Revision 13 frame transactions, which use this ring, have a replacement. No supported client uses the ring |

**Step 4 names memfd seals, which are being replaced under t444**, as in
[section 4](#create-and-secure-on-each-kind-of-host). Until then this holds:
step 4 must not be done with the grow and shrink seals alone. A hostile shell
component could then remove pages under a mapped read. Both shipped SDK
producers already set all four seals
(`vendor/rust-desktop-sdk/source/crates/sophia-isb/src/lib.rs`, `MappedRing`;
`vendor/c-desktop-sdk/source/src/image_producer/ring.c:41-42`). A test producer
that writes with a file call must change to a mapping. Until step 5 the
positioned read needs its own storage tests like any other read path.

## Still open

**Open:** how many sources the shell may have under this contract. The two
counts in [section 7](#7-limits-and-accounting) cover applications. It is to be
decided before step 7 of the [migration](#11-migration). t461 owns that step
and this number. Step 8 has no task yet.

### Moved to other tasks

On 2026-12-26 niltempus decided that t443 ends when this text is complete and
the owner of both SDKs has signed it. The signature names the commit that it is
for, and is recorded with the task. That qualifies no host. What only a test,
a measurement or a port can settle belongs to these tasks. Each item is still
open.

| | Open | Task | Blocks |
| ---: | --- | --- | --- |
| 1 | The numbers for the two memory totals. The rules are decided. 512 MiB for one launch account and 1 GiB for all are suggestions, from [the table](#what-each-total-admits). They wait for the Linux release tests | t379 | The application grant |
| 2 | Measured numbers for the [counts of sources](#counting-sources). 256 and 1,024 are starting limits for tests only | t379 | The application grant |
| 5 | A release proof on Linux. The watch for the object's deletion failed, because pinned pages outlive the object. Until another mechanism passes `storage-release`, every source that was sent stays charged until Session ends | t444 | Ending any charge |
| 6 | The named storage tests on Linux: all four, between two processes, with the recorded time limit | t444 | The first host |
| 7 | The handle carrier without `SOCK_SEQPACKET` | t378 | macOS, PureDarwin, Redox |
| 8 | Page discard on FreeBSD, and on each later BSD host: OpenBSD, NetBSD and DragonFly. FreeBSD has no future-write seal | t377, then each host's own | Those hosts |
| 9 | A mechanism that fixes pages, and one for release, on macOS and PureDarwin. The candidate for the first is that Session locks the pages of its own mapping. There is none for release | t446 | Those hosts |
| 10 | Freezing record sizes, magics, reasons and causes. The draft byte contract and its corpus exist and two codecs agree. It comes with the SDK pin move, which niltempus decides separately. The same move says in `docs/sophia-shell-files.md` that bits 21 and 22 are also reserved at revision 14. Both SDKs carry a checked copy of that file, so it cannot change alone | t444 | Both SDKs |
| 16 | Old pages that a pin keeps alive beside a refill on Linux, and the overlap while the kernel replaces pages. They must be bounded, charged or ruled out | t444 | Qualifying Linux. Calling any charge a total bound |
| 17 | On Linux Session's copy does not yet keep its limit against a hostile client. Find a mechanism that makes it. Also the storage tests with swap in use, not run | t444 | Qualifying Linux |
| 18 | How Session establishes which launcher started a program, for its [launch account](#launch-accounts) | t379 | The application grant |
| 19 | The size of the account that programs with no established launcher share | t379 | The application grant |
| 20 | What happens to a launch account, and to the charges on it, when its policy entry changes or is removed | t379 | The application grant |
| 21 | The application's `validation_timeout_ms`, which is the length of both [deadlines](#deadlines) | t379 | The application grant |
| 23 | How many sources the shell may have | t461 | The shell's move to this contract |

The other SDK owner signed off an earlier version of this text as a draft on
2026-12-26, for both the C and the Rust SDK, with no host qualified and no wire
format frozen. The clarifications it asked for are now in the sections they
belong to.
