# Ordinary Linux pixel copies

**Linux is not qualified.** This opt-in test checks a cooperating producer.
It cannot establish a storage guarantee or credit a source. No result here
enables an SDK capability or admits a host. The qualification cases and
their required failing controls in the [contract](../../../docs/sophia-shared-pixel-memory.md#proof)
are all **NOT RUN** by this tool. The earlier failed host result stands.

From this directory on Linux, run `python3 -B test_check.py` for the verdict
controls and `python3 -B check.py fixture` for the ordinary file fixture.
Run `python3 -B check.py dmabuf` for the candidate path on a host that
already provides access to the device. The runner never substitutes one
route for the other. Keep stdout, stderr, exit status, source revision and
kernel release for every attempt.

The owner allocates the object after creating the child. On the candidate
path it closes its backing file after export. It maps the buffer read-only,
touches every page, and sends only the buffer descriptor over a private
sequenced Unix socket. The child writes a frame and waits for the reader's
acknowledgement before writing again. The reader compares every byte and
checks the final frame again after the child exits.

## Rules set before the run

Use 64 full copies at each size. Each 8,294,400-byte copy has a 50 ms limit.
Each 33,177,600-byte copy has a 100 ms limit. Time the reader's whole copy
with the monotonic clock, including CPU access synchronization. The target
is page aligned and populated before timing. Communication, byte comparisons
and reporting are outside the interval. No progress page is shared.
Thread CPU time is diagnostic and cannot excuse wall time.

One late copy, wrong byte, missing or duplicate result, incomplete run,
timeout, signal or other error fails the ordinary run. There is no trim,
retry or averaging. Retain every failed result. An interrupted run with
no output is a failure. A later experiment cannot change an earlier result.
The runner checks exact thresholds and its controls reject a single extra
nanosecond at either size. These are timing and completeness controls only.

## Host record for 2026-12-26

Linux 6.18.71_1 on x86-64 remains **NOT QUALIFIED**. The failed copy
experiment is separate from the ordinary check. It completed 483 out of
520 planned cases. Rounds 0 through 36 finished. Round 37 yielded two
results. The other 37 cases have no result. The measured series exceeded
the 50 ms limit 13 times at 1080p and the 100 ms limit once at 4K.
At least one delay was unexplained. Other builds overlapped the experiment.
No time or case was discarded. The evidence cannot establish a host bound.

| Evidence | SHA-256 |
| --- | --- |
| Recorded source revision by content | `cc309c41df18544e28e41486fb7205a1158b904dbf3d7104f0e233df2703e511` |
| Declared rules | `d93132df532054e0f4f600bbaf8466fc790be14d1671420c3f4e1204bcfc91dd` |
| Transcript at stop | `110b6fdd3a428c6c845ba2cbd1ab0ff2398806ad7d506cf37cdb4972d11b7d87` |
| Concurrent work record | `bf45e0a36afdbc6f2aeda8ebd514fcb63aac6ecc62f036ee0fed126607ebdcef` |

These digests identify private evidence. They do not let a reader reproduce
the experiment. Independent review remains open.

The ordinary run at `fc2afa7d8` used the same kernel. All 64 comparisons
at each size passed on both routes. The largest measured times in ns were

| Route | 1080p | 4K |
| --- | ---: | ---: |
| File fixture | 260,956 | 2,279,019 |
| DMA-BUF | 226,832 | 2,132,901 |

### Qualification rules

Only a recorded pass for each required test and its failing control on the
same host and read path can support a guarantee. A missing group, an
unexpectedly successful control or conflicting results cannot yield a pass.
One failure stands even if other cases pass. No host may offer a ring from
these results. A startup check is also required. A separate proof is needed
before returning any storage credit.

| Contract test | Required evidence | This runner |
| --- | --- | --- |
| storage-size-fixed | Fixed extent and readable last byte | NOT RUN |
| storage-pages-fixed | Complete backing and readable contents through every required transition | NOT RUN |
| storage-read-no-fault | All required reads complete through peer teardown | NOT RUN |
| storage-peer-cannot-block | Both time limits and the reader fault condition hold in every required case | NOT RUN |
| storage-reader-cannot-write | The reader cannot write or raise access | NOT RUN |
| storage-release | All memory returned including outstanding kernel uses | NOT RUN |

The contract defines the operations and controls. The first four tests are
mandatory. Reader write protection is a separate bit. Release is an accounting
decision. Neither follows from the first four.
