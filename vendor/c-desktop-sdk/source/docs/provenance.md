# Extraction and contract provenance

## Shell revision 22 draft, 2026-12-31

Signed Sophia commit `698debec50037c33412fe6b8d305368bbedea33c` supplies the
private draft for a bar on every output (t543). The copies in `spec/` match
`docs/sophia-shell-r22.md`, `protocol/sophia-shell-r22.kdl` and the three
`protocol/golden/sophia-shell-r22-*.tsv` tables byte for byte.
`spec/SHA256SUMS` covers all five files. It follows
`30171ad0b37b6c76f16811d9dc42fcb16a0995fe`. It settles the order of the checks
on an allocation request, the generation that a change gives an allocation, and
that discovery refuses a zero connection, grant or channel.

Sophia has not published this commit. Do not publish this import before it
does. The import adds no code, and earlier contract copies are unchanged.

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

## Retained shell transfer frames, 2026-12-29

Signed Sophia commit `fe8664e383cab950f199212535ed4488cb630150` supplies
`docs/sophia-shell-transfer-frames-v1.md`,
`protocol/sophia-shell-transfer-frames-v1.kdl` and
`protocol/golden/sophia-shell-transfer-frames-v1.tsv`. The copies under
`spec/` and `spec/golden/` are unchanged and pinned in `spec/SHA256SUMS`.

## Shell transfers v1, 2026-12-29

Signed Sophia commit `d888030ccdf443dffd9d3d8b29843229cb7b08c3` supplies
`docs/sophia-shell-transfer-v1.md`, `protocol/sophia-shell-transfer-v1.kdl`
and `protocol/golden/sophia-shell-transfer-v1.tsv`. The copies in `spec/`
and `spec/golden/` are unchanged. The hashes are in `spec/SHA256SUMS`.
The opt-in revision 18 peer checks the four single-target examples.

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
`spec/golden/sophia-wm-v1.records`. Both commits reach Sophia's master by a
merge, in the same change that pins this SDK, so their ids are final. See
`spec/SHA256SUMS` for the digests.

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

## Local observer transport trial, 2026-12-16

The C setup scheduling change extends `3c5cb10` alongside Rust
`7de7dd0` on Sophia `40fb29b47`. The wire fixtures and public layout are unchanged.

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

## Shell r10 DMA-BUF GPU source (t339), 2026-10-22

Adds the opt-in DMA-BUF producer and shell adapter on the r10 owned-ring
base: image-channel source kind 4 (discovery/init mask 6), capability
bit 14 required and granted, and an explicit
`sophia_ip_begin_dma_buf` / `sophia_ss_image_begin_dma_buf` source API
for one-plane LINEAR XRGB with plane offset and stride, owned or
borrowed fd custody. ImageBegin admission precedes Source; the exact
SourceReleased is required before slot reuse, and disconnect leaves
slot custody UNKNOWN. Owned-ring CPU methods are unchanged and remain
the default; DMA-BUF stays opt-in and off unless configured.

`make -j4 check` is green, including the extended image producer and
image channel codec tests. Native GPU evidence is still pending: no
native GPU producer has been run against a live Sophia Session, and
nothing here claims same-device capture qualification. Enablement
waits on that comparison.

Follow-up: the DMA fd check is lseek SEEK_END size plus the discovered
DMA source byte limit with overflow-checked plane arithmetic (no
ioctl probe; a memfd fixture proves wire shape and custody only). The
adapter validates the exact published format row, r10 welcome and
ImageBegin gates admit bit 14 beside the ring, DMA statuses route to
the producer (never the RingProducer), and native adoption of a DMA
offer requires Accepted plus SourceReleased with disposition
Captured (2), not Retained (1).

Final parity alignment: `config.dma_buf` selects the DMA producer
lifecycle exclusively — no ring registration, drive, event or status
routing in that mode — while a normal config keeps the ring; both
protocol bits are still negotiated either way, so no combined-producer
offer-id allocation exists. Discovery advertising mask 6 with
ChannelReady granting only 4 leaves a default ring client fully
working and DMA unavailable. Tests cover the DMA end-to-end flow,
the granted-4 ring client, and native adoption blocked before
SourceReleased, refused after a Retained release, and consumed after
a Captured release.

## Shell r10 owned ring, 2026-10-21

Pins the shell owned-ring contract from Sophia's signed commit
`c2193fa4baa1af01ea46ef3eac48106029258e98`. The files are copied byte for
byte: new `spec/sophia-owned-ring.md`, `spec/sophia-owned-ring-v1.kdl` and
`spec/golden/sophia-owned-ring-v1.tsv`, and the amended
`spec/sophia-image-channel.md`, `spec/sophia-shell-files.md` and
`spec/sophia-shell-files-v1.kdl`. `spec/SHA256SUMS` is regenerated. The pinned
copies at that commit's parent matched this SDK's previous spec, so the
contract commit is the only change.

