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

## Shell revision 22, selection, Limits and reading the bindings

The [revision 22 draft](../spec/sophia-shell-r22.md) lets one bar connection
serve several outputs. An outside client uses it through `sophia-shell-client`, as
[below](#a-revision-22-bar-in-your-own-crate). The codecs under it are hidden, behind
the `experimental-shell-r22` feature of `sophia-shell-protocol`, which is off by
default and turns on the revision 20 codecs:

- Selection and Limits, with the choices of the first Linux host: the base
  `0x430040781` alone or with `TARGET_POINTER`. The other three extensions
  cannot be offered, and their fields in Limits must be 0. `max_bar_sources` is
  1 to 3, as on the wire, and `max_panels_per_output` is exactly 1.
- The whole `OutputBindings` file, object kind 9.
- `AllocationRequest` and `AllocationResult` with their binding generation, 176
  and 208 bytes with the envelope. A zero generation is refused. One never
  issued still decodes, because Session judges it. Role 4 and a nonzero
  `opening_event_id` are refused, since neither extension can be offered.

The feature also has state without a connection for pull discovery, frame records
and pixel loans. `record::Record` judges a whole `SP2D` record. It refuses all
rows if the record is malformed or foreign, if one row contradicts what the
client has read, or if a source is above `max_bar_sources`. A row that is only
newer, not granted yet, older or retiring refuses nothing and cannot be used. A
loan starts only from an accepted record. Judge it again after each change of
what the client knows. The draft does not say what follows a refusal. Both SDKs
run the same 106 records.

`client::Client` is trial policy on top of it, for one connection. It takes the
bytes of announcements, both files, `AllocationResult` and `SP2D`, and judges
them together:

- A malformed or foreign input, a publication that goes back, or a contradiction
  ends the connection for good. Both files under the same facts must name the
  same outputs, apart from Retiring rows. `Outputs` with the same facts may
  change its row order and its transaction, and nothing else.
- Files of different facts are a race. The client reads again, without a time
  limit. Until both files are fresh and agree, it asks for no new allocation and
  changes none. Held rows can still be offered, and releases and loans go on.
- A binding generation keeps its source, output and output generation for good,
  also without a grant. A Retiring row keeps them while `Outputs` moves ahead. It
  is never Bound again, and a retired generation never returns. Files and
  generations may be skipped. Only files tell which generations have retired.
  The client compares with the last file, the held grants and the newest binding
  of each source, and forgets older ones.
- At most one bar for each output and source, one popout and one overlay are held,
  so four, or five when `max_overlays` is 1. Lower totals in Limits hold too, and
  the overlay counts in them. One grant more ends the connection. A change counts
  once. Only an end that names the current generation makes room.
- After the end a source with an open loan stays taken. `Client` does not know
  the loans, so the caller has to keep to that.

- `draft` makes the next `AllocationRequest` from one name: the binding of a new
  bar, the bar of a new popout, or the allocation that changes or ends. Ids rise
  by one. One popout is held or asked for at a time. A release waits for no file,
  only for a child or an answer that is owed.
- `answered` matches each `AllocationResult` to its request first and to the
  grants after that. A result that nobody asked for, or that gives something
  else, ends the connection. So does a picture larger than `max_resource_bytes`.
  Session may end an allocation while a request for it is on its way.

It opens and sends nothing. The trial connection below gives it its two files,
the results and `SP2D`. Loans stay beside it, so they settle after it has ended. Both SDKs run the same
123 joined rows and the same 177 cases of real bytes. One of them,
`a-sixth-live-allocation`, is older than the rule of one popout and now ends at its
fourth grant.

The C SDK runs the same two selection and bindings tables: 86 selection and Limits rows, 12 of them
accepted, and 56 bindings files, 12 accepted and 44 refused.

The `experimental-output-bindings` feature of `sophia-shell-client`, also off by
default, can negotiate the base and read `output-bindings`. Offer exactly
`ShellClientOptions::panel_outputs` on a blocking attach, then call
`take_output_bindings`:

- Each announced qid is read again, even when `facts_generation` is unchanged.
  The old fid is closed before the next open.
- A wrong epoch, grant, generation or source ends the connection. So does a
  new publication whose `bindings_revision` does not rise, or whose facts go
  back. Revisions may skip, because a superseded publication is not read.
- `Outputs` and the bindings arrive separately. Compare `facts_generation`
  before using them together.
- Both files and their announcements go through `client::Client` before they are
  delivered, so a contradiction ends the connection, also in a file that the
  caller asked for.
- `pixel-pull-v1` is opened once. `SP2D` is read whole from it after each new
  file of bindings, one read at a time. The channel has to be the
  `content_grant_epoch` of the Limits, and an `SP2D` never changes that. Any
  failure of that file ends the connection.
- `may_ask_for_bar` says whether a bar could be asked for now. Every byte of the
  journal that was received must be handled, and no event may wait for the
  caller. The newest announced files must be read and agree, `SP2D` must be read
  after them, and the binding must be Bound. Nothing else waits for this.
- At every other revision, an announcement of kind 9 ends the connection and the
  file is never opened.

`ask_for_allocation` sends one request, and the result is delivered by
`take_content`. A new bar, a popout or a change must be the next record to go. A
release may wait in the queue. A refused submit owes no result. Each grant causes
one more read of `SP2D`. Only this call and those for frames and input below
send anything. Those of older revisions are refused.

`ExclusivePanel::inherit_sources` maps the sources of the launch from
`SOPHIA_PIXEL_SOURCE_FDS`, all or none. `give_pixel_sources` takes as many as
Limits names. `paint_pixels` lends the source of one bar or popout,
`offer_pixels` writes its `SP1O`, and `take_ended_loan` says how the loan ended.

- Each source has one loan. Loans on different sources settle in any order. A bar
  and its popout take turns in one source.
- The SDK names each picture. A target, which is a role on a source, has two
  resource ids at most and keeps them. Offer numbers rise over the connection.
- A source is always 4 MiB. A picture is never larger than `max_resource_bytes`.
- `ESTALE` stops that allocation generation only. `EINVAL` and `EAGAIN` free the
  source, and the SDK does not try again. Any other answer ends the connection.
- No popout can be asked for until the last picture of the one before it is
  released.

`open_stream`, `commit_scene`, `close_stream` and `retire_picture` show the
accepted pictures. Each binding has its own frame stream, with its own credit.
`take_frame` delivers the answers, and its `facts_generation` is the binding.

- The SDK picks stream ids, candidate generations and transactions. Each is one
  rising series of the connection, and a refused submit uses its numbers up.
- A commit changes one picture at most: the bar, the popout, or the popout goes.
  It takes the newest accepted picture and retires the one it replaces. The first
  commit of a binding shows the bar alone.
- What is shown belongs to the binding. A bar that changes needs a new stream,
  which goes on from the last picture. A new binding waits until the
  pictures of the old one are returned. It cannot change while its popout is shown.
- A popout that has ended stays on screen until a commit without it.
- Open and commit must be the next record to go. Close and retire may queue.
- A frame event must repeat every number of what it answers, or the connection
  ends. An event of one binding never changes another.

Both SDKs replay the same 1610 stream steps and 1126 input steps.
`examples/sophia-bars-rs` shows a bar on every output with these calls. Its two
programs need the feature `experimental-output-bindings`.

`panel_outputs` offers the base and `panel_outputs_pointer` adds `TARGET_POINTER`.
`take_pointer` delivers every `Action` and pointer record of either profile.
`answer_input` and `acknowledge_pointer` send the acks.
For a click on an indicator, first answer it as consumed. Then call
`activate_indicator` with its event and the generation from
`take_indicators`, before the acknowledgement time is over. The result comes from
`take_indicator_activation_outcome`. It has only run against a scripted Session.

- An input is judged when it arrives. It ends the connection if it names a
  candidate that was never sent, an allocation that was never granted, or an
  allocation on another output. Input that crosses the end of its bar is fine.
- One pointer state serves all outputs. Hover ends on one output before it begins
  on another.
- The SDK picks the transactions of the acks. An ack may wait in the queue, and
  new work waits for it. If Session refuses one, the connection ends.

Both SDKs replay the same 27 object records and 114 allocation records.

### A revision 22 bar in your own crate

It works on Linux x86-64 only and is off by default. The draft can still change, so
pin one signed commit of this SDK:

```toml
[dependencies]
sophia-launch-client = { git = "...", rev = "..." }
sophia-shell-protocol = { git = "...", rev = "..." }
sophia-shell-client = { git = "...", rev = "...", features = ["experimental-output-bindings"] }
```

Every type in the calls above comes from `sophia_shell_client` or is a plain record of
`sophia_shell_protocol`. Do not name `shell_r20`, `shell_r22` or `pixel_records`: they
are not an interface. `examples/sophia-bars-rs` is such a client. Its `launch.rs`
signs in and `bars.rs` runs the loop.

1. Take the sources with `ExclusivePanel::inherit_sources`, sign in, attach with
   `ShellClientOptions::panel_outputs` or `panel_outputs_pointer`, and call
   `give_pixel_sources`.
2. Wait with `wait_for_io` and call `poll_io`. Then empty `take_output_bindings`,
   `take_content`, `take_ended_loan`, `take_frame` and `take_pointer`.
3. For each Bound row, ask for a bar, paint and offer its picture, open its stream
   and commit.

The library reports these endings, and the client decides what follows. The example
does this:

- `LoanEnd::Cancelled` on a bar that is still Bound: it offers the same picture once
  more. After a second one it waits for a click on that bar.
- Outcome kind 3, reason 11 on a commit that changes only the bar: it keeps the
  accepted picture and commits it again after a click on that bar. Nothing tells the
  client when a lock cover has gone, so do not try again in a loop.
- Outcome kind 3, reason 11 on `Change::PopoutLeaves`: it waits 1000 ms and tries
  once, and again after each one. A click on that bar brings one attempt forward.
  Until then it commits nothing and opens no stream there. The
  [revision 20 draft](../spec/sophia-shell-r20.md) has the whole rule.
- `LoanEnd::Stale`: the allocation is over. The news of it can come later.

### What has run against a real Session

The example ran in disposable Linux guests on signed private Sophia commits that have
not landed. Session, its content pass and its input routing were real. The flips, the
clicks and the changes of outputs were supplied, and the picture was composed in
software. Each run had two outputs and two sources, once side by side with the base and
once stacked with `TARGET_POINTER`. The C programs passed the same runs. Fixed outputs
also ran in the other two pairings and with two equal sizes.

| Run | Rows of the test matrix in Sophia decision `xy78yqjg` | SDK commit | Sophia commit |
| --- | --- | --- | --- |
| fixed outputs, one popout | m01 to m03, m21 | `972abfc33d35f5ba569f4ce4f0e8a242895132aa` | `3403c0ffc758770cc9c550f345ccb008fef3d749` |
| outputs come, go and change scale | m11 to m14, m17, m25 | `58afcd2adb84283a919d9b7f32704acdd84121f9` | `86610f359f7716bd03af95aff260aee91521a457` |
| offset, gap and mixed scale | m04 to m07 | the same | `9c30720c33eb76183c0a901dc4b04960cc2d54f2` |
| lock and unlock of idle bars | m19 | the same | `62ce7eb552c6fc41f734f992620a6507276d69db` |
| an output moves | m15 | the same | `2060e61c7e699f9da52b217d7409be68f535b001` |

- The client requires `0x430040781`, or `0x470040781` with `TARGET_POINTER`. Session
  answered `0x430040783` and `0x470040783`, which adds `WORK_AREA_RESERVATION`.
  Both ran in every row. No run sent hover, press, drag or steps.
- m01 ran with two sources, and its golden row has three. m07 ran with bars 24 thick,
  and its golden row has 26.
- Scripted tests only, in later commits than those above: both recoveries after a
  cancelled loan (m20) and a cancelled commit.
- No run: an unsupported scale (m08), a mirror group (m09), more outputs than sources
  (m10), a change of outputs that is rolled back (m18), named openings (m22 to m24), and
  refused launches (m26 to m28). Session always publishes its rows by output id, so
  reordered rows (m16) cannot occur there.
- This SDK cannot offer the overlay, popout keys or named openings. Three sources are
  accepted and have only scripted tests.
- A cancelled commit that removes a dismissed popout still ends the example.
- No run used a real display, scanout or a change made by a real output proposal.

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
