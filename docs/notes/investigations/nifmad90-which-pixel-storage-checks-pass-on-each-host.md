---
id: nifmad90
date: 2026-12-29
kind: investigation
status: investigating
tags: [investigation, rendering, portability]
---
# Which pixel storage checks pass on each host?

## Question

After the [ordinary window trial](btvms1il-when-a-native-window-stops-sending-pixels.md),
what evidence can we reuse for [t444](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t444)?
The [ownership decision](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md)
keeps the producer away from the image that Session displays. A mapped
source that Session sends to a client has a different lifetime.

## Results on 2026-12-29

Sophia `bc63bcfb5e098defb6fa3c885e4f9c13bee0c60a` pins C
`e3ddf91a7616194b47ed321d60d3a728bb847ce6` and Rust
`b80b26580dea8d3f7dc2ab6dc34bb2b48a214176`. Both pins match Sophia's
four version 1 tables and the application version 2 table byte for byte.

| Check | Crunch, Linux 6.18.71_1 x86-64 | Mini, macOS 27.3.1 arm64 |
| --- | --- | --- |
| C `check-shared-memory` | Passed, including the Linux writer and positioned reads | Passed, including refusal of the writer and revision 10 import |
| Rust `sophia-shell-protocol` and `sophia-shared-memory` | 301 passed | 300 passed |
| Client and reader in separate processes, mapped source | All four language pairings passed at both sizes | Unavailable for this Linux mechanism |
| Private transfer to a Rust owner, C and Rust clients | Six tests per client passed | Six tests per client passed |

The C codec accepted 254 and rejected 1,501 shared records. It checked
35 layouts, 86 admission cases and 245 application version 2 rows.
On each host both SDKs accepted the original tables. Adding one byte
to the expected total for `hd-two` or the image size for `full-hd`
in separate copies made both report the changed row. Each change
also tripped Rust's check on the number of refusals.

The private transfer trial used the pinned 9P clients with a test file
and a separate byte stream. It included 1920 × 1080 and 3840 × 2160
windows, two panel sizes, denied admission, interrupted input and a
reader wake. The fixture supplied the grant, backing and queue allowance.

### Linux storage interoperability

