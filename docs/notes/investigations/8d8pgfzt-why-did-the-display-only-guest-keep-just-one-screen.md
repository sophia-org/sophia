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
Test a real worker lease inside the donor owner before the next
package. Keep the primary card path and the existing admission rules.

Run 20 tested only the trial script for `niltempus-a58ba4fd2a4fd551354b`.
The guest restored the prior release after a timed stop and after
early logout. A prior login worked after each restoration. A new
package needs its own script pins and rehearsal. The SHA-256 of
`run20/SHA256SUMS` is
`620d1431a5a30dea22a48de5504210b27d857ffc7976bb670deb63c8069ae139`.

## Validation and remaining work

Keep [t552](../../../todo.md) open. AMD export worked off screen.
Only the renderer failure has been captured in a running guest.
The first dock trial had no corresponding renderer failure. Use the
ordinary log to identify the stage on the next supervised trial.
The managed session still has to import the buffer on the real dock,
present a distinct picture on each screen, move the pointer between
them, cover both on lock and handle unplug and reconnect. Record
whether the first flip needs a retry.
