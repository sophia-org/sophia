# Provenance

## Shell revision 22 draft, 2026-12-31

Signed private Sophia commit `b6f6e76470c0154ce241657702956083f928be36`
supplies the draft for one bar connection on several outputs (t543): the
Markdown document, the KDL layout and three golden tables. The copies in
`spec/` match byte for byte and `spec/SHA256SUMS` has their digests. Sophia
has not landed this commit, so do not publish this import before it does.

Signed private Sophia commit `21c23141cb9b2813ccadd4485c8d329b0c4a3664`, its
child, then states the file sizes and the duplicate checks of `OutputBindings`
and adds four golden rows.

Its child, signed private `30171ad0b37b6c76f16811d9dc42fcb16a0995fe`, requires
one panel per output and matching connection epochs in Limits, with three more
golden rows, 168 in the three tables.

Its child, signed private `698debec50037c33412fe6b8d305368bbedea33c`, orders the
checks of an `AllocationRequest`, says when its id is used up and how a change
numbers the allocation, and refuses a zero connection, grant or channel in
`SP2D`. It adds nine golden rows, 177 in the three tables. The copies now match
that commit. None of the three has landed, and no layout changed.

This import adds no code. Earlier revisions are unchanged.

## Shell revision 21 and admin version 2 drafts, 2026-12-31

Signed Sophia merge `96e7473d7959bc4d8a76eae2d900ab0457aab4c3` supplies the
drafts for named openings and key input in a popout (t540 and t536).
The two Markdown documents, two KDL layouts and three golden tables
in `spec/` match Sophia's copies byte for byte. Their digests are in
`spec/SHA256SUMS`. The library and the earlier contract copies are unchanged.

## Shell revision 20 pointer clarifications, 2026-12-31

Signed Sophia commit `2504f9233bea844d0eaa52b5fc581a563a6f614a` supplies the
current copies of the seven draft files named below, byte for byte. It states
when hover is cleared and named again under a still pointer, what a press
captures, which reasons each outcome takes and how an action is cancelled. One
target may take both the wheel and a drag, so the row that refused this is gone.
No layout changes. Sophia has not landed this commit
yet, so do not publish this import before it does.

## Shell revision 20 draft, 2026-12-31

Signed Sophia merge `61e376da4e080400ad97dfbb9ef6db52206ca037` supplies the
draft for pointer input and overlays (t535 and t537). The copies in
`spec/` match `docs/sophia-shell-r20.md`, `protocol/sophia-shell-r20.kdl`
and all five `protocol/golden/sophia-shell-r20-*.tsv` tables byte for byte.
`spec/SHA256SUMS` covers all seven files.

This import adds no code. Earlier revisions are unchanged.

## What closes a popout, 2026-12-30

Signed Sophia commit `53264eb50ff4134e4dc3232277965366d8bffee3` supplies
`spec/sophia-shell-files.md`. It states that an opening launcher withdraws
every popout, that a press outside a popout dismisses it wherever the press
lands, and that a frame still showing a withdrawn popout is cancelled (Sophia
t538). The wire format is unchanged and no library source
changes. The commit reaches Sophia's master by a merge, so its id is final. See
`spec/SHA256SUMS` for the digest.

## Retained bar and popout, 2026-12-30

Signed Sophia commit `f3e8ccccdc5ef6724623cae71d10a87b4e1f3397` supplies
the lock dismissal rule, revision 19 discovery and negotiation layouts,
and the [paired discovery and loan records](../spec/golden/sophia-shell-pull-popout-v1.tsv).
Both surfaces use one authenticated source. Dismissal preserves the last
presented image identity until a successful bar-only commit retires it.

## Cancellation before a copy request, 2026-12-30

Signed Sophia commit `02eed2f3ee538e98479a33cb91deff9e76241b64` supplies
the updated private pixel pull contract, layout and window cancellation
fixture. A waiting offer can be cancelled before a copy request. The client
must match the zero-byte cancellation status and the source return to the
same loan and confirm the offer write before reusing the source. A timeout
or transport error cannot authorize reuse. The Colour example coalesces
redraws and waits 500 ms after cancellation before offering a new frame.

## Matched native 9P intake, 2026-12-30

Signed Sophia commit `ca07db0c4d87b79c17188c9fb5181b26fa77c8b5` supplies
`docs/sophia-pixel-pull-v1.md`, `docs/sophia-shell-pull-v1.md`, their
matching layouts under `protocol/`, and the shell and window pull
fixtures under `protocol/golden/`. The byte-for-byte copies in `spec/`
and `spec/golden/` are pinned in `spec/SHA256SUMS`.

The matched Linux profile selects revision 19 for native windows,
the bar and the launcher. The launch owner supplies a fixed source.
Each producer must wait for the matching return before writing it
again. Resource acceptance and source return do not prove presentation.
The bar uses retained frame transactions. The launcher keeps its
allocation, focus and catalog rules across the new transport.

## Retained frames over shell transfers, 2026-12-29

Signed Sophia commit `fe8664e383cab950f199212535ed4488cb630150` supplies
`docs/sophia-shell-transfer-frames-v1.md`,
`protocol/sophia-shell-transfer-frames-v1.kdl` and
`protocol/golden/sophia-shell-transfer-frames-v1.tsv`. The copies under
`spec/` and `spec/golden/` are byte-identical. Their SHA-256 digests are
in `spec/SHA256SUMS`.

## Shell transfers into Session storage, 2026-12-29

Sophia commit `d888030ccdf443dffd9d3d8b29843229cb7b08c3` supplies
`docs/sophia-shell-transfer-v1.md`, `protocol/sophia-shell-transfer-v1.kdl`
and `protocol/golden/sophia-shell-transfer-v1.tsv`. The byte-identical
copies under `spec/` and `spec/golden/` replace the private panel fixture.
Their SHA-256 digests are in `spec/SHA256SUMS`. The Rust example exercises
the single-target, full-frame subset. Host qualification remains separate.

## Host services files v1, revision 6, 2026-12-30

Signed Sophia revision `acdc847e0b223fcdd5f92edc00d0916cceebc2de` supplies
`docs/sophia-service-files.md`, `protocol/sophia-service-files-v1.kdl` and
`protocol/golden/sophia-service-files-v1.records`. The copies in `spec/` and
`spec/golden/` are byte for byte the same, and `spec/SHA256SUMS` checks them.
The codecs and sessions were written in the SDKs from that contract.

## Application pixels v2, 2026-12-27

The signed Sophia tree `cf7f6583a7d42b82c7577210e2c83d47f9c3cf8d`
supplies `docs/sophia-application-pixels-v2.md`,
`protocol/sophia-application-pixels-v2.kdl` and
`protocol/golden/sophia-application-pixels-v2.tsv`. The copies under
`spec/` and `spec/golden/` are byte for byte the same. Their SHA-256
digests are in `spec/SHA256SUMS`. The version 1 files remain unchanged.

The SDKs check 229 records and compare the Hello packet for one setup
with 16 examples. These checks cover the client side. Session must
verify the launch separately and decide whether to grant access.

## Draft application files v1, 2026-12-26

Sophia revision `6293924a21494076a989c6c6886cbbbbcb0b52b8` supplies
`docs/native-application-files.md`, `protocol/sophia-application-files-v1.kdl`
and `protocol/golden/sophia-application-files-v1.tsv`. All three are unchanged
at public revision `c97803b0fe3588f154782d295650bc4348750913`. The copies
under `spec/` keep the upstream draft headers and are checked by SHA-256.
The input table includes Level 5 in the eighth modifier bit.

## Shared pixel records and image discovery, 2026-12-26

Signed Sophia revision `07cddc781467ecdcccecdec3d2cbbe5738a78417` supplies
the shared pixel memory contract, its version 1 KDL and four tables, and
the shell and image channel contracts. The copies in `spec/` and
`spec/golden/` are checked by `spec/SHA256SUMS`. Both SDKs test the same
record, layout and admission rows. The fourth table lists the faults used
to assess test coverage. The channel rows were added after that assessment.

The codec checks bytes. No host gains a storage guarantee, and this change
does not negotiate shell revision 14 or enable a pixel channel. On a live
role connection, a wire 11 refusal during image discovery ends that image
attempt. The client keeps serving the role.

## WM indicator steps, 2026-12-25

Signed Sophia commit `1b18f176312a1b9d220cb56a7c43f79918af9226` supplies
`spec/sophia-wm-files.md` and `spec/sophia-wm-files-v1.kdl`. It allocates
capability bit 27 and Projection row 65295 (Sophia t040). Signed Sophia commit
`d287b278c41deafe55940b515cf0ae86bdadf06f` supplies the golden row in
`spec/golden/sophia-wm-v1.records` and the codec that `sophia-wm-protocol`
copies. Both commits reach Sophia's master by a merge, in the same change that
pins this SDK, so their ids are final. See `spec/SHA256SUMS` for the digests.

## Workspace wheel, 2026-12-25

Signed Sophia commit `1b18f176312a1b9d220cb56a7c43f79918af9226` supplies
`spec/sophia-shell-files.md` and `spec/sophia-shell-files-v1.kdl`. It follows
`093436f8e` below and allocates capability bit 21, event 59 and submission 282
for revision 10 (Sophia t040). Both commits reach Sophia's master by a merge,
in the same change that pins this SDK, so their ids are final. See
`spec/SHA256SUMS` for the digests.

## Focused-window labels, 2026-12-25

