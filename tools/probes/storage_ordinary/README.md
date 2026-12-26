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