The source base is C `7a8f77eae2a68d2464b022b8883b8ecfb2b43a28`; there is no
vendored or Kleis change. Lock r2 and metadata r1–r8 APIs are unchanged, and
the r9 sealed shell adapter stays. The Rust pair is Muse's `shellr10-owned-ring`
series. Record both published revisions here before Sophia imports them.
[API parity](parity/api.md#shell-r10-owned-ring-2026-10-21) records the
custody contract, tests and evidence limits.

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
The paired Rust removal is signed and published as
`fbde253ef297e282357080600a560f1824cd6b50`. The C r9 launcher/dock peer also
passes sealed submission through the owning shell session against the shared
production fixture (`isb-only-c-roles-01.log`). The API parity update records
the changed operations and evidence limits.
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

Device-hidden `make check` passes with strict compiler warnings, including the
new role and deferred-attachment controls. The first role fixture used a
four-byte generic Limits object beside larger image discovery bounds and was
correctly refused; the fixture now publishes matching content bounds. Diff
checks pass. Logs are retained as `isb-client-migration-20261018` in the owning
Sophia development-evidence directory. The independent Rust suite passes.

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
roles, implemented in C `e777235`. This sync changes no C library behavior;
the Rust producer counterpart remains open.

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

## Shell contract reconciliation, 2026-10-16

The shell file specification now matches signed Sophia `d817e6d8ab1906ff191e6bbb1fec9a902ead9b89`:
per-connection request ordering, reusable read-buffer accounting and the accepted
CPU/allocation cost scope. This refreshes the document and its digest; no C API,
wire record or implementation changes. Sophia's immutable snapshot check requires
this equality before adopting the new SDK revision.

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

## t333 Rust WM protocol foundation

Rust now extracts Sophia's neutral WM codecs as `sophia-wm-protocol`. Its schema,
API/file docs and golden corpus were compared byte for byte with this SDK's
pins; no C contract or implementation changed. Rust's 71 extracted tests and
C's full independent `make check` pass. Matrix 17 retains the full missing Rust
WM session checklist; codecs alone do not establish client or export parity.

## t333 local close comparison and shell audit

Rust now exposes explicit local close with retained custody. C's existing
`unknown_after_issued_submit`, staged-close, closed-reservation and outcome-ring
tests cover the matching outcomes; full `make check` passes. Matrix 16 maps
remaining shell session operations and names Rust's automatic fetch/journal
policy and missing allocation-free size query, for production-export review.
C code and layouts are unchanged in this slice.

## t333 configurable queue comparison

Rust can now represent every C queue size and select zero control headroom for
a shared pool. The C descriptor control uses two slots: held reservation
credits block other admission; after commit/handoff, one record is outside the
queue in separate transaction storage, so another can enter before the queue
fills. Rust retains the wire-owned record's charge. Full `make check` passes;
matrix 15 records this storage/accounting difference rather than promising
identical admission timing. No C production behavior or layout changed.

## t333 general batch comparison

Rust's general batch API now covers the native, descriptor, indicator and
catalog records already accepted by C's submission/reservation API. A new C
scripted-session control reserves a descriptor pair, services the connection,
then commits both and observes each Submitted outcome. Full `make check`
passes. Matrix 14 records raw-submission responsibilities and Rust's prepared
handle ownership. C layouts and production behavior are unchanged.

## t333 presentation and edit convenience comparison

Rust now provides borrowed presentation metadata and reserve-before-edit
convenience matching `sophia_ns_presented` and `sophia_ns_input_apply`. A new
independent C test verifies a callback returning false is invoked once and
produces a Stale ACK. Full `make check` passes. Matrix 13 records Rust's
pre-encoded disposition selection and fail-closed panic behavior; C callbacks
must return normally. No C layout or production behavior changed here.

## t333 owning Rust facade comparison

Rust now owns and services a native connection through `NativeLauncherSession`.
C retains its borrowed `sophia_ns`/`sophia_ss` model. Matrix 12 documents event,
transaction, snapshot and clock differences. A C regression verifies that reading
an Action again does not restart its receipt-based deadline hint. Full
`make check` passes. Rust's five facade controls and full workspace checks pass;
production-export qualification remains pending. C layouts and behavior are
unchanged in this slice.

## t333 native pointer response comparison

The Rust lifecycle now matches C's retained Action and atomic activation/ACK
response. A new C control proves a displayed nonselected row can activate;
existing tests cover busy admission, cancellation and one activation at a time.
Full `make check` passes. Rust separately checks exact wire records, stale
actions, preparation cancellation, queue saturation and split custody outcomes.
Matrix revision 11 records the prepared-handle API difference and remaining
facade work. No C production behavior or layout changed in this slice.

## t333 cancellation after a refused End

`sophia_ns_resource_cancel` cancels a tracked Begun or Admitted resource by
identity, including after End has closed the local upload window. It preserves
the identity until the server's terminal event. Current uploads use the existing
transport cancellation wrapper. This adds a function without changing layouts.
The independent C control covers refused End, busy admission, a stale generation,
identity retention, current-upload cancellation and rejection of Accepted
resources. Full `make check` passes; Rust's paired native suite passes 26 tests.
Production-export qualification remains pending.

## t333 permit expiry before candidate refusal

`test_expiry_before_submit_refusal` failed on `c678319`: after a locally admitted
candidate, authoritative permit expiry followed by submit refusal recreated a
wait for the expiry already consumed. The helper then refused every new demand.
Late terminal permit observations now clear the consumed permit identity, and
candidate refusal restores a wait only while that identity remains outstanding.
An old terminal record cannot disturb a newer demand. The regression and full
`make check` pass; Rust's paired lifecycle controls cover both observation orders.
This changes no public layout or wire contract. Production export qualification
and SDK pin adoption remain pending under t333.

## t333 reservation identity correction

Two live C sessions could issue the same reservation serial and accept each
other's token. `reservation_is_bound_to_its_session` reproduced the incorrect
cross-session cancellation on `cfa6561`. Reserve now records the owner address
and connection epoch; cancel and commit validate both before changing state.
The regression and full `make check` suite pass. No wire contract changed.

The public `sophia_ss_reservation` layout changed. Version 0.10.0-dev is marked
unreleased; consumers and foreign-language bindings must rebuild together with
the SDK. The session must not move or be reinitialized with a live reservation.
Rust `a2c0e74` supplies matching delayed-content capacity control with private
connection-bound identities. Matrix revision 4 records remaining differences.
Sophia production adoption and export gates remain pending.

## t317 final contract reconciliation

The launch-authentication and shell-descriptor contract snapshots are copied
from signed Sophia `a41011f27dec1e82b58957099691381c03471231`.
They document the implemented supervised role boundaries and generic supplied
descriptor-client conformance seam. This changes documentation and its hashes
only: no SDK source, tests, ABI or wire layout changes. Earlier execution
evidence retains its original candidate identity. Final Sophia integration
and release qualification remain separate gates.

## Authenticated output handoff (t317)

The first joined Session run exposed an unscheduled bootstrap after successful
authentication: the borrowed constructor returned without queuing `api`, so a
poll-driven caller waited until its deadline. The constructor now starts the
same bounded bootstrap driver as the fresh-fd entry point. Both constructors
must immediately expose writable work or a zero timeout. Removing that drive
fails `output bootstrap must schedule its first request without peer input`.
Device-hidden full `make check`, the focused omission control and the restored
full suite pass. Their self-excluding manifest identities are respectively:

- `t317-output-sdk-schedule-01`: `6f12d2bfef802194d3c66766358dde4c0d21f6086a78437e7a35bbf8dc0992f0`.
- `t317-output-sdk-schedule-control-01`: `1bdf8b93dced799287b2df53c84f9fd4349f9e7cb48978e66676edfcf7e3102c`.
- `t317-output-sdk-schedule-restored-01`: `6f12d2bfef802194d3c66766358dde4c0d21f6086a78437e7a35bbf8dc0992f0`.

`spec/sophia-output-files.md` is copied from signed Sophia commit
`d5c9b63a3aa0fc088d45467700b6c131a1902c36`. It specifies the verified-afid
startup and exact admitted-root handoff; no output record layout changes.
`sophia_os_open_attached` borrows that quiescent wire and sole root, refusing
pending work, unknown roots, insufficient bounds and overlapping storage.
It begins with `api`, leaving transport identity and negotiated 9P state intact.

Device-hidden `make check` passes with the existing scripted output lifecycle
scenarios exercised through both constructors. These supply admission and do
not claim a real Factotum exchange. Forcing the new constructor to plain attach
fails at `output role handoff must not attach again`; the restored full suite
passes. An earlier reset control was stopped for a wrong prediction: the
generic 9P client's phase guard refused Tversion before the scripted peer saw
it, failing the progress assertion. That STOP record is retained unchanged.

Evidence package manifest SHA-256 identities:

- `t317-output-sdk-02`: `50f00c3dcb7348cbf57cab1617dbdd924cb0dd8997a4cc0633eb4fd1b3ffbc28`.
- `t317-output-sdk-reattach-control-01`: `cc952882e5c182884ea0c8bf8b966f9b2e364faf68c386d3916faec743f42053`.
- `t317-output-sdk-restored-02`: `50f00c3dcb7348cbf57cab1617dbdd924cb0dd8997a4cc0633eb4fd1b3ffbc28`.

The packages record dynamic candidate hashes and executable paths/hashes;
no binaries are copied. The normative copy and its digest were updated after
the code runs and checked separately. Production output-owner interoperability
and migration of the native proof remain Sophia integration work.

Initial source: `https://github.com/sophia-org/sophia`, commit
`987cfd393a11edaa99e8b3c58be80d21167fb287` (signed t252 merge).
The source tree was copied from `bindings/c/` into `src/`, preserving paths
below that directory, license, copyright, and existing test vectors.
`provenance/import.sha256` records the unmodified imported bytes. Later SDK
changes are recorded by signed commits; that import manifest remains historical.

The authoritative shell file contract is API version 1. This snapshot includes
native record families for shell revisions 6, 7, and 8. A revision's presence
does not imply every capability is granted: negotiation and runtime owners
remain authoritative. The api file supplies the attach epoch.

`spec/` contains copies of the following files at the same source commit:

- `protocol/sophia-shell-files-v1.kdl`
- `protocol/sophia-shell-v1.kdl` (IPC compatibility)
- `protocol/golden/sophia-shell*.frames` (IPC test corpus)
- `docs/sophia-shell-files.md` (file lifecycle contract)
- `docs/sophia-9p-profile.md`
- `docs/references/diod-9p2000L-protocol.md`

`spec/SHA256SUMS` pins all copied reference bytes. The original B7 codec work
also recorded profile blob `de101e3d` and diod reference blob `48d63c80`, upstream
`de51d1ee1bd5`. The current complete copy digests are the SDK reference inputs.

The shell file KDL comments and lifecycle document were subsequently updated
from Sophia commit `436fb1ac`, with audit qualifications in `e9750572`, to
clarify native launcher clocks, generations, input acknowledgement and close
settlement. These updates change no field layout. `spec/sophia-wm-files.md`
is also copied from `e9750572`: the shell contract references its custody rules,
including paced EAGAIN retries and unknown custody across disconnect. The other
reference copies retain the initial source revision above. Reference documents
retain their own notices; they are not compiled into the libraries.

To update a contract, choose a reviewed Sophia commit, copy the changed
authoritative files, update the digest manifest and provenance revision,
implement and test compatibility, then sign the SDK commit. Sophia integration
must pin that exact SDK commit and verify the copied contract against its own
authoritative KDL before running offline gates. No build downloads contracts.

The copied generated `sophia_wm_v1.{c,h}` is legacy socket compatibility from
the same source commit. Its generator and authoritative schema remain in Sophia;
this initial extraction does not advertise a WM file client.

## WM file implementation inputs

The WM file layer uses these additional unmodified contract inputs from Sophia
`de776c68afdf9a133818f86917893c3362dc9fb7` (signed):

- `protocol/sophia-wm-files-v1.kdl` → `spec/sophia-wm-files-v1.kdl`
- `protocol/sophia-wm-v1.kdl` → `spec/sophia-wm-v1.kdl`
- `protocol/golden/sophia-wm-v1.records` → `spec/golden/sophia-wm-v1.records`
- `docs/sophia-wm-api.md` → `spec/sophia-wm-api.md`

The WM file KDL, rows, corpus and WM file lifecycle document are byte-identical
between Sophia `9fcaec782` and this revision. These pinned documents still
describe transitional IPC support in Sophia; they do not weaken this SDK's
complete 9P migration target.

## WM file row layouts

`spec/sophia-wm-files-v1.kdl` is copied unmodified from Sophia
`264080faeeabb1df69765a1c3cb26eb1bd30d265` (signed), which moves the 8 ordinary
and 14 extension fixed row layouts, the extension capability gates and scalar
constants into the file contract's `row-layouts` block and spells its booleans
`#true`. `spec/sophia-wm-files.md` is copied unmodified from the later signed
Sophia `4a03927421d13a9084295c5ace62c6d9de81d381`, which only narrows that
document's claim: the schema owns extension gates, while ordinary row
disclosure and additional capability dependencies stay in the typed file
validators. The KDL is identical at both commits. The copies at `264080fae`'s
parent were byte-identical to the previous pins, so these two files replace the
`de776c68a` and `e9750572` copies above; no other contract input changes.
Widths, kinds, maxima and values are unchanged.

`tools/generate_wm_rows.py` now takes rows only from that block. The generated
`src/sophia_wm_records.h` and `src/wm_files/rows.c` are byte-identical to the
previous output except for the first comment line naming the source. The
socket schema stays pinned while the compatibility library remains; the
generator refuses any drift between its rows and the file rows, but it no
longer defines the file codec. The golden row corpus still tests the row codecs.

## Native shell queue and welcome bounds

`spec/sophia-shell-files-v1.kdl` and `spec/sophia-shell-files.md` are copied
unmodified from signed Sophia
`d040013bbdd9e84716faa1e06aeb7b7e020ba44a`. They specify native record queue
charges and exact journal reserves, and name `max_chunk_bytes` as the file
upload budget. The existing Limits layout and its mandatory relationships
remain unchanged. On every valid Limits value this budget equals the previous
`min(max_frame_payload - 48, max_chunk_bytes)` calculation.

The same contract makes the existing role welcome bounds explicit on the file
wire: 1–16 descriptors, 1–128 label bytes and 1–16 pending activations. Invalid
welcomes are refused during encoding and decoding. This replaces the two shell
file references above; every other contract copy retains its earlier pin.

## Persistent catalog identity rule

The shell file KDL and lifecycle document above are refreshed from signed
Sophia `1ae31f132105b5e178c62d3689f1f3d73bf95412`. They explicitly require
byte-exact distinct identity names when a catalog discloses identities. This
documents the existing persistent identity bijection; labels may still repeat
and plain launcher catalogs have no identities. No layout or code changes
accompany this reference update. Other contract copies keep their earlier pins.

## Proposed descriptor records (development only)

`spec/proposed/descriptor-layout.kdl` and `descriptor-records.md` are unmodified
copies of Sophia's proposed ADR `4oapm903` and its layout fragment from signed
commit `0cbb7ea5b3aade7fee6ee271fe03e57e3cf2e78f`. Their original paths are
`docs/notes/decisions/4oapm903-descriptor-layout-proposal.kdl` and
`docs/notes/decisions/4oapm903-carry-descriptor-families-as-native-shell-file-records.md`.
`spec/proposed/SHA256SUMS` binds these development inputs separately from the
published contracts; `make check-spec` checks both sets. Relative links and the
proposal's historical implementation status are preserved in the copied ADR.

The ADR copy is subsequently refreshed from signed Sophia
`348dee082260706158447bc2e65745992a071423`. It clarifies that hidden descriptor
candidates have no entries and that generations may repeat across distinct
slots. The KDL is byte-identical; no field layout changes.

The ADR is refreshed again from signed Sophia
`731c5295bb2bf5bc875a1704a27f76a9e44e5086` to state shortcut slot uniqueness and
mandatory chord/action text explicitly. This preserves the prior shortcut
validator's rules; the proposed byte layout is still unchanged.

The descriptor codec implements all seventeen proposed envelopes: three whole
objects, eight event bodies, two activation acknowledgements and four
presentation candidates. Literal native file vectors test them independently
of the Rust codec and the old socket frames. Development profile selection,
metadata/combined readiness and snapshot fetch/ack holds have scripted-peer
coverage. Large queued candidates use explicit caller-owned staging with
scripted capacity, reservation and custody controls. Real-export conformance
remains pending in the C SDK path. This is not acceptance of the contract or a
release claim.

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

Sophia's signed source retirement at `5b1d9ac4e` follows the accepted
whole-release rollback decision. This SDK removes the shell/WM socket library,
its headers, frame tests, socket schemas and frame corpora. Surviving spec
files and the WM row corpus retain their original digests. The row generator
reads the file contract alone; its generated codecs are unchanged.

`sophia_desktop_select_shell` now takes the file path and output argument.
Environment selection refuses the retired socket variable, including empty
values. File connection authentication, bounded retry and ownership stay with
the existing connection helper. The C file suites and generator checks pass
in device-hidden isolation; release integration is recorded by Sophia's pin.
The initial checksum-pruning attempt incorrectly treated already prefixed
paths as relative to spec; the checksum gate refused it. The corrected list
retains every existing file and passes without changing retained digests.

The release also imports `spec/sophia-shell-files.md` from signed Sophia
`2ea546bac9836aa1aed61ddeb52cc552710a9b8a`. This documentation correction points
to the file schema and records that the existing Limits fields and validation
relations survive adapter retirement. No wire layout changes. Its new digest
is recorded in `spec/SHA256SUMS`; all other retained digests are unchanged.

## Release 0.3.0: output file role

`spec/sophia-output-files-v1.kdl` and `spec/sophia-output-files.md` are copied
unmodified from signed Sophia `2f3264c432cc50af93e4fd911a71fc83117ca78e`.
The KDL is the layout authority for `sophia_output_files.h`; the document
supplies the file lifecycle, snapshot invariants and the revision-1 limitation
that current transform and VRR are not published. The codec and session were
written from these files, not translated from Sophia's Rust implementation.
Their digests are recorded in `spec/SHA256SUMS`; all other digests are
unchanged. Scripted-peer tests enforce the documented export rules. Sophia's
independent C fixture at that commit passes negotiation, exact topology fetch,
proposal delivery, terminal outcome and cumulative acknowledgement against the
production OutputFileService. Evidence is
`t253-c-peer-lifecycle-exchange.log` in Sophia's development evidence directory.
The final 0.3.0 candidate also passes `make -j1 all check` (contract digests and
17 test programs) in device-hidden isolation, recorded in
`t253-sdk-030-check.log`. The peer linked against those built libraries passes
the same production export fixture in `t253-sdk-030-export.log`.
The SDK sources were the release candidate; version and provenance edits do not
change those sources. This qualifies the C file client, not physical topology
effects, native presentation, Rust client parity or output default selection.

## Release 0.4.0: 9P2000.L output transport in the WM api

`spec/sophia-wm-files.md` and `spec/sophia-output-files.md` are copied
unmodified from signed Sophia contract commit
`b0721d0de6a03cb44e57b0a923c6c385cf40b676`. The WM document names the WM
`api` file's exact bytes and removes the WM's output grant. The output document
becomes revision 1 and takes over physical ownership and recovery from the
retired output IPC contract. Their new digests replace both entries in
`spec/SHA256SUMS`. No other imported contract changes; every other digest is
unchanged. That commit is a contract source, not a qualifying Session build.

The WM session (`src/wm_session/bootstrap.c`) requires the exact `api` bytes
`sophia-wm-files version=1 output_transport=9p2000.L` followed by a newline.
The retired `current_ipc` value, a missing newline, a different letter case and
an api without the transport field are refused before negotiation. Scripted
tests assert each refusal with no submission. A private mutant accepting the
retired string alongside the current one fails that test. The output session's
wrong-api negative (a WM api offered to the output role) is unchanged. The
output codec already keeps the outcome reason as an open u16 value, as revision 1
requires. No output codec or session source changes in this release.

`output_files` stays true. It is backed by Sophia's output file role at signed
Sophia `ddd27bd6d9ac6d8e73394d9326705a7a62916f35`: native proof preparation
(13 export tests and the protected Session fixture), performance qualification,
and an attended four-stage native run (validate, reject, commit-restore and
peer-death rollback) assembled by niltempus `bec6db137d7e`. The evidence is
`t253-native-run-bec6db1-01` and `t253-perf-ddd27bd6d-01` in Sophia's development
evidence directory. The run covered one DRM card with two heads and a
refresh-only change on one head, verified by KMS and owner readback records.
Resolution, position, enable, transform, mirror and multi-card changes are not
qualified by it.

`make all check` passes in device-hidden isolation at normal priority with the
available CPUs (17 test programs). Build and test guidance no longer prescribes
a fixed nice value or job count.

## Release 0.5.0: additive chord lifecycle

`spec/sophia-wm-files-v1.kdl`, `spec/sophia-wm-files.md` and
`spec/sophia-wm-api.md` are copied unmodified from signed Sophia commit
`86bf65046627ef9fea2a041ae10b08472b3271d1` on `feature/generic-chording`. That
commit is the additive contract commit. Its parent, `dd62b50c8`, held copies
byte-identical to the previous pins, so the import brings only this change.
The commit is published for source reachability. It is not an implementation
or acceptance claim: Session does not implement the lifecycle at that commit.
The three new digests replace their entries in `spec/SHA256SUMS`, and every
other digest is unchanged.

The contract adds capability bit 20, `action_lifecycle`. It also adds the
Configuration-only extension row `ConfigurationActionLifecycle` (kind 65294,
16 bytes, at most 256, gated on `action_lifecycle`, `actions` and
`configuration`) and the ActionLifecycle cause (kind 7, 24 bytes).

`tools/generate_wm_rows.py` now expects 15 extension rows. It routes this row
to the Configuration family: the contract reads it only in a Configuration,
although it is written with snapshot transfer. The regenerated rows add the
capability constant, the row codec, its layout and its reserved check; earlier
rows are unchanged.

`src/sophia_wm_files.h` and `src/wm_files/bodies.c` hand-code the cause. Its
body is serial, action, phase, reason and count. It requires `actions`,
`configuration` and `action_lifecycle`. Decoding, and encoding through the
same check, accept only Held with reason 0, or Ended with reasons 1 to 5, a
nonzero serial and action, and a count of at least 1. Negotiation
(`src/wm_session/events.c`) fails when the selected capabilities include
`action_lifecycle` without both `actions` and `configuration`, matching
Session's selection rule.

The codec checks the row's layout, its capability gate and its reserved bytes.
Session's semantic validation owns two further kinds of rule, and the codec
repeats neither:

- Catalog and cross-row rules: each action is in the catalog, is not a session
  operation, and appears in at most one row.
- The per-row value rule: `held_ms` is 0 or 50 to 5000.

Literal vectors cover every phase and reason pairing, count 0 and the
saturated maximum, a zero serial or action, an unknown cause 8, each missing
capability, and the Configuration rows with their capability gate and reserved
bytes. Scripted-peer tests cover the negotiated dependency in both directions
and the cause being refused before an application sees it when the capability
was not negotiated. Three bounded mutants are each killed by these tests:
removing the cause's capability gate, removing the negotiated dependency, and
accepting Held with any reason.

## Release 0.5.1: golden row for the chord lifecycle

Sophia's contract commit `86bf6504` changed the WM file KDL but not the outputs
generated from it, so 0.5.0 copied a golden row corpus without the new row.
Signed Sophia commit `3a1dce11febb64df2fc98a83f5ac1ff342287947`, the follow-up
to `86bf6504` on `feature/generic-chording`, adds those generated outputs and
nothing else. `spec/golden/sophia-wm-v1.records` is copied unmodified from it.
Its one new line is the `configuration_action_lifecycle` sample: action 5,
`held_ms` 150, reserved 0. The new digest replaces that entry in
`spec/SHA256SUMS`; every other contract copy and digest is unchanged.

`wm_files_test` decodes that row with the existing generated codec and now
expects 23 golden rows. An unrecognised row still fails the test. Against the
0.5.0 sources the new corpus fails with "unrecognized golden row". No library
source changes; v0.5.0 is unchanged and remains tagged.

## Release 0.6.0: ChordAction

`spec/sophia-wm-files-v1.kdl`, `spec/sophia-wm-files.md` and
`spec/sophia-wm-api.md` are copied unmodified from signed Sophia contract
commit `b0a2b0303b02af27598def07f455e8e0240b9366` on
`feature/generic-chording`. Its parent held copies byte-identical to the 0.5.1
pins, so the import brings only this change. The golden corpus is unchanged,
because the new cause adds no fixed row. The three new digests replace their
entries in `spec/SHA256SUMS`.

The contract adds capability bit 21, `chord_actions`, which requires
`action_lifecycle`, `actions` and `configuration`. With it, a keyboard
activation of a followed chord arrives as ChordAction: cause 8, 24 bytes,
holding the activation serial, the chord serial and the action, all nonzero.
The opener carries equal serials. The regenerated rows add only the capability
constant.

`src/sophia_wm_files.h` and `src/wm_files/bodies.c` hand-code the cause.
Decoding, and encoding through the same check, require all four capabilities
and refuse a zero field, so a client that selected `action_lifecycle` alone
(0.5.1 behaviour) refuses cause 8. Negotiation (`src/wm_session/events.c`)
fails when `chord_actions` is selected without the lifecycle, actions and
configuration. Cause 9 is now the unknown code in the literal tests.

New tests:
- literal ChordAction vectors: the round trip, the opener's equal serials,
  each missing capability, and each zero field;
- scripted peers: all sixteen combinations of the four related capabilities,
  and cause 8 refused before an application sees it without `chord_actions`
  but delivered with it.

The ChordAction cause is qualified only by literal and scripted-peer tests:
Session does not send it yet.

## Release 0.7.0: held capture

`spec/sophia-wm-files-v1.kdl`, `spec/sophia-wm-files.md` and
`spec/sophia-wm-api.md` are copied unmodified from signed Sophia contract
commit `ac04e1a7487e9be3a238075e3c624aff93705f2d` on `feature/held-capture`. Its parent held copies
byte-identical to the 0.6.0 pins, so the import brings only this change. The
golden corpus is unchanged, because the contract adds no fixed row. The three new digests replace their entries in
`spec/SHA256SUMS`.

The contract adds capability bit 22, `held_capture`, which requires
`surface_instances` and `presentation_actions`. With it, a presentation whose
outputs are all Overlay may carry a keyboard output and bindings. Sophia passes
modifier keys through such a capture and takes only other keys. The
regenerated rows add only the capability constant.

The presentation codec already carries `keyboard_output`, output modes and
bindings without judging their combination, so no codec change is needed.
Negotiation (`src/wm_session/events.c`) fails when `held_capture` is selected
without both dependencies. The scripted peer's full capability set (`WP_CAPS`)
now includes bit 22.

New test: scripted peers check all eight combinations of the three related
capabilities.

Held capture is qualified only by scripted-peer tests: Session does not
implement it yet.

## Release 0.8.0: experimental lock provider role

The lock provider contract is copied unmodified from Sophia `fd6ea7538` on
`lock/t034-next`, the branch that became Sophia's lock provider role (t294):

- `protocol/sophia-lock-files-v1.kdl` → `spec/sophia-lock-files-v1.kdl`
- `docs/sophia-lock-files.md` → `spec/sophia-lock-files.md`
- `protocol/golden/sophia-lock-files-v1.records` →
  `spec/golden/sophia-lock-files-v1.records`

The three copies are byte-identical at Sophia's signed master merge
`61d545c9087a685c5161f0d5f3132436aa82d31e` ("Merge the lock provider role
(t294)"), which this release names as their contract revision. Merging the
implementation did not accept the contract: the copied text still marks
itself revision 1 (draft), and the bytes are kept unchanged. The lock API is
therefore experimental in this release and can change incompatibly until
Sophia accepts the contract explicitly. Every other
`spec/` copy is unchanged and also matches that master. The three new digests
are added to `spec/SHA256SUMS`.

The release adds two headers and changes none:

- `sophia_lock_files.h` (`sophia_lf_*`): the record codec (decoding, encoding,
  submission and acknowledgement framing), checked against Sophia's golden
  records and the contract's refusal rules.
- `sophia_lock_client.h` (`sophia_lc_*`): a nonblocking lock provider client
  over the existing 9P client. It reads `api` and `limits`, negotiates with
  any UI chords, keeps one submission and one upload in flight, and
  acknowledges an event only after the caller consumes it. ObjectPublished is
  presented only after that exact lock object has been read. A superseded
  announcement is consumed unread. End and Cancel carry their Begin's
  transaction. The client neither discovers the socket nor reconnects.

`struct sophia_lc_client` is declared in full for caller allocation, so its
layout is part of this release's surface. It holds the 9P client by pointer,
its operation slots (`struct sophia_lc_operation`) embed the existing
`struct sophia_9p_handle`, and its other members are new lock record types.
No existing header, structure or symbol changes. The client's cross-file
helpers are named `sophia_lc_internal_*`. `lock_client_test` defines the
generic `lc_*` names to prove that a consumer may use them.

Tests: `lock_files_test` holds literal round trips of the golden records and
the refusal rules. `lock_client_test` runs scripted 9P peers through bootstrap,
negotiation and refusal, lock object fetches including a superseded
announcement, uploads (admitted, rejected, refused, cancelled), demands,
candidates, EAGAIN retry, custody held until acknowledged, and ESTALE.

One scratch run against Sophia's production lock export passed (Sophia
`fd6ea7538`). The permanent harness belongs in Sophia once this release is
vendored. Until it passes, `compatibility.json` declares `lock_files` false.
Upload throughput is bound by the single upload write in flight. Pipelining
uploads is a follow-up that needs no contract change.

## Release candidate 0.9.0: bounded lock upload pipelining

All contract copies remain byte-identical to 0.8.0. The experimental lock
client adds opt-in windows of one to eight Twrites on the existing upload
cursor. Default one-write behavior remains. Five request slots are reserved
for non-upload work; kleis uses sixteen slots and a window of eight. The
caller-allocated client grows, so consumers must rebuild for this 0.x release.

Each write has a distinct handle and count. Reply reordering preserves issued
offsets, and End requires all bytes acknowledged. Cancel stops new writes and
drains outstanding replies before releasing the borrowed frame. A short write
in a pipeline cancels the resource instead of guessing the remote cursor.
A terminal resource status also drains outstanding writes before closing its
fid. A terminal connection is disposed rather than replayed.
An upload Rerror now cancels the resource in single-write mode too, rather
than only closing its fid. The peer's errno is retained; a pipelined short
reply requests cancellation without inventing a remote errno.
After the last outstanding reply, an internally queued Cancel creates its
wire request in that same service call. Poll interest exposes the write
immediately; applications do not need a timer to advance local SDK work.

Local scripted controls cover a withheld first reply, reverse replies, input
and ack progress with eight writes held, cancellation during an upload, short
and failed writes, resource rejection while writes remain, disconnect, and
single-write short-write retry. Four mutants (serializing the window, early
borrow release, wrong offsets and ignoring cancellation) fail named assertions.
The strict C suites, generator checks and all suites under clang ASan/UBSan
pass. Production integration and device throughput are separate Sophia gates;
this record makes no throughput claim.

## t317 profile checkpoint

Only the 9P profile copy and its digest change, alongside this provenance and
the explicit coverage limit. The profile is Sophia's t317 candidate on base
`e855fd75acd8ac38b7b779cc5377acd5d2c0c223`, not that base's profile. Sophia's
subsequent immutable SDK pin binds the candidate trees. No C implementation
or public API changes; Tauth and launch authentication remain unimplemented.

## t317 generic afid primitives

The subsequent C implementation uses the same pinned 9P profile: Tauth returns
an afid with QTAUTH; attach-with-afid explicitly names that conversation while
uname/aname remain claims and n_uname is NOUID. Ordinary attach delegates with
NOFID and preserves existing behavior. Auth refusal and a winning flush return
the reserved fid, while Rauth winning the race retains it until clunk.

Scripted tests check literal request bodies, read access on the returned afid,
root-only cleanup after an attach refusal, auth refusal, both flush orderings,
QTAUTH exclusion from ordinary roots, malformed qid types and record lengths.
Launch-channel authentication and role bootstrap are not implemented by these
primitives. Production-export interoperability remains a separate Sophia gate.

The strict C suite and the same suite under clang ASan/UBSan pass. Two controls
are refused by the tests: accepting an ordinary qid as an auth qid, and leaking
the Tauth fid on refusal. Sources are restored and the normal suite passes
again. Local evidence `t317-sdk-c-afid-01` has self-excluding SHA256SUMS hash
`e277c561ca483e52e07364aef71fb26dfbcd1d7c9845e00745340bedb202d362`;
it records binary paths/hashes, not copied executables. This result paragraph
follows the captured candidate; implementation and tests are unchanged.

## Shared launch conversation and lock root handoff

`spec/factotum-launch-authentication.md` is copied from signed Sophia
`6937794595d0a7d266f52d5ede65c31f3e41bc51`. It supplies the fixed challenge/status
records and private relay view used by `sophia_launch_auth.h`. The generic 9P
library remains independent of these Sophia-specific records.

The helper owns one pending request across two caller-owned clients, copies
bounded claims, relays its own afid's challenge, and exposes the admitted root
only after clunking its temporary afid and relay fids. It retains the launch
channel itself. A fixed five-second total deadline and monotonic caller time
bound retries and silent peers. EAGAIN at Tauth is paced without renewing the
deadline; other refusals are terminal, with no ordinary-attach fallback.
The lock client's admitted-root constructor resumes its existing bootstrap at
`api` without Tversion or Tattach. Scripted tests cover successful handoff,
malformed challenge/status, relay refusal, short write, retry, deadline,
backwards time, cancellation, retained fid counts and busy/unknown root refusal.
Initialization marks the supplied launch-channel fd CLOEXEC before I/O and
fails if that operation fails. This is descriptor-flag evidence; it does not
prevent deliberate forwarding or proxying by a cooperating capability holder.
Production interoperability and normal Session startup remain separate gates.

The strict C suite and clang ASan/UBSan suite pass on the formatted candidate.
Controls discriminate accepting a refused relay/status, omitting the total
deadline, failing to set CLOEXEC and re-attaching the already admitted root.
All sources are restored, compared against the complete candidate inventory,
and the normal suite passes again. `t317-sdk-launch-03` has self-excluding
SHA256SUMS hash `dfeff9a787310c59ae5faa8eff5c7112cd9eb8e19104a675b5c8b8b74ca6319d`.
Only this result paragraph follows the captured candidate; executables are
recorded by path/hash, never copied to evidence.

## Normal lock-provider admission contract

`spec/sophia-lock-files.md` and `spec/factotum-launch-authentication.md` now
come from signed Sophia `49eacf6462cfbe1eec8195ddeed5a1090c932447`. They describe
normal provider startup through the protected launch channel, Factotum afid
exchange, immutable identity and current custody. Record layouts and SDK code
are unchanged. Sophia's provider join uses this SDK's existing launch helper
and admitted-root lock constructor; physical/client rollout remains separate.

## WM admitted-root handoff

`spec/sophia-wm-files.md` now comes from signed Sophia
`3e60e53077e4a6e7ff4b79d63b81a2b5b41c8896`, which requires authenticated attach
for normal WM startup and replacement. Record layouts are unchanged.
`sophia_ws_open_attached` exclusively borrows a quiescent admitted wire/root,
checks capacity, fid ownership, pending/partial I/O and disjoint allocations,
and starts at api without Tversion or Tattach. The existing fresh-fd constructor
retains its behavior; an authenticated endpoint refuses its anonymous attach.

The entire scripted WM session suite runs through both constructors. Scripted
admission is supplied, not a Factotum verdict. The strict full C suite and
clang ASan/UBSan suite pass. A reattach mutation fails at `WM handoff must not
reattach its admitted wire`; omitting the initial drive fails at `WM bootstrap
must schedule its first request without peer input`. Each control restores
the captured source bytes, and the full normal suite passes again. Evidence
records executable paths and hashes, never copied binaries.

| Package | SHA256SUMS SHA-256 |
| --- | --- |
| `t317-wm-sdk-01` | `5f719e780b952163b15e6508b1747ba9156bc295ad599de1f5d0b56afc67363e` |
| `t317-wm-sdk-reattach-control-01` | `347646d477574c9d5e800e6269e5577f9edbacdb713430aadbf62919a1d18962` |
| `t317-wm-sdk-schedule-control-01` | `c465dacce28429aa2af1fd4397d63cce1d0b537e713fa201afee5b16a4770966` |
| `t317-wm-sdk-restored-01` | `044f35d24f1d5a5e861e937771a623fae5faf0a54f926cff637c15fbcc22120e` |

The contract copy/digest and this documentation follow the captured code
candidate; no implementation or test bytes changed. Production WM-owner
interoperability and deployed-client migration remain separate gates.

## Shell admitted-root handoff

The shell contract copy is from signed Sophia
`3b1cf9b82f192d35c4c52d5d85a49ccba1125ad8`. Record layouts are unchanged.
`sophia_ss_open_attached` and its external-staging form borrow the authenticated
wire/root and schedule the api read without version or attach. The lower
record client exposes `sophia_sf_client_init_attached`. Poll integration uses
the borrowed connection. Legacy raw constructors retain their behavior.

The strict full suite and clang ASan/UBSan suite pass. New scripted tests cover
bar, launcher, dock and descriptor negotiation, inline/external staging, bar
submission custody, wrong root, partial input and overlapping wire storage.
Admission is supplied; successful production authentication remains a separate
join. A reattach control fails at `shell handoff must not reattach its admitted
wire`. Source is restored and the full normal suite passes again. The first
control attempt is retained as STOP: a root diagnostic fired before the
intended wire assertion; the diagnostic was moved after wire processing.

| Package | SHA256SUMS SHA-256 |
| --- | --- |
| `t317-shell-sdk-handoff-dev02` | `c2b73714eb44ada432be8c950ff1114c084d3fb9451bd31d4e6ab54b27d36f7e` |
| `t317-shell-sdk-handoff-restored01` | `bc1b1e71b5aaeeaceb403d225b0ce4a359b01489fe94b7972023c49f5c7e30bb` |

Evidence records binary paths and hashes, not copies. This provenance addition
follows the captured candidate; no implementation or test bytes changed.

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

Qualification: the full C `make check` suite and the namespace UBSan trap-mode probe pass. ASan was not run: the linker could not find its runtime libraries. Removing the declared endpoint-count check makes the complete-line truncation test fail. The source and all candidate files were restored byte-for-byte. This control qualifies truncation refusal, not authentication or a live Session launch.

- `t318-c-discovery-01`: SHA256SUMS `52a43273353fe43ed83e4e5a45fc1a7b0e79a9bd15c5e1d929e829f6e2c3a41c`.
- `t318-c-discovery-count-control-01`: SHA256SUMS `f74ef362887be288ebaafdebe5d159ce0fc0bdb5655888e06ab7210adb21dac1`.

## Sequential recipe endpoint authentication

The launch helper can reuse the completed conversation's exclusive, quiescent
relay for another endpoint without resetting the first role transport. Pending
relay work refuses. Independent scripted peers exercise both properties; no
production multi-endpoint launch is claimed by this SDK-only run. The C check suite passes.

Evidence `t318-c-relay-01` has SHA256SUMS SHA-256
`226a7028ea678c8f2bb3b2082541c3365b8eeb1013bc6850afc52d3c950125ea`. The candidate hashes cover
all modified/untracked files at the run; this provenance addition follows it.

## B3 implementation checkpoint, 2026-10-17

The upload window implements the queued-shell-writes amendment already pinned
from signed Sophia `feaf3cbc7`. No new server feature, wire field or capability
is inferred. Scripted tests cover four outstanding writes, rolling refill,
reversed replies, short/EAGAIN recovery, iounit, fences, direct clockless retry
and an idle session's retry timeout. Eight-slot attached clients retain support
with three upload credits. [API parity](parity/api.md) records the independent Rust candidate
and C rebuild requirement. Old/current export compatibility, signed snapshot
adoption, fairness diagnostics and native cost qualification remain separate
gates; no B3 performance result is claimed.

## t339 optional r10 DMA-BUF record vocabulary

The image-channel contract comes from signed Sophia `b47a6a094b3cc5a4da0c1a720d32040dbe05dd8d`. Revision 10 admits the existing image lifecycle envelopes and exact ImageBegin receipt for optional DMA-BUF capture. CPU upload remains owned-ring only; source admission belongs to the server. This codec checkpoint does not enable the shell GPU producer or establish C/Rust producer parity, native capture, or performance qualification.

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

`src/shared_memory` and `src/sophia_shared_memory.h` were written in this
repository, not copied from Sophia. They come from commit
`ca2012c317480af7c388611efa7012bb8c1f028d`. The layout cases in
`src/tests/shared_memory_layout.tsv` match the Rust SDK's at
`4cd7aa9c14e3b06dbf7f44f30d1ee682d5abf562`:

c69bb1813567b7e28534ce1630421488a7e9e1a16a095123e5996354e498ebdf  src/tests/shared_memory_layout.tsv

Rust has a Mach handoff on macOS that C lacks; see
[API parity](parity/api.md#experimental-shared-memory-2026-12-25).
