---
id: 8d8pgfzt
date: 2027-01-01
kind: investigation
status: investigating
tags: [investigation, rendering, session]
---
# Why did the display-only guest keep just one screen?

## Question

Can the managed login use one card to render a frame for a second
card that has no render node? This is a prerequisite for the
[x13 DisplayLink test](../plans/cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#t552).

## Evidence

On 2027-01-01 two disposable Void guests ran the private package
`niltempus-ff87485a036b898cdc29`. Sophia `a0f125e3b` is on
`refs/mini-private/t552-managed-log`. Niltempus `ae27de661` sets
`SOPHIA_ENABLE_DISPLAY_ONLY_SCANOUT=1` in the managed entry. Hagia was
`e02b88e6b` and Konche was `b1465600a`. The six client hashes matched
the review in Niltempus `da06920ec`.

- Run 9 upgraded from `niltempus-1e115aa4e0b5202087bd` with only the
  rendering card present. The switch reached Sophia. The guard armed
  without adding the account to the input group. Lock rejected the wrong
  password and accepted the right one. Normal logout returned 0. A second
  login ended by the emergency chord with status 130 and restored the
  console. Rollback restored the prior release, which logged in without
  the switch and exited cleanly.
- Run 10 loaded vkms alongside virtio-gpu before either login. The prior
  release left the console on vkms. The trial did too. These are different
  releases, so this comparison does not isolate the switch.

The Mini holds the receipts under
`~/.local/state/sophia/x13-guest-20270101/`. The SHA-256 digests of
the verified checksum lists are

| File | Digest |
| --- | --- |
| `run9/SHA256SUMS` | `3357cea039fe33e0be0b888c212139b108967d80b5f6c8e753f33b63d34a0409` |
| `run10/SHA256SUMS` | `9d4f50a8f91e29a897d08c4ec25ed3465b64acee37ebcd596853cded978f5360` |
| `run11/SHA256SUMS` | `c8d8ad40d94cbb4c7bfcea61a0cab499209ef2c4254779d1b463e6f7322c1374` |
| `t1/SHA256SUMS` | `7b6c592adca116f09424da0b8df13cefa59a7a8bc7684f76ff2e9d449b600542` |
| `t2/SHA256SUMS` | `2a681d65c61733938b4cf81056ff281b4695c4068e84b94325b04e1e2b1a443f` |
| `run14/SHA256SUMS` | `11610f81b84527f589f60bd4832dddf996f7dc1f302dd59cfea0ae5a361fb8ba` |
| `run15/SHA256SUMS` | `5f0c3272d436092308c025b01b6fc83da8135c443f70d911c3888be5c74627dd` |
| `run16/SHA256SUMS` | `7ae6cd226605341b450e0607a40a64b1aba959c0bbbe5eb944b7fb95e4c3541f` |
| `run17/SHA256SUMS` | `06e9fd53b784f83af80d5b037011c4d3b8d734b05fb70221f7dd2536f0f94ad9` |
| `dock-trial1/SHA256SUMS` | `2318beffb157edc2c3fd0c8f87b1384b90cb32807723672d4e6a1545bcca0e68` |
| `amd-offscreen/SHA256SUMS` | `a7b215432bdd9d969e84746f0f570128104124b8c8d631b0c541ff6d56130096` |

## Finding and resolution

In `run10/101-decoded.txt`, records 7 and 8 mark both heads ready.
Record 27 resolves two outputs. Record 31 reports
`GbmSurfaceUnavailable` on the second renderer's first request.
Record 38 refuses startup and records 41 and 73 resolve and commit a
single output. In `101-screens.txt`, virtio-gpu scans out Sophia's
3840×2160 frame while vkms still scans out the console's 1024×768
frame. Logout returned 0 and the groups drained.

The failure lies after display discovery and before a borrowed frame
reaches the display card. The first error alone cannot identify which
buffer layout failed last. In the native EGL renderer,
`output_candidates.rs` already offers XRGB8888 with linear usage and no
modifier list. In `candidates.rs`, `preferred_scanout_failure_detail`
can retain an earlier error across later attempts.

### Which attempts failed

Run 11 used `niltempus-8fbaede0e06f39d859d8`. Only the Sophia pin
changed, to `18e7aeee8` on `private/t552-surface-detail`. The new
diagnostics captured six attempts at the second output's first mixed
frame in `run11/101-decoded.txt`, records 31 through 36.

| Attempt | Format | Modifier list | GBM usage | Failure |
| --- | --- | --- | --- | --- |
| 1 | XR24 | Linear | 21 | Surface creation, errno 22 |
| 2 | XR24 | Linear | 5 | EGL buffer swap |
| 3 | XR24 | None | 21 | EGL buffer swap |
| 4 | XR24 | None | 5 | EGL buffer swap |
| 5 | AR24 | Linear | 21 | Surface creation, errno 22 |
| 6 | AR24 | None | 5 | EGL buffer swap |

Usage 5 requests scanout and rendering. Usage 21 adds linear storage.
Four attempts created a surface but failed at `eglSwapBuffers`. The
record does not include the EGL error. Record 45 reports
`no_render_sibling` during recovery. Record 49 adjusts the mode, and
record 79 commits one output. The login group drained on logout.

When Session gets an unnamed hardware failure it tries an advertised
mode near 60 Hz. That explains the 3840×2160 fallback. The control
login used 1280×800. The trial did not establish that the panel had
already shown a frame at the control's mode.

Private change `5c4a99bdb` names the head if the borrowed renderer
cannot produce its first picture. Adaptive recovery can then leave
out that connector and keep the other output's settings. On Bean,
4 backend and 46 Session cases passed in the first filter, followed
by 6 first-picture cases and strict Clippy. The receipt is
`~/.local/state/sophia/t547-p5.qSHhLr49/gate-5c4a99bdb/gate.log` on
the Mini, SHA-256
`f2f27c265eea348d75a92e3d807adc45b2954ff967427595976065a209be3f25`.
Run 11 predates this change.

### The same surface on the primary and render nodes

The isolated `t1` probe used the guest's Linux 6.18.71 kernel and the
package's Mesa 26.2.3. Both nodes reported `kms_swrast` and llvmpipe.
Each process tried the same six layouts at 1024×768 without a mode
change. Sophia was not running.

On both nodes, attempts 1 and 5 failed at surface creation with
`EINVAL`. Those requests combined the linear usage flag with a
modifier list. Each of the four remaining attempts on `card0` swapped
and locked a linear buffer with one plane. Each on `renderD128`
failed at swap with `EGL_BAD_ALLOC`. Mesa reported that the kernel
refused `DRM_IOCTL_MODE_CREATE_DUMB`. The direct buffer creation
test in the same guest also succeeded on the primary node and returned
`EACCES` on the render node.

This explains all six refusals for this software guest. It leaves open
whether a different renderer can export a usable buffer to the dock.

The separate `t2` attempt to start a virtual 3D device was inconclusive.
QEMU exited while paused, before the guest ran. The launcher did not
save an exit status or identify the cause. No 3D allocation was tested.

### Keeping the panel mode during fallback

Run 14 used `niltempus-c2a97397a55adbcab7d9`, with only Sophia changed
from run 11 to `5c4a99bdb` on `private/t552-first-picture-refusal`.
The test deliberately used the software renderer that failed in run 11.
The same six attempts failed again. One replacement followed the
startup refusal. Records 47 and 80 in `run14/101-decoded.txt` show
one output resolved and committed with zero adjustments.

The kernel timings in `100-modes.txt`, `101-modes-early.txt` and
`101-modes-late.txt` agree. The panel kept 1280×800 at 75 Hz and the
console stayed on vkms at 1024×768. The trial logged out with status 0,
no remaining user processes, groups or guards and no OOM record.
This demonstrates fallback at login. It does not establish a second
picture, recovery after hotplug or behavior after a successful flip.

### Off-screen export on the x13

In one unprivileged probe the x13's AMD render node used Mesa
`radeonsi`. The first XR24 request combined a linear modifier list
with linear usage and failed with `EINVAL`. The second, using the
linear modifier with usage 5, drew, swapped and exported a 1920×1080
buffer. It had one plane, modifier 0, stride 7680, offset 0 and size
8,294,400 bytes. All 4,800 samples of the mapped buffer matched the
drawn color. Both requests without a modifier list returned an
unspecified modifier. Neither establishes a linear layout.

Only the AMD render node was available to the probe. The session
records before and after were identical. The probe used its own
surface and did not open the dock or change a display.

### Managed stop and rollback

Runs 15 and 16 used the same private desktop as run 14,
`niltempus-c2a97397a55adbcab7d9`. The prior release was
`niltempus-1e115aa4e0b5202087bd`. Both were disposable guests.

In run 15 the managed login refused a switch to tty2. Session drained
the outputs, logged `sophia_live_session_vt` with `status=rejected` and
`phase=request`, and stayed on tty7. The intended command never ran on
tty2. The record does not give the cause of the refusal. The bar and
launcher restarted and Session tried the borrowed display again.
This leaves [the VT round trip](../plans/8jcykhdc-secure-session-lock-authority-and-lock-provider-role.md#t297-attended-acceptance)
open for the installed seat.

A timer started on a separate console before login invoked the installed
`sophia-stop hagia` after 180 seconds. It returned 0. Session reported
143 after TERM. The wrapper, guard and groups were gone, the keyboard
was back in Unicode mode and the greeter returned. Run 15 stopped
before a logged-out rollback.

Run 16 avoided switching consoles within Sophia. The guest upgraded
while logged out. After an early normal logout the timer stopped
without signalling another process. Rollback restored the prior release
and its original permission files and removed the trial's files. The
timer declined to stop the prior login. That login then ended normally
with no groups or guard left. Activation ran as root on the guest
console. These checks used virtual devices and did not exercise a
physical dock or a stalled driver.

### First physical dock login

Run 17 rehearsed the single-script procedure in a disposable guest.
The timer stopped a trial login at 180 seconds. On a second pass
the script survived logout from the prior desktop and restored it
after the trial login ended early. A concurrent start and an
out-of-order restore were refused. The guest used a root console.
It did not exercise sudo or recovery after a power loss.

On January 1 the x13 ran one managed login on
`niltempus-c2a97397a55adbcab7d9` with the DisplayLink dock attached.
Mason saw a normal laptop panel and a blank external monitor.
The dock picture **failed**. The fallback kept the panel usable.

The display records show both heads ready. Session resolved two
outputs with no adjustments, then reported a hardware refusal
112 ms later with `failure_code=unclassified`. It committed one
output with no adjustments. The retained records contain no renderer
failure or allocation attempt. They do not identify which preparation
step failed or establish that import or a flip succeeded.

The login ran from 16:01:11 to 16:03:25 and exited with status 0.
The script restored `niltempus-1e115aa4e0b5202087bd` and verified
the restored selection and permissions. The receipt contains the
display records, the operator observation and the rollback log.
It excludes the rest of the session log.

## Testing preparation diagnostics

The first diagnostic package, `niltempus-f437737217795ea3804b`,
used Sophia `616c56040` and the other inputs from run 14. In run 18
the second renderer failed at event 37. Startup refused the layout at
44 and committed one output with no adjustments at 80. The panel kept
1280×800 at 75 Hz. Both logins drained and the guest shut down.

The logging check failed. The decoded daily log had no
`sophia_live_scanout_prepare` record. The CLI selects names in
`scanout_diagnostics.rs` before the Session filter runs. The new name
was missing from that first selection. Testing the Session filter
alone missed it. SHA-256 of `run18/SHA256SUMS` is
`df84dc18558ceef355351e3e3ea30353e67d54d0a25d44464f8e5e186a91ef9e`.

Run 19 passed on `niltempus-a58ba4fd2a4fd551354b` with Sophia
`ded685ccf`. The CLI now admits that exact name on the exporter
target. A regression test covers both the CLI and the stored log.
Event 38 in the ordinary log recorded the failure once.

```text
sophia_live_scanout_prepare schema=1 status=refused output=2 head=2 stage=Renderer reason=RendererExportFailed detail=GbmSurfaceUnavailable
```

The six renderer attempts keep their own error details. The panel
kept the control's full 1280×800 timing at 75 Hz in both readings.
One refusal led to one replacement and one commit with zero
adjustments. The input guard was armed. Both logins drained and the
guest powered down. The SHA-256 of `run19/SHA256SUMS` is
`84baf4afc88261e8c232885a4e23cd0855fc8e5fc94bb70576db884be7a0eeeb`.

## The worker handoff to a different card

On `ded685ccf`, the worker lease's `export_scanout_dma_buf_fds`
in `exporter/worker/lease.rs` always returns `Ok(None)`. The donor
owner in `exporter/export.rs` delegates to that lease and reports
that it does not share the display card's DRM file. In `prepare.rs`
that combination yields `ScanoutExportFailed` before PRIME import.
The renderer can draw successfully and still have no way to hand
the picture to the other card. A worker on the display card's own
file already has local handles.

This is a defect visible in the source. The first physical trial
did not log the failing stage. Run 19 stopped earlier in rendering.
A test with a real worker lease in the donor owner reproduced the
missing export. At `88041759a` a worker rendering for another card
sends the plane files with the frame. The lease returns duplicates.

Run 20 tested only the trial script for `niltempus-a58ba4fd2a4fd551354b`.
The guest restored the prior release after a timed stop and after
early logout. A prior login worked after each restoration. The SHA-256 of
`run20/SHA256SUMS` is
`620d1431a5a30dea22a48de5504210b27d857ffc7976bb670deb63c8069ae139`.

### Second physical dock login

On 2027-01-01 the production exporter and worker at `154f1eafb` ran on
the x13's AMD `renderD128` with host Mesa 26.2.8. The donor admitted a linear
1920×1080 XR24 frame with one plane, stride 7680 and offset 0. The file
still held 8,294,400 bytes after the lease ended. This off-screen check
measured size only. Run 21 rehearsed the timed stop and rollback in a
guest whose second renderer still failed at allocation.

On the same revision, `niltempus-2cd03c34f15399a49c9b` started a
managed x13 session with two outputs and no adjustments. The kernel
reported both connectors enabled. Mason saw an extended desktop,
moved the pointer onto the Dell and opened a window there after
switching focus. This build had just one bar. At 180 seconds the timer
stopped the login and the script verified restoration of the previous
release. The trial did not measure tearing or frame freshness.

### Cursor and reconnect on the x13

On `niltempus-c672f4c2799074ba8082` Mason saw no pointer on the Dell
with the lid closed. Session routed 223 pointer events in 20 seconds
without identifying the input device. Later, after lid and cable changes,
Session stopped with `preview_image_pending`. The fatal record identifies
neither the client nor the call site.

On 2027-01-02 the x13 ran `niltempus-f5a316d87b2afdbd9aab` with
Sophia `7231040bd` and Niltempus `f076c0433`. Sophia used an atomic
cursor plane on the laptop and drew the pointer into the Dell's frame.
Mason saw the pointer on the Dell with the lid closed. In 10.039 seconds
on the Dell alone, Session admitted 583 cursor changes. The desktop
repainted 10.96% of the combined target area across 622 frames. This
includes application updates and says nothing about GPU time or USB
latency.

One login committed five layouts in order. Both screens started, the
Dell remained when the lid closed, both returned when it opened, the
panel remained after unplugging, and both returned after reconnect.
Mason confirmed the pointer worked after reconnect. The kernel showed
`card0-eDP-1` and `card1-DVI-I-1` enabled. The Dell used a timer with a
16,666 µs minimum period because the sequence query was unsupported.

After the final commit, the sample through 13:31:43 UTC counted 136
scanouts and 136 retirements in aggregate. The delivery log reached
its detail quota. No runtime fatal or image migration record appeared.
The departing display owners drained. The login was still running.

### What the software tests cover

At `7231040bd` a pending image delays the affected repaint or software
Present. Injecting that condition failed both regression tests before
the fix. In a separate stress test, two Presents retired once each
after 512 deferrals. The other output stayed queued during 512 deferred
ordinary repaints. The physical reconnect did not establish that this
race occurred again.

Guest 14 used the same desktop package with a test profile and one
virtual card. A window on workspace 5 kept drawing through repeated
changes. Across five removals and four returns the workspace followed
the surviving screen and returned to the second screen. Interaction,
single-screen lock and teardown passed. The separate strict checker
refused the planned launcher replacement as a premature shell exit.
Both cursors used the legacy hardware path. No image migration or
borrowed renderer ran in this guest.

### Evidence digests

| SHA-256 list | Digest of the list |
| --- | --- |
| `donor-native-run1/SEAL` | `385d49a61f85add620533ff2e56e9f399bc0e1b2f41e63a93cd6168612bfdd97` |
| `run21/SHA256SUMS` | `04b276d656bc4313584c7be5aed5cba39ab62b71830a263d5bd2f88dc5082534` |
| `dock-trial2/SHA256SUMS` | `9ab6427b24a71edbe5a7c0576defbdf4074a2681f07ad6d56afa9afcb3ce4b5c` |
| `guest14/SHA256SUMS` | `609fd89b4d25b1025f15bebdd0aa00bb10fb08d27b3ae1fcdc38d32627b72d34` |
| `display-review-7231040bd/receipt/RECEIPT.sha256` | `03d4ee56735c88b213dee53a5011bd3a8c456f6a1e030bae5894b543a260be37` |

The last receipt includes the package manifest, the regression logs
and `reconnect-check.log`. Its `baseline-c672.log` and
`actual-7231040bd.log` cover different logins.

## Validation and remaining work

On `7231040bd` the Linux `cargo xtask check` in `bean.log` passed
these tests with simulated devices and errors.

- `no_gpu_or_several_leave_a_display_only_card_without_a_renderer`
- `excluded_gpu_is_not_inspected_even_after_card_renumbering`
- `a_refused_import_gives_the_slot_back_and_leaves_nothing_on_the_card`
- `display_cursor_cannot_leak_onto_the_first_lock_cover`

Run 19 exercised a real allocation failure on the software renderer.

### Current resumption

Keep [t552](../plans/cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#t552)
open. On one signed release, show distinct pictures and a bar on each
screen, move the pointer across them and verify both lock covers.
Unplug, use the panel, reconnect and repeat the two-screen check.
Record the active modes, rendering and display cards, buffer path,
completed flips per screen, any first-flip retry and final logout
cleanup. Verify that login without the dock leaves the panel usable.
