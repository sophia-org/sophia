# How the GPU panel uses 9P

The managed Linux desktop can select a GPU drawing sheet for the top bar
at login. The bar draws one picture. Session takes a GPU copy and displays
only its own copy. **9P carries the decisions about the picture. The pixel
bytes stay on the graphics device during an ordinary update.**

This is the first use of the [Session-owned storage design](notes/decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md).
The reviewed single-output desktop uses it by default. Building Sophia
alone leaves it off. Revision 17 and capability bit 26 belong to this
paired implementation. They have no public compatibility guarantee.
The [shared pixel memory contract](sophia-shared-pixel-memory.md),
[ordinary application protocols](sophia-application-pixels-v2.md) and
[public shell files](sophia-shell-files.md) keep their existing meanings.

## Check a running desktop

On a managed login, inspect the current session on the desktop host.

```sh
run=${XDG_STATE_HOME:-"$HOME/.local/state"}/sophia/managed-session/current
grep -E 'sophia_panel_sheet|sophia_shell_component .*role=bar ' "$run/notable.log"
```

Follow one bar slot and the same connection and content grant epochs.

| Record | What it proves |
| --- | --- |
| `status=launch cause=selected` with the slot | Session selected the reviewed sibling executable. |
| Bar `status=negotiated`, `revision=17 gpu_mode=direct` | The protected bar and Session agreed on the sheet profile. |
| `status=start` and `status=custody` | Session began the attempt and recorded the reservation and the loan separately. |
| `status=shown` with nonzero `candidate` and `presentation_epoch` | The display reported presentation. This is the first visible success. |
| `status=stop` followed by a fresh ordinary connection | The attempt ended. Check the cause and the ordinary bar's own negotiation and presentation. |

A launch, an acknowledged offer or a live bar process alone cannot prove
presentation. Check for a later stop. A revision 13 lean bar is the
ordinary GPU recovery path. Launcher and other component revisions are
independent. At shutdown the summary counts copies, late results,
withdrawals and busy slots. Cadence records split display intervals into
setup, ready, copy and retirement phases. Zero measured intervals cannot
establish a frame rate.

A useful smoke test is to open a terminal after the first shown bar,
then open and close a native CPU-rendered window. Check for completed X
Present events, committed layouts, a live panel and no new fatal record.
If the login ended, read its own `failure-cause` and `events.*.v1` in
the retained session directory. The `current` link can move at login.

## Which path carries each picture?

| Path | Pixel storage and transfer |
| --- | --- |
| Earlier shared ring | The producer and receiver share memory slots and coordinate publication and reuse. The slots already used shared memory. |
| Revision 16 rehearsal | A separate local byte channel transfers a bounded picture into Session storage. This was the CPU trial. |
| Revision 17 bar | One shared drawing allocation and two private GPU destinations. A single local descriptor transfer supplies the source. Each accepted update needs one GPU copy. |
| Other windows | Native applications, X11 clients, other shell roles and the ordinary bar retain their existing transports. They can share a composed frame with the new bar. |

The term *unified* describes the intended ownership and presentation rules
across roles. The new carrier currently covers the bar. A working terminal
beside it demonstrates composition. The terminal still speaks X11.

## From login to a displayed picture

1. The desktop build pairs the bar program name and digest with Session
   and the verifier public key with the bar. Session checks one direct GPU
   bar, discrete input, the lean recovery configuration and one active
   output. A disconnected configured connector does not count as active.
   An initial wait for the first output preserves an unspent attempt.
2. The login owner, Session and the supervised bar check the running
   peers, role connection, grant and render device. The owner records a
   debit before a handle can leave. Session opens the render node afresh.
   Setup requires a 64-bit Linux host, supported device operations and
   nonzero, fully CPU-visible VRAM as reported by amdgpu. Unknown memory
   figures or failed mapping cause refusal.
3. The setup worker clears the entire source object, including stride
   padding and the tail, inside a write-only DMA-BUF sync bracket. The
   bracket and successful unmap establish initialization. There is no GL
   clear fence. Only the retained source goes to the bar, once, through
   the adjacent `t533.sheet` socket. The protected 9P stream carries no
   descriptors. The bar never receives either private destination.
4. Session and the bar compare the retained object's device and inode
   and the complete discovery record before the first draw. The login
   owner signs one approval bound to the fresh request. The bar checks
   the signature and exact connection, imports the LINEAR XR24 image,
   finishes its GPU work and offers the sheet. It waits for a matching
   release before writing again.
5. The copy worker checks `POLLOUT` on Session's retained object immediately
   before submission. A clean check covers earlier readers and writers.
   Session blits on the worker context, inserts a fence on that same
   context and flushes. Only confirmed success on that job can publish
   the copy. A pending poll is normal. A query error proves no completion.
6. Each copied picture has resource ID 1 and the next copied generation.
   The bar still needs a frame permit and a candidate. A presented
   candidate makes the associated input targets active. Preparation alone
   cannot do so. The previous generation retires separately.
7. Native composition samples the private picture under a reader lease.
   A submitted read ends on its output context's exact fence. An old
   reader can outlive replacement, lock or stop. A slot stays unavailable
   until every reader is done. The panel cannot be offered for direct
   scanout or an overlay plane.

