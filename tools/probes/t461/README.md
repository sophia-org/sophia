# Pixel queue and resident panel checks

## Stock userspace intake

Run as the ordinary user on Crunch with KVM, a cached offline build,
the pinned Void 6.18.71_1 kernel and trusted local SDK test programs.
The runners assemble diskless guests. They do not load a kernel module
or change host limits. Build the C peer with `make pull-peer` and the
Rust peer with `cargo-slot sophia-desktop-sdk-rs cargo build --offline --locked --release -p sophia-shell-client --example private-panel-st1 --features experimental-panel-pull`
in their respective SDK trees. Set `pull_c` and `pull_rs` to the absolute
paths of the two executables. Run from the Sophia checkout.

```sh
probe=tools/probes/t461/linux/pull
bash "$probe/run.sh" --boot "$pull_c" "$pull_rs"
bash "$probe/shell.sh" "$pull_c" "$pull_rs"
bash "$probe/runtime.sh"
bash "$probe/runtime.sh" --mixed
bash "$probe/runtime.sh" --ring
bash "$probe/runtime.sh" --timing 24
bash "$probe/runtime.sh" --timing 512
```

The first command drives the real application login, image channel,
Configure and 9P pixel file. Omitting the two paths runs just the
application cases. The second checks the two SDK bar producers through
Session, including retained frames, source limits and a kill after frame
20. The third checks the private backing, image repair, source mutation
and helper cancellation. It also puts a stopped producer above an
8 MiB cgroup memory threshold. Require a fresh high event, two correct
images and a debit for the outstanding source through the last reader
at both sizes. The fourth checks settlement of 960 attempts
through the 9P export and compares every pixel of another 120 frames
at each height. It uses a local producer with a real helper. The last
three commands measure revision 10 and the candidate at both heights.

Both SDK peers must accept `--pull FD --protected [--frames]`.
The launcher places each monitor behind its exec gate in a fresh
six-task, 32 MiB cgroup with swap disabled. The protected peer checks
the Session identity on the role and launch sockets before 9P startup.
The launch stream stays silent. The application log must include six
matching launch and retirement rows. With both SDK paths it must also
include two protected shell waits during the stopped application copy.
The shell log must show five separate waits per SDK, including the kill
case. These checks use a fixed inventory in the guest. An empty group
alone cannot establish the lifetime of every external source reference.

Use an idle host and keep all logs. A checker pass verifies the recorded counts. Compare
the measurement boundaries before interpreting CPU numbers.

For the helper's standalone controls, copy `intake.c`, `test.py`, `test_fault.c`
and `test_filter.c` from the probe to an empty private directory and run there.

```sh
cc -std=c11 -O2 -static -Wall -Wextra -Werror intake.c -o intake
python3 test.py
```

Two tests of the Rust owner need this helper at `/usr/bin/sophia-intake` and a few
pages of free locked memory, so they are ignored by default. Run them in a guest:
the `sophia-linux-peer` library tests with `intake --include-ignored`.

The older slot and stream experiments below are historical controls.

## Native client guests

Build the guest and its clients from a checkout with the locked dependencies
available offline. The Linux probes build the checkout’s `xtask namespace`
runner for the host. QEMU gets a private network namespace, read-only
kernel and initramfs files and the KVM device. The guest uses Sophia’s own
Linux launcher. Use a matching Session build in packaged desktop probes.

Use the same stock kernel and KVM setup described above. Give the runner
absolute paths to the C and Rust Colour programs, Focus, Lom and Bemenu
built for the pull profile. Use Lom's minimal configuration with a clock
that displays seconds. Each command builds a Session test from this
checkout and boots a separate disposable guest.

```sh
probe=tools/probes/t461/linux/pull
bash "$probe/applications.sh" "$colour_c" "$colour_rs" "$focus"
bash "$probe/applications.sh" --bar "$lom" "$seconds_config"
bash "$probe/launcher.sh" "$bemenu" /usr/share/fonts/TTF/DejaVuSansMono.ttf
bash "$probe/launcher.sh" --named-bar "$slider_rs"
```

Require both pictures per client, the recorded role and supervisor
outcomes and empty launch groups. The launcher also has to reopen under
the original process before a fresh launch. These runs supply the
display and do not change the running desktop.