The [cross-language matrix](../../sophia-shared-pixel-memory.md#cross-language-matrix)
ran with a cooperating client and two slots. Each combination of C and
Rust reader and writer used separate executables. The reader passed a
fresh, size-sealed file over a Unix sequenced-packet socket. The writer
mapped it and closed the descriptor before the reader finished sealing it.
Each slot held generations 2 and 4. Both readers rejected a wrong
generation before each capture, checked all pixels, and retained the first
private copy through reuse and teardown. That made 32 copies and 32
refusals across eight combinations of language and size. The writer
waited through each copy. The test did not change a generation mid-copy.

The Rust reader used `PixelSource` and `PixelView`. The C fixture used the
pinned SDK's storage primitives. These are storage results. The control
bytes came from the fixture. The original Rust reader copied a whole
image in one call. The C reader split it at 1 MiB. Neither checked a copy
deadline. A watchdog on the process cannot establish a bound on the copy.

### Copy deadlines in the private readers

The second trial kept the same eight combinations and the original
generation checks. Both readers used one monotonic deadline per attempt
with a fixture limit of 5,000 ms. They checked it before reading, after
each unit of at most 1 MiB, after verification and at acceptance.

In every combination, injected expiry on frame 5 and cancellation on
frame 6 stopped the copy at 1 MiB. Frame 7 expired at acceptance after
all bytes had been copied. The current image kept frame 4's address and
bytes in all three cases. Frame 8 succeeded. Removing either the check
between units or the last check at acceptance made the corresponding
test fail in both languages. This proves where the fixture stops.
Host scheduling, concurrent mutation and public admission remain open.

### Lifetime and the four guarantees

The 33 Linux accounting, panel and window controls passed. One byte of
sent source kept its 2 MiB charge. Reusing or discarding a sent ring
kept 6 MiB charged in the one-source case and 16 MiB in the two-source
case. A retained private reader prevented destination reuse and preserved
the bytes beyond owner shutdown. Dropping the final reader returned the
private charge.

| Property of a Session destination | What the private controls established | Evidence still needed |
| --- | --- | --- |
| SIZE_FIXED | A short reservation or extent prevented acceptance | Real allocation limits and an inventory of every issued capability |
| PAGES_FIXED | An incomplete backing receipt prevented publication | Native residency and backing through final use |
| READ_CANNOT_FAULT | A live reader retained its bytes and prevented reuse | Native alias and fault checks through teardown |
| PEER_CANNOT_BLOCK | A second window progressed while a partial pixel expired | Native queue bounds, scheduling, cancellation and time limits |

The [old source rules](../../sophia-shared-pixel-memory.md#old-sources)
still apply. The retained Linux deletion probe observed the end of the
object. Its logs contain no kernel pin trials. The contract records why
deletion failed as a release sign. No new release sign was established.
Keep sent sources charged through Session end.

The previous macOS and PureDarwin Mach trials concern a mapped source.
A checksum-verified recount of three 39-observation runs per host
reproduced the adverse backing and release results. The other three
required properties remained incomplete. On FreeBSD 15.2, the earlier
guest passed codec and geometry tests on C `95266c7f0` and Rust
`49c8c1a63`. Its imports refused the unavailable path. All four version 1
tables still match the ones in that trial. The newer application writer
refusal and version 2 cases need a run on FreeBSD at the current pins.
No host qualified.

## Which implementations still overlap?

The Rust wire codec has one owner. `sophia-protocol` re-exports
`pixel_ring` from the SDK's `sophia-shell-protocol`. The C SDK implements
the same records independently and shares the vectors.

| Work | Owners and reason to keep or revisit them |
| --- | --- |
| Slot layout | Rust's `pixel_ring/layout.rs`, `shell_files/owned_ring.rs` and `sophia-shared-memory/src/ring.rs` still compute the padded extent. The C SDK has `shared_memory/pixel.c` and `ring.c`. The role limits differ. The arithmetic remains a candidate for sharing within each language. |
| Shell revision 10 | The runtime uses the SDK's `SourceLayout` and `SourceReader::read_at`. Session keeps custody, generations and deadlines. Checking seals on arrival lets the image channel refuse before an import reaches the journal. |
| Application images | The Linux `PixelSource` receives its last seals after the writer maps it. `PixelView` loads the shared bytes atomically. The runtime's `window_image_copy.rs` checks the generation and deadline around the copy. The shell uses positioned reads. |
| Other mappings | `sophia-isb::MappedRing` serves the older producer. `SealedMapping` serves immutable inputs. `ProducerRing` also backs recorder counters. The SDK's experimental `sophia-ring-transport` carries messages. Each has different access and lifetime rules. |
| Darwin | The Rust SDK's `darwin.rs` contains the Mach storage adapter. The retained Mach experiments test host behaviour independently. They provide no second production receiver. |

## Evidence

The private evidence directory is `~/.local/state/sophia-mini-crunch/t444-t466-bc63bcfb5/`
on Crunch. See `sdk/`, `matrix/matrix-final.log`, `review444.md`,
`matrix-deadline/README.md`, `evidence444/report.md`,
`rust-peers.log`, `c-peers.log` and `mac/`. The mini keeps the same inputs
in `~/.local/state/sophia-mini/t444-t466-bc63bcfb5/` and the Linux results
in `linux/`. The private probe archive has SHA-256
`b0c55b6ae46f3991472ac1e9f91a35da57a5c254bb0881337ce244a7ffc93b36`.
On either machine extract it beside a checkout called `sophia`. Run
`bash run-sdk.sh` then `bash run-peers.sh`. On Linux run
`bash matrix/run.sh` as well. Run the separate `bash controls.sh` after
the SDK checks to reproduce the two changed tables in `controls/`.
See `control-final.log` for the expected failures. The separate
`matrix-deadline/` trial needs the original `matrix/` sources and
`t444-release/` at `bc63bcfb5`. Its logs and checksums are beside it.
The older FreeBSD report lives on Crunch
at `~/.local/state/t331/t444/RESULT-freebsd-receiver.md`.

## Current resumption

Keep [t444](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t444)
open. Repeat the pinned tests on FreeBSD, complete the
[host evidence](../plans/xzv9dytc-keep-display-pixels-in-session-owned-storage.md#evidence-before-enabling-a-host)
with native backing and failing controls, and check any proposed transfer
capability independently in both SDKs. Keep public negotiation and the
[performance comparison](zys46xgi-how-many-bytes-a-window-requests-for-a-small-redraw.md)
separate from these results.