### One successful update

After the initial handoff, the same sheet serves successive draws. The
bar can reuse its source before the compositor has finished with the
private copy.

```mermaid
sequenceDiagram
    participant B as Bar
    participant S as Session
    participant D as Display
    B->>B: Finish drawing into the shared sheet
    B->>S: Offer n on 9P (SS1O)
    S->>S: Copy into a free private image and confirm the fence
    S-->>B: Release n as copied (SS1R)
    Note over B,S: The bar also waits for the write reply
    B->>S: Request a frame permit
    S-->>B: Grant the permit
    B->>S: Submit the candidate with the copied resource
    S->>D: Compose the private image with application layers
    D-->>S: Report presentation
    S-->>B: Presented with the display epoch
    B->>S: Retire the previous resource
    S-->>B: ResourceReleased after the previous readers finish
```

A first picture has no previous generation to retire. An update that
ends in withdrawal or lateness stops before the permit request.

### Private sheet records

Discovery is a read of `sheet`, including EOF at offset 128. Open
`sheet-offer` once for writing. Each record starts with four ASCII
bytes and its total length as a little-endian 32-bit integer. Remaining
fields are little-endian 64-bit words, in the order below.

| Record | Bytes | Payload |
| --- | ---: | --- |
| `SS1D` | 128 | Connection epoch, content grant epoch, topology, output ID and generation, allocation ID and generation, scale generation, width, height, render major, render minor, pitch, object bytes, XR24 fourcc |
| `SS1O`, `SS1R`, `SS1N` | 96 | Connection epoch, content grant epoch, topology, event sequence, offer number, allocation ID and generation, output ID and generation, freshness, status |

An offer (`SS1O`) has sequence and status zero. Offer numbers start at
one. The event journal carries the release (`SS1R`) and redraw request
(`SS1N`). Release statuses are 1 copied, 2 withdrawn and 3 late. The write
reply and the release can arrive in either order. Only one offer can be
outstanding. A redraw advances freshness and has number and status zero.
An old draw keeps its original freshness and can only be withdrawn.
A release for equal numbers on another connection cannot end custody.

See [discovery and binding](../crates/sophia-runtime/src/shell_transport/files/sheet.rs),
[offer and journal checks](../crates/sophia-runtime/src/shell_transport/files/export/sheet_offers.rs)
and the [copy owner](../crates/sophia-renderer-live/src/panel_exchange/owner.rs).

## Failure and recovery

| Condition | Result |
| --- | --- |
| No destination free | Withdraw the offer. Request a fresh picture when a slot becomes available. |
| Exact unused or completed work observed from 500 ms to under 2 s, still wanted | Return late, discard the update and keep the last eligible picture. Three consecutive late results end the attempt. A timely copy resets the count. |
| Unknown end, fence error or outstanding work at 2 s | End the attempt and retain uncertain resources. No new submission or guessed release. A stalled owner can miss the deadline even if a report was queued. |
| Lock | Hide the panel and revoke its input and new reads. Withdraw pending presentation. Withdrawal neither adds to nor resets lateness. Copy deadlines keep running. |
| Unlock | Request a fresh picture. The bar area stays empty until a fresh presentation or recovery. The first-show budget is 10 seconds of unlocked time. Another lock pauses the remaining budget. |
| Output loss, additional active output, size or scale change, revoked grant or lost reader | Hide the old picture and use ordinary recovery for the rest of the login. Never stretch a stale picture. |

Three late results can leave a picture stale for nearly six seconds of
copy time plus drawing and recovery. Repeating two late copies followed
by one timely copy can keep a slow bar active indefinitely. If Session
itself dies the login ends.

Each allocation is capped at 4 MiB. The 12 MiB reservation covers the
source and both destinations. The source debit survives local retirement
once the handle might have left. Read `held` and `retained` together.
The latter can overlap the former while the worker is live. The login
owner prevents another loan in that login. `restart_scope=UNPROVEN`
records the remaining uncertainty about the last external reference.

## What the terminal failure taught us

Release 107 displayed the panel, then the first GPU application Present
could end the login with `GPU content is unavailable to the CPU renderer`.
The CPU backing pass tried to read the GPU-only panel. In release 108
that pass skips the sheet. Native composition retains it on GPU and CPU
application updates and ordinary repaint. Explicit CPU capture still
refuses a frame it cannot represent. This avoids a silent incomplete
capture or a readback on every frame.

On the single-output Linux desktop on 2026-12-29, revision 17 reached
`shown`. Two terminal windows remained open while a native colour demo
was launched, clicked and closed. No fallback or Session fatal appeared
during that check. The [regression tests](../crates/sophia-backend-live/tests/support/lifecycle_tests/sheet_mirror.rs)
exercise mixed presentation, repaint, CPU updates and explicit capture
with simulated display targets.

The copy worker isolates waits and mapping from frame scheduling. Mesa
can still serialize submissions for the device. Work attached between
the readiness check and the blit can delay unrelated frames. A failed
page fault during the one-time CPU initialization can deliver SIGBUS to
Session even with fully visible VRAM. The live smoke test does not prove
bounded driver progress, final external release, multi-output operation
or general availability to other roles and hosts.
