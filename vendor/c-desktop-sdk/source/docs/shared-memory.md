# Experimental shared memory in C99

Run `make check-shared-memory` at the SDK root. This builds an independent
static archive and test with no Rust dependency. Nothing is installed.
The opt-in header is `src/sophia_shared_memory.h`. Serialize access to all
handles except the positioned reader described below. Pool and lease
reference counts are ordinary C99 values.

A successful constructor or registration returns a new owned handle. Never
use an output value on failure. Cancel a pending fill explicitly or publish
it. Discard borrowed pointers on publication, cancellation, freeze or free.
A pool preallocates 1 to 4 private destinations. Each capture or retain
requires one drop. A lease pins its destination across pool destruction.
All consumers must finish reading it before the last drop. Signal with a
write that suppresses SIGPIPE or handle that signal in the application.

## Positioned reads for the revision 10 shell

The receiving owner selects the role and the grant limit. The source
layout checks the per-slot limit against both the role and the grant.
Check granted slot count, total bytes, identity and authority separately.

| Role | Slots | Maximum pixel bytes per slot |
| --- | --- | --- |
| Revision 10 shell | 1–4 | 4,194,304 |
| Version 1 shell | 2–4 | 4,194,304 |
| Version 1 application | 2–4 | 33,177,600 |

The source includes a 4096-byte header per slot and its rounded pixel
extent. A four-slot application source can be 132,726,784 bytes. Host
accounting rounds separately. Version 1 has geometry only here.
Session creates that backing. The revision 10 entry point rejects
both version 1 roles. Existing pools, producers and immutable regions
retain their previous limits.

Linux revision 10 import consumes one descriptor on every outcome.
It requires a readable, close-on-exec regular file with grow and shrink
seals and the exact source length. Check seals before length. Additional
seals are allowed. The older experimental ring import still requires
all four seals. Other hosts refuse revision 10 import.

Use `sophia_sm_source_bytes` to validate the layout before calling
`sophia_sm_import_r10`. The owner and one worker can share a pointer to
the reader. Call `sophia_sm_read_at` with a separate buffer for each read.
Call `sophia_sm_source_reader_free` only after the worker has finished.

Setup can report `SOPHIA_SM_BAD_SEALS` or `SOPHIA_SM_WRONG_LENGTH`.
A short read reports `SOPHIA_SM_SHORT_READ`. A host call that fails
during setup or a read reports `SOPHIA_SM_SYSTEM` and preserves errno.

A read copies 1 to 1,048,576 bytes at any checked source offset into
the caller's exclusive destination. That includes eight bytes at a
slot start for the generation. It has no retry loop and uses no pool.
The unit limits bytes per call. It gives no bound on elapsed time.
The owner reserves the destination, orders and checks both generation
reads, checks cancellation and the original deadline between units,
and discards the entire image after any failed read. Release the
source charge only under the owner's lifetime rules and never while
a worker still needs the reader. No host acquires a storage guarantee.

## Scope and guarantees

This experiment supplies byte storage. It grants no session, role, connection,
peer identity or display access. It defines no public 9P record. Existing SDK
callers keep their storage paths. Every external producer, including shell
and lock clients, needs the same isolation. A read-only alias alone leaves
the producer free to modify pixels.

| Path | Linux | macOS and PureDarwin ARM64 |
| --- | --- | --- |
| Frozen | Verify file seals, regular type and exact size, then map read-only | Locally create a private Mach VM copy with read-only maximum protection |
| Reusable | A size-sealed file and bounded positional reads | A read-only Mach share and bounded VM reads |
| Reversible transfer | Unsupported | Unsupported |

Frozen regions accept 1 byte through 4 MiB. Freezing consumes the writer even
on error. The Linux importer consumes the received descriptor on every
outcome. Receive it close-on-exec. Check grow, shrink, write and seal seals
before trusting the size. A reusable source uses the future-write seal in
place of the write seal. It cannot qualify as immutable on that basis.
Darwin accepts no external port as proof of ownership or immutability.
Independent launch, protected Mach handoff and session authentication remain
outside this experiment. Other targets refuse storage creation. FreeBSD and
Redox need native evidence for size, permissions, lifetime and release before
either can advertise support.

A local protection change leaves other writable aliases intact. Linux's
future-write seal also preserves existing writers. A third path needs evidence
that **all** writers lose access before consumption, readers lose access before
reuse and a process exit cannot strand authority. Refusal preserves the writer.
No caller silently falls back to another path.

## Reuse and trust

1. Bind one reader and producer to a fresh nonzero epoch and a fixed layout.
   The supervisor budgets all rings, private pools and leases across clients.
   Each ring has 1 to 4 slots of up to 4 MiB each. The slot starts with a
   4096-byte reservation containing a little-endian 64-bit generation at byte
   zero, followed by payload rounded up to a multiple of 4096. Payload lengths
   are positive multiples of four. This internal layout is experimental.
2. Fill the **entire** requested span. Prior contents can remain in an unused
   suffix. Never reuse a ring between principals. Publish the exact offer on
   an ordered control channel before notifying the receiver. Keep mutable
   aliases inside the producer. Only one fill may be outstanding.
3. Check the offer against authenticated owner state and the expected image
   dimensions, format and length. The reader checks bounds and freshness,
   copies into a free private destination and rechecks the generation.
   An inconsistent capture consumes the generation. Busy leaves it retryable.
   Never spin for a slot. Re-register on counter exhaustion.
4. Check content on the private bytes. Even two matching generation reads
   allow a dishonest writer to supply mixed pixels. They prove neither
   consistency nor authorship. Retain only a lease on the private result.
   Once capture ends, the owner can release the exact source offer independently
   of retained leases. Duplicate and stale releases fail. Retire the epoch on
   disconnect. Registration is one-shot. Discard the ring on registration
   failure. On Linux the sealed descriptor moves to the reader. The producer
   retains its existing writable mapping and no extra file reference.
5. Notifications are hints. Use the caller's readiness loop. Publish state
   before signalling, coalesce when already signalled, drain until would-block,
   arm and recheck state before sleeping. Handle EOF and signal errors as
   disconnection. No background thread, sleep or retry loop runs in the library.

Producer mappings exclude fork inheritance. The inherited handles themselves
are invalid in a child. Never touch or destroy them there. A fixture may opt
a Darwin reader into read-only inheritance before a single-threaded fork.
All subsequent children inherit that view until it is dropped. Serialize
creation and mapping against fork and exec, including socket flag setup on
Darwin. The fixtures use no live desktop clients.

## Coverage

The C and Rust SDKs use the same layout cases and independent custody tests.
The Linux cross-check passes a frozen descriptor and a second-slot,
second-generation ring from Rust to the C test across exec. The Darwin
fixtures use supervised fork. The C suite separately tests a writable alias
during a local protection change. These checks do not qualify a public
transport or alter SDK pins.
