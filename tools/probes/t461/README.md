# Linux pixel queue and resident panel checks

Run from the root of the Sophia checkout. These are independent,
screenless checks. Read the
[qualification result](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#two-message-queues-on-crunch)
before interpreting a successful exit.

## Two private queues

Use an ordinary Linux account with POSIX message queues, procfs, a C11
compiler, `timeout` and `sha256sum`. The user needs room for two queues,
each with two messages of 8,192 bytes. No change to host settings is
needed on Crunch.

```sh
sh tools/probes/t461/check.sh
```

The parent opens each end separately, removes the name and passes only
the writer and a test socket across exec. The socket carries barriers.
One child fills its queue, changes its own blocking mode through a
duplicate and tries another send with a deadline. The parent leaves that
queue full while receiving from the other child. Expect 23 and 481
messages for two complete frames. A missing last byte keeps frame two.
After draining and closing the first reader the parent lets its writer
send again. Expect `owner_closed=1 writer_still_queues=8192`.

The script also requires exit 3 and preservation of frame one when it
changes the second length or the last pixel byte. Exit zero from the
script reproduces all observations. The bytes are synthetic. This
program uses neither the Sophia launcher nor a 9P grant. It measures
no kernel memory peak or scheduling deadline.

## Resident panel and replacement

Use a disposable Linux process with permission to register buffers in a
disabled io_uring and with 16 MiB of locked memory available to that
process. Run the two tests alone. They inspect process counters and
registration can also draw on a shared user allowance. Keep the ordinary
login and system limits unchanged.

```sh
cargo test --locked --offline -p sophia-runtime --lib \
    --features experimental-resident-transfer,experimental-native-frame-transaction,test-support \
    -- --ignored --test-threads=1 --nocapture \
    replacement_keeps_the_prior_reader_pinned_and_charged \
    resident_large_panel_matches_revision_ten_pixels
```

Expect two passes. Check the peak locked and pinned bytes, the remaining
reader and the final zero in the replacement line. The other test
checks 120 frames with the revision 10 drawing and byte oracle. Both
tests use the private Rust receiver independently of the C program.

The separate storage suite includes a refusal test that requires exactly
8 MiB. In the same disposable environment, lower the limit for that
command alone. Expect four passes.

```sh
prlimit --memlock=8388608:8388608 -- \
    cargo test --locked --offline -p sophia-runtime --test resident_transfer \
    --features experimental-resident-transfer,test-support \
    -- --ignored --test-threads=1 --nocapture
```

## One confined sender per queue

On the x86-64 Linux test host, run this separately from the other
message queue checks.

```sh
sh tools/probes/t461/check-confined.sh
```

Use a nonroot account with the locked Rust dependencies, static C
libraries, Python 3, Bubblewrap, procfs, `prlimit` and `timeout`. The
runner uses the Crunch library layout under `/usr`. It needs permission
to create an isolated IPC namespace and register the four small
destinations. Leave the ordinary 1 MiB lock limit unchanged.

The script builds the test binary and a static sender. It sets the
disposable process's message quota to 33,152 bytes, twice the observed
creation debit on Crunch. The check requires two creations to succeed
and a third to fail. Other activity on the same user account or a
different kernel layout can invalidate that precondition.

The test owner creates both queues in the private namespace. Each
writer becomes descriptor 1 of one trusted bootstrap. Descriptor 0 is
a read-only command pipe. The sender closes the other descriptors and
installs a syscall filter before sending the ready marker. Only reads,
synchronous message sends and exit remain available. No ordinary SDK
program runs under this filter.

The test uses the Runtime receiver and registered destinations for
both a panel and a window. It checks a full queue, independent window
progress, cancellation, the last reader, both orders of process exit
and receiver teardown, and an abandoned retirement. Expect exactly one
passing test. The printed counts refer to the fixture's byte accounts.
The final charge for the abandoned attempt is intentional.

Each message goes through an 8,192-byte temporary buffer. Test commands
replace a role's offer and grant, and the test supplies the expiry
time for the short frame. This exercise gives no evidence of the full
kernel allocation cost, an authenticated application launch or actual
presentation. See the [recorded results](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#one-confined-sender-per-queue).
