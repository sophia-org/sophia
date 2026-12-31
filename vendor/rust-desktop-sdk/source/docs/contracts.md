# Pinned contracts

`spec/sophia-shell-files-v1.kdl` is a pinned copy of the file contract Sophia
owns (`protocol/sophia-shell-files-v1.kdl` in the Sophia repository).
`spec/sophia-shell-files.md` is the normative text of the file
contract (custody, retry, snapshot pins, role outcomes) that the client
implements, `spec/sophia-wm-files.md` the envelope, custody and retry rules
it adopts, `spec/sophia-9p-profile.md` Sophia's 9P2000.L subset, and
`spec/references/diod-9p2000L-protocol.md` the pinned dialect text, which is
GPL-licensed and kept for reference only under its own notice.
`spec/sophia-lock-files-v1.kdl`, `spec/sophia-lock-files.md` and
`spec/golden/sophia-lock-files-v1.records` are the lock provider contract, its
text and Sophia's golden records, which `sophia-lock-protocol` must render
byte for byte. They are pinned from Sophia's signed master merge `61d545c90`,
but the contract still marks itself revision 1 (draft): the lock codec is
experimental and can change incompatibly until Sophia accepts the contract
explicitly. A lock provider only renders: the contract carries no secret and no
unlock.
`spec/SHA256SUMS` holds every digest; Sophia's gate refuses a vendored SDK
whose copies differ from its own.

## Native applications

The [application files](../spec/native-application-files.md),
[record schema](../spec/sophia-application-files-v1.kdl) and
[examples](../spec/golden/sophia-application-files-v1.tsv) cover window
lifetime and input. [Application pixels v2](../spec/sophia-application-pixels-v2.md)
adds an explicit choice for a single connection. Its
[schema](../spec/sophia-application-pixels-v2.kdl) and
[vectors](../spec/golden/sophia-application-pixels-v2.tsv) use the
same layouts and image size checks as version 1.

The matched Linux build uses [revision 19](../spec/sophia-pixel-pull-v1.md)
for both roles. Build `sophia-colour-rs` with `experimental-pixel-pull` and
run it with `--native` under the authenticated launcher. A cancelled
offer still needs its matching release, including cancellation before a
copy request. The client never retries on the ring protocol.

## Shared pixel records

The [contract](../spec/sophia-shared-pixel-memory.md) and
[KDL](../spec/sophia-shared-pixel-memory-v1.kdl) define version 1.
The independent codec in `sophia_shell_protocol::pixel_ring` checks
1,755 records, 35 layouts and 86 admissions from `spec/golden/`.
Host qualification and channel negotiation remain separate.

## Session-owned shell transfers on Linux

The [transfer contract](../spec/sophia-shell-transfer-v1.md),
[layout](../spec/sophia-shell-transfer-v1.kdl) and
[shared vectors](../spec/golden/sophia-shell-transfer-v1.tsv) define
the revision 18 profile. The example below uses the single-target
fixture with equal connection, grant and channel IDs. The protocol also
permits distinct IDs and two targets, which this example rejects.

The opt-in `experimental-panel-st1` feature in `sophia-shell-client`
provides the `private-panel-st1` test executable. With no arguments it requests only
revision 18 with mask `0x08000781` and accepts only an exact revision 18
welcome with `0x08000783`. Neither mode retries another profile or
enables host policy.

The caller supplies a trusted role socket and equal connection and grant
epochs. The client checks that the role socket and sibling `pixel-v1.sock`
have the same peer credentials and that the server runs under the client's
UID. It opens `pixel-transfer-v1` on the authenticated 9P connection.
This profile covers one 1920 by 24 bar with full damage, one output and
one outstanding offer. Use a dedicated thread for blocking operations.

In transfer-only mode, `Panel::draw` borrows the source through accepted resource status and
producer release, then submits retirement. `Panel::collect` waits for
every destination return after the final reader lets go. Neither operation
proves presentation. Loss, timeout or refusal drops the owner and closes
both sockets without replay. The SDK does not select this profile by default.

The example's `--frames` option selects `Mode::RetainedPair` through
`Panel::connect_with_mode`. It requires exactly two draws and revision 18
with request `0x08040781` and welcome `0x08040783`. The
[retained frame contract](../spec/sophia-shell-transfer-frames-v1.md),
[layout](../spec/sophia-shell-transfer-frames-v1.kdl) and
[vectors](../spec/golden/sophia-shell-transfer-frames-v1.tsv) reuse the
revision 13 frame layouts without embedded images or a ring.

Each draw waits for transfer status and producer release before submitting
its frame. The second frame retires the first. The peer requires both
Presented notices, accepts the predecessor return only after the second
Presented and waits for both that return and stream closure before reporting
`settled` and `returned`. The last displayed resource stays until disconnect.

## Launcher over shared pixels

The native launcher can draw in one inherited 4 MiB source instead of
uploading its pictures. The [revision 19 profile](../spec/sophia-shell-pull-v1.md)
requires and accepts exactly `0x100009a0`, only on an authenticated
connection on Linux x86-64. Opening, input, frame demand, presentation and
retirement are those of the other launcher revisions.

