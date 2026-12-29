# Three shared slots for one test window

Use this C11 fixture to compare a reusable snapshot with a direct read.
The [t466 plan](../../../docs/notes/plans/oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md)
sets the limits of the comparison.

Both paths require a cooperating producer. It writes only a free slot and
leaves the bytes alone until release. A snapshot costs one full image copy
and stays stable after the source is released. A direct read saves that
copy and holds the source longer. The producer still has write access.
The fixture grants no application access and qualifies no host.

## Run the software checks

Supply the same reference fill as the other runner. Use
`tools/external-bar/common` from the niltempus repository at
`2eabb1ae4ea90c6a0eedf4ff61efc77f666afdb4`. Its `fill.c` has SHA-256
`97ee24b465ad43246fa25ae73417409ed68b69c8d3db73d30ce663cb0a328269`.

```sh
cd tools/probes/t466
./check.sh "$HOME/dev/niltempus/tools/external-bar/common"
```

The child fills three shared slots. The parent draws into a software
target. Only control records pass through the pipes. A separate check
compares every pixel of each acquired image and the target, including
areas outside the reported damage.

At 1920 × 1080, 2560 × 1440 and 3840 × 2160, each path runs five cases.

| Case | Expected result |
| --- | --- |
| Idle | Hold the first image with no further offers. |
| Fresh | Read five complete redraws. |
| Small | Read five images. After the first, update only the top left 64 × 64 pixels. |
| Overproduction, FIFO | Read all eleven offers in order. |
| Overproduction, replacement | Keep the first offer. Read six and supersede five before reading them. |

The checks also exercise full queues, exact releases, snapshot reuse,
a wrong generation, cancellation and damage carried across skipped offers.
There is no clock or display here. All 30 cases check correctness only.
The plan allows 3840 × 2160 in software only.

## Compare wake policies on Linux

From this directory run the following command with the same reference fill.

```sh
sh check-wake.sh "$HOME/dev/niltempus/tools/external-bar/common" 2>wakes.log
```

The parent puts fill requests, outcomes, releases and the final stop
in a 32-place queue. The child returns offers on the original pipe.
One run writes to an eventfd for every queued record. The other skips
a write while a wake is pending. Both use the same queue, process
boundaries and software target. Only one process publishes to this
queue. It finishes the write before posting another notice.

The checks compare all 30 results, including the pixel checks and
release counts. A final control withholds the first wake. The waiting
child must detect a queued request with no signal. An outer timeout
fails the check. The log counts records, eventfd writes and drains for
each case. Scheduling can change how many writes a drain consumes.
These counts do not establish presentation latency or CPU savings.

## Replay the same pictures through Session

From the Sophia root on Linux run

```sh
cargo test --locked -p sophia-session --features native-session --lib \
    images::tests::transfer:: -- --include-ignored --nocapture --test-threads=1
```

The small 129 × 93 case runs by default in the native Session suite.
The command adds all three reference sizes and a separate lost-frame
control. Compare `offers`, `read` and `superseded` for each size and
workload with the output of `check.sh`. The Rust fixture selects unread
replacements before requesting pixels. It uses three private source slots,
a nonblocking stream, the Session receiver and the Engine image queue.
The fixture supplies the clock and the decision to show an image.

`requested` counts pixel bytes, `framing` counts the 16-byte prefixes
and `turns` counts receiver calls. Keep these separate from the C
fixture's `copied` count. The [software results](../../../docs/notes/investigations/zys46xgi-how-many-bytes-a-window-requests-for-a-small-redraw.md)
describe the two baselines and the repair after a skipped frame.

## Connect a runner

Link `t466.c` and the reference `fill.c`. The interface is in
[`t466.h`](t466.h). The runner owns the mappings, control connection,
scheduling, timing and presentation. Serialize calls on each object.
The library starts no threads, waits on no queue and allocates nothing
per frame. A callback runs inline and must not call back into the reader.

1. Use `t466_layout_init` on both sides with the same fixed size. Map
   at least `source_bytes` of fresh shared storage. Host page rounding
   leaves the slot stride unchanged. Each slot starts with a 4096-byte
   header and an aligned, lock-free 64-bit generation in little-endian
   order. Pixels begin after the header in tight BGRA rows.
2. Create one producer and one reader. Select `T466_SNAPSHOT` or
   `T466_DIRECT` on the reader and set replacement to zero or one.
   Snapshot mode allocates and touches two private images at creation.
   `T466_SMALL` initializes all slots to shade zero before the first offer.
3. Call `t466_produce` for each desired frame. The serial starts at one
   and sets the shade. Each slot has its own even generation. Send the
   offer by value and call `t466_submit` in order. A producer with no free
   slot returns `T466_AGAIN` and changes nothing. Count missed turns
   separately from actual offers.
4. Forward each notice to `t466_notify` in order. Copy the serial, slot and
   generation before the callback returns. Every submitted offer gets
   one outcome and then one release. Only a matching release permits reuse.
5. Call `t466_acquire` to borrow the next image. `T466_AGAIN` consumes
   nothing. `T466_CHANGED` settles a refused offer. A successful borrow
   includes damage from skipped offers. The first answer covers the window.
   Snapshot mode checks the generation before and after copying in pieces
   of at most 1 MiB, then releases the source. Direct mode checks it once
   and borrows the shared pixels until `t466_reader_done`.
6. Keep the old image until its replacement has taken its place. Pass the
   old offer to `t466_reader_done` then. Both paths allow two outstanding
   borrows. At shutdown, cancel pending offers, finish the last borrows
   and deliver the notices before freeing either side or unmapping.

Read `t466_get_counts` before freeing the reader. At the end every offer
must have a release, with no live slots or readers. The byte count covers
only copies into private images. It excludes the producer fill, texture
upload, software target and scanout. A smaller damage rectangle alone
does not reduce a full texture upload.