`--named-bar` takes the Rust SDK's `sophia-panel-rs` built with
`experimental-target-pointer`. The script installs it in the guest as
`sophia-slider-rs`. The tested build is from SDK revision
`141d86edf`, sha256
`65841ebd773dbd28e506c3fbd79c1803df28aae73627c339b78495ef477e6e7f`.
The bar starts beside two supplied outputs and has to stay on the one its
connector names after the primary moves, then exit with success. An absent
connector falls back to the primary. For an ambiguous one Session has to
report `service_failed` with `cause=layout`.

### Agent-kit guests

The [agent workflow](../../../docs/agent-context.md#testing-bar-placement-and-native-windows)
exposes two of these fixtures as explicit Linux x86-64 KVM checks. Use the
stock kernel above, a non-root account, and absolute paths to trusted,
host-linked clients built from the pinned SDKs. The guest copies matching
runtime libraries from the build host. Record client hashes before running.
Set `T461_KVM_LOCK` to a shared lock file to serialize guests on a busy host.
When the outer command already holds that lock, leave the variable unset.

```sh
cargo-slot sophia cargo xtask agent-kit --bar "$slider_rs" 640x360 800x600 vertical
cargo-slot sophia cargo xtask agent-kit --native-windows "$colour_c" "$colour_rs"
```

`--bar` takes the same revision 20 client as `--named-bar`. Supply two
sizes in pixels, each 320–3840 wide and 240–2160 high, and either
`horizontal` or `vertical`. At scale 1 the second output sits immediately
to the right of or below the first. The test supplies displays, connectors,
primary output, authentication fixture and presentation. The bar process,
role handshake, allocation, pixels and Session's work areas are exercised.

Read `placements` in launch order. The named connector selects output 2.
An absent connector selects the primary, output 1. Only the selected
output reserves the top 24 pixels. Removing the second output from the
supplied rows keeps a bar on output 1 connected. A separate launch on
output 2 must disconnect on removal and release its reservation. This
exercises revision 20. The vertical arrangement checks placement and work
areas only. It does not project pixels or route input at the vertical
offset. Revision 22 bindings, removal during a copy on a
shared connection and physical hotplug still need separate coverage.

#### One bar connection on two outputs

`--bar-matrix` is the harness for [revision 22](../../../docs/sophia-shell-r22.md).
The launcher asks the build it made whether the host serves the request. If
it does not, the command stops with status 3 before it makes a guest or opens
KVM.

```sh
cargo-slot sophia cargo xtask agent-kit --bar-matrix fixed base \
    "$bar_c" "$bar_rs" 640x360 800x600 vertical
```

`fixed` keeps both outputs side by side or stacked. `layout` sets them apart
and out of line, one from a negative position, with output 2 at scale 2.
`move` shifts output 2 and reverses Session's list of outputs. `change`, `lock`,
`mirror`, `pressure`, `capacity` and `unplug` are described below. All but `fixed` take
`base` or `pointer` only. The sizes and layouts are those of `--bar`. The
two clients come from the C and Rust SDKs and run in turn, one launch each.

| Profile | Revision and mask that the client negotiates | What the build contains |
| --- | --- | --- |
| `base` | 22, `0x430040783`, without `TARGET_POINTER` | the two-output host, which brings the pointer code |
| `pointer` | 22, `0x470040783`, with `TARGET_POINTER` | the same |
| `legacy` | 20, `0x70040783` | the output bindings and the pointer code |
| `legacy-off` | 20, `0x70040783` | the pointer code, no output bindings |
| `legacy-host` | 20, `0x70040783` | the two-output host, which brings the bindings and the pointer code |

Pointer code in a build is not a grant. In `base` the client does not ask for
`TARGET_POINTER` and the profile grants no pointer input. In `pointer` the
profile grants press and drag. The checker compares the mask that the guest
negotiated. In the legacy profiles the bar's entry does not ask for every
output.

A result names the rows of the
[test matrix](../../../docs/notes/decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix)
it covers in `cases`, by their numbers in `protocol/golden`, and every other
row in `not_run`. Run the checker's controls alone with

```sh
python3 -B tools/probes/t461/linux/pull/bar_matrix_controls.py
```

They alter made-up transcripts and are not evidence of a bar.

For the legacy profiles, `fixed horizontal` uses output 1 as the primary
with no preference. In `fixed vertical` (m29 and m31), the profile names
the absent DP-3. The supplied connectors are DP-1 and DP-2. Output 1
is first and active, but output 2 is the committed primary. The only
row, bar, reservation and click must belong to output 2 on source 1.

`legacy-host` checks that an older bar behaves the same when the two-output
host is compiled in. It is a compatibility check on a made-up desktop. The
packaged Konche bar speaks revision 22. Every build refuses a profile whose
bindings, host or direct shell it was not built with, before it boots and
again in the guest. The launcher also asks the build under another profile's
name and stops if it agrees.

The legacy profiles need each SDK's revision 20 client:
`sophia-slider-c`, built with `TARGET_POINTER=1`, and `sophia-panel-rs`, built
with `experimental-target-pointer`. `sophia-panel-c` offers revision 19 in
either build, and Session refuses it here. Both clients are sliders, so a click
gives a press and no `Action`. A bar's `presented` is the digest of what its output
shows in the bar's place after the last completed flip. The fixture composes
that picture in software, so it is not evidence of scanout.

The revision 22 clients are the two SDKs' trial bars, one program for each
profile. Each paints a different pattern on each output and has two targets on
each bar. Target 1, the left half, repaints that bar once. Target 2 opens a
popout of 200x120. The guest clicks target 1 on each bar alone. It then holds
the copy for output 1 and clicks output 2 twice, and output 2 must show both
new pictures before the held copy is let go. Last, output 1 opens its popout
and a press on output 2 must close it and do nothing else. Session's own
content pass does all of this. `bar_sources` and `bar_source_bytes` are read
from the reserved sources, not from the `limits` file, whose decoding the
clients check.

In `change` output 1 keeps its bar and output 2 does not. Output 2 comes, goes
with its popout open, returns, goes while its copy is held, returns, and is
rescaled from 1 to 2 with the same pixels, so its size must be even. The
fixture puts each new set of outputs to the runtime in the order of Session's
own rebuild: pause, settle, rebind, resume. No display is added or removed, and
nothing here shows that a real one would be noticed. Bar 1 must keep its
binding, source and allocation in all ten steps and change its picture only
for a click. A client's lines must match one exact list, in order.

The guest saves output 2's presented targets and asks Session to activate
them again while the output is absent, after it returns, during retirement
with a copy held, after replacement and after rescaling. None may issue an
action. The current target with the same number on the replacement must
issue one action through that same path and repaint the new bar.

The rows it can claim are limited. `m12` is a removal with an open popout.
Whether a commit was in flight then is not checked. `m13` is its confirmed
half only. `m14` replays old input targets. It does not inject a client
commit or credit for an old binding. `m17` is a rescale, not a
new mode. Its checker and controls are `bar_matrix_change.py` and
`bar_matrix_change_controls.py`.

`lock` covers two bars that are ready and idle, and brings them back (`m19`).
Session's lock state, cover, revocation and proof of coverage are the real
ones. The fixture supplies the flips, the clicks and the accepted verdict, so
no password, authenticator or lock screen takes part. While locked, every pixel
of both outputs must be the cover. A click on each bar, and the targets of the
old pictures offered again, must activate nothing before, during or after.
Both bars must return with the same picture, binding and allocation and then
take one click each. Real input never comes this far, because a locked Session
keeps it. That gate is not part of this guest. Nor is a popout, a repaint or a
pointer press that the lock interrupts. The files are `bar_matrix_lock.py` and
`bar_matrix_lock_controls.py`.

`loss` runs a bar of revision 20, which is told of one output for its whole
life (`m32`, `m33`). It takes the legacy profiles, and the SDKs' own
sliders. Output 2 comes, changes to half its size, goes and returns. Each time
the bar must keep its process, its one row, allocation, reservation and picture,
and take a click on a picture that was flipped after the change. Then output 1
goes. Session must end the bar without telling it of an empty set, and its own
scheduler must start the next launch, which gets output 2. The fixture supplies
the order of the rebuild, the new outputs, the new primary, flips and clicks. The
files are `bar_matrix_loss.py` and `bar_matrix_loss_controls.py`.

`mirror` gives output 1 two heads and output 2 one (`m09`). The first size is
that of both heads. The client must get one bar for the group and one for the
other output, with two bindings, sources, allocations and work areas in all.
Both heads must show the same picture. After one click on the group's bar, the
first head flips alone and must show the new picture while the second still
shows the old one. Then the second follows. Output 2 must not change until its
own click. The fixture supplies the group, at scale 1 and without fitting, so
nothing here shows that Session forms one from a profile. The files are
`bar_matrix_mirror.py` and `bar_matrix_mirror_controls.py`.

`pressure` cancels one picture of bar 2, as Session does when it is short of
memory, and requires the client to offer it again by itself (`m20`). The
fixture supplies the cancellation. No memory is used up, and nothing here shows
when Session would cancel under a real load. One click on bar 2 starts it. The
first offer is cancelled before Session asks for the copy. The copy for the
second offer is held, and bar 1 takes a click and repaints once meanwhile.
After the release bar 2 must show the picture of that one click, without a
second click or a third offer. The checker computes every picture from the
trial bars' colours. The files are `bar_matrix_pressure.py` and
`bar_matrix_pressure_controls.py`.

`capacity` makes four outputs of the two sizes, for a host with two sources.
Outputs 1 and 3 get a bar. Output 2 has the second size with an odd width, at
scale 2, which placement refuses (`m08`, reason 1). It comes before output 3,
so a source is still free when it is refused. Output 4 could have a bar, but no
source is left (`m10`, reason 2). The golden row has four eligible outputs and
three sources, and the result says so in `golden_differs`. Each output gets one
click where target 1 is or would be. The bars must each take theirs and repaint
once. The other two outputs must have no allocation, picture or reservation,
and no click there may reach the client. The reasons are those that Session
published. The trial bars do not print them. The files are
`bar_matrix_capacity.py` and `bar_matrix_capacity_controls.py`.

`unplug` joins things that `change` takes one at a time (`m11` to `m14`).
Output 1 is alone at first and must keep its bar when output 2 joins. Output 2
goes while its popout is on screen and another copy on its source is held.
Output 1 takes a click and repaints while the old binding is retiring. Output 2
then returns with the same id, and the old copy is let go only after that. At
the end output 1 is alone again and takes one more click. `horizontal` leaves
both outputs at scale 1. `vertical` also moves output 2 to the right by 40 and
puts it at scale 2. In both, output 2 must be at least 400x288, in even
numbers.

To get there the fixture holds back the flip of the popout's frame and clicks
target 1 of bar 2. The screen still shows the bar alone, so Session's router
takes it for an ordinary click on the bar. After the flip the client owes a
repaint, and that is the copy held. Each click is taken before the next. The
receipt requires the popout on screen and the copy held in the last reading
before the removal.

The late copy must settle once. No record names the reason, so the checker
looks at what follows: the returned bar has a new binding on the same source,
and every picture it shows until its first action is a fresh bar's. The late
one would show a repaint. `supplied_cancellations` counts only those that a
fixture asks for, and must be zero.

Clicks go through Session's router and are counted in each step's `actions`.
`injected` is apart from them: the fixture hands Session two old targets of
output 2, from before the popout and with it, while the output is away, once
it has returned with the old copy held, and when its new bar is shown. None may
activate. A current target given in the same way must, and that one also counts
in `activated`. No pointer event was late here. A routed click on the new bar
comes last.

It covers only part of its rows. The late copy ends, so a copy that never does
(`m13`) is not here. Old clicks are tried, but not old commits, credits or
acknowledgements (`m14`). The outputs have no connector names, so nothing here
shows that a name finds its output again. The files are `bar_matrix_unplug.py`
and `bar_matrix_unplug_controls.py`.

`--native-windows` takes the two native pull Colour clients from the
three-client guest. Each client starts in its own group. The fixture supplies
layout sizes directly. A first request for 1266×1396 would need 7,069,344
bytes, over the 4 MiB slot limit. Require exactly one budget retirement,
no accepted image and no image charge. If the client had opened the
events file, it also reads a budget End before reporting Retired.
Each client's `end_observed` records whether it saw that event.
For a window already drawing at
540×352, the oversized request must leave the old size usable. A Space
key triggers a new picture at that size before the window shrinks to
480×300. A preserved window receives no oversize configuration.

The host checks the client and Session records together. Only a successful
test, matching receipts and empty process groups produce a JSON result.
An empty process group establishes that no tasks remain. Check image bytes
separately in `outstanding_bytes`. The fixture retains one source charge
of 765,952 bytes per drawing client in the parent account. The guest does
not measure memory after an installed desktop logs out.

### Pressure admission

The Linux pull profile uses separate cgroup v2 leaves for Session and
its trusted intake processes. The login wrapper provisions the tree.
The role fixtures make their own tree under `/cg/lab` in the guest.
Require a nonzero `pull-intake pids_peak` and an empty intake leaf after
the waits. The helper must move and verify its own group before exec.
Its producer gets no authority over group membership.

| Group | Memory cap | Task cap |
| --- | ---: | ---: |
| Login | max | 5632 |
| Owner | 4096 MiB | 2048 |
| Owner / Session | 3072 MiB | 1536 |
| Owner / intake | 1024 MiB | 512 |
| Native applications | 3072 MiB | 1536 |
| Shell components | 1024 MiB | 512 |
| Ordinary applications | max | 1536 |

Session places each ordinary application in the login's `app` group before
exec. That group and the login itself also have `memory.swap.max` at `max`.
Every other group has zero swap. `memory.high` is `max` in all of them.
Only the disposable tests lower the threshold. The observer samples
usage and local events every 250 ms and also watches event notifications.
It uses the smaller of the hard cap and any finite high threshold.
With neither on the login, what applications use there does not count.
At 85% usage or a new high event it suspends new work. At 95%, on a
new hard limit or OOM event, or on loss of trustworthy data it fails
closed. A sample older than two seconds cannot authorize work. Four
consecutive quiet ticks below 75% clear a suspension. Extra notifications
cannot accelerate recovery.

A common ancestor or intake restriction affects both roles. A restriction
specific to the application or shell tree affects only that role. Even
while healthy, the owner checks room for the projected new images before
admission. These checks supplement the byte and source ledgers. They do
not reserve kernel memory. No pressure transition repays an exposed
source or changes an existing loan's deadline.

Expect `sophia_pixel_pressure` on state transitions and
`sophia_pixel_admission` for a refused native launch. A refused launch
must leave the next leaf unused. The user can request the launch again
after recovery. Missing shell components resume through the ordinary
scheduler. A refused additional window ends with the existing
`WindowEnd::Budget` response. Previously funded windows keep their file
and image lifecycle.

### Proving recovery on a packaged desktop

Only a fresh measurement of critical pressure may cancel a waiting
offer on a funded channel. Missing or stale observations still block
new allocations. A waiting offer has no copy request. Match the
zero-byte cancellation status, source return and write receipt before
offering again. The example clients keep the current picture, combine
changes and wait 500 ms before retrying. A helper that has already
received a request must finish by the original deadline. A failed read
ends the affected window and never authorizes reuse of an uncertain
source. Stop polling the closed helper before the next retirement turn.

The monitor accounts for concurrent preparations until a later sample
covers their completion. The launch check can accept historical role
memory events after recovery only if the three hard counters still
match the fresh observation. A new hard event, an unhealthy leaf or
a failed custody check still refuses the launch.

Use the reviewed release and its exact Nix store closure on Crunch.
Set `RELEASE` to the desktop output, `LOM` to the matching Lom source,
and `OUT` to a fresh directory outside the checkout. The harness
uses the stock kernel pinned in `desktop.sh`, a private virtio seat,
the login limits, a test policy and a seconds clock. It launches the
packaged Session directly inside a disposable guest. It does not
exercise the greeter, host seat handoff or physical scanout.

Use the paired release and its default WM launcher. Forcing the
experimental native WM backend makes this package refuse startup.
Run the two synthetic checks on the Linux host with the same
`/usr/bin/busybox.static` as the guest.

```sh
mkdir -m700 "$OUT"
nix-store -qR "$RELEASE" > "$OUT/closure"
sed 's|format "%d/%m/%Y %H:%M"|format "%d/%m/%Y %H:%M:%S"|' \
    "$LOM/examples/minimal/shell.kdl" > "$OUT/clock.kdl"
cd tools/probes/t461/linux/pull
export T461_KVM_LOCK="$HOME/.local/state/sophia-mini-crunch/t461-kvm.lock"
bash runtime.sh --pressed
bash window_failure.sh
bash desktop.sh "$RELEASE" "$OUT/closure" "$OUT/clock.kdl" "$OUT/series" \
    boot-intake session intake boot-session intake session
bash desktop.sh "$RELEASE" "$OUT/closure" "$OUT/clock.kdl" "$OUT/refocus" focus
python3 -B shape_controls.py
python3 -B shutdown_controls.py
python3 -B desktop_controls.py "$OUT/series" "$OUT/refocus/1-focus"
python3 -B desktop_check.py "$OUT/refocus/1-focus" focus
```

Every boot also starts one ordinary application, a program without a window
or a namespace recipe. The fixture only makes its group and names it. At
every sample the same process must be alone in `app`, and every group must
have the limits above. This does not show an ordinary application under load.

The separate focus boot binds Super+F8 to Hagia's first column. It
brings the original C window back into view after a fourth application
opens, changes its colour by keyboard and checks its release and a
subsequent software presentation on that surface before shutdown.

During a startup challenge the host waits for desktop readiness and
both role diagnostics before acknowledging the five-second hold.
Both shell leaves must remain unused until recovery. In every boot,
lower the target's `memory.high` before the first application and again
with three applications and both shell clients present. Require one
explicit refusal each time, an unused next leaf, automatic recovery of
both roles and fresh user-initiated launches after relief. Never replay
a refused action. Check process identities, helper placement, changed
pictures, source settlement, Session exit and an empty login group.
Keep client shutdown errors separate from the Session exit. Only
the protocol checks distinguish a cancellation before a request from
one after a request. The console alone cannot establish that distinction.

At each sample, match each intake PID and start tick to the executable
in the release closure. Require one helper with four destination files
for the two-surface bar and two destinations each for Bemenu and every
native window. Keep the same helpers across pressure and recovery.
These samples check the launch arguments. The separate popout tests
exercise the second pair of buffers.

Require both shell clients to exit successfully between frontend stop
and shell quiescence. A guest subreaper waits for Session separately
from the fixture processes. Fail if any application or broker is left
for the subreaper, even when all groups eventually empty. The subreaper
cannot prove retirement of aliases held outside those processes.

## Portable queue accounting and receiver

From the checkout run the same checks on each Unix host with the
repository Rust toolchain, Python 3 and the locked dependencies cached.

```sh
sh tools/probes/t461/check-portable.sh
```

The runner builds the Runtime library with test support and links the
nineteen receiver checks and four fixed slot checks. It compiles the budget and
queue modules directly with their nine unit tests. The two common 9P
pixel record checks cover both roles, including rejection of stale
bindings and legacy stream offers. Expect 34 passes.
This avoids the full workspace's platform-specific development
dependencies. The receiver checks use supplied backing and a Unix
stream or test input. The queue accounting itself needs no OS resource
API, file descriptor or process ID.

To run the same executable in a guest, use a new output path. With
two more arguments the script cross-compiles for that Rust target
using the specified linker. Install the target libraries and provide
a linker with the guest's system libraries. On Mini the arm64 build
also ran in PureDarwin. The FreeBSD guest used a Zig linker wrapper
with the matching sysroot.

```sh
sh tools/probes/t461/check-portable.sh --build-only "$native_test"
sh tools/probes/t461/check-portable.sh --build-only "$bsd_test" x86_64-unknown-freebsd "$bsd_linker"
```

Run the resulting file with `--test-threads=1` on the matching system.
Require the 33 named passes and a successful exit.

The fixed slot tests drive the real receiver with supplied host events.
They cover the single-copy limit, stale completions, partial row reads,
expiry, independent progress and retirement. The 64 KiB slot holds
payload. Native transport costs and scheduling require separate evidence.

The owner reserves one queue allowance before setup. It can give up a
local reservation on rollback. Before a writer can escape, its host
adapter declares a limit and takes one retirement obligation. For
each copy the owner must first reserve another place. Only an
independently confirmed retirement frees that place. Dropping the
obligation leaves its place occupied. All readers and writers share
the original debit. Any missing confirmation converts that debit into
a lasting charge when the final share goes away. Image readers keep their own
charges throughout. A port must supply its own writer and release
evidence. Only the confined test currently exercises an external
handoff. See the [known writer checks](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#known-writer-copies).

## Linux experiments

Run the following checks from the root of the checkout. They are independent,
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

## Confined queue writers

On the x86-64 Linux test host, run this separately from the other
message queue checks.

```sh
sh tools/probes/t461/check-confined.sh
```

Use a nonroot account with the locked Rust dependencies, static C
libraries, Python 3, procfs, `prlimit` and `timeout`. The
runner uses the Crunch library layout under `/usr`. It needs permission
to create an isolated IPC namespace and register the four small
destinations. Leave the ordinary 1 MiB lock limit unchanged.

The script builds the test binary and a static sender. It sets the
disposable process's message quota to 33,152 bytes, twice the observed
creation debit on Crunch. The check requires two creations to succeed
and a third to fail. Other activity on the same user account or a
different kernel layout can invalidate that precondition.

The test owner creates both queues in the private namespace. It
starts two children on the panel queue and one on the window queue.
Each child gets one writer as descriptor 1. Descriptor 0 is
a read-only command pipe. The sender closes the other descriptors and
installs a syscall filter before sending the ready marker. Only reads,
synchronous message sends and exit remain available. No ordinary SDK
program runs under this filter.

The test uses the Runtime receiver and registered destinations for
both a panel and a window. It checks a full queue, independent window
progress, cancellation, the last reader, both orders of process exit
and receiver teardown, and an abandoned retirement. Expect exactly one
passing test. The printed counts refer to the fixture's byte accounts.
Require `first_reaped` to equal `revoke`. Both queue creation slots stay
occupied until the second panel child exits. The remaining panel charge
then covers one retained image. The final charge for the abandoned
window attempt is intentional.

Each message goes through an 8,192-byte temporary buffer. Test commands
replace a role's offer and grant, and the test supplies the expiry
time for the short frame. This exercise gives no evidence of the full
kernel allocation cost, an authenticated application launch or actual
presentation. See the [recorded results](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#known-writer-copies).

## Linux copy slot fixture

Run as an ordinary user on the pinned x86-64 Linux test machine.
Use the [guest launch prerequisites](#linux-guest-launch-limits),
the locked Rust dependencies, GNU make, binutils and matching Void
`6.18.71_1` headers and kernel. The runner checks the kernel and
configuration hashes. Use the guest runner only. Never load the test
module on the host.

```sh
bash tools/probes/t461/linux/slot/run.sh >slot.log 2>&1
python3 -B tools/probes/t461/linux/slot/check.py slot.log
```

Require both commands to succeed. Repeat in a fresh boot with a
different log. The runner builds a temporary initramfs, uses the
same isolated QEMU command as the listener test and verifies the
serial log. Guest PID 1 loads the driver and gives the control file
to the unprivileged owner. Its 16 MiB memory-lock allowance ends
with the guest. Each fixture peer lowers its own limit to 1 MiB.

Expect six protected launches, five bindings, an unbound cancellation,
two early exits and refusal of a seventh creation. The fixture uses
the Runtime supervisor, receiver, image budgets and reader references.
A separate test socket supplies commands and results. Image bytes
travel through the two fixed driver slots. No 9P capability, SDK peer,
physical display or installed driver is involved. The [guest results](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#protected-copy-slots-in-a-linux-guest)
distinguish slot retirement from total host memory accounting.

## Application dispatch in the guest

Use the [same disposable machine and prerequisites](#linux-copy-slot-fixture).
The Session test also needs the locked native Session build dependencies
and GNU `strip`. Run as an ordinary user. Keep both exit codes and the log.

```sh
bash tools/probes/t461/linux/slot/run.sh --dispatch >dispatch.log 2>&1
python3 -B tools/probes/t461/linux/slot/check_dispatch.py dispatch.log
```

Repeat in a fresh guest with another log. The runner builds the Session
library test with `experimental-resident-transfer`. Only that binary gets
the `t461_slot` configuration and the guest ABI library. The same binary
runs the protected client with a different test selector. The runner
installs nothing outside the temporary guest image.

Expect six authenticated launches, ten complete transfers and two
unfinished frames. Check the old pixels and the remaining image debit
after the client exits, its leaf empties and the writer retires. Require
a zero balance only after the reader drops. A seventh creation must fail.
Require one passing parent test and the final confirmation from guest
PID 1.

The worker uses its ordinary listener and poll loop. During the fourth
launch, pause the copy after the first 64 KiB of frame two. The same
worker must negotiate a fresh 9P connection. Another worker must serve
and retire the fifth application before the fourth loses its grant.
The final client withholds the suffix until the original two-second
deadline. Require expiry without publication and refusal of the late
suffix. The test allows less than 500 ms for the owner to observe and
close an expired transfer, and at most 256 visits during the wait.
Neither tolerance extends the deadline.

The application uses the existing 9P login, image channel and Configure
exchange. A fixture socket on standard output passes the writer once
and coordinates the turns. Only the fixed slot carries pixels. The test
supplies grant policy, offers, revocation order and display decisions.
See [the worker results](../../../docs/notes/investigations/btvms1il-when-a-native-window-stops-sending-pixels.md#progress-on-the-application-worker)
for what remains open before host qualification.

## Linux guest launch limits

Use a Linux x86-64 machine with KVM, QEMU, a static C
toolchain, Python 3, cpio, gzip and a local kernel with built-in cgroup
v2, memory, pids, POSIX message queues, devtmpfs and a serial console.
Use trusted local binaries only. The runner reads their dynamic
dependencies with `ldd`. See [the SDK build commands](../../../docs/notes/investigations/7f77hzg1-which-shell-transfers-a-private-session-can-settle.md#repeating-revision-18).
Build each Session test executable from the current tree and keep
both output paths.

```sh
for storage in experimental-panel-transfer experimental-resident-transfer
do
  cargo test --locked --offline -p sophia-session --lib --no-run \
    --features "$storage,experimental-native-frame-transaction"
done
bash tools/probes/t461/linux/run.sh "$kernel" "$supplied" "$resident" "$c_peer" "$rust_peer"
```

The runner creates a temporary initramfs. Only its init process sets
limits, inside the disposable guest. Session and each SDK run as an
ordinary user. The VM has no network, host filesystem share, writable
disk or display. The guest grants four tasks and 32 MiB to each fresh
SDK cgroup. It checks the limits before executing the SDK,
verifies the same PID after exec and waits for the group to empty.
It records the group's charge at exit independently of task count.
Guest init prints each test's output after collecting its launch
records so the two streams cannot split a line.

The guest first tests a pair of processes sharing one Unix stream in
two separate cgroups. Both processes hold a copy of the writer. Compare
one-byte and 8,192-byte sends under the same socket settings. The owner
checks the unread data after the first process exits, receives a marker
from the second and observes EOF while that process is still alive.

The next six controls use a pathname listener with backlog zero and
descriptor reception disabled. Each ordinary writer creates its own
socket after entering a fresh one-task group. The observer delays
accept or accepts and verifies an empty socket before releasing the
writer. In both cases it waits for writer exit and an empty group
before checking every unread byte. Early bytes are a negative control.
The Session owner rejects them at its first peek.

Replay with `python3 tools/probes/t461/linux/check.py LOG --listener`.
Use `--crunch` for the pinned 6.18.71_1 image and its predicted sender
counter and payload for each write size. The older `--writers` option
requires just the shared-writer controls in addition to the launch
matrix. The [single-writer results](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#one-writer-with-default-socket-settings)
explain the accounting limits.

Expect one four-task control, eight named Session cases, sixteen SDK
launches and a successful check of the serial log. The control uses
a POSIX queue. The SDKs keep the revision 18 Unix stream. Do not
combine their results into a claim about a single transport.
See [the writer results](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#a-surviving-writer-outside-the-first-cgroup) and [the earlier guest results](../../../docs/notes/investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#linux-guest-launch-limits).
