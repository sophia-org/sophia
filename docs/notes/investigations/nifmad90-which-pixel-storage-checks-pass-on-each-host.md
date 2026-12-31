---
id: nifmad90
date: 2026-12-29
kind: investigation
status: investigated
tags: [investigation, rendering, portability]
---
# Which pixel storage checks pass on each host?

## Current resumption

The [protected login on Crunch](#protected-login-on-crunch) qualified
the [matched release](#matched-release-on-crunch) on 2026-12-30.
The result covers the installed Linux profile on that host. The [task plan](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461)
defines the exit. Keep the [stream refusal](#one-writer-with-default-socket-settings)
and [kernel experiment](#protected-copy-slots-in-a-linux-guest) as
historical evidence.

## Matched release on Crunch

The Crunch release on 2026-12-30 was
`niltempus-9151749b60886c305c21`. The package pins Sophia
`089e79ad21308311f00298ea0669d73dd8039780`, Lom `b8e22f185`,
Bemenu `a2bc2ed97`, Focus `32202f621` and the C and Rust SDKs
`0a3bbc2` and `df5a3ce`. The public integration at `3fddbd2cf`
also includes the newer services contract, the operator tests
and the component plans. The operator uses the measured SDK pair.
The deployment checks compare all 91 sealed files, the five client
digests and the login configuration against the previous installation
after accounting for the release path.

| Artifact | SHA256 |
| --- | --- |
| Package inventory | `7382d9339be500153a12c453a6e5745a1d07071a85a6770e1f1f6d9c9aa197e6` |
| Session executable | `2ded7c145f413ca3492dd921c3e441f0db4fe1e1680274d732b9f643f1dcc2d0` |
| Intake executable | `29fe3f33af079ba765fcbe5c5456021913a94ac48dca42b22d451e2e6d9b9993` |
| Sorted store closure list | `70466c76d06d5db668b7cf595e2510321ba305373d547cd9007254731670b532` |

### Protected login on Crunch

The operator installed the measured release after voluntarily ending
the old session. The former desktop stayed installed and pinned for
rollback. A fresh login on tty7 ran the checked Session executable
on stock Linux 6.18.71_1. The profile kept its original settings and
used one output. The executable digest, release inventory, service,
launch limits, seat and observed process groups were checked separately
from the disposable tests.

Lom and Bemenu negotiated revision 19 at epochs 1 and 2 with no GPU
grant. The operator confirmed the calendar and launcher worked.
Session recorded 340 by 280 popout events and three launcher
presentations 64, 54 and 68 ms after their respective requests.
These are Session timestamps. They exclude keyboard delivery and do
not measure physical scanout latency.

The initial sample showed no native application processes. With the
operator's temporary permission, the installed agent started the three
applications by registered name. They ran together under the protected
launcher. Only the focused test window received Space. Each Colour
window changed all 981,948 pixels of its 946 by 1,038 content area.
After Focus returned from offscreen it changed 11,949 pixels inside
its window. The comparisons used Session's screen capture, excluded
the bar and kept only counts and bounds. They establish a visible
change in the composed image. They do not test the function keys.

| Live sample | Distinct writable sources | Locked read-only destinations | Helpers | Locked and pinned KiB each |
| --- | ---: | ---: | ---: | ---: |
| Bar and launcher | 2 | 6 | 2 | 24,576 |
| Both plus three applications | 5 | 12 | 5 | 47,592 |
| Rust Colour closed | 4 | 10 | 4 | 39,920 |
| Rust Colour opened again | 5 | 12 | 5 | 47,592 |
| Test windows closed | 2 | 6 | 2 | 24,576 |

The replacement used a fresh process, helper and leaf, changed the
same number of pixels and left the previous leaf empty. All four native
leaves ended empty without a limit event. The original two shell
processes and helpers remained. Access ended and the operator's other
windows stayed open. The local measurement inventory is
`physical/snapshot.sha256` under the qualification directory below,
SHA256 `67cddfc57148191e703aa65c8d5fb3cde24543022e4259d7eec69ebd6263cd33`.

### Scope of the Linux storage result

Use the live measurements together with the
[protected tests](#protected-launches-and-mixed-settlement-on-crunch),
[pressure checks](#packaged-pressure-tests) and the
[paired shell tests](7f77hzg1-which-shell-transfers-a-private-session-can-settle.md).
Each observation covers a different part of the host boundary.

* **SIZE_FIXED.** The [receiver](../../../crates/sophia-linux-peer/src/resident_pixels/linux/intake.rs)
  seals each extent. The [helper](../../../tools/probes/t461/linux/pull/intake.c)
  checks size, distinct files and seals before work. The two shell
  sources each had 4 MiB. Each native source had 3,927,792 bytes.
  None shared a backing identity with a Session destination.
* **PAGES_FIXED.** The receiver locks and
  [registers](../../../crates/sophia-linux-peer/src/resident_pixels/linux/pins.rs)
  the entire destination. Every sampled destination was fully resident,
  locked and excluded from forks and dumps. The measured locked and
  pinned totals matched at each sample.
* **READ_CANNOT_FAULT.** Display mappings were read-only. Only the
  isolated helper writes a selected spare and removes access before
  reporting completion. Fault and retained-reader tests covered a
  stalled or lost helper, source mutation and replacement. No live
  measurement read a helper's private address space or a client file.
* **PEER_CANNOT_BLOCK.** One outstanding loan, bounded copy and
  retirement deadlines and separate launch budgets isolate producer
  work from display reads. The sibling-window tests checked progress
  during a stalled read. The pressure tests checked refusal, continued
  service and recovery. They give no worst-case scheduling guarantee.

The source account keeps its debit when the last writer is uncertain.
Neither an empty leaf nor a return to the initial mapping count proves
the last alias disappeared. The result is limited to the protected
userspace path. It does not qualify the historical queue experiments,
a kernel module, untested hosts or a different release.

### What a clean logout must show

In the earlier guests both protected shell components reported failure
after the frontend stopped. Session closed their wires and killed their
inner processes. On normal logout, `13542720d` revokes service, sends
the pinned clients SIGTERM and gives them two seconds to exit. Faults
still take the immediate stop path. Check the actual exit of each client
between frontend shutdown and shell quiescence. Keep nonzero exits,
signal deaths and timeouts visible.

That change alone hid another problem. In six runs with four native
windows, the shell pair exited successfully but the guest subreaper
collected five other children per run. Those were the application
processes and the metadata broker. Killing the wrappers first lost
their waits. An empty group after cleanup did not identify who had
reaped the processes.

With `fac86bad9`, the supervisor stops the pinned application or broker
first and leaves Bubblewrap to collect its child. After the owner loop,
Session gives pending application retirements one shared three-second
deadline. A timeout records a failure and keeps the reservation.
The [packaged test](../../../tools/probes/t461/README.md#proving-recovery-on-a-packaged-desktop)
separates Session's descendants from the harness, reports any children
it has to reap, and checks the login group independently.

### When the lock wins the race

A submitted bar update can wait behind an unrelated flip. If a lock
cover reaches the output before that update enters the repaint queue,
Lom still needs a result while the display is locked. Waiting for unlock
can exceed the client's five-second deadline.

In `089e79ad2` the renderer reports the displaced update when the cover
actually reaches the output. Session matches the grant, output generation
and candidate and returns one cancellation. It retains the last shown
bar and its receipt without restoring the dismissed popout. If the
repaint was already queued and shown, the ordinary presentation stands.
The [Session regression](../../../crates/sophia-session/tests/support/component_reconnect/lock.rs)
checks both orders with simulated display completions and verifies the
receipt again after unlock.

### Bar, popouts and launcher in the assembled desktop

Two separate boots used the package's executables and registered store
closure, the stock Void 6.18.71_1 kernel, a virtual seat and guest
configuration. The real login uses the user's existing top bar and
clock. Only the guest ran the extra modules. The harness launched
Session directly. A separate fixed-entry login test checked the split
groups, missing delegation, migration and disposal with a stub seat.

* The first guest opened ten calendars and ten control centers. It
  handled two month changes, eighteen outside dismissals and two locks
  with a popout open. Each lock lasted at least thirteen seconds before
  the fixture supplied input. After each unlock, the original bar drew
  again and the original launcher reopened. Bemenu presented three
  openings in one process. The same two helpers appeared at each sample.
* The second guest used virtual audio devices and test providers.
  During sixty external volume changes the receiver accepted sixty
  popout updates and sixty-six bar updates. The output completed 126
  presentations during the interval. Pixel comparisons covered levels,
  mute, both directions of a device switch and three distinct clock
  readings. A further lock dismissed the volume popout. This run leaves
  the [earlier missed device switch](7f77hzg1-which-shell-transfers-a-private-session-can-settle.md#volume-and-clock-updates)
  unexplained.
* Both guests recorded Lom stopping on a signal, Bemenu returning
  zero, both shell exit records arriving before quiescence and no
  residual tasks. The virtual audio pollers joined before their
  daemons stopped.

### Replaying the packaged pressure workload

Only two of the first six consoles passed every check. Four observations illustrate
why a final zero exit code does not settle every question.

* The second boot reported 39 ms of keyboard dispatch lag. The original
  case-insensitive kernel fault check matched libinput's words
  `client bug`. Replaying the original bytes with `361eaa36d` reported
  the delay and passed the remaining checks. Thirty controls put a
  real fault on either side of the message or inside it. All failed
  as intended. A fresh Session-pressure boot passed the original test.
* In the third boot Hagia printed `remote=116` immediately before a
  shell exit on the same serial line. Both success strings appear,
  but the test requires two distinct records. Keep that failure.
* In the fifth boot C offered frame 9. The allocation publisher stopped,
  the client reported acceptance and the console recorded no matching
  return. The last recorded release was frame 8. No later reuse appeared.
  Neither process exit nor an empty cgroup establishes a release. Count
  the frame as unsettled. The log does not distinguish a lost reply from
  a client stopped before it could print the reply.
* In the sixth boot a focus cancellation cleared the first mark. The
  application acquired a second lease and processed Space, then drew
  and released a picture with one mark. The test required two. Keep
  the original refusal even though the process remained alive.

The unchanged checker passed five of six boots on the second series.
The remaining boot printed a 21 ms keyboard delay with its prefix on
a different line. The serial console again joined the window manager
diagnostic to a shell exit. Keep that run unverified. The same
startup-pressure scenario passed the first series. Every scenario
therefore has an independent pass, but neither six-boot series passed
in full. The console also carries Hagia's `remote=116` and occasional
client disconnects during teardown. Keep these separate from shell exits.

Even when an offscreen retry settles after the publisher stops, that is
no evidence of a visible recovery. A separate boot returned the original
C window to the viewport at (9, 33), changed its colour by keyboard and
matched the return of generation 10 and a subsequent software retirement
on that surface before shutdown. The client identities stayed stable.
The retirement event does not identify the exact frame.

Three standalone runs passed the original checks for Session pressure,
return to view and startup under Session pressure. Across the two
series and the standalone tests, ten of fifteen boots passed every
check. These ten recorded twenty admission refusals followed by
recovery, stable helpers, both shell exits and no adopted descendants.
The two separate shell guests also passed. The inventory of all
seventeen runs, checks, software and input digests is
`source461/mini-operator/paired-port/qualify/qualified4/qualification.sha256`
on Crunch, SHA256
`7152890f5e052ea251edca5ede30b3c2276b3ea1a588420d6d54b69c2f4ccb7f`.
Use the original consoles and results for both series. The independent
delay classification changes no deployment decision or recorded verdict.

## Packaged pressure tests

On 2026-12-30 the [disposable guest](../../../tools/probes/t461/README.md#proving-recovery-on-a-packaged-desktop)
ran on Crunch with stock Void Linux 6.18.71_1, virtio video and input,
the login memory and task limits, zero swap and a 1,280 MiB memory lock
limit. It used a seconds clock to make panel changes observable. The
guest launched the assembled Session directly, with a test policy and
the packaged Hagia, Lom, Bemenu, C and Rust Colour clients and Focus.
This covers the process and pixel paths inside the guest. The physical
seat, real login route and scanout on Crunch remain untested.

### Why launch admission alone failed

The first six boots used Sophia `18d5050fe` and desktop `438157180`.
Each refused a new launch before applications started and again with
three running. Fresh launches succeeded after relief. Yet the original
C window disappeared on all six runs after a fourth application opened.
On one run Lom restarted twice. The first checks had proved admission
recovery and missed a loss of continuity.

A window can hold both private pictures across a change in layout.
When a spare does not become available by the deadline, a waiting
offer now consumes its number and generation and receives a matching
cancellation and source return without a copy request. The same rule
applies under measured critical pressure. Both SDKs enforce that
order. The five clients coalesce redraws and retry after 500 ms.
A request already issued keeps its original deadline. A lost helper
cannot authorize source reuse.

### Helper faults and sibling windows

The focused `--pressed` test used the runtime from `18d5050fe` with
the new guest controls. Three boots throttled one helper. During the
stall a sibling on a separate budget completed all 24 draws in each
boot. The longest observed owner turn was 2 microseconds. The reader
kept its bytes across source rewrites and hole punching. No uncertain
copy was published or credited. Killing the helper woke the receiver.
If a deadline report was already queued it took priority over EOF.
The old datagram channel failed the death check. Eleven deliberate
changes to the test inputs or implementation failed their controls.

A separate run with `memory.high=0` on the shared intake group took
about four seconds to open a lane, and two of 24 neighbouring draws
took over 100 ms. A connection worker can still stall during helper
startup if the limit changes after admission. On the release source,
the same control took 2.07 seconds to open, with no missed neighbouring
draws on that run. A repeat of the isolated stall control also passed.
The shell prepares its helpers outside the display loop. A shared intake group cannot promise
independent scheduling. The matched login leaves this threshold at
`max`.

Three two-window guest runs at `300526c3b` used one authenticated
connection. Killing a helper during a read, stopping it past the
deadline and killing it before dispatch each ended only the affected
window. Its pull file became stale without returning the loan. Its
image kept its bytes and the exposed source stayed charged. The
sibling drew throughout and the same connection opened a replacement
window. With both destinations held, cancellation before the request
kept the sequence continuous. The next small damage caused a full
repair after a reader dropped. On `18d5050fe` the connection ended.
On `02eed2f3e` polling between the failure and retirement panicked.
The final code clears read interest before that poll.

Four independent guest boots also triggered the real admission
monitor with a spare destination. The test put the intake threshold
3% above current usage. That made the sample critical without an
actual throttle event. Offers 1 and 2 had succeeded. Offer 3 received
cancellation and return with no request. Offer 4 immediately after
relief did too. After 999–1,000 ms, offer 5 succeeded with full repair.
A separate shell transport test supplied the pressure decision and
checked the same waiting cancellation, generation consumption and
retry. Stopping and resuming an already issued copy under the same
decision preserved the deadline and the original source loan.

### Combined desktop and return to view

The release was `niltempus-6ab823efefd3fd1ffb67`. All 90 manifest
checks and all five client digest checks passed. The existing Crunch
native configuration passed the packaged CLI's config check. The
unprivileged login and verifier controls refused as expected. Keep
the released inputs distinct from the later test and evidence changes.

| Input | Signed revision |
| --- | --- |
| Sophia | `300526c3b1e7462685aa3f1a4cd5ea9a668426f4` |
| Desktop | `98987ddcc68e06f8d35f6d3c9cff54954e9f8da0` |
| C SDK | `b9d57f4e9116a8a26e9424a74a73092d965a0861` |
| Rust SDK | `5f6ba0ba720b7bab9ff478b7c8f0357dad4e4b20` |
| Lom | `b1729b2884bc029c54f758b2dad9600906eaa8a0` |
| Bemenu | `0890481a21c260d3ea5d0d3a9da1b12c220227a9` |
| Focus | `69e994532e66ea51c60a24a9fbc3f287514e77a0` |

Six boots alternated pressure on Session and on intake. Each lowered
`memory.high` to 4,096 bytes for five seconds before launching
applications and again with three running. All twelve attempted
launches were refused while the next process group was unused.
All twelve fresh attempts after recovery succeeded. Two boots also
began under a lower threshold. In both, the shell groups stayed
unused until recovery. Lom and Bemenu then started automatically.

The original checker accepted five runs. On boot 4 it treated the
initial normal observations while Session was still small as early
recovery. Both roles subsequently reported critical pressure before
the handshake. Neither returned to normal until relief. Replaying the
same six logs with ordering checked from the first pressure transition
accepted all six. Four inserted early recoveries failed the check.

In every boot the same Session, Hagia, Lom, Bemenu, three applications
and five helpers survived the busy desktop challenge. A fourth
application got its own helper. The C window received 34 cancellation
and release pairs over the six boots. The logs cannot distinguish a
cancellation before a request from one after it. In the first boot,
acceptance of frame 17 overlapped shutdown. Do not use that acceptance
as evidence that a visible window recovered.

In a seventh boot, the 626 × 758 original C window moved from
x = −1,263 to x = 9 on the 1,280 × 800 guest output. Focusing the
first column and pressing Space changed its colour. Frame 10 was
accepted and generation 10 returned. Session then recorded software
presentation retirement on the same surface. The original processes
and all six helpers were present before the allocation publisher
stopped. The retirement identifies the surface only. The
checker rejected six altered versions of this sequence.

All seven Sessions exited successfully and emptied the login group.
The shell components reported failure on shutdown after the transport
closed and Hagia reported a dispatch error. There was no premature
shell process exit. Do not claim graceful client shutdown, real OOM
survival or bounded latency from these runs. The helper death test
used an explicit kill. No test changed Crunch's installed login.

### Pressure evidence

Both [evidence directories](#evidence) contain the same 214 files in
`source461/native461x/pressure-proof-6ab823efefd3fd1ffb67/`.
The SHA-256 of `MANIFEST.sha256` is
`9360fc7d124768038b2c0d1bc71732040f11409091ab75fd12128cbe1610f807`.
Verify the files from that directory. The [replay instructions](../../../tools/probes/t461/README.md#proving-recovery-on-a-packaged-desktop)
also work with `pressure8/series7` and `pressure8/refocus7/1-focus` as
the inputs to `desktop_controls.py`.

* `pressure8/series6` preserves the failing runs. Compare
  `pressure8/original7.tsv` with `pressure8/rescored7.tsv` and
  `native461x/pressure7/replayed.log` for the startup ordering check.
* `native461x/verified7.log` ties the release manifest and private
  source revisions to the client bytes used in separate role guests.
  `native461x/pressure7` holds their logs, the helper tests and shell
  transport tests. The empty-test-filter log is a rejected stale build.
  The window fixture now checks the test inventory before booting.
* `runtime-pressure-w3p7-logs`, `window-failure-w3p7-logs` and
  `window-pressure-w3p7-logs` preserve the independent helper, failure
  and measured cancellation runs with their original checksums.

## Native release clients on Crunch

On 2026-12-30 the [native client guests](../../../tools/probes/t461/README.md#native-client-guests)
used the stock Void Linux 6.18.71_1 kernel. They exercised the protected
Session launcher, role login and the common 9P pixel file. Each role ran
in a separate diskless test. The tests supplied display completion.
They establish neither simultaneous desktop operation nor physical scanout.

* The C and Rust Colour applications and Focus each supplied a first
  540 × 352 image and a second 480 × 300 image after Configure. The
  owner checked the pixels and held an earlier reader across replacement.
  Each exposed source kept its 765,952-byte charge after process exit.
* Two protected Lom launches each produced two different 1920 × 24
  pictures using the seconds clock. The first stopped on a signal. The
  second lost its role connection. Closing the connection before stopping
  the whole group had left a child for PID 1 in an earlier run. Targeting
  the confined child lets its supervisor reap it. Check both the wait
  result and the empty leaf. Disconnect is a failure for the client.
* Bemenu drew the opening and a changed picture after text input. Two
  openings shared one process, launch group and source. A fresh process
  repeated the exercise. The same-output case preserves the open file,
  offer sequence and resource generations across dismissal.
* Cancellation before a request once advanced only the wire generation.
  The next offer then failed in the content store. The store now spends
  that generation too. Five helper checks cover cancellation before and
  after a request, stale offers, premature rebind and a missed deadline.
  A stalled copy cannot authorize source reuse.

The protected build selects the new file for both roles. Capacity stays
fixed at the initial window allocation, up to 4 MiB. A changed output,
scale or topology needs a new launcher binding. The desktop login tests
used a fixed stub. The [combined guest](#combined-desktop-and-return-to-view)
now covers helper and display-owner pressure. The [fresh login](#protected-login-on-crunch) followed those tests. The owner [retired the revision 10 comparison](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md#acceptance-of-the-native-release-2026-12-30).

## Protected launches and mixed settlement on Crunch

The [userspace decision](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md#userspace-intake-2026-12-30)
allows a trusted Session helper to read a fixed producer source during a
loan. On 2026-12-30 the [stock guest runners](../../../tools/probes/t461/README.md#stock-userspace-intake)
exercised both roles on Void Linux 6.18.71_1. All runs used diskless
guests on Crunch. The host configuration and installed desktop stayed
unchanged.

### Launch and peer identity

Session reserved one fresh cgroup v2 leaf before each launch. It placed
the wrapper before releasing the exec gate, then checked that the inner
process belonged to that leaf and to the expected protected launch.
Each leaf allowed six tasks, 32 MiB and no swap. The application guest
limited the whole group to 64 tasks and 512 MiB. Each shell guest group
allowed 32 tasks and 256 MiB. The guest supervisor kept the cgroup tree
outside the client mounts. A spent leaf could not serve a replacement.

The application path checked the live worker again before dispatch.
Retirement required the supervisor wait, the end of the worker and an
empty leaf with clean limit counters. A failed wait, a limit event or an
unresolved leaf keeps the application place occupied. No wait on the
Session owner thread retries a delayed cgroup update.

The first C peer failed before 9P startup. Its PID namespace hid the
Session PID. Both private SDKs now check the role stream against a
separate inherited launch stream before sending 9P requests. They check
the credentials and hold live process handles simultaneously. Hidden
PIDs require the same pidfs device and inode. The launch stream carries
no messages. The existing direct fixture still requires a visible PID.

### Exercise of both roles

Six authenticated window launches passed through the limited recipe
path. Of twelve offers, ten completed their copy, eight were selected
by the Engine queue and one completed copy was returned as cancelled
after a new Configure. Revocation prevented the other completed copy
from being published. Two intake helpers stopped during a loan. In the first
case a sibling answered a 9P version request, each protected SDK bar
delivered two frames and another application worker delivered two
images. The second stopped job expired under the original two-second
deadline. The owner observed that expiry 1,122 µs late and refused
publication. Each launch kept the previous reader alive across teardown.

For each SDK a separate run completed five protected launches. The
first three settled 120 frames alongside a partial window, 200 beside a
stalled peer and 50 beside a busy peer. The fourth exercised two
retained transactions and held the second image through exit. The fifth
killed the producer after the twentieth acceptance and checked that
image before releasing its last reader. Both SDKs reached the private
16 per component and 32 per Session source ceilings and the 64 MiB
byte limit using one real allocation and sibling reservations.
The checkers rejected 13 altered application logs and 12 altered shell
logs, including missing waits, wrong launch identities, premature
refunds and duplicate retirement rows.

### Settlement and source lifetime

The mixed test used the 9P export, its journal, the real helper and
resource store with a local producer, supplied login and supplied time.
It repeated the following twelve-offer distribution 80 times.

| Outcome | Attempts | Settlement |
| --- | ---: | --- |
| Accepted | 560 | Request, status and release |
| Stale generation or topology | 80 each | Refused before request |
| Cancelled while waiting | 80 | Cancelled status and release |
| Bad last pixel or expired helper | 80 each | Abort recorded, channel closed, no reusable release |

The owner acknowledged 2,000 journal records and reaped 240 helpers.
Another 120 full images at each of 1920 × 24 and 1920 × 512 matched
exactly, with 360 records at each size. The supplied clock in the mixed
test exercises settlement. The application run exercises real expiry.

### A slot was returned too early

A new check kept the producer receipt outstanding after the helper
exited and both images were disposed. The byte charge remained but
the source count fell to zero. The old code attached that count only
to the destinations. The fixed receiver shares one source slot between
both images and the writer obligation. A replacement at that point
now fails, even with a writable source still open. Receipt retirement
and final reader release can happen in either order.

In a separate run within the same test the owner deliberately lost one
receipt. The source and all display images were closed. The source
count stayed at one and the 188,416-byte debit became permanent. A
replacement needing that capacity failed with `LimitPermanent`.
The portable test covers both orders, with and without a receipt.

### A stopped writer above its memory threshold

A separate guest exercised the Runtime receiver at both sizes. A
trusted test process held a writable alias of the actual source. It
touched 9 MiB in a group with an 8 MiB high threshold, a 32 MiB hard
limit and no swap. It removed and rewrote the last page, then stopped.
The owner required both a new kernel high event and a current charge
above the threshold. The first image stayed byte-exact and a full
second read produced the expected change within two seconds while the
writer remained stopped.

| Size | New high events | Group bytes at stop | Source bytes still charged after helper and readers |
| --- | ---: | ---: | ---: |
| 1920 × 24 | 119 | 9,957,376 | 188,416 |
| 1920 × 512 | 136 | 10,072,064 | 3,936,256 |

A replacement that needed one byte of the occupied allowance failed.
The owner killed and waited for that exact child, checked that its group
had no tasks and still observed the debit until it retired the receipt.
The run recorded no hard limit or out-of-memory event. The separate
load group put pressure on the producer. The display owner and helper
were in their own groups. This run did not stress the whole machine or
measure every source operation a general application could perform.
The checker rejected 16 changed logs covering both sizes, including
missing pressure events, missing charges and repeated records.

### Scope of the result

The guest exercises real protected launches and a finite set of
cooperating test programs. The application uses a Rust test client.
The SDK window checks cover the records. The shell login policy and
renderer are supplied. No physical presentation was measured. These
checks do not establish the cost or final lifetime of every alias a
general client might create. The empty groups and final fixture
balances cannot prove physical memory reclamation. Keep the host
admission gate closed pending the [storage checks](#what-the-backing-controls-establish)
under pressure and an enforceable policy for outstanding references.
The earlier [CPU samples](#receiver-cpu-samples) still show a higher
receiver cost. No timing comparison used these protected runs.

### Reproducing the protected runs

Use the [stock runner commands](../../../tools/probes/t461/README.md#stock-userspace-intake)
from this change with C SDK `1b2721d` and Rust SDK `2e819ef`. The two
portable runs passed 34 checks each on arm64 macOS and x86-64 Linux.
The following SHA-256 digests identify the protected binaries and
the logs retained under `source461/settle461` on Crunch. The red log
captures the early source refund before the fix.

```text
45918d60a9e4a6677ed67decbb6861297be56c3976d11a82d74f86cf39b04be3  pull-c
753d8e34eca94ef1f617eb45911845ff3cefe455b6319ba6d73f5d07d03af46f  pull-rs
b369582346b907f520b27f973b25ea0f2fa7e609e25a6091878074bc1f468140  sophia-intake
a5c3c3762dafabf9729e84d4d71d2a02041d07c59fe1737939ef943ec7cd34e0  joint.log
5d9049fdc845a91a7c73ab7e77111ec902c93716f632050f32e48d08bccd7927  shell.log
f94aab5583c2ae6e9f13a4cf3a3c550e4c10f91a99619a5e455cc30bedddc027  mixed.log
1710eac7ef4cb546d4bfc64d5550c1f5f4b8b76fe4680df03e3f1b8a993edb39  mixed-red2.log
e783241a9e3a004bfe5f21e3db5332b1761cdf29126bac7b6058910d97e6aab9  pressure.log
```

## Installed baseline on Crunch

On 2026-12-30 the manifest at
`/opt/sophia-niltempus-desktop/current/manifest` named release
`niltempus-97eb2e49fa752fb7cf29`, Sophia `487a029e2` and integration
`71b226754`. The previous release link was intact. The installed
desktop profile selected Lom for the bar with direct GPU access,
Bemenu for the application launcher and the native commands
`sophia-colour-c`, `sophia-colour-rs` and `sophia-focus-demo`.
The new helper was absent from the release and from its current
development path at `/usr/bin/sophia-intake`.

In Sophia `3f5009ce2`, the protected shell selection still requires a
test build. Only the test dispatcher selects the window pull grant.
The SDK peers exercise a fixed panel. The private window example uses
a frame below the 4 MiB status limit. A full 1920 × 1080 BGRA frame
requires 8,294,400 bytes. Production admission must cover real window
sizes or explicitly refuse them. The guest memory lock allowance was
local to the test. No login package or live process was changed.

## Stock userspace intake on Crunch

On 2026-12-30 the window dispatcher and both SDK bar producers exercised
[the common 9P file](../../sophia-pixel-pull-v1.md) in disposable x86-64
guests on Crunch. The [runners](../../../tools/probes/t461/README.md#stock-userspace-intake)
used the stock Void 6.18.71_1 image, no extra module and increased memory
lock limits inside the guests only. The tests selected private revision
19 explicitly. No installed grant or SDK default changed.

The roles share discovery, offer, request, ResourceStatus and return.
Window responses use the per-window file. Shell responses keep their
place in the single role journal. Each producer receives one fixed
source, inherited at launch for the bar or sent once on the authenticated
image channel for the window. The latter must match the discovery read
on 9P. All per-frame messages go through 9P. Only the trusted Session
helper receives the private copy request. One full 1920 × 512 image
takes one job and four positioned reads directly into an unused image.
There is no full-frame intermediate buffer or per-chunk handoff.

### Applications and shell overlap

Six protected launches authenticated through the application dispatcher.
The first trial exposed discovery too early. Now the window export waits
for the first Configure acknowledgment, rejects an earlier attempt and
hides the old ring and frames files. A new Configure can supersede the
old serial even when the extent stays the same. The owner checks live
admission, window, grant and serial again at publication.

| Second offer | Result after the first accepted image |
| --- | --- |
| Current | Accepted and returned, with the new Configure serial |
| Superseded | Copy completed, cancelled status and return, previous image kept |
| Revoked | Copy completed, no publication or reusable return |
| Interrupted | Helper stopped, other clients progressed, owner cancelled |
| Neighbour | Two images accepted and returned while the interrupted helper stayed stopped |
| Silent | Helper stopped, original two-second limit expired, no publication |

Ten of twelve copies completed. The owner selected eight images for
display. Eight accepted loans and one cancellation reached a return.
The other three channels closed without granting reuse. In the last
replay the owner observed the two-second expiry 8,545 µs late and
refused publication. During the stop
the same worker answered a sibling 9P version request. The C and Rust
shell peers each completed two frames in turn and returned their charges.
A separately authenticated neighbour used another worker and shared
application budget. The trial supplies display selection and separate
role owners. It establishes neither physical presentation nor fairness
between two drawing clients on one worker.

The application guest capped the enclosing group at 512 MiB and 64 tasks,
the owner at 256 MiB and 24 tasks and each producer at 32 MiB and six
tasks, with swap disabled. Each 3,932,160-byte source and each of two
destinations cost 3,936,256 bytes in the image account. The three charges
totalled 11,808,768 bytes. Each held reader kept one image charged through
helper and producer retirement. Each leaf ended empty and each image
account returned to zero. A supervised fixture handoff and an empty leaf
cannot prove the absence of external aliases in a general launch.

### Shell checks

The second guest ran each SDK independently under a fresh aggregate
256 MiB, 32-task limit with swap disabled. Each completed 120 frames
beside a partial window, 200 beside a stalled peer and 50 beside a busy
peer. Two retained transactions presented in the fixture and the
predecessor retired. A frame-two reader verified the bytes after the
connection and helper exited. The final reader release returned the
remaining charge. With one real grant and reserved sibling capacity the
test reached 16 sources per component, 32 across Session and 64 MiB.
An excess reservation failed. Closing before negotiation recovered the
unarmed reservation without requiring a replacement.

A separate run killed each SDK child after the twentieth acceptance.
After helper exit, keeping the source receipt and frame 20 outstanding
cost 376,832 bytes. Retiring the producer receipt left 188,416 bytes.
Dropping the last reader restored zero. The shell launcher and renderer
are fixtures. The real SDK producers exercised the shell transport.
Both SDKs checked both roles' records against the same examples. The
protected window program was a Rust test client.

### What the backing controls establish

| Requirement | Passing controls in the stock guest | Still required for host admission |
| --- | --- | --- |
| SIZE_FIXED | Fixed source and two size-sealed destinations. One byte short failed before admission. | Enforce all grants, replacements, source aliases and helper inventory in the ordinary launcher. |
| PAGES_FIXED | Preallocated, locked and registered destinations. An unregistered destination failed setup. | Qualify residency and all mapping rights through teardown under host pressure. |
| READ_CANNOT_FAULT | The owner reads a private, read-only mapping. A held image refused reuse. Source rewrites and hole punching left accepted bytes intact. | Verify isolation and final alias lifetime for ordinary same-user launches. Audit every display read under pressure. |
| PEER_CANNOT_BLOCK | A stopped helper left a neighbour runnable. Timeout or cancellation withheld the new image. Injected short reads and expiry failed the job. | Bound launcher work and fault delays, including a stuck helper, abandoned debt and all replacement attempts. |

The helper has one outstanding job, disables write access before reporting
completion and cannot authorize publication. The owner checks the report
and keeps uncertain work charged. Reaping the helper and retiring the
producer are separate events. The rewrite test exercised concurrent source
mutation. It did not establish all possible fault timings. No other OS
has run the native intake checks. The 33 portable checks passed on
arm64 macOS and x86-64 Linux. They include both record examples and
the stale-identity and legacy-profile refusals.

### Receiver CPU samples

These earlier receiver-only samples predate the joined application file.
Each row used 120 warm frames and 2,000 measured frames at width 1920.
Values are microseconds of CPU per measured frame. Revision 10 counts
its ring worker. Pull counts the dispatch-through-publication owner
thread and the helper group. Neither column measures end-to-end 9P,
client drawing or physical display latency.

| Height | Pacing | Revision 10 | Pull |
| ---: | --- | ---: | ---: |
| 24 | Burst | 19.701 | 52.226 |
| 24 | 60 Hz | 31.895 | 113.071 |
| 512 | Burst | 417.991 | 809.199 |
| 512 | 60 Hz | 486.975 | 1068.085 |

All 8,000 measured pull images matched. The paced samples had zero
missed deadlines. Each of four one-second idle observations recorded
zero readiness wakes and zero helper CPU. Pull used more CPU in all four
samples. The seven baseline workload checks included the 960-offer mixed
settlement run. The [later settlement run](#settlement-and-source-lifetime)
checks the corresponding one-loan outcomes. The CPU samples establish
no parity claim.

### Reproduction inputs

The shared profile is at Sophia `b04db9107`, C SDK `8dee2651` and Rust
SDK `32aa5d49`. The Sophia implementation and guest scripts accompany
this entry. The guest executables had the following SHA-256 digests.

```text
5de45ea643d3c3fe73913c527dabcdd65767abe2ba5370988d82c76d6ccba448  pull-c
0411390e6077a9a32e5e88c54bed0747a25f5bc1136b6186c9bc05c0610b2bdf  pull-rs
b369582346b907f520b27f973b25ea0f2fa7e609e25a6091878074bc1f468140  sophia-intake
```

The retained Crunch transcripts under `source461/pull461` have these
SHA-256 digests. Each runner checks its own guest transcript. New logs
will differ in process IDs and timestamps.

```text
69668ff8e6ae11ad512983067f21710ddcc279ecaf8046f6ace8989b25401f6f  joint-stock.log
d881c3afb2f80c08f65de0e08e9e53f127043a26e2daa2464271a9ad67a04ba5  shell-final.log
83fbe0cb2d430b4fb3d04d200d1a449683070cc5d1c130f9c4aaf7051c7659a2  rt-stock.log
eb9b813c3945cff3d3c0de3017dee695a48f7a28f3136ad13b87c7999edfd75d  ring.log
e3a446f90b90d69fc76f086f660c4e1eb076c9724e72a404723cb6e66d8eb3cd  24.log
a56c63346b963b771d885e8408f020acb6da500320ef348b71611b9c6dc0224b  512.log
```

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

The same sources ran at `17f29a658`. Sophia's eight
`shared_pixel_memory_contract` checks passed, including the altered-code
and missing-row controls. On Linux and macOS the SDK's `SourceLayout`
and the wire codec's `RingGeometry` agreed on all 35 layouts, every slot
offset and the first invalid slot. They admitted 17 and refused 18.
Adding one byte to the expected `hd-two` extent total failed the comparison.

| Host | Rust SDK tests passed | C checks | Private transfers to the Rust owner |
| --- | ---: | --- | --- |
| Linux 6.18.71_1 x86-64, Crunch | 301 | Codec, storage, writer and positioned reads | 8 with each client, also 8 each in the smaller locked trial |
| macOS 27.3.1 arm64, Mini | 300 | Codec, storage and expected Linux import and writer refusals | 8 with each client |
| FreeBSD 15.2 amd64, QEMU | 291 on each of two boots | Codec, layout, capability and import and writer refusals | 8 with each client on both boots |
| PureDarwin 25.5.0 arm64, QEMU | 300 | Codec, storage and expected Linux import and writer refusals | 8 with each client |

The Rust counts cover `sophia-shared-memory` and `sophia-shell-protocol`.
FreeBSD omits nine custody tests compiled only for Linux and macOS.
The C storage check returns after layout and capabilities when rings are
unavailable. A refusal confirms a closed gate. The guest binaries executed
on the named kernels. Neither guest supplied physical acceptance.

The C codec accepted 254 and rejected 1,501 shared records. It checked
35 layouts, 86 admission cases and 245 application version 2 rows.
On all four systems both SDKs accepted the original tables. Adding one
byte to the expected total for `hd-two` or the image size for `full-hd`
in separate copies made both report the changed row. Each change also
tripped Rust's check on the number of refusals. The fault table matched
byte for byte. We did not inject every listed host fault.

### Session-owned transfer

The [storage boundary](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md)
is the destination. Session reserves two images, chooses the slice for
each receive and keeps the displayed one private through its final reader.
The client gets a request for bytes and no handle to either destination.
The earlier six-test trial covered 1080p and 4K. The expanded trial on
each host exercised the same two independent clients, 16 receiver tests
and two sender tests. It used the pinned 9P clients, a private file,
a separate byte stream and supplied admission and queue allowances.

| Private case | Expected result for both C and Rust |
| --- | --- |
| Valid offer | The owner checks the 32-byte offer and returns a 32-byte request naming the frame, rectangle and payload length. |
| Complete frame | A 16-byte prefix precedes the requested rows. Only a complete, checked image gets a receipt. Compare every pixel and the previous reader. |
| Partial update | Fill both destinations first. Check the union of damage, an empty update and repair after a lost baseline. |
| Denied or interrupted | Refuse the unauthorized attach. Seven prefix bytes followed by EOF fail the transfer and preserve the previous image. |
| Held reader | Refuse reuse through the last clone. Its release wakes the owner without another offer. |

The last row exercises the owner in both suites. The peers use a private
test encoding. The review found no existing public capability for this
exchange. A ring-mapped reply would falsely assert a handle transfer.
Keep the test prefix, receipt and fixture errors private. A future public
change needs a distinct capability, error mapping and shared vectors in
both SDKs before negotiation. No published word or revision changed.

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

## Four guarantees at the Session destination

The [minimum controls](../plans/xzv9dytc-keep-display-pixels-in-session-owned-storage.md#evidence-before-enabling-a-host)
ran on each system. A short budget failed before allocation, an incomplete
backing receipt prevented publication, a reader blocked reuse and a second
stream published eight frames while the first withheld a suffix. The
stalled frame expired. These are fixture results.

| Host | SIZE_FIXED | PAGES_FIXED | READ_CANNOT_FAULT | PEER_CANNOT_BLOCK |
| --- | --- | --- | --- | --- |
| Linux | Two native extents checked. Full capability inventory open. | Small pairs passed at 1 MiB. Panel replacement passed in an isolated 16 MiB process. | Last reader retained the bytes. Native fault and alias coverage incomplete. | Independent progress passed. The proposed queue bound failed. |
| FreeBSD guest | Supplied extent checked. Resident adapter refused. | No native adapter | Supplied reader lifetime only | Progress control passed. Native queue and scheduling bounds unproved. |
| macOS | Supplied extent checked. Resident adapter refused. | No native adapter | Supplied reader lifetime only | Progress control passed. Native queue and scheduling bounds unproved. |
| PureDarwin guest | Supplied extent checked. Resident adapter refused. | No native adapter | Supplied reader lifetime only | Progress control passed. Native queue and scheduling bounds unproved. |

Crunch kept its original 1 MiB lock limit. With either client, a
384 × 256 window locked 786,432 bytes for two destinations. After owner
shutdown the reader kept 393,216 locked bytes and one image debit. Its
last drop and the disposal worker returned both counters to baseline.
A pair needing two 768 KiB locks failed without a residual charge.
The queue allowance in this trial was supplied separately.

The Linux panel plan charges the greater of 128 KiB and the receiver's
`SO_RCVBUF`. On three isolated Unix streams that was 212,992 bytes.
Before the first read, the default sender queued 212,992 bytes, a smaller
sender queued 65,536 and a larger sender queued 507,904. The receiver
drained and verified every byte after sender close. Changing only the
sender option exceeded the proposed allowance by **294,912 payload bytes**.
This disproves a bound based on the local option. It gives no upper bound
on kernel memory or scheduling delays. No production grant was used.

## Two-message queues on Crunch

**Reject this carrier for t461.** The proposed limit of two messages
bounds waiting payload. Session cannot yet account for all copies in
progress or detect when the last writer gives up the queue. Keep
`PEER_CANNOT_BLOCK` open.

On Linux 6.18.71_1, the [software probe](../../../tools/probes/t461/README.md)
opened separate read and write descriptions for each of two queues,
removed the names and handed the writers to separate children across
exec. Test sockets carried barriers. Neither child used the protected
launcher. No display or 9P grant took part. The probe receives into
8,192 bytes of scratch space before copying into the candidate image.
The barrier tells the test when to check the short frame. Production
still needs direct placement and its own deadline.

| Control | Observed |
| --- | --- |
| Full queue | Two 8,192-byte messages fit. An extra byte got `EAGAIN`. A message of 8,193 bytes got `EMSGSIZE`. |
| Duplicate writer | The child cleared its own nonblocking flag. The reader stayed nonblocking. A third full send reached its 200 ms deadline with two messages still queued. |
| Independent queue while the first stayed full | The receiver checked 1920 × 24 in 23 turns and 1920 × 512 in 481. Each turn read one message. The 16-byte prefix counts in both totals. |
| Incomplete third frame | The receiver got 184,335 of 184,336 bytes and retained frame two. |
| Two separate corruptions of frame two | A wrong length and a changed last byte each caused exit 3 and retained frame one. |
| First queue drained and reader closed | The surviving writer sent another 8,192 bytes. |

A second probe lowered only its children's message quota. With the user
account otherwise free, creation failed at 16,575 bytes and succeeded
at 16,576. An empty, unlinked queue held by a duplicate writer prevented
another creation at 16,576. Closing that writer restored headroom. A
second run reproduced the same log. This measures a creation debit
against the user's 819,200-byte allowance. The
[Linux quota calculation](https://github.com/gregkh/linux/blob/v6.18.71/ipc/mqueue.c#L365-L384)
accounts for 16,384 bytes of payload and 192 bytes of metadata here.
It gives no measurement of peak kernel allocation or physical release.

In upstream Linux 6.18.71 the [send path](https://github.com/gregkh/linux/blob/v6.18.71/ipc/mqueue.c#L1107-L1150)
[allocates and copies the message](https://github.com/gregkh/linux/blob/v6.18.71/ipc/msgutil.c#L98-L121)
before checking for a full queue, even on a nonblocking send. A blocked
sender can keep that copy while waiting. Two queued messages plus one
such sender account for 24,576 payload bytes in this model. This is an
inference from the source. The probe observed the timeout and queue
depth. The [receive path](https://github.com/gregkh/linux/blob/v6.18.71/ipc/mqueue.c#L1240-L1261)
can refill the queue before it finishes copying and freeing the message
it just removed. Receiver scratch, allocator costs and open references
also need funding.

The launch review found no per-launch limit on simultaneous senders.
Launch slots, window counts and shell source counts constrain different
resources. A single writer passed at `Startup::advance` before
`ProtectedSpawn` can acquire aliases. Revocation must stop Session
consumption independently. Before reconsidering this path, enforce a
bound on concurrent calls and writer inheritance, fund the whole cost
before handoff and prove final release or keep the charge. Native
scheduling and progress under pressure remain unverified.

## One confined sender per queue

**2026-12-29, Crunch.** In a private Linux experiment the Runtime
receiver could keep the queue charge until it had closed the reader
and reaped the one permitted writer. The result depends on a trusted
bootstrap that can do very little. The [rejection above](#two-message-queues-on-crunch)
still applies to general clients.

The [runner](../../../tools/probes/t461/README.md#confined-queue-writers)
put the owner and its children in a fresh IPC namespace before queue
creation. Each queue had two slots of 8,192 bytes. The owner opened a
nonblocking reader and a separate blocking writer, removed the name and
passed the writer to a static child. It reserved the queue and both
images before creating the queue and registered both destinations
before handing off the writer.

Each child closed surplus descriptors and installed a filter allowing
only reads, synchronous message sends and exit. Before the ready marker,
the child verified that duplication, reading descriptor flags and
querying its PID were refused. After the marker the owner checked one
thread, descriptors 0 and 1 only, no new privileges and an active filter
through procfs. One thread can have at most one synchronous send in
progress. No child could start another thread or pass on the writer
under this filter. Only the trusted test bootstrap ran before it.

The two independent receivers used 1920 × 24 BGRA frames. Each new
frame took 23 successful message reads. Both held real registered
destinations under the ordinary 1 MiB lock limit. The fixture allowed
65,536 bytes per queue and charged 188,416 bytes per image. It measured
the following balances in bytes.

| Event | Panel | Window | Total |
| --- | ---: | ---: | ---: |
| Both funded | 442,368 | 442,368 | 884,736 |
| Panel revoked, old image still held, writer still alive | 253,952 | 442,368 | 696,320 |
| Panel writer reaped, same image held | 188,416 | 442,368 | 630,784 |
| Last panel reader dropped | 0 | 442,368 | 442,368 |
| Replacement panel writer exited, reader still open | 442,368 | 442,368 | 884,736 |
| Replacement closed, window retired without a confirmed wait | 0 | 65,536 | 65,536 |

The first panel kept frame one while frame two filled its queue. The
window published eight exact frames with the panel still full and a
ninth after revocation. The panel refused a reservation of 188,417
bytes, one more than its remaining balance. The same request succeeded
after the test confirmed the writer's death by `SIGKILL`, while the old
image was still readable. A repeated retirement check gave no second
refund. The replacement exited normally before the local reader closed.
In both orders the two-queue quota excluded a third creation until the
remaining end closed.

Window frame ten lacked the last byte. Publication failed and a supplied
clock reached the deadline. The reader still saw frame nine. After its
release the owner deliberately abandoned the wait receipt. The fixture
kept the queue debit permanently against the grant, launch entry and
parent. A fresh grant under that entry could no longer spend the full
limit. The panel could still spend its own allowance. Independent test
cleanup reaped the child and restored both kernel creation slots. This
last case models a missing receipt, without inducing a wait failure.

Ten repeat runs gave the same balances. Three altered runs had to fail.
Room for a third queue invalidated the quota check. A changed frame
number and invalid premultiplication reached `WrongTransfer` and
`Format` respectively.

### What remains open

The payload calculation for each confined lane must allow two queued
messages, one send and one receive in progress. That is up to 32,768
bytes before metadata, allocator rounding, open references and the
8,192-byte receiver buffer. The test observed full queues. It did not
measure a blocked third send or a peak kernel allocation. The 65,536-byte
allowance remains a test input. The application and shell accounts here
share an artificial parent to exercise contention.

The test uses `Command`, two fixed targets, a synthetic grant and a
command pipe. No ordinary SDK can run under this four-call filter. The
real protected launcher must establish equivalent bounds before client
code runs, including any aliases in wrappers and concurrent calls from
a multithreaded client. The authenticated 9P dispatcher, direct receipt
into the private image, native scheduling under pressure, presentation
and both SDKs still need evidence on a qualifying path. There is no
change to revision 18 or to host admission.

See `source461/bounded461/` in the [evidence directories](#evidence).
The final isolated run is in `script-third.log`, repetitions in
`repeat.log` and altered runs in `controls.log`. Verify
`bounded461/proof.sha256` from `source461/`. The source patch applies to
Sophia `3cc6f0bd8`.

## Portable queue accounting

On 2026-12-29 the [same 22 tests](../../../tools/probes/t461/README.md#portable-queue-accounting-and-receiver)
passed on four systems. The logs agree on every test name.

| System | Execution | Budget and retirement | Receiver with supplied storage |
| --- | --- | --- | --- |
| Linux on Crunch | Native x86-64 | 6/6 | 16/16 |
| macOS on Mini | Native arm64 | 6/6 | 16/16 |
| FreeBSD 15.2 | Guest on Mini, cross-built for amd64 | 6/6 | 16/16 |
| PureDarwin | Guest on Mini, same arm64 executable as macOS | 6/6 | 16/16 |

The shared code charges each queue once. While setup stays local,
rollback returns its allowance. Before passing a writer to a client,
the host takes a single obligation to account for every writer.
The last local reference and the host's confirmation can arrive in
either order. Both are necessary to return the allowance. Losing
the confirmation leaves a lasting debit in the grant, launch entry
and parent. Other image storage can still return its own credit.

On Mini the tests rejected four altered builds that returned credit
early, reused the writer, ignored retirement or accepted a second use
of the original debit. See `owner-controls.log`.

The confined Linux test exercises the handoff. The other platforms
exercise the same accounting with supplied outcomes. Each port still
needs to bound its transport and establish when the last writer is
gone. A successful close or an empty process group alone cannot
establish that. No host gains admission from these checks.

The harness links the Runtime library and compiles the budget and
queue unit tests separately. On Mini the full Runtime test build
stopped in the existing `sophia-isb` dependency on Linux memory file
seals and `LinuxDontFork`. The macOS and FreeBSD library builds each
reported 15 warnings. The standalone test driver built with warnings
denied. See `hosts.log`, `mini-prod.log`, `linux-prod.log`,
`bsd/portable.serial` and `pure.serial` in the records below.

## Linux guest launch limits

The [disposable guest](../../../tools/probes/t461/README.md#linux-guest-launch-limits)
used Crunch's Linux 6.18.71_1 kernel. Its common cgroup allowed 128
tasks and 512 MiB. The Session group allowed 64 tasks and 384 MiB.
Each new SDK group allowed four tasks and 32 MiB. All disabled swap.
Session and the SDKs ran as an ordinary user with a 1 MiB lock limit.
These are guest test settings. The application ceilings and host
configuration did not change.

Before each SDK exec, guest init checked the launcher's parent,
placed the single-threaded stub in an empty group and read back the
limits and membership. Init then checked the executable and membership
of that same PID. The Session test waited for a successful child exit.
Init required an empty group before accepting the next launch.

Two boots of the final build each passed eight cases with 16 SDK
launches. Both C and Rust used revision 18 with supplied and registered
destinations. Each combination ran 120 frames beside a partial window,
200 beside a stalled panel, 50 beside a busy panel and two retained
frame transactions with a predecessor release. The window, time and
renderer callbacks came from the fixture. The SDKs used the existing
9P role and Unix pixel stream. The test launcher bypassed protected
application startup.

In `final.log` every C group peaked at one task and every Rust group
at two. No SDK group hit its task or memory limit. After each group
emptied, `memory.current` still read 208,896 to 684,032 bytes.
The sampled `sock` counter stayed at zero. Neither counter isolates
all transport allocations or proves the final release. The parent
and Session peaks accumulate across cases within a boot.

A separate control in each boot admitted four tasks and refused a
fifth with `EAGAIN`. Four senders transferred 32,768 bytes through a
two-message POSIX queue. The receiver waited for a full queue before
draining it. No SDK used this queue. This bounds the number of tasks
in this control. Costs of concurrent calls, kernel allocations and
outstanding references still need a bound for the chosen carrier.

Both machines keep `source461/cg461/` under the [evidence directories](#evidence).
Verify `cg461/proof.sha256` from `source461/`. The patch applies to
Sophia `641f11072`. See `final.log`, `repeat.log` and `summary.log`.
The verifier refused 12 altered logs. Earlier packaging attempts
missed a library path. Rehearsals included a cached build and
interleaved serial output. Only the final two boots used the rebuilt
executables and separate test output.

## Known writer copies

On 2026-12-29 the [portable runner](../../../tools/probes/t461/README.md#portable-queue-accounting-and-receiver)
passed the same 27 tests on Linux and macOS and in the FreeBSD 15.2
and PureDarwin guests. Eight cover accounting and nineteen cover the
receiver. PureDarwin used the exact executable that ran on Mini.

The private test owner declares a writer limit before its first
handoff. It takes one obligation before exposing a writer and another
before making each copy. Each confirmation frees one place. Losing a
confirmation leaves its place occupied. The original queue allowance
stays charged once, through the last local reference and all the
obligations. An unconfirmed balance becomes a lasting debit. No host
can infer the number of copies just by counting these obligations.
Only the test owner uses this interface.

Two owners raced for the last place. Exactly one got it. An abandoned
copy kept the grant from funding a replacement. With a Unix stream, a
second writer began a partial frame after the first writer closed.
The frame expired and a held reader still saw the first picture.
After receiver teardown the last writer and reader each kept their
own charge. A separate case observed EOF after a write shutdown with
both descriptors still open. The owner refused late registration and
retained the debit when the last receipt went missing. Five deliberately
changed builds each failed the relevant controls.

### Confined Linux writers

On Crunch the [confined test](../../../tools/probes/t461/README.md#confined-queue-writers)
passed a copy of the panel writer to a second child. Both sent the
ready marker through the same POSIX queue. The window still advanced
while the panel queue was full. The owner revoked the panel and
reaped the original child. A third queue still failed to open.
The panel account held 253,952 bytes, including 65,536 for the queue.
Only after the other child exited could a replacement use that
allowance. The held image kept 188,416 bytes through its last read.
The window's missing receipt left its own 65,536 bytes charged.

Ten repetitions gave the same balances. The children ran the same
restricted bootstrap as the
[earlier test](#one-confined-sender-per-queue). The host controlled
every initial descriptor and the children could not create copies
under that filter. The allowance is a fixture value. This test does
not establish a kernel memory ceiling for ordinary clients.

### A surviving writer outside the first cgroup

Two boots of the [private Linux guest](../../../tools/probes/t461/README.md#linux-guest-launch-limits)
used one Unix stream pair per write size. Each writer process ran
as an ordinary user in its own one-task, 32 MiB cgroup outside the
SDK subtree. The owner deliberately gave each process a copy of the
same endpoint. The first filled the nonblocking stream until
`EAGAIN`. Neither group needed any additional task.

| Write size | Receiver setting | Sender setting | Unread payload verified after first exit |
| ---: | ---: | ---: | ---: |
| 1 byte | 212,992 | 524,288 | 683 bytes |
| 8,192 bytes | 212,992 | 524,288 | 483,328 bytes |

The owner waited for the original process and its empty group before
draining every byte. The second process then sent a fresh marker and
shut down writing. The owner observed EOF while that process still
lived. A launcher must account for all holders, including any outside
the first group. Keep the transport gate closed. The larger payload
alone exceeds the receiver setting by 270,336 bytes. The smaller
payload gives no upper bound on the overhead of individual writes.
The sampled memory counters cover the processes and their work.
They cannot isolate all transport costs.

Each boot also passed the separate four-task control, eight Session
cases and sixteen SDK launches on the existing revision 18 stream.
The SDKs did not run in the two-process control. The SDK launcher and
display remain fixtures. The verifier refused 21 altered logs.

See `source461/carrier461/` on both machines under [Evidence](#evidence).
Verify `carrier461/proof.sha256` from `source461/`. The patch applies
to Sophia `7b7bc55a3`. See `hosts.log`, `owner-controls.log`,
`isolated.log`, `final.log`, `repeat.log` and `summary.log`. The
rehearsal in `trial.log` used older Session executables and is excluded.

### One writer with default socket settings

**Reject the revision 18 stream for protected admission on this host.**
The payload alone exceeded the private resident owner's allowance by
16,384 bytes. A larger allowance based on the sender's counter still
leaves costs outside the account.

Two fresh [guest boots](../../../tools/probes/t461/README.md#linux-guest-launch-limits)
used the same Crunch x86-64 kernel and configuration, Linux 6.18.71_1.
One ordinary task in a fresh 32 MiB group created the writer after
entering the group. The observer matched the resident listener's
pathname form, backlog zero and disabled descriptor reception.
Both buffer settings stayed at 212,992 bytes. No writer was copied.

In one run per write size the observer waited to accept until after
writer exit. In the other it accepted and checked for an empty stream
before letting the writer start. Each writer stopped at `EAGAIN`.
The observer waited for exit and an empty group before checking the
peer identity, unread count, every payload byte and EOF. Both orders
gave the same results on both boots.

| Write bytes | Writes | Payload after exit | Sender TIOCOUTQ before exit |
| ---: | ---: | ---: | ---: |
| 1 | 278 | 278 | 213,504 |
| 8,192 | 24 | 196,608 | 215,040 |
| 32,768 | 7 | 229,376 | 234,752 |

The observer drained early bytes to count them. Session refuses bytes
already visible at accept. The controls tested the cost of the channel
before applying any 9P policy. The separate eight Session cases and
sixteen SDK launches passed on each boot with their fixture launcher.
They supply no protected launch receipt.

#### What the counter covers

The installed image and configuration matched Void's kernel and header
packages at `linux6.18:db92b087d03`. The [package recipe](https://github.com/void-linux/void-packages/blob/db92b087d03/srcpkgs/linux6.18/template)
pins the 6.18 source and the 6.18.71 patch. The four packaging patches
touch build tools. The type sizes came from the image's own BTF.

For ordinary copied writes, `net/core/sock.c` checks the current sender
counter before allocating the next buffer in `sock_alloc_send_pskb`.
The three writes above cost 768, 8,960 and 33,536 counter bytes each.
Six large writes reach 201,216, so the seventh fits the entry check.
The pinned verifier predicts all three pairs of counts independently.

For this kernel and copy path, a buffer contributes at most 37,120
counter bytes. That includes 256 for the aligned packet header, at most
4,096 for the linear allocation and 32,768 for fragments. Given a
sender setting capped throughout at S and at most N simultaneous
ordinary writers on one endpoint, the counter can reach at most
`S - 1 + N * 37120`. This calculation excludes other send operations.
It cannot set the grant's total transport charge.

* In `net/unix/af_unix.c`, `unix_stream_connect` creates the prospective
  peer and handshake buffer before checking the backlog. Concurrent
  setup, retry and replacement may overlap. Count both endpoints,
  listener, file tables, aliases, credentials, paths and allocator costs.
* `skb_release_all` in `net/core/skbuff.c` invokes the destructor before
  releasing the data. The sender can regain counter space first. A read
  of zero proves neither final disposal nor the absence of other writers.
* The supervisor's pre-exec gate records process identity before the
  wrapper runs. The SDK controls use direct children. The Rust peer
  also uses a watchdog thread. The launcher has no receipt covering
  every task, outstanding call, escaped reference and deferred release.

The source review established neither a bound on the overlap of those
costs nor a safe point for recycling the complete debit. This decision
applies to the reviewed profile. It makes no claim about all possible
Unix stream implementations.

### Fixed copy slot

The [replacement model](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#replacement-design-for-step-6)
passed the same 31 portable checks on Linux, macOS, FreeBSD 15.2 and
PureDarwin. Four new checks use the Runtime receiver and a single
64 KiB slot. They exercise a four-chunk frame, an unread tail across
row vectors, an expired copy beside a progressing lane, and failed
completion with no retirement receipt. An early version accepted a
completion with the right length but the wrong identity. Both the
ordinary and cancellation controls failed until the model matched
scope, transfer and offset on completion.

The model serializes host events in one process. It supplies backing,
clock and retirement. The 64 KiB value covers only the staging bytes.
It supplies no native protection, allocation ceiling or scheduling
guarantee. The FreeBSD installer first refused archive attributes.
Repacking the kit in USTAR format let the guest run the tests. The
macOS and FreeBSD library builds retained 15 warnings each.

See `source461/decision461/REPLAY.md` under [Evidence](#evidence) for
the two boot receipts, kernel inputs, review notes, failed controls
and host results. The pinned checker refused 15 altered versions of
each serial log, including identical changes to both listener phases.

### Protected copy slots in a Linux guest

On 2026-12-29 the [guest fixture](../../../tools/probes/t461/README.md#linux-copy-slot-fixture)
ran twice on Crunch with the same 6.18.71_1 kernel as the listener
trial. Both boots completed all six protected launches. Each boot
started with two empty slots and allowed six creations in total.
Only guest PID 1 loaded the test driver. The owner ran as uid 1000
with a 16 MiB memory-lock limit. No host setting changed.

The fixture moved each wrapper into a fresh cgroup before exec.
Runtime checked the launch reservation, role and custody of the
inner process. The owner checked membership and waited separately for
wrapper success, custody withdrawal, EOF on the unused launch channel,
an empty group and the final writer release. A different reservation
with the same generation and a different role both failed the custody
check. Each leaf allowed six tasks, 32 MiB and no swap. Peak task
counts were three in the concurrent case and two elsewhere. Neither
boot reported a limit event.

| Launch | Protected role | Observed outcome on each boot |
| --- | --- | --- |
| 1 | NamespaceClient | Registered two window destinations. Verified all 3,932,160 image bytes in 61 turns. Held the next copy, refused a simultaneous submit and expired the frame at the original two-second deadline. The resumed submit returned `ECANCELED`. |
| 2 | MetadataShell | Locked two panel destinations. Verified all 245,760 bytes in four turns while launch 1 was held. Two successive 500-column updates required a 1,000-column repair. Including the prefix, the receiver reached offsets 60,016, 65,536 and 96,016. It revoked a later repair with 5,520 unread bytes in the slot. |
| 3 | NamespaceClient | Reused the first slot under a fresh epoch while a reader still held the old window. Verified the replacement and all old pixels. Both image charges returned after the final releases. |
| 4 | NamespaceClient | Cancelled setup after protected launch and before binding. The slot stayed charged until the writer left. |
| 5 and 6 | NamespaceClient | Requested a clean early exit with zero bytes and one complete 65,536-byte chunk respectively. Neither partial frame could publish. Local receiver ownership kept the charge even after writer retirement. |

The owner reserved 69,632 bytes per occupied slot and two image
destinations. The window needed 7,942,144 bytes and the panel 569,344.
One byte short refused the window before handoff. A known duplicate
outside the first launch group kept the exact replacement over budget
after that group emptied. The last writer release and both accounting
receipts left just the reader's 3,936,256 bytes. Losing the panel
receipt on purpose left a permanent 69,632-byte debit.

The driver takes one claim before reading the request. It copies up
to 64 KiB from the submitting task into the slot. A serialized owner
copies the result into the receiver's prefix and destination slices.
Neither operation faults pages in. The controlled pause is between
claim and payload copy, outside the lane lock. Stale frame and offset,
empty spans and a second submit could not advance a ready slot.
Retirement required both a closed slot and the file's final release.
These checks establish progress during this pause. They give no
general bound on scheduling or repeated refused calls.

The two static lanes occupied 131,264 bytes for 131,072 payload
bytes. The common cgroup peaked at 15,970,304 and 16,039,936 bytes.
Those readings cover the observed workload. The pool predates the
group's workload and survives until power-off. The release callback
rules out further file use but runs before final file memory disposal.
The test does not price all entry work, aliases, file allocations or
deferred frees. A task limit and a fixed payload pool alone cannot
establish that ceiling.

Grants, fixture commands and the display reader are supplied. The
test passes the writer through the supervisor's test I/O and keeps
the launch channel silent. It does not authenticate a 9P client,
exercise application grant or Configure changes, register panel
storage, qualify a host or compare performance. No public wire value
or SDK change follows from this test.

See `source461/native461/REPLAY.md` under [Evidence](#evidence) for
`roles.log` and `roles-repeat.log`. Each passed all 34 rows. The
checker rejected 87 altered transcripts per boot. Separate guest
runs detected a wrongly refunded missing receipt and loss of the
preceding panel update. The first launch attempts lost custody on
the initramfs root. The existing guest re-root helper allowed
Bubblewrap to start. An initial exit check also overcounted an
incomplete destination that close had already released.

### Accounting for the joined guest

The [application trial](btvms1il-when-a-native-window-stops-sending-pixels.md#application-dispatch-through-a-fixed-slot)
used the same pinned Linux kernel and disposable machine. Session
reserved two registered 3,936,256-byte destinations and one 69,632-byte
slot debit per grant, 7,942,144 bytes in all. Each launch used the
256 MiB grant ceiling inside the 512 MiB launch account. The four
successive launches shared a 1 GiB application parent. No shell debit
came from that parent.

| Resource | What the joined trial enforces |
| --- | --- |
| Payload | Two static lanes total 131,296 bytes including metadata. Reserve 139,264 bytes once after rounding each lane up to a page. A grant occupies one unit of that pool. |
| Setup and file lifetime | The driver spends a creation credit before allocating a file. Six credits last to power-off. Four bindings and two abandoned setups exhausted them. Releasing all six files did not admit a seventh. |
| Copy | The first claimant in the bound process pins its task identity. A sibling with the file was refused. Each claim spends one permit before reading data. Three clients had 122 permits each, the cancelled client had 62. The driver refused 123 at binding and extra submissions after exhaustion. |
| Process envelope | The wrapper entered its leaf before exec. Six tasks, 32 MiB and zero swap covered each launch. PID 1 set a hard file descriptor limit of 256 per process and checked the whole group was empty at exit. |
| Retirement | One writer obligation covered the owner's file, one the handoff. With the owner still holding the file, retirement failed after successful reap. Only the final file release, driver retirement and both accounting receipts let the queue debit reach zero. |

The earlier two-thread cancellation fixture still uses the separate
unrestricted binding. The joined trial counts copy claims. An arbitrary
number of refused system calls could still incur entry costs. The
descriptor limit alone cannot account for references in transit. The
test socket, process resources, producer buffers, wakeups and deferred
file destruction have no complete per-grant price. The guest's 2 GiB
of RAM contains guest allocations through power-off. Neither that limit
nor cgroup peaks establish the cost on an installed host. Keep the host
gate closed.

See `source461/join461/REPLAY.md` under [Evidence](#evidence) for the
guest boots, the separate portable checks and the transcript controls.

### Two active applications

Two further boots on 2026-12-29 ran [the ordinary service loop](btvms1il-when-a-native-window-stops-sending-pixels.md#progress-on-the-application-worker)
with a guest-only copy adapter. All six creation credits now went to
authenticated launches. The seventh creation still failed. The static
lane sizes did not change.

| Check | Result in each boot |
| --- | --- |
| Before creating a writer | One byte short of the resident grant failed. A separate supplied backing receipt one byte short also failed. The account returned to zero. |
| Shared application parent | The fourth and fifth grants used 15,884,288 bytes together. After the fifth retired, the fourth still owed 7,942,144. |
| Slot readiness | Four grants had 122 ready chunks each. Two had 62 each. Poll observed all 612 transitions and one deliberately paused copy. |
| Retirement | Each launch still owed 3,936,256 bytes for its reader after the queue retired. The last image drop and disposal returned the balance to zero. |

The owner registers before inspecting both lanes. A ready chunk stays
readable through a partial take. Each successful single-task copy
issues one readiness notification. The paused copy has a separate
priority indication. While it is held the other worker asks only
for data. Empty checks include the interval after reap with the alias
open. These counts record distinct transitions observed by poll.
They cannot distinguish a wake from a timeout rescan or prove a
scheduling bound.

The 122 or 63 claim limits count admitted calls. Work on refused
calls, file references in transit and deferred destruction still
lack a complete reservation. This guest driver runs only from the
disposable boot image. There is no corresponding installed adapter.
The full host claim remains closed. See `source461/service461/REPLAY.md`
under [Evidence](#evidence) for the inputs and transcript controls.

## Resident panel replacement on Crunch

These tests use the private Session receiver and its existing fixture
allowances, separately from the queue experiment. At the ordinary
1 MiB lock limit four small registration controls passed. Three of the
four larger storage controls failed there, including a check that needs
exactly 8 MiB. One disposable launch ran as the usual user with a
16 MiB limit. Its 8 MiB child passed all four storage checks, including
rollback after the second 1080p lock failed. The ordinary login retained
its 1 MiB limit.

Both panel tests passed in isolation on 4 KiB pages. A 1920 × 512 panel
matched the revision 10 pixel oracle on 120 frames, with one request,
status and release per frame and an empty journal after acknowledgement.
This checks pixels and settlement. It supplies no timing comparison.

The replacement test kept a reader of the 1920 × 24 panel while admitting
the 1920 × 512 panel. With one byte too little, Session refused the
replacement. At the exact budget the four destinations accounted for
8,232,960 bytes in each of `VmLck` and `VmPin` on the same mappings,
with two disabled rings. The parent charged 8,675,328 bytes including
four 4,096-byte image allowances and two 212,992-byte stream allowances.
After both owners stopped, the last reader saw all 184,320 bytes and held
188,416 bytes of credit. Its release returned both counters, the ring
count and the parent debit to zero. This covers the tested extents and
reader lifetime. The native alias and fault review remains open.

The [evidence directories](#evidence) contain `source461/mq461/`.
See `observed.log`, `credit.log`, `pins-default.log`, `resident.log` and
`run.w0wxHcYq/memory.log`. The two reviews are in sibling directories
`mq-review6/` and `mq-review8/`. From `source461/` verify
`mq461/proof.sha256`. The four source changes in `mq461/queue.patch` apply
to Sophia `b9a135859`. The upstream files are identified by
`mq461/kernel.sha256`.

## Linux source release

[Item 5](../../sophia-shared-pixel-memory.md#old-sources) has a negative
result. Across 20 archived `storage_release` blocks, a page remained
readable after object deletion in 80 pipe cases, 80 registered-buffer
cases and 60 DMA-BUF cases. The 20 post-seal DMA-BUF creation refusals
do not count. The eighth enclosing run failed a separate replacement
test. Its release block completed. These are retained findings from
`0059eca05`, without a signed binary binding or a new kernel trial.

No deletion notification can justify a refund on that evidence. Keep a
sent source charged through Session end. A private destination returning
to its owner says nothing about the pages of a source sent to a client.
The original 33 Linux controls and a later overlapping set of 31 passed.
A one-byte source kept its 2 MiB charge. Reuse and discard kept 6 MiB
for one source and 16 MiB for two. In a separate three-test budget check,
an early-refund mutation failed both retention tests. Ordinary rollback
still passed.

Older macOS and PureDarwin Mach trials concerned mapped sources. A
checksum-verified recount of three 39-observation runs per system
reproduced the adverse backing and release results. The other three
properties remained incomplete. No host qualified.

## Which implementations still overlap?

The shared Rust implementation on master is the pinned
`sophia-shared-memory` crate. Both the SDK's application writer and
the runtime's shell receiver use its `SourceLayout`. The runtime imports
the shell source with its `SourceReader`. The byte codec lives in
`sophia-shell-protocol` and `sophia-protocol` re-exports it. The receiver's
`owned_ring_protocol.rs` adapts the SDK's records to Session types.
Authority and deadlines stay with Session.

The inventory in `~/.local/state/t331/t379/host-code-inventory.md` on
Crunch also lists these remaining implementations.

| Work | Disposition |
| --- | --- |
| Slot extent | Keep the wire checks in `pixel_ring/layout.rs` and `shell_files/owned_ring.rs` and the host calculation in `sophia-shared-memory/src/ring.rs`. Wire fields are 64-bit and revision 10 permits one slot. Host storage must fit local address space. The 35-row comparison checks the shared v1 arithmetic. |
| C SDK | Keep the independent implementation against the same vectors. `shared_memory/pixel.c` checks v1, `ring.c` serves the older storage API and `image_channel/owned_ring.c` checks revision 10. The older client creates its ring in `image_producer/ring.c`. |
| Copy and generation | Shell revision 10 uses bounded positioned reads through `SourceReader::read_at`. The application maps a Session-created source before its final seals. `PixelView` uses atomic loads under `window_image_copy.rs`. Keep the two readers because their access rules differ. Both must check the generation around the read. |
| Seals and immutable images | Keep arrival checks to refuse on the image channel before the journal. The Rust and C image producers check outbound seals. `SealedMapping` checks immutable imports with role-specific length and seal errors. These are separate custody transitions. |
| Other rings | `sophia-isb::MappedRing` supports the earlier producer API. `ProducerRing` also supports flight recorder counters. The experimental Rust `sophia-ring-transport` and C `nine_p/ring.c` carry 9P messages with their own geometry. |
| Handle and peer checks | `sophia-linux-peer` and the Rust SDK's `sophia-ring-transport` both receive descriptor rights and check the peer on Linux. The former also handles FreeBSD packet rules. The latter is a Linux-only client transport. Keep transport-specific checks outside the pixel crate. |
| Mach entries | Rust `darwin.rs` and C `shared_memory/storage.c` are independent SDK adapters. The earlier Mac frame experiment remains outside master. |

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

### Follow-up records

Both machines keep `next/evidence.tar.gz` with SHA-256
`f8463d5949c4938dc6c8ece0a3bd88232c24a80eaf54380a721476a5ccc81ede`.
Extract it in an empty directory and run `python3 verify.py` there.
The recount checks the guest and Mac receipts, both negative rows,
the Linux retention and queue logs and the offline frame controls.
It reproduced `verified.log` on both machines. See `REPLAY.md` for
the build inputs and the limits of that check.

On Crunch, `release444/report.md` identifies the retained Linux release
blocks and budget controls. `queue444/report.md` gives the socket options
and payload counts. `audit444/review.md` contains the independent recount
before the expanded PureDarwin run. See `next/locked-rust.log` and
`next/locked-c.log` for the Linux resident trials. The earlier FreeBSD
guest result at `~/.local/state/t331/t444/RESULT-freebsd-receiver.md`
used different pins.

On Mini, `next/bsd/` contains the FreeBSD cross-build and serial logs.
The installer image and compressed archive matched their published
SHA-256 values. The test disk was disposable with no guest network.
The first boot passed the joined controls but 45 KDL tests lacked their
input file. The rebuild supplied the original spec tree, ran tests from
the crate directory and set the build-time path to that tree inside the
guest. `second.serial` and `complete.serial` cover the ordinary and
optimized wider SDK tests. The extra 29 binaries contributed 277 passes
per run. Count the 14 SDK checks in the joined group once. The other 35
checks cover resident refusal, transfers and senders.

`next/pure-full.serial` adds the complete SDK run to `next/pure1.serial`.
`next/mac-final.log` gives the Mac peer checks. A first Mac packaging
attempt reused a clean test executable for a changed table. Separate
Cargo target directories for the two changed fixtures restored the
expected failures. The four successful comparisons all require the
specific row and the Rust refusal-count check to fail.

## What the result allows

The [t444 exit](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t444)
calls for the shared implementation, tested controls, the inventory
and a recorded Linux result. Those checks establish conformance and
the limits above. They grant no host permission to advertise images.
Keep the release and host gates closed. Before enabling a transfer,
prove the queue and memory lifetime on that host and review its public
contract and both SDKs together. The
[performance comparison](zys46xgi-how-many-bytes-a-window-requests-for-a-small-redraw.md)
has its own exit.