Signed Sophia commit `093436f8e17695f483ac08a8915eea459a3c8ba5` supplies
`spec/sophia-shell-files.md` and `spec/sophia-shell-files-v1.kdl`. It allocates
capability bit 22 and object kind 8 for revision 10 (Sophia t043) and words the
stall limit from the first blockage (t406). The commit reaches Sophia's master
by a merge, in the same change that pins this SDK, so its id is final. See
`spec/SHA256SUMS` for the digests.

`sophia-shell-protocol` has the codec, and `sophia-shell-client` delivers the
object through `poll_focused_labels` and `take_focused_labels`.

## Shell journal credit and order, 2026-12-24

Signed Sophia commit `1a8f80e4509981dc0f5eefd3626420bf5c88b370` supplies
`spec/sophia-shell-files.md`. It describes how journal credit, queue order,
visibility and acknowledgement work, including ring offers refused at
admission. The wire format is unchanged. See `spec/SHA256SUMS` for the digest.

## Indicator activation intervals, 2026-12-24

Signed Sophia commit `2670ab26da1c4387756a127cb4521fac0f9853ed` supplies
`spec/sophia-shell-files.md`. It defines the direct activation interval across
a lock, per-connection set numbers and event ID spending. The wire format is
unchanged. See `spec/SHA256SUMS` for the digest.

## WM projection outcomes, 2026-12-24

Signed Sophia commit `1bdd76db6dec39d01b08aa558e4f68af0b657519` supplies
`spec/sophia-wm-files.md`. A rejected projection leaves the WM connected
for the next independent cause. The wire format is unchanged. See
`spec/SHA256SUMS` for the digest.

## File layout checks, 2026-12-24

Sophia `ca51da154048d53c78cd55a7f971e0ca6debd7a5` supplies the WM file KDL and complete record
examples, the admin line grammar, the broker and shell KDL and the
WM, admin and shell reference updates. The bytes on the wire are
unchanged. See `spec/SHA256SUMS` for the copied files.

## WM client reference, 2026-12-24

Sophia `3ae1ec43f82b86ed85faa336f0caabe1f521329c` supplies
`spec/sophia-wm-files.md` and `spec/sophia-wm-api.md`. The reference
explains startup, request IDs and placement outside the work area.
The wire format is unchanged. See `spec/SHA256SUMS` for the exact bytes.

## WM status, 2026-12-23

Sophia `a212e57ccea460e27c77707a165b792d0cb58ea2` supplies
`spec/sophia-wm-files.md`, including the optional read-only `status` file.
The binary schema is unchanged. See `spec/SHA256SUMS` for the exact bytes.

## Administrative API discovery, 2026-12-22

Sophia `0ee247aa5b6159cc5cc331e05213eaa828b74875` supplies
`spec/sophia-admin-files.md`, including the optional read-only `api`
snapshot. See `spec/SHA256SUMS` for the exact bytes.

## Notification trial, 2026-12-19

Sophia `6625ad73495c99ced0a53f215cd10ad7c04ed834` defines the
notification sender and presenter files used by this trial.
See `spec/SHA256SUMS` for the exact bytes.

## File and URI handoff trial, 2026-12-19

Sophia `d209bb0d4a3294ddb6b920e5114b266a182b177d` defines the
dedicated portal client and its single-use file or URI grant.
See `spec/SHA256SUMS` for the exact bytes.

## Portal policy trial, 2026-12-19

Sophia `917c3ee6c5c9d9c66d00a707678d6b2a9890f8f7` defines the
opt-in provider role in `spec/portal-policy-files.md`. The previous
pins were Rust `6e759b6` and C `e7b9dfc`.
See `spec/SHA256SUMS` for the exact bytes.

## Native text trial, 2026-12-19

Sophia `339c29c531d1e68466078add2132999688d8ffa7` defines the
opt-in editor and input-method records in `spec/native-text-files.md`.
The trial starts from Rust `9c3c173` and C `e1566d2`. See
`spec/SHA256SUMS` for the exact bytes.

## Edge provider trial, 2026-12-19

Sophia `0dc5548710db7850ab09cf2cec8cf41dbc7b802d` supplies the
edge role in `spec/sophia-shell-files.md`. The trial extends Rust
`eee16465` and C `8e59b760` using the existing revision 10 records.
See `spec/SHA256SUMS` for the contract bytes.

## Negotiated clipboard, 2026-12-18

The optional clipboard profile in `spec/sophia-portal-files.md` and
`spec/portal-client-files.md` comes from Sophia
`53f821f1cc7a2543c5a6e185b8a2ab6e629452b1`. Both SDKs start from
the tested v1 pair, Rust `f600271` and C `8018d89`. The base envelope
and v1 KDL remain unchanged. See `spec/SHA256SUMS` for the exact files.

## Portal recipient transport, 2026-12-18

The t358 export starts from Sophia `1046d02bc`, Rust `3eda0be` and
C `3d16243`. The coordinated changes to `portal-client-files.md` and
`local-9p-transport-trial.md` describe the recipient opener. See
`spec/SHA256SUMS` for the exact contract bytes. The handshake, file
records, caller-driven startup and inspection policy are unchanged.

## Automatic inspection transport, 2026-12-18

This coordinated export starts at Sophia `ebfaea6b7`, Rust `7138b61`
and C `2df37c7`. The two SDKs carry the same December 18 selection
rules in `spec/local-9p-transport-trial.md` and the same account of
the retired broker and administration protocols in
`spec/factotum-launch-authentication.md`. See `spec/SHA256SUMS` for
the exact source bytes. The handshake, panel v1 and image authority
are unchanged.

## Shell journal revocation, 2026-12-17

Rust base `dc7c3b5` follows the existing stop rule in
`spec/sophia-shell-files.md` for held journal operations. C revision
`60830238b1da057c2365d0719a0d4c044fdff5f6` already classifies both
stream errors as stale. The C custody and events suites and a separate
peer returning ESTALE on ACK confirmed terminal custody and ACK bounds.
No wire, API or contract revision changed.

## Manual journal wake, 2026-12-16

The shell wait fix extends Rust `7de7dd0`. The t351 investigation in
Sophia exposed the race during revision 13 frame settlement. A
scripted file peer reproduces it without a ring. The pinned contracts,
wire formats and acknowledgement rules are unchanged.

## Local observer transport trial, 2026-12-16

The observer wait and setup changes extend Rust `8593eb5` and C
`56eb89e` against Sophia `191385576`. The pinned fixtures are unchanged.

The protected observer fixtures extend Rust `55e6cd5` and C `5793987`
against Sophia `43c766fb6`. The transport endpoint uses the existing
72-byte records and an independently issued inspection grant.

Sophia commit `6d96cdd53937945134850713a530457d9ab48ff4` supplies
`spec/local-9p-transport-trial.md`, `spec/sophia-local-transport-v1.kdl`
and `spec/transport-v1.txt`. SHA256SUMS covers all three. The trial
reuses the existing queue layout and conditional wake. Panel v1 keeps
its own 48-byte records. See [API parity](parity/api.md) for the two SDK entry points.

The follow-up pressure and failed-switch fixtures extend the independent
peers from Rust `b7acae3` and C `c4293ec`. The role contract, mapping
layout and pinned fixtures are unchanged.

The cancellation and wait failure controls extend Rust `e9fded3` and
C `abf9222` without changing the client libraries.

## Mapped producer dispatch, 2026-12-16

Rust SDK base `7760c34`. Every shell dispatch polls the transport once
to observe notifications and peer exit. On subsequent internal rounds
a settled mapped connection can skip the poll when arming its queues
finds no reply, remaining fragment or writable pending request. Local
event processing and acknowledgement work still run. Socket transport
and negotiation keep polling. A close racing an idle check remains
observable at the next socket wait and dispatch.

This is internal to the Rust shell drive loop. The C implementation has
no dependency on this loop. No change to public operations, wire records,
capabilities, verified pins or parity status. The control-ring test checks
interest before a read, after queueing it, after publication and after a
complete or truncated final reply with hangup.

## Already-ready request batching, 2026-11-06

Internal scheduling change on signed `564be8c7`: apply one buffered journal
event before retiring outputs and queuing ready ACK/submission requests. The
Sophia contract copies and wire vocabulary are unchanged. [API parity](parity/api.md) records
the C ordering counterpart, tests and device-free proof; native qualification
is separate. No production feature or default is enabled by this checkpoint.

## Complete-write SFT transport, 2026-11-06

The optional `frame-submit` contract is copied verbatim from signed Sophia
`205304b41f9a817c54979e4bb8b83f695adc3ff1`. `spec/SHA256SUMS` pins its bytes. Record layouts,
capabilities and negotiation defaults are unchanged. See [API parity](parity/api.md) for the
paired custody/error contract, caller storage rebuild requirement and preserved
small-msize behavior. Source and device-free wire evidence is recorded in
sophia-sft-combined-submit-01; this is not a native CPU improvement claim.
Signed SDK imports and pinned producer integration are a separate checkpoint.


## Terminal-only SFT, 2026-11-06

Paired bases: Rust `b483e1ee9d79730705d372ffcebd47c7b12c4514`,
C `0df720b0b1af7dd793f55b2bceac867bc1261b6b`.
Required capability bit 19 opts an r13 SFT connection into terminal-only
notices; bit 18 and existing image/content prerequisites remain mandatory.
Both SDKs require an exact matching grant, refuse unsolicited/missing grants,
accept terminal credit without a Prepared notice and reject Prepared under
this option. Ordinary r13 behavior and all byte layouts remain unchanged.
Caller-owned stream credit, source-release ownership and ACK batching are
unchanged; there is no automatic retry with a weaker capability request.
The bar, launcher, dock and descriptor negotiation masks preserve this option
without granting any role or image authority it does not already require.

