# Experimental shared memory

This unpublished crate depends only on libc. `WritableRegion` borrows its
writable bytes exclusively. `SlotGuard` cancels on drop unless published.
`SnapshotPool` preallocates 1 to 4 private buffers, independent of ring depth.
Cloning a `FrameLease` shares its private allocation. A live lease keeps the
allocation alive after pool destruction. An outstanding reference prevents
reuse. The capture path allocates no new buffer.

## Application writer

The experimental Linux writer consumes a fresh source after the application
client matches RingGranted and RingSource. Only the authenticated issuer can
establish that the source is fixed in size and has one writer. The host
adapter asserts that contract at `SessionSource::from_session`. Its safety
conditions apply until the mapping is dropped. It cannot accept an arbitrary
file from a caller. Source layout and accounting stay separate.

The client queries only the length, makes one shared writable mapping and
closes the descriptor before reporting RingMapped. After RingReady, lend
the aligned generation and exact pixel range only for a free slot. Reuse
requires the matching release. The grant, file operations, deadlines and
admission policy belong to the owner. No other host maps this source.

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
accounting rounds separately. Version 1 readers stay out of this API.
Session creates that backing. The revision 10 entry point rejects
both version 1 roles. Existing pools, producers and immutable regions
retain their previous limits.

Linux revision 10 import consumes one descriptor on every outcome.
It requires a readable, close-on-exec regular file with grow and shrink
seals and the exact source length. Check seals before length. Additional
seals are allowed. The older experimental ring import still requires
all four seals. Other hosts refuse revision 10 import.

Use `SourceLayout::new` to validate the layout before calling
`SourceReader::import_r10`. The owner and one worker can share the reader
by reference or through an `Arc`. Call `SourceReader::read_at` with a
separate buffer for each read.

Setup can report `SourceError::BadSeals` or `SourceError::WrongLength`.
A short read reports `SourceError::ShortRead`. A host call that fails
during setup or a read reports `SourceError::System` with the I/O error.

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
The Rust experimental ring can also cross a supervised Darwin exec. The
producer chooses exactly one registration, either a local reader or a
`mach_entry()`. The latter owns a send right. Borrow its name for one
COPY_SEND to the private inbox, then drop the entry. Never send its
numeric value as application data. On failure retire the ring.

The receiving owner must validate the Mach descriptor and kernel sender,
check the current session and hold the received right through
`RingReader::import_mach`. Drop the right on success or error. Use locally
chosen geometry and epoch. The map is read-only, excluded from fork, and
read only through kernel copies. A successful map proves neither logical
length nor immutability. Retain only private leases and check authorization
again before delivery. The OS handoff and authentication belong to the
caller. The new adapter is for the fixed, supervised Rust diagnostic. It
adds no public role operation. Independent Mach registration in the C SDK
remains unqualified. Do not advertise this as a shared client capability.

Other targets refuse storage creation. FreeBSD and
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

## Reproduction

Run from the Rust SDK root with the repository's Cargo wrapper.

```sh
cargo-slot sophia-desktop-sdk-rs cargo test --locked --offline -p sophia-shared-memory
cargo-slot sophia-desktop-sdk-rs cargo clippy --locked --offline -p sophia-shared-memory --all-targets -- -D warnings
cargo-slot sophia-desktop-sdk-rs cargo build --locked --offline --release -p sophia-shared-memory --examples
```

On Linux, run the resulting `interop` example with the path to the C
`shared_memory_test` executable. For timings use the release example directly.

```sh
python3 crates/sophia-shared-memory/tools/measure.py /path/to/frame_probe raw.jsonl primary
```

`smoke` exercises three BGRA sizes, four source depths, retention of one or
four frames and burst or delayed consumers. `primary` measures 640×360 with two
slots, one retained frame and a burst workload. `matrix` measures all 48 cells.
Use a fresh output path and a quiet host. Each arm starts fresh processes.
Thirty-two warmup frames precede each measurement. Both arms validate every
pixel in private storage. Direct fill removes the producer staging copy.
The consumer capture and acknowledgement policy are identical.

The six counters for each process are user and system CPU in microseconds,
minor and major faults and voluntary and involuntary context switches.
The end-to-end p99 covers acquisition through receipt of the release.
Setup includes warmup. Teardown includes child exit and wait. Byte counts
are logical reservations and copy volume, excluding page rounding, metadata
and the optional staging buffer. Control record counts are not scheduler wakes.

Each measured cell alternates 12 pairs of 2000 frames per arm. Triples report
the low bound, mean and high bound of a two-sided 95% paired Student interval.
Require positive combined CPU savings, upper relative CPU change at most +1%
for each process, and upper p99 change at most +50 µs. A passing cell covers
only that comparison. Idle readiness, isolation, cleanup, cross-platform
evidence and production admission require separate review. This fixture does
not time the compositor, compare against an existing application or establish
zero-copy transport.

### Comparing the fixture's pixel checks

The default `scalar` verifier retains the original per-pixel equality check.
Pass `--verifier reduce` to the Python driver, or append `reduce` after the
workload when invoking the example directly. Both reject incomplete pixels
and check the same private bytes. The reduction uses safe integer operations
that the compiler can vectorize. Compare fill arms with the same verifier.
Report any difference between verifiers as fixture CPU. It cannot establish
a storage or compositor improvement. Run the corruption cases separately.

```sh
cargo-slot sophia-desktop-sdk-rs cargo test --locked --offline -p sophia-shared-memory --example frame_probe
```