Use `ShellClientOptions::launcher_pull` with `ShellConnection::from_attached`,
then give the `ExclusivePanel` to `NativeLauncherSession::pull_bind` after the
first allocation. A local refusal gives the source back. Call `pull_rebind`
after each later allocation. It never waits: `PullRebind::LoanOpen` means the
last loan is still open, and `PullRebind::PlaceChanged` means the source cannot
be used there.

Both SDKs keep the same rules:

- A picture is settled and registered during dispatch, once its status, its
  return and the write reply have all arrived. A cancelled one must be drawn
  again. A picture may be shown only on the allocation it was drawn for.
- The caller names each picture. A new id is higher than every earlier one and
  starts at generation 1. Each reuse adds exactly 1, also after a cancel. A
  connection has at most 16 ids, or fewer if Session grants fewer.
- A new opening may change the size but nothing else. After a change of
  output, scale or topology the launcher must exit and be started again.
- A local refusal sends nothing. A wrong loan record, status or discovery
  ends the session.

`tests/support/panel_launcher.rs` covers the rules with a scripted peer. A live Session has not been tried yet.

## Private bar and popout profile

The [revision 19 profile](../spec/sophia-shell-pull-v1.md) requires
`0x30040781` and accepts exactly `0x30040783`. One loan covers one
picture at a time. A scene lists the bar first and changes at most one
picture. Even a cancelled loan needs a matching source return and write
receipt before reuse. Ordinary single-surface clients keep their limits.

On Linux x86-64, `sophia-shell-client` enables `panel-pull` by default.
It accepts only the profile with a bar and a popout, `0x30040781`. The bar-only
profile, `0x10040781`, still needs the `experimental-panel-pull` feature.
Use `ShellClientOptions::panel_pull` with `ShellConnection::from_attached`
on the authenticated shell connection. Before sending anything on the role
or launch channel, check both with `ExclusivePanel::session_pins` and keep
the pins until disconnect. After the bar grant, transfer the
single 4 MiB `ExclusivePanel` to `bind_panel_source`. Keep its inherited
descriptor stable and respect the sole-writer requirements of
`ExclusivePanel::inherit`.

Call `bind_panel_popout` after the child grant and drive the connection
until `panel_popout_ready` before painting. On dismissal use
`release_panel_popout` and retire the old picture in the bar-only scene.
Wait for ResourceReleased before reusing its resource ID. The separate
panel frame codec accepts the pair only on this negotiated path.

`examples/sophia-panel-rs` is a complete client: one bar and one popout. On
2026-12-31 it ran against a live Session, built from Sophia `d7aec6cc7` with
`native-pixel-popout`, in a disposable virtual machine with one 1280x800 output.
It opened and closed its popout by click, by a press outside it and by a lock,
came back after unlock and left at logout.

Expect these from a live Session. It closes a frame stream whose credit goes
unused, so open the next one when a frame is ready. It cancels every frame while
locked, so wait before trying again. A press outside the popout arrives as an
`Action` of kind 2, to acknowledge.

With default features disabled, enable `panel-pull` explicitly to use
this adapter. The older `experimental-panel-pull` feature also enables the
ST1 fixture. Neither feature grants the client a role or a source.

## Shell revision 21 and admin version 2 drafts

The [shell draft](../spec/sophia-shell-r21.md) describes named openings
and keyboard input in a popout. The [admin draft](../spec/sophia-admin-files-v2.md)
describes requests for a named opening. Their layouts and golden tables
are included for review. This SDK implements neither draft. It does not
offer shell revision 21 or issue admin version 2 commands.

## Shell revision 20, selection, Limits, scenes and pointer records

The [revision 20 draft](../spec/sophia-shell-r20.md), its
[layout](../spec/sophia-shell-r20.kdl) and its golden tables
`spec/golden/sophia-shell-r20-*.tsv` are pinned copies. A hidden codec
needs the `experimental-shell-r20` feature of `sophia-shell-protocol`, off by
default.
It covers the four selections, the 296-byte Limits object and `TARGET_POINTER`:
target flags, the five pointer events, `PointerAck`, `Action` of kind 4, and what
a client keeps of hover, press, unacknowledged records and held actions. It also
covers the `FrameCommit` of a bar and its popout, with target flags and up to 128
targets. The tests use the selection and Limits tables, every field of the
pointer records in the layout, the target flags of every pointer row and the
scene rows without an overlay. No table row runs against a Session. Overlays have
no codec, and neither does a scene of three surfaces.

A default build offers no revision 20, and no Sophia host accepts it. The
`experimental-target-pointer` feature of `sophia-shell-client`, off by default
and for Linux x86-64 only, adds `ShellClientOptions::panel_pointer`: exactly
0x70040781 at revision 20, on an attached connection.
`FrameStream::submit_targets` commits 128 flagged targets. `take_pointer` returns
pointer events and actions in order, `enqueue_pointer_ack` acknowledges what was
taken, and `enqueue_pointer_answer` answers an action that is still held.
Everything else keeps the revision 19 records, and any other answer from the host
ends the connection. Its tests use a scripted host. It has not run against a
Session. The same feature of `sophia-panel-rs` turns the example panel into one
slider that takes the wheel and a drag, for a disposable desktop only. It prints
each record and ack.