Matching scripted negotiation and real journal tests cover the option,
missing/unsolicited grant, missing SFT, terminal credit and illegal Prepared.
Existing golden vectors and legacy lifecycle tests remain applicable. This
checkpoint is device-free, not native qualification or default enablement.
Host evidence: `~/.local/state/sophia-sft-terminal-only-implementation-01`.


## SFT drained-image fallback, 2026-11-04

Adds the explicit same-binding legacy image bridge after stream and source
drain. The ordinary r13 entry-point guards, wire grammar and resource custody
remain unchanged. See [API parity](parity/api.md) for paired bases, ownership and evidence.
No host pins or producer/default negotiation are changed by this SDK checkpoint.

## SFT owning stream credit, 2026-11-04

Paired bases: Rust `a5481d1df3bee9851e181ec84dfb04ab340b4d32`,
C `14e751d3b541056d080b8363a1dec66ebb2a64c8`. Fixed-size one-credit stream
owners now join local queue acceptance with exact lifecycle correlation.
The allocated wire grammar and low-level transport remain unchanged.
See [stream parity](parity/api.md#sft-owning-stream-credit-2026-11-04) for
close/expiry races, custody limits and the pending source/producer joins.
Evidence and exact publication identities are recorded in
`~/.local/state/sophia-frame-client-stream-01` and its publication receipt.
No host SDK pin or production enablement changes in this checkpoint.

## SFT typed client transport, 2026-11-04

Paired source bases: Rust `bf8dc0142f5ee305779c78916edc3a960db19cc0`,
C `1d4ab9db683c055914846d36dbaeb2f73fd21bd9`. The pinned SFT wire contract
and goldens are unchanged. Typed whole requests and events now use the
existing owning connection's bounded transaction and journal paths under
explicit r13/bit-18 negotiation. Defaults remain unchanged.

See [API parity](parity/api.md#sft-typed-client-transport-2026-11-04) for
ownership, compatibility and the still-open stream/source/producer gates.
`~/.local/state/sophia-frame-client-transport-01` records checks and source
trees; its separate publication receipt records exact signed commits before
any host import. No vendored source or product pins are changed here.

## Mapped ISB builder, 2026-10-18

Adds in-place ISB construction to both SDKs: the Rust leaf crate `sophia-isb`
(`MappedIsb`, re-exported with `create_mapped_isb` by `sophia-image-producer`)
and C `sophia_ip_isb_create_bounded`, with the existing C create on the same
hardened path. Existing APIs are unchanged in signature; the Rust `pwrite`
builder remains. Source bases: Rust `fbde253ef297e282357080600a560f1824cd6b50`,
C `14c8fce5d0d75d21b43ee6eb7a01232c0abd1399`. Published revisions are recorded
by Sophia's import manifest and evidence.
[API parity](parity/api.md#mapped-isb-builder-2026-10-18) records the
contract, ownership differences, tests and evidence limits.

## Byte-upload API retirement, 2026-10-18

This working series follows the accepted ISB-only amendment and removes the
shell and lock byte writers, their public helpers, retry state and upload fids.
Passive protocol values remain for conformance/refusal tests. Native launcher
resources enter the lifecycle only through settled-image adoption. The Rust
owning session now exposes its image adapter and adoption operations directly.

Source bases: C `a1c41aa0217037b0578f6606f589ed9846ee9247`, Rust
`9495fc426951bf168dcf827c67a231a5028e508c`; Sophia export qualification uses the
ISB-only worktree based on `001265f6d8a4e49eccb959c451e77b28cf0d3205`.
The API parity update records the changed operations and evidence limits.
Older upload-window evidence below describes the retired implementation.


## Native ISB adoption, 2026-10-18

The paired native-launcher adoption APIs consume a verified settled offer only
after role, grant, bounds, duplicate and registry-capacity checks. They preserve
retirement across matching late Accepted observations and fail closed on
contradictory status. See [API parity](parity/api.md) for the exact custody contract and the
different C/Rust event-consumption controls.

Final device-hidden validation passes: Rust workspace all-target tests and
strict Clippy, Rust formatting, and C's full `make check`. The Rust adoption
target includes six controls; the C shell image target independently covers
the same cases. The initial C fixture failure was a retained ResourceStatus
blocking a later SourceReleased read; consuming that application head fixes
the fixture without weakening producer settlement. The supplied deferred
Limits grant is now 3, matching its existing metadata and status fixtures.

Logs are under Sophia's development-evidence directory,
`isb-client-migration-20261018/cli-rust-final-tests.log`,
`cli-rust-final-clippy.log` and `cli-c-final-check.log`. Earlier failed runs
remain retained. No production-export, authenticated-launch, native-cost or
physical-presentation acceptance is claimed by these SDK checks.

## ISB-only producer and role setup, 2026-10-18

This implements the accepted ISB amendment in signed Sophia
`9941d4c838e388e4944452ffaab06f69eae2c84f`; the already-pinned spec copies are
unchanged. C and Rust remove producer byte fallback together and permit shell
image setup after negotiated Limits. Dock and launcher keep their role grants
at r9; existing cancellation and retained backing custody are unchanged.
[API parity](parity/api.md) distinguishes the independent scripted controls from production
client migration and native acceptance, which remain separate work.

Device-hidden controls: the full workspace passed 919 tests; after adding the
last exact-mask control, the native-role and image-adapter targets passed 60.
Workspace all-target Clippy with warnings denied, formatting and diff checks
passed. Evidence is retained as `isb-client-migration-20261018` in the owning
Sophia development-evidence directory. The matching independent C suite passes.

## ISB naming, 2026-10-18

niltempus approved Immutable Shared Buffers (ISB) as the name of the production
CPU image architecture. The coordinated Sophia working tree based on signed
`0045f3436` supplies the updated image, shell and lock contract text; exact bytes are
in `spec/SHA256SUMS`. Both independent SDKs rename the source builders together:
Rust `IsbSource`, `create_isb`, `finish_isb`; C `sophia_ip_isb_create` and
`sophia_ip_isb_finish`. Callers must rebuild against these names. Wire values,
seal checks, ownership, failure handling and generated/golden codecs are
unchanged. Sophia's byte-upload retirement is accepted but remains pending;
this naming change does not claim it is implemented.

## Lock sealed-source refusal names, 2026-10-17

The lock KDL, lock contract and shared image contract are copied from the
coordinated Sophia working tree based on signed `d5ffb8d2a`. The exact bytes
are recorded in `spec/SHA256SUMS`; reasons 10/11 name invalid source and timeout.

## Image cancellation identity, 2026-10-17

The shared image contract is copied from the coordinated Sophia working tree
based on signed `67b38ae5d`. Its exact digest is in `spec/SHA256SUMS`.
It records the approved ResourceCancel identity and custody rules for both
roles. This update changes contract text only; producer parity remains open.

## Shared image-channel acceptance, 2026-10-17

Spec copies come from the coordinated Sophia acceptance working tree based on
signed `eea44c4d2`; exact bytes are identified by `spec/SHA256SUMS`. Sophia will
adopt this signed SDK revision with those same authoritative contract bytes.
The public r9/r2 image codecs and runtime channel are not implemented by this
commit. Reviewed lifecycle peers are Rust `8f7dc5d` and C `b2ca17d`; the accepted
contract preserves their evidence limits and leaves production byte paths intact.


## Queued shell submit, 2026-10-17

The shell contract copy comes from signed Sophia `feaf3cbc7`. B2 queues
submit behind the final record write, retaining both tag outcomes before retry
or failure. Earlier fragments, startup and the covering-ACK barrier retain
their ordering. A failed record never retries its paired submit; observed
acceptance survives the failure and the connection stops.

Independent C and Rust scripted tests cover legacy and reusable writers,
withheld and reversed replies, early Submitted, short records and paired
submit refusals. Rust's shell-client tests and strict Clippy pass; the full C
suite passes, including prior-fragment ordering. Both independent startup peers
pass both Sophia `116075541` (the oldest supported export) and `feaf3cbc7`
with metadata and content negotiation. These startup exchanges do not cover
every export failure path. Vendor adoption and native performance remain pending. B3 pixel-write
windowing is not implemented by this change.

## Reusable shell transaction writer, 2026-10-17

The optional `transaction-reuse` node follows signed Sophia `ee22309ba`.
Both SDKs probe after negotiation and its covering ACK; only lookup ENOENT
selects legacy transactions. Successful writers survive submissions; covering
ACKs permit reuse, and definitive refusals close the writer before replacement.
C retains explicit caller-driven ACK scheduling and startup readiness; admission
waits for discovery and the writer barrier. Rust retains its automatic and manual
ACK modes. C consumers must rebuild against the changed client storage layout.
Independent scripted tests cover repeated reuse, refusal replacement and lookup
errors. Both independent startup peers pass the real export. Snapshot adoption and
native performance qualification remain pending; request reductions are not measured allocation savings.

## Allocation-free shell candidate sizing, 2026-10-17

Rust now counts validated application candidates through the same field writers
used for encoding. Whole-candidate validation borrows rows, descriptor uniqueness
uses bounded stack storage, and padded strings no longer need a temporary vector.
C already supplies allocation-free sizing; its independent literal and boundary
tests now assert the returned sizes directly. [shell record sizing](guides/shell-sizing.md) maps the APIs and
header differences. The Rust protocol and shell suites, strict protocol Clippy,
C check suite and standalone allocation probe pass. Both independent startup
peers pass Sophia's real metadata/content export. The probe establishes zero
allocations only for its named queries; no throughput improvement or full t333
release qualification is claimed.

## Lock handoff and role inventory audit, 2026-10-17

C now rejects attached lock startup with extra fids or partial input, matching
Rust's existing guard. The new C partial-input regression failed before the
fix; independent extra-fid and partial-input controls now pass in both SDKs.
The full C suite, Rust lock suite and strict lock Clippy pass. Both independent
peers pass Sophia's protected idle and queued-tail revocation tests. The WM and
lock maps identify current APIs and distinguish historical qualification runs.
Fresh authorized replacement and SDK reauthentication still need audit.

## Caller-driven shell startup, 2026-10-17

Rust adds an owned nonblocking startup driver; C's existing borrowed session
already provides the counterpart. Both publish the operation map in
[shell startup](guides/shell-startup.md) and independent executable peers. Each peer passes Sophia's
real-export fixture with one-byte dispatch budgets, with and without content
limits. Admission is supplied by the fixture; no protected launch or physical
presentation is claimed. The Rust shell suite, strict all-target shell Clippy
and C check suite pass. Full desktop release acceptance remains under t333.

## Portal and broker publication candidate, 2026-10-16

This series adds native portal requester sessions and broker sessions in both
SDKs, and joins recipient capture/frame operations to their session drivers.
The broker codecs follow the pinned Sophia `519f07fd1` contract; no legacy IPC
framing or runtime owner is imported. C remains independently usable without
Rust. The complete Rust workspace and C check suites pass, as does the Nim
requester binding smoke test. Detailed paired scenarios and exact export-peer
hashes are in [API parity](parity/api.md) and [portal parity](parity/portal.md).

The broker's shared-core export fixtures cover negotiation, retirement and
atomic two-row disclosure responses. Both peers also pass the protected variant
using actual ProcessSupervisor evidence and Bubblewrap 0.13.0; current executable
hashes are in [API parity](parity/api.md). Production reducer integration and the live migration
remain open in Sophia t314.
These additions do not establish full t333 parity or change installed SDK pins.
Earlier checkpoints below describe their source state at the time.

## t333 broker discovery and incoming events

The independent C and Rust discovery/event codecs follow the designed
`sophia-broker-files-v1.kdl` and markdown copied from signed Sophia
`519f07fd1b6db3a665ae1e74368a3d2e234cbf9c`. No broker runtime or legacy IPC
framing is imported. The manifest pins the exact source bytes. These passive,
allocation-free decoders are not a broker client or an implemented export;
response encoding and request correlation remain next.

## t333 administrative info decoder

The new passive info decoder is implemented from the pinned
`spec/sophia-admin-files.md` grammar (Sophia `baedfd0c9`), independently
in C and Rust. It imports no runtime owner or transport. Both parse into
fixed-size values without heap allocation; literal and malformed-boundary
tests pass. Remaining administrative codecs and the client are still missing.

## t333 native WM protocol foundation

`sophia-wm-protocol` extracts neutral WM codecs, passive policy records and
selected identifier/geometry/support types from signed Sophia
`1d071c144199548b55d8c42a961aa3e13b60ef74`. The crate's `EXTRACTION.md` records
source hashes, selections and adaptations. No Engine, X11 or IPC owner is
included. WM KDL, API docs, file docs and golden corpus match the C SDK's pins
byte for byte; the new spec entries pass SHA-256 verification.
The 71 extracted tests, full workspace suite, strict Clippy and C's independent
suite pass. This supplies codecs, not a WM session or production-export gate.

## t333 local close and shell operation audit

`ShellConnection::close` settles local custody without I/O and retains decoded
observations; the owning native facade additionally disarms lifecycle authority.
Tests cover idempotence, held credits, unsent versus uncertain submissions,
retained Submitted and input cleanup. Full workspace tests (43 native), strict
Clippy and C's full suite pass. C's existing custody controls independently
exercise explicit close. Matrix 16 records the shell operation audit, including
Rust's automatic snapshot/journal management versus C's manual controls and
the lack of a separate allocation-free Rust size query. Those differences need
production-export review; this is not a full desktop parity claim.

## t333 configurable queue limits

`QueueLimits` makes total records/bytes and optional control headroom explicit.
Defaults are unchanged. Configuration requires a live empty queue without
reserved credits; the wire-owned front remains charged until settlement.
Tests cover boundaries, invalid settings, busy resizing and retained headroom.
The independent C descriptor test documents its different handoff accounting:
one record moves into separate transaction storage outside its queue limit.
Full workspace tests, strict Clippy and C's full suite pass. Matrix 15 records
supported ranges and accounting; production-export adoption remains pending.

## t333 general role batches

`ShellBatchItem` extends immediate, prepared and serviceable delayed admission
to native/descriptor/indicator/catalog operations as well as content. Tests
cover native response pairs, cancelled preparation, retained credits after
validation/size failure, delayed descriptor pairs and catalog role/record checks.
C independently exercises a delayed descriptor pair. Full workspace tests,
strict Clippy and C's full suite pass. Matrix 14 distinguishes raw submission
from lifecycle eligibility and keeps production-export qualification pending.

## t333 presentation access and input edit convenience

`presented` exposes borrowed presentation metadata and row slots, separately
from focus eligibility. `apply_native_input` and session `apply_input` reserve
before the edit and pre-encode both ACK dispositions before application code
runs. Choosing the result and committing need no allocation or I/O. Panic fails
the lifecycle closed before resuming unwinding, preventing replay after a caught
panic. Three new tests check both wire dispositions, pressure/uneditable-input
suppression and panic. Presentation checks cover Prepared, Presented and close.
Full workspace tests (38 native), strict Clippy and C's full suite pass; C adds
the independent declined-edit control. Production-export acceptance is pending.

## t333 owning native session

`NativeLauncherSession` integrates exclusive connection ownership, retained
events, transaction assignment, native operations and scheduling obligations.
Five new controls cover initialization, repeated head reads, response Drop,
transaction exhaustion, monotonic time, disconnect cleanup and action hints.
The C suite independently checks that repeated Action reads keep the original
hint. Full Rust workspace tests, strict Clippy, the final 35 native tests and
C's full suite pass. Matrix 12 records ownership/clock/snapshot differences and
remaining helper inventory; production-export qualification remains pending.

## t333 native pointer responses

The lifecycle retains Actions until required ACK admission and constructs exact
pointer activation/ACK pairs from current focus and displayed rows. A prepared
response can be dropped without consuming the action. Queue failure changes no
ownership; commit tracks separate custody tickets. Both SDKs independently test
activation of a displayed nonselected row. Rust also checks stale and cancelled
actions, exact wire records, saturation and each split-refusal order. Full
workspace tests, strict all-target Clippy and the final 30 native tests pass;
C's full suite passes. Production-export acceptance remains pending.

## t333 explicit resource cancellation parity

C now exposes `sophia_ns_resource_cancel`, matching Rust's explicit-resource
cleanup after a refused End. A new Rust regression verifies cancellation keeps
the identity until terminal status and then allows another Begin. All 26 native
tests and C's full `make check` pass. C separately checks saturated admission and
stale generations. This is SDK evidence, not production-export qualification.

## t333 native resources and pacing

The Rust lifecycle now owns allocation requests, orphaned grants, bounded
resource identities, upload progress, retirement and frame demands/permits.
The scene helper fills current identities and admits only accepted resources
under a usable permit. Advisory expiry does not cancel server authority; a
definitively refused candidate waits for authoritative permit end unless that
end was already observed. Caller writes may split the declared image chunks;
only Stored advances local upload progress, and uncertain bytes are not replayed.

Two regressions exposed existing defects. In C `c678319`, expiry before a
candidate submit refusal recreated a wait for the same expiry; its new control
failed before the companion correction. In Rust's existing file wire, refused
ResourceBegin claims leaked all four slots. The new six-refusal control failed
before repair. Definitive refusal now releases its pending claim, and queued
payload for a vanished binding becomes DroppedUnsent instead of stalling.

The native suite now has 25 passing tests. Full workspace tests, strict Clippy
and C's full suite pass. Allocation controls cover resize rejection, close,
late grants and invalidation; resource controls cover partial writes, refusal,
cancel, retirement and release; pacing controls cover local expiry, cancellation,
candidate admission and both expiry/refusal orders. No SDK pin, native campaign
or production export was changed. Pointer handling and the full facade remain.

## t333 native presentation and keyboard lifecycle

`NativeLauncherLifecycle` tracks ordered openings, candidate outcomes, exact
focus bindings, input revisions and activation outcomes. The tracked candidate
API registers metadata only after successful admission. A retained input cannot
be skipped; its prepared response reserves capacity before an edit and commits
without allocation or I/O. Cancellation keeps the input, refused ACKs are counted
once rather than replayed, and disconnect/correlation failure disarms authority.

`NativeLauncherObservation::Published` now exposes catalog/output announcements
before their objects finish fetching, allowing immediate stale-scene checks.
Downstream exhaustive matches must handle this new variant. Nine new lifecycle
controls cover Prepared versus Presented, exact/replaced/revoked focus, retained
inputs and cancellation, saturation, deadlines, ACK refusal, activation admission,
close/reopen, late Presented and disconnect. The full workspace suite, final
native suite and strict Clippy pass; C's full suite passes at `62b62f6`, including
its independent `test_focus`, `test_input`, `test_activation` and `test_close`.
These are SDK checks, not production-export qualification. Resource and permit
ownership, pointer-response batching and the full lifecycle facade remain open.

## t333 native launcher transport

The shell client now carries revision-7 native launcher records under the
pinned shell-file contract. Negotiation requires the launcher role, exact
capability mask and Limits. Typed observations preserve order across native
events, shared content outcomes and fetched application catalogs. Whole native
candidates and allocation/input/activation records use the existing custody
lane. A prepared keyboard response admits activation then ACK atomically, each
with its own ticket; no lifecycle authority is inferred from admission.

Seven scripted-peer tests cover negotiation refusal, event order, catalog
fetching, allocation/candidate submission, response cancellation and saturation,
invalid inputs, malformed padding, foreign epochs and split disconnect custody.
Workspace tests and strict all-target Clippy pass. C's full `make check` passes
at `f8ca212`, including independent native codecs, input reservation and ordered
activation/ACK controls. Its helper tests use a session stand-in; production
export qualification remains pending. Full Rust lifecycle, pointer-response
batching and delayed native reservation APIs remain open under t333.

## t333 custody lookup

`custody_result` adds explicit unissued/evicted lookup results while preserving
the existing optional query. Rust ledger boundary and scripted disconnect
controls and C’s independent retention-boundary test cover the distinction.
No wire or production pin changes; native-launcher transport remains a
prerequisite to lifecycle parity, recorded in matrix revision 6.

## t333 atomic content batches

The shell client now admits independent content records and whole candidates
as one bounded local batch, directly or through either reservation form.
Each item keeps its transaction and custody ticket. Encoding stages distinct
upload-slot claims without consuming them; failure and cancellation discard
all claims. A fixed four-slot array replaces the single staged resource start.
Mixed batches spend bulk credits; all-ACK batches retain control headroom.

Rust workspace tests and strict all-target Clippy pass. Batch controls cover
order, transactions, invalid middle records, size limits, cancellation, slot
reuse, control credits and distinct Submitted/Unknown/DroppedUnsent outcomes
after one disconnect. C's existing atomic-admission tests and full `make check`
pass at `a90e235`; no C implementation change is needed for this slice. Matrix
revision 5 names remaining non-content batch and native lifecycle gaps. There
is no wire change, production pin adoption or new performance qualification.

## t333 delayed-content capacity reservations

`reserve_capacity` holds encoded-unit and byte credits without borrowing the
connection. Records can be chosen later while dispatch and unreserved admissions
continue. Commit validates token identity, size and records, retains credits on
failure, and issues tickets only on success. Explicit cancellation or terminal
classification releases credits. Tokens use private shared identities, avoiding
cross-connection and stale-token collisions without global counters.

Rust workspace tests and strict all-target Clippy pass. Controls cover credit
isolation, control headroom, service while reserved, sizing/validation failures,
stale/wrong-connection tokens and closure. C's paired identity test exposed a
serial collision across two live sessions and passes with its owner/epoch fix;
the full C check suite passes. C's changed token layout requires a consumer
rebuild and is marked unreleased 0.10.0-dev. Neither SDK candidate is yet adopted
by Sophia's production pins; native and export qualification remain separate.

## t333 prepared content reservations

The Rust shell client exposes reservations for one content operation or a whole
candidate. Preparation runs the existing encoder, acquires pending-wire, outbox
and custody-ledger capacity, and returns an exclusive connection borrow. Commit
moves the prepared units into the queue and issues tickets without further
allocation or I/O. Cancel and Drop discard the staged units and upload claim.
This guarantees local admission, not remote custody or semantic acceptance.

Workspace tests, strict all-target Clippy and formatting pass. Controls cover
exclusive borrowing, cancellation, saturation, invalid groups, slot reuse and
disconnect, plus queue storage before/after commit. C's existing reservation
controls gain successful cancellation coverage; `make check` passes. Matrix
revision 3 names the remaining gaps: arbitrary groups, delayed-content and
serviceable reservations, and native lifecycle integration. Source-pin adoption,
production-export and physical/performance gates remain separate.

## t333 caller-controlled dispatch

`ShellConnection::dispatch` accepts monotonic caller time and a whole-call byte
budget. A shared `IoBudget` limits all internal transport rounds to the supplied
bytes and 32 syscall attempts per direction. Zero budget allows local processing
without socket I/O. Backward caller time is rejected without changing state.
The existing convenience driver retains its own clock and work limits, including
the conditional clock read when a retry actually needs time. Both drivers now
use the C SDK's 4–256 ms retry schedule; wire custody rules are unchanged.

Workspace tests cover deterministic caller-time retries through the cap, invalid
time, one-byte progress to Submitted custody, partial reads/writes and shared
budget exhaustion. C has a matching partial-request budget control alongside
its existing monotonic-clock and retry tests. Clock representation limits and
driver-mixing rules are explicit in [API parity](parity/api.md). This candidate still needs
Sophia source-pin adoption and production-export qualification; no native
performance benefit or installed-desktop acceptance is claimed.

## t333 external event-loop API

The shell client now lends its socket through `AsFd` and reports read/write
interests and immediate local work through `io_interest`. Applications combine
these with the existing retry deadline in a level-triggered loop. The generic
pipeline exposes the same interest value; its convenience wait uses that value.
Typed events, newly admitted work and exhausted drive rounds prevent an unsafe
sleep. Terminal connections report an error instead of live interests.

Workspace tests and all-target Clippy pass, including new independent scripted
checks for idle interests, queued requests, buffered replies/events and closure.
The C SDK at `65ea947` passes `make check`, including its existing poll and retry
controls. [API parity](parity/api.md) maps the APIs and names remaining clock, budget and
role gaps. No wire contract or specification snapshot changed. Sophia production
pin adoption and its export gates remain separate; this is not an installed
desktop or performance qualification.

## t331 conditional retry clock

Submission retry handling reads the clock only when a pending retry has no
new event progress and is eligible for a later-pass deadline check. Idle and
ordinary upload rounds no longer query time for an absent retry. The refusal
pass rule, event-driven retry and deadline comparison remain unchanged.
Workspace tests, all-target Clippy and formatting pass. Native CPU savings
remain unmeasured; this change does not alter socket scheduling or custody.

## t331 batched writer setup

The shell-file contract snapshot comes from signed Sophia `d817e6d8a`.
Its request-order guarantee permits a fresh writer's walk and open to be
queued together. The SDK still waits for both successful replies before
payload, uses sequential setup at the existing capacity limit, and discards
both pending replies when an upload slot retires. Submission, acknowledgement,
upload and clunk barriers are unchanged. The generic 9P API is unchanged.

The SDK workspace tests and all-target Clippy pass. Independent scripted peers
check either reply order, refusal, malformed walk, pending-slot retirement
and the one-credit fallback. These checks establish protocol behavior, not
native CPU or allocation improvement; Sophia's paired qualification remains
separate.

## t317 final contract reconciliation

The launch-authentication and shell-descriptor contract snapshots are copied
from signed Sophia `a41011f27dec1e82b58957099691381c03471231`.
They document the implemented supervised role boundaries and generic supplied
descriptor-client conformance seam. This changes documentation and its hashes
only: no SDK source, tests, API or wire layout changes. Earlier execution
evidence retains its original candidate identity. Final Sophia integration
and release qualification remain separate gates.

## t317 reusable local launch client

`sophia-launch-client` is implemented here against the pinned
`spec/factotum-launch-authentication.md` contract. It adds no Sophia-specific
behavior to the generic 9P pipeline. It owns the role afid and private relay
conversation, a total deadline, exact challenge/status validation, temporary
fid cleanup and reauthentication after Tversion. Descriptor-number adoption
belongs to the application's platform bootstrap; this crate accepts owned Unix
streams, marks the generation channel CLOEXEC and introduces no unsafe code.

On Linux x86_64, the device-hidden SDK workspace run passes 351 tests, zero
failed or ignored, all-target Clippy with warnings denied and formatting.
Eight new independent scripted-peer tests cover the launch client. Controls
replace authenticated attach with plain attach, alter the relayed nonce, and
omit CLOEXEC; each fails its named wire/descriptor assertion, and all source
bytes are restored before an eight-test positive rerun. These are SDK controls,
not a production Session/Factotum interoperability claim.

The closed development-package SHA256SUMS identities are:

| Package | Manifest SHA-256 |
| --- | --- |
| `t317-rust-launch-sdk-01` | `cbee6ce3adab7d99257ea3b2ac72699ba76efac3ed4437cb85e5cd7bca418160` |
| `t317-rust-launch-afid-control-01` | `bff08b1aa30f06acd3cc3dd87e398521b6cec1e7feffc64f723a1582c7b3d641` |
| `t317-rust-launch-nonce-control-01` | `97109739994b370bdf9ddc96a824db8e6faf0524bc4c1288679cffbb10f7e313` |
| `t317-rust-launch-cloexec-control-01` | `406c164232d0f15a78a3cc2ea7d28ce7f884bdf23a6fdb24cd6951377a997be2` |
| `t317-rust-launch-restored-01` | `7c144f76e96467225168e0a1a1b65043a77681ff697fb570829014e8e13417cc` |

Existing contract copies are unchanged. Sophia must pin this signed SDK source
and run its independent protected-client join before claiming that integration.

Extracted from the Sophia repository (`sophia-org/sophia`), branch
`sdk/rust-desktop-sdk` at `e47c37472` (base: master `987cfd393`, the t252
merge). Later changes are made here first; Sophia vendors a pinned snapshot.

| Crate | Sophia source |
| --- | --- |
| `sophia-9p-records` | `crates/sophia-9p/src/records.rs` |
| `sophia-9p-client` | `crates/sophia-9p/src/{client,client_codec,pipeline}.rs` |
| `sophia-desktop-ids` | `crates/sophia-protocol/src/ids.rs` (`OutputId`, `TransactionId`) |
| `sophia-shell-protocol` | `crates/sophia-protocol/src/{shell,shell_files,byte_cursor}` and tests `shell_file*.rs`, `support/shell_files_kdl` |
| `sophia-shell-ipc` | `crates/sophia-protocol/src/ipc/{types,frame,cursor,neutral_errors,shell_content,shell_catalog_actions,shell_indicators,shell_catalog_transaction}.rs`, the handshake half of `ipc/shell_v1.rs`, and `byte_cursor.rs` |
| `sophia-shell-client` | `crates/sophia-shell-client` |
| `spec/sophia-shell-files-v1.kdl` | `protocol/sophia-shell-files-v1.kdl` at `d040013bbdd9e84716faa1e06aeb7b7e020ba44a` |
| `spec/sophia-shell-v1.kdl` | `protocol/sophia-shell-v1.kdl` |
| `spec/sophia-shell-files.md` | `docs/sophia-shell-files.md` at `d040013bbdd9e84716faa1e06aeb7b7e020ba44a` (the normative shell file contract) |
| `spec/sophia-wm-files.md` | `docs/sophia-wm-files.md` at `4a03927421d13a9084295c5ace62c6d9de81d381` (the custody and retry rules the shell contract adopts) |
| `spec/sophia-9p-profile.md` | `docs/sophia-9p-profile.md` |
| `spec/references/diod-9p2000L-protocol.md` | `docs/references/diod-9p2000L-protocol.md` (GPL; reference only, see its notice) |
| `spec/golden/sophia-shell-*.frames` | `protocol/golden/` (content, content-malformed, catalog-actions, indicators, launcher, v1, v1-malformed) |

| `sophia-lock-protocol` | `crates/sophia-protocol/src/{lock_files,byte_cursor.rs,codec_error.rs}` and tests `lock_files.rs`, `lock_file_schema.rs`, `lock_file_golden.rs`, `support/file_schema.rs`, at `fd6ea7538` (branch `lock/t034-next`, unmerged) |
| `spec/sophia-lock-files-v1.kdl`, `spec/sophia-lock-files.md`, `spec/golden/sophia-lock-files-v1.records` | `protocol/sophia-lock-files-v1.kdl`, `docs/sophia-lock-files.md`, `protocol/golden/sophia-lock-files-v1.records` at `fd6ea7538` |

Edits made on extraction: crate paths, crate roots and manifests, doc links
that named server modules, the socket wire behind `ipc-compat`, and the KDL
path in the conformance tests.

`spec/sophia-wm-files.md` was refreshed unmodified from Sophia
`4a03927421d13a9084295c5ace62c6d9de81d381` (signed). Since the earlier pin, the
document points the WM row layouts at the file schema's `row-layouts` block
(`264080fae`), says the socket schema no longer defines them, and says the
schema owns only extension capability gates, with ordinary row disclosure left
to the typed file validators. The custody and retry rules this SDK adopts are
unchanged. This SDK has no WM client and copies no WM schema.

`spec/sophia-shell-files-v1.kdl` and `spec/sophia-shell-files.md` were
refreshed unmodified from Sophia `d040013bbdd9e84716faa1e06aeb7b7e020ba44a`
(signed), which includes `fe5bd3f6b`. The `Negotiated` body keeps its layout
and now states the shell role's welcome limits for every profile: descriptors
1-16, label bytes 1-128 and pending activations 1-16. File upload chunks use
`max_chunk_bytes` directly; the `max_frame_payload` and
`max_input_queue_bytes` fields and their +24/+48 relations stay mandatory in
the Limits layout. The document also states Session's native queue charges
and journal reserves, which this client does not implement.

## Persistent catalog identity rule

The shell file KDL and lifecycle document above are refreshed from signed
Sophia `1ae31f132105b5e178c62d3689f1f3d73bf95412`. They explicitly require
byte-exact distinct identity names when a catalog discloses identities. This
documents the existing persistent identity bijection; labels may still repeat
and plain launcher catalogs have no identities. No layout or code changes
accompany this reference update. Other contract copies keep their earlier pins.

## Descriptor record model

The `shell::{descriptor,tabs,reference,launcher}` passive records and the
sanitized label/trust/attention values in `shell::metadata` are extracted from
Sophia `262eb82bcf2ce87401ba82dc17cc832952046e43`, under
`crates/sophia-protocol/src/packets/{shell_v1,shell_tabs,shell_reference,shell_launcher,chrome}.rs`.
The field shapes and enum values are unchanged. Their pure validators preserve
the corresponding `ipc/shell_*` structural checks, with tab counts checked by
subtraction and each tab entry validated directly instead of constructing a
temporary standalone snapshot. Owner checks and transport are not included.

This model prepares the descriptor file role; it does not add that role to
the served contract or enable it in the client. The spec copies and wire kinds
are unchanged. The new model tests cover cardinalities, exact action identity,
family-specific text and selection rules, style bounds and outcome epochs.

The native `encoding::descriptor` whole-object values implement the layout
proposal in Sophia ADR `4oapm903` at `262eb82bc`: Descriptors, Tabs and
Shortcuts after the domain transaction. They are newly written against those
offsets, not copies of socket frames. Literal-byte tests cover every prefix
and row, maximum object sizes, padding, optional-value flags and truncation.
The published shell file kind list and client role remain unchanged until
the complete descriptor amendment is implemented and accepted.

The same proposal now has native event and candidate values for descriptor,
tab, reference and revision-4 launcher records. Literal-byte controls cover
all fourteen values, enum tags, the shared launcher activation identity,
reserved words, complete tables, text padding and individual size caps.
Every truncation and trailing data are refused. Two compiled mutations
(accepting a non-boolean acknowledgement and changing a reservation edge tag)
fail these controls. The default and all-feature workspace gates pass 624
tests in total, with strict clippy in both configurations. That slice supplies
value codecs only.

The following file-envelope slice assigns the proposal's seventeen kinds,
checks header class and domain identity, and preserves per-kind size bounds.
The byte-identical layout proposal from Sophia `262eb82bc` is copied to
`spec/descriptor-files-proposal.kdl`; it stays separate from the unchanged
published contract. KDL completeness checks include that proposal, with no
old record or assertion removed. The default and all-feature suites pass
632 tests in total, with strict clippy in both configurations. An epoch-check
removal compiles and fails the cross-epoch refusal control.

The descriptor client role, production export and independent C peer are not
implemented by these codec commits. This branch remains unpublished until
those pieces and the contract amendment agree.

## Descriptor file client

The client now reads the pre-admitted API role separately from capability bit
0, validates the descriptor capability families and selects the plain catalog
when that role requests it. Metadata-only admission does not fetch Limits;
content admission requires Limits bound to the attach in both the envelope
and grant. Bootstrap events require ordered, current-epoch custody before
Negotiated. No socket compatibility encoding was added.

The three new snapshot feeds use the existing immutable-object fetch and ack
holds, with individual encoded caps and decoded allocation budgets. Descriptor
candidates use the existing typed outbox and Submitted custody lane;
activation acknowledgements use its reserved control capacity. The client
does not present geometry, commit work areas or decide action admission.

Scripted 9P tests cover all seventeen kinds, maximum cardinalities and text
sizes, fragmented object reads, supersession, role and family refusals,
metadata-only and combined admission, plain catalogs, indicators and queued
custody. Bootstrap controls cover stale epochs, repeated sequences, missing
or duplicate custody, invalid record lengths and both Limits identities.
The default and all-feature workspace gates pass 664 tests in total, with
strict clippy in both configurations and formatting clean. Compiled mutations
removing the role gate, snapshot ack hold and Limits grant-epoch check each
fail their specific assertions. Production export and independent C peer
gates remain outstanding; the branch stays unpublished.

## Accepted descriptor file contract

`spec/sophia-shell-files-v1.kdl`, `spec/sophia-shell-files.md` and
`spec/sophia-shell-descriptors.md` are copied unmodified from signed Sophia
`3330ecf7701356ffc42eb986c294ab6ffe422229`. The seventeen descriptor kinds and
twenty-four body/prefix/row layouts are now part of the normative file KDL;
their bytes and validation rules match the earlier proposal. The separate
proposal copies are removed. This supersedes the development-only contract
status above, without changing the library's wire behavior.

Sophia's independent C production-export test covers all seventeen kinds
(`8fa095da3`); its protected C CPU work-area test (`6e7ddf8ea`) checks matching
presentation before reservation changes. Descriptor proof/serve/bar-proof and
launcher hosts (`85158df80`) use the C SDK peer. Session startup is fixed to
9P at `6fdee6049`, with 704 passing tests and the protected C presentation
assertions retained. Narthex's thin C bindings at `c49dd92` pass local and
protected host tests. These are deterministic and isolated development gates;
no installed-desktop or physical GPU claim is added by this contract update.

## Descriptor contract documentation correction

`spec/sophia-shell-files.md` is refreshed from signed Sophia `086cd6e75ba4d12e30735de5b9aad7df9c687e18`.
The role table now uses the accepted native descriptor sizes and feed bounds,
and removes superseded client-migration observations. Wire layouts, library
sources and tests are unchanged from the accepted-contract revision above.

## WM Session source retirement

`spec/sophia-wm-files.md` is copied unmodified from signed Sophia
`8c4c58d6e99ac98b59d5f0d4d07e9e11bee2c2fe`. Session now defaults to WM files and refuses
current-ipc selection. Rollback selects a previously verified compatible release;
latency qualification stays open. Wire layouts, custody rules and SDK library
sources are unchanged. SDK compatibility removal is a separate follow-up.

## Shell Session default retirement

`spec/sophia-shell-files.md` is copied unmodified from signed Sophia
`49d63533d235d94574f9b32b9cd476cfbdb319b1`. Every Session shell role now defaults to 9P
and refuses explicit current-ipc selection. Protected launch supplies the
owner's 9P endpoint; recovery uses a compatible older whole release. The
default remains experimental while latency and physical qualification are
open. This reference update changes no library source, wire layout or custody
rule. SDK compatibility source removal remains a separate follow-up.

## Release 0.2.0: socket compatibility retirement

Following signed Sophia `5b1d9ac4e`, the SDK removes `sophia-shell-ipc`,
`ipc-compat`, the socket connection API and socket schemas/corpora. Retained
file contracts keep their digests. The fixed Limits value in
`crates/sophia-shell-protocol/tests/fixtures/limits.value` preserves the
original corpus payload without its retired frame envelope.

Native file round trips, offsets, malformed records and bounds remain in the
protocol suite; socket/file parity assertions retire with the socket encoder.
Candidate refusal/retry and catalog response atomicity move to the scripted
file peer. File object tests retain complete catalog publication, fragmented
reads, epoch/generation fencing and mixed event handling. The old socket
handshake and counted catalog assembly tests retire with those encodings.

Migration exposed missing file-client response checks: catalog and indicator
activation pairs could use an acknowledgement for a different action. Both
helpers now reject mismatched echoes before acquiring queue or submission
custody. The file-peer controls vary each identity and disposition field,
verify refusal spends no ticket, then observe the correct ordered pair.
Recovery remains a complete compatible older release; no live-session or
performance claim follows from these source changes.

The release imports `spec/sophia-shell-files.md` from signed Sophia
`2ea546bac9836aa1aed61ddeb52cc552710a9b8a`. This documentation correction points
to the file schema and preserves existing Limits fields and validation
relations; it changes no layout. All other retained spec digests are unchanged.
The restored indicator check also exposed an inconsistent existing ordering
fixture, which now acknowledges the same action as its activation. Isolated
workspace tests and strict all-target, all-feature Clippy pass.

## WM output transport naming

`spec/sophia-wm-files.md` is copied unmodified from signed Sophia contract
`b0721d0de6a03cb44e57b0a923c6c385cf40b676`. The WM `api` file now names
`output_transport=9p2000.L`, and the WM receives no output endpoint or grant.
This SDK has no WM client, and its connection reads only the shell role's
`api` line. The document remains the reference for the envelope, custody and
retry rules the shell contract adopts, which this revision does not change.
Library sources, wire layouts and the other spec digests are unchanged.

## WM chord lifecycle contract

`spec/sophia-wm-files.md` is copied unmodified from signed Sophia contract
`86bf65046627ef9fea2a041ae10b08472b3271d1`, the additive chord lifecycle
commit on `feature/generic-chording`. It adds the `action_lifecycle`
capability, the Configuration rows declaring followed actions and the
ActionLifecycle cause. This SDK has no WM client, so none of that is
implemented here. The document remains the reference for the envelope,
custody and retry rules the shell contract adopts, which this revision does
not change. Library sources, wire layouts and the other spec digests are
unchanged.

## WM ChordAction contract

`spec/sophia-wm-files.md` is copied unmodified from signed Sophia contract
`b0a2b0303b02af27598def07f455e8e0240b9366` on `feature/generic-chording`. It
adds the `chord_actions` capability and the ChordAction cause that marks a
followed chord's own keyboard activations. This SDK has no WM client, so
nothing of it is implemented here; the document remains the reference for the
envelope, custody and retry rules the shell contract adopts, which this
revision does not change. Library sources, wire layouts and the other spec
digests are unchanged.

## WM held capture contract

`spec/sophia-wm-files.md` is copied unmodified from signed Sophia contract
`ac04e1a7487e9be3a238075e3c624aff93705f2d` on `feature/held-capture`. It adds the `held_capture` capability: an Overlay presentation may
carry a keyboard output and bindings while modifier keys pass through. This
SDK has no WM client, so none of that is implemented here. Library sources,
wire layouts and the other spec digests are unchanged.

## Lock provider codec (draft)

`sophia-lock-protocol` is extracted from Sophia `fd6ea7538` on
`lock/t034-next` (t294), which is not merged: the lock contract is a draft and
can change until Sophia merges it. The lock codec files are unmodified. Edits
on extraction: `codec_error.rs` drops the conversions from Sophia's shell
`ValueError` and `InvalidRecord`, which the lock codec never uses;
`byte_cursor.rs` drops the `u8`/`i32` reads and writes, which it never uses;
the tests take the KDL and golden records from `spec/`, and the golden test
only checks Sophia's file, never regenerates it. The C SDK's lock files pin
the same three contract copies.

## Release 0.3.0

This release brings two additive changes and the WM contract documentation
imported since 0.2.0 (see the four WM sections above). Every `spec/` copy is
byte-identical at Sophia's signed master merge
`61d545c9087a685c5161f0d5f3132436aa82d31e` ("Merge the lock provider role
(t294)").

- **`sophia-lock-protocol`** (new crate): the lock provider codec extracted
  from Sophia `fd6ea7538` (see "Lock provider codec (draft)" above). The three
  lock contract copies are unchanged at that master merge, which this release
  names as their contract revision. Merging the implementation did not accept
  the contract: the copied text still marks itself revision 1 (draft), so the
  crate is experimental and can change incompatibly until Sophia accepts the
  contract explicitly. The crate renders all of Sophia's golden
  lock records byte for byte. It has no client.
- **`sophia-9p-client`**: `Pipeline::write_secret` queues the same Twrite
  frame as `write`, then zeroes the request body once it is queued, and the
  output buffer's spare capacity after each send until the buffer empties.
  Dropping the pipeline zeroes the whole buffer. Before a secret is queued,
  the buffer reserves the full capacity its bound allows, so no later
  request can reallocate and free a copy unzeroed. `scrubbing_output` and
  `output_capacity` report that state for tests. Sophia's session lock sends
  the unlock password to its authentication agent through this path (t034
  security review, finding 3).

API compatibility with 0.2.0: no public item was removed or changed. The
additions are the new crate and `write_secret`, `scrubbing_output` and
`output_capacity`. `Pipeline` gains a `Drop` impl, but its fields are
private, so no caller can move out of it and no existing code breaks.

## t317 authentication foundation (development)

The authentication records and pipeline operations were developed alongside
Sophia's t317 candidate on base
`e855fd75acd8ac38b7b779cc5377acd5d2c0c223`. The profile copy comes from that
candidate, not the base commit. Sophia's subsequent immutable SDK pin binds
the two trees without a circular commit reference.

This adds Tauth/Rauth and explicit-afid attach, including bounded fid and tag
custody through refusal and both flush orderings. Scripted peers check exact
wire fields and reject malformed authentication qids. The closed-peer test
also accepts ConnectionReset, which is a valid result when a peer closes with
unread request bytes. There is no role-specific authentication policy here.
Public enums gain variants, so exhaustive downstream matches must be updated;
this is a development revision, not a new compatibility release.

## Normal lock-provider admission contract

`spec/sophia-lock-files.md` and the newly copied
`spec/factotum-launch-authentication.md` come from signed Sophia
`49eacf6462cfbe1eec8195ddeed5a1090c932447`. They specify the protected launch
channel, Factotum afid exchange, immutable identity and current custody selected
by the candidate's normal lock-provider startup. Record layouts and Rust code
are unchanged. This SDK still provides only the generic afid primitives;
the reusable launch exchange and a real protected Rust peer remain t317 work.

## Shell authenticated-root handoff

`ShellConnection::from_attached` takes exclusive ownership of the role pipeline
and root returned by the launch client. It refuses poisoned, busy or multi-fid
pipelines, then shares the ordinary shell negotiation beginning at `api`,
without Tversion or a second attach. It does not select claims or automatically
adopt environment descriptors. The generation channel remains the caller's.
The shell contract copy is from signed Sophia
`bd9ee9460a28870ab15876e447ef5139e462efe5`; its record layout is unchanged.

Scripted supplied-admission tests negotiate all four shell profiles, confirm
the single attach and epoch, and observe both custody acknowledgements. They
do not qualify the production Factotum join. A reattach mutation fails at
`shell handoff must not attach again`; all captured fixture bytes are restored.
The restored full workspace passes 352 tests with zero ignores, all-target
Clippy with warnings denied, and formatting. The contract hash check passes
from `spec/`; an earlier invocation from the repository root failed to locate
the files and is retained in the log.

| Package | SHA256SUMS SHA-256 |
| --- | --- |
| `t317-rust-shell-control-01` | `3e907f85d5aab68c45a473919e321047c37386185993dbc7633446116bd1ee2f` |
| `t317-rust-shell-handoff-01` | `8831bf871112944b935bdfc55f47c0f50af5268ed77818883bd18eed49881f4c` |

The positive package retains executable paths/hashes, never binary copies.
This provenance addition follows the captured candidate; implementation and
tests are unchanged. Production interoperability and deployed-client migration
remain separate gates.

## Shared WM contract reconciliation

The WM file contract copy now matches signed Sophia
`bd9ee9460a28870ab15876e447ef5139e462efe5`, including normal authenticated
WM startup and replacement. No codec or client implementation changes.
This aligns the shared contract snapshot before the Rust shell production join.

## Recipe authentication audience sets

The authentication contract is copied from signed Sophia `c57cc30eedce72dfeacea6ced3d49df78b26da52`.
It adds a bounded approved-audience set on the private Session-to-Factotum
owner interface. Public afid and launch-relay bytes are unchanged; no SDK
implementation changes or new authentication qualification are claimed here.

## Namespace discovery foundation

`spec/namespace-discovery.md` is copied without modification from signed Sophia
`2ef7e39b984dfba12f346c1f4d2b98e08edb6d65`. The discovery parser and Linux directory lookup are
implemented independently against that contract. Local socket tests cover pinned
directory identity, long endpoint names, symlink refusal and descriptor flags.
These tests do not claim Session launch integration or authentication; endpoint
visibility never grants permission.

Qualification: the full Rust workspace tests, formatting and all-target Clippy with warnings denied pass; the new discovery crate has six tests. Removing the declared endpoint-count check makes the complete-line truncation test fail. The source and all candidate files were restored byte-for-byte. This control qualifies truncation refusal, not authentication or a live Session launch.

- `t318-rs-discovery-01`: SHA256SUMS `33505120dfb446fac6cf96216c1e8d4b2ffb25cd67733ef4db08618d7d58a3f9`.
- `t318-rs-discovery-count-control-01`: SHA256SUMS `2accef4c8b395582c20439ac9cc07470e16a0d7bac688b73b739d0e191f994ac`.

## Sequential recipe endpoint authentication

The launch helper can reuse the completed conversation's exclusive, quiescent
relay for another endpoint without resetting the first role transport. Pending
relay work refuses. Independent scripted peers exercise both properties; no
production multi-endpoint launch is claimed by this SDK-only run. All ten launch-client tests and all-target Clippy pass.

Evidence `t318-rs-relay-01` has SHA256SUMS SHA-256
`5f977b28ea9941fe9459fb65b8efef5850adb0648e4cf84d74b76aa69e650625`. The candidate hashes cover
all modified/untracked files at the run; this provenance addition follows it.

## B3 implementation checkpoint, 2026-10-17

The upload window implements the queued-shell-writes amendment already pinned
from signed Sophia `feaf3cbc7`. No new server feature, wire field or capability
is inferred. Scripted tests cover four outstanding canonical units, rolling
refill across eight units, reversed replies, short/EAGAIN recovery, iounit,
End ordering and fences. Known successful bytes survive terminal failure.
The independent C candidate is described in [API parity](parity/api.md). Old/current export
compatibility, signed snapshot adoption, fairness diagnostics and native cost
qualification remain separate gates; no B3 performance result is claimed.

## t339 optional r10 DMA-BUF record vocabulary

The image-channel contract comes from signed Sophia `b47a6a094b3cc5a4da0c1a720d32040dbe05dd8d`. Revision 10 admits the existing image lifecycle envelopes and exact ImageBegin receipt for optional DMA-BUF capture. CPU upload remains owned-ring only; source admission belongs to the server. This codec checkpoint does not enable the shell GPU producer or establish C/Rust producer parity, native capture, or performance qualification.


## Optional r10 DMA producer and adapter, 2026-10-22

Extends codec snapshot `57286856687a5e9d032896f2ae81ce75b50abec5` with explicit
producer-completed LINEAR XRGB8888 DMA source custody and shell adapter APIs.
The optional r10 contract comes from Sophia `b47a6a094b3cc5a4da0c1a720d32040dbe05dd8d`.
See [API parity](parity/api.md) for descriptor ownership, paired C work and unclosed native
evidence gates. Current owned-ring CPU uploads and the lock ISB plane remain.

## Sophia Frame Transactions wire contract, 2026-11-04

The SFT prose, schema and golden vectors are copied verbatim from signed Sophia
commit `ced86c71ff001ab4e4130fc0dff40c71261da068`. `spec/SHA256SUMS` pins their bytes.
This is explicit r13 / bit 18 vocabulary; existing client defaults remain
unchanged. Codec work does not establish host admission, producer integration,
C/Rust parity, native qualification or a performance improvement.

The prose includes signed clarification `54c6c8c9107199ca89a8528247c5b552bd203d87`: surface indices
are zero in the one-surface profile and embedded images fit the 4 MiB protocol
maximum. Smaller registered capacity and allocation limits remain owner checks.

Shell prose synchronized from signed Sophia `da653bd3d68c25c3357db0008d9d401143ce8732` before
import: the SFT pointer now names its allocated, default-off contract, and the
existing role-limit paragraph reflects the host grants. No wire layout, SDK
limit value, owning-client behavior or negotiation default changes in this sync.

## SFT owning copied-source join, 2026-11-04

The owning image path now joins the pinned SFT FrameCommit with the existing
D4 two-slot source protocol. No schema, authority or negotiation default changes.
See [API parity](parity/api.md) for paired ownership, refusal and unknown-custody rules. Host
pin import, concrete producers, model traces and native qualification remain open.

## SFT worker-fill integration, 2026-11-04

The existing worker-fill lineage is joined with SFT source admission without a
new wire revision or dependency. [API parity](parity/api.md) records the C caller-ownership
counterpart and remaining real-producer/host gates. Final paired revisions and
tests are recorded in sophia-frame-worker-fill-01 and its publication receipt.

## SFT initial retained resource establishment, 2026-11-04

The existing ordinary Offer path can establish retained images before an output
stream opens. The paired explicit initial-upload APIs preserve its source and
host-admission contracts and leave every negotiation default unchanged. See
[API parity](parity/api.md); no new record, capability, renderer path or wire value is added.

## Independent observer grants, December 16

The provisioning contract and packet layout come from signed Sophia
`09eb4df70cbdd688af00d5888f62b6090cbf06ab`. The protected Session fixture supplies the
issuer on stdin. Only explicit test launches opt in. No change to the panel
wire, wake protocol or producer schedule.

## Panel lifetime under lock and standing demand, 2026-12-17

`spec/sophia-shell-files.md` copies the shell contract from signed Sophia
`a2d794087b210ef03afbabe3853a26ec44a2cfeb`. It describes a queued demand
beside an outstanding permit, cancellation before renderer submission
under lock and fresh input on a restored presentation. These Session rules
use existing records and keep the original presentation identity.

## Shell status, 2026-12-24

`spec/sophia-shell-files.md` copies the shell contract from signed Sophia
`dbb482bb399426d62b5fa043d4c3d938690462af` (now on Sophia's master), including
the optional read-only `status` file. The binary schema and
`spec/sophia-shell-files-v1.kdl` are unchanged. See `spec/SHA256SUMS` for the
exact bytes.

c3aeb43404334d72ed5041f0194fb41aa29975c15a9f82ac8412647e5572a124  spec/sophia-shell-files.md

## Output status, 2026-12-24

`spec/sophia-output-files.md` and `spec/sophia-output-files-v1.kdl` copy the
output contract and schema from signed Sophia
`2541c65e408c85db9fcbf1916c02e2a61d569729` (now on Sophia's master). They add
the optional read-only `status` file and its `file` entry. No record layout
changes. See `spec/SHA256SUMS` for the exact bytes.

0430ba5a92a8ee6edae225908fbff0dab67219a48c7a419daa98ea789b229156  spec/sophia-output-files.md
680c66aea6459377df7c726b45440aee74f45ad9c7221f00bd588d720b3e693f  spec/sophia-output-files-v1.kdl

## Broker status, 2026-12-24

`spec/sophia-broker-files.md` copies the broker contract from signed Sophia
`91793c19cb1fb6cc37ea2f115761d841e5200af6` (now on Sophia's master). It adds
the optional read-only `status` file, and its opening paragraph now says the
Session's broker runs on this contract. The schema lists no files and is
unchanged. See `spec/SHA256SUMS` for the exact bytes.

62fc87fc9bdf47dd85a809872a5c1b36a9f4fc1a77d71ba2001f953e04847e43  spec/sophia-broker-files.md

## Experimental shared memory, 2026-12-25

`crates/sophia-shared-memory` was written in this repository, not copied from
Sophia. It comes from commits `379c290871bf38c8a3387c717eff04a2511a013c` through
`4cd7aa9c14e3b06dbf7f44f30d1ee682d5abf562`. Its layout cases match the C SDK's at
`ca2012c317480af7c388611efa7012bb8c1f028d`:

c69bb1813567b7e28534ce1630421488a7e9e1a16a095123e5996354e498ebdf  crates/sophia-shared-memory/tests/layout.tsv

C has no counterpart for its Mach handoff on macOS; see
[API parity](parity/api.md#experimental-shared-memory-2026-12-25).
