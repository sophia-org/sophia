# Session-owned shell transfers, revision 18

Linux only. Run `make check-st1` for local controls. `make st1-peer` builds
`build/st1-peer` for the isolated Session harness. Neither target is in the
default build or install. The ordinary shell client stays unchanged.
This fixture alone cannot establish release parity between the SDKs.

The caller supplies one line on stdin with the positive grant epoch, absolute
role socket path and positive frame count separated by single spaces. Both
grant epochs and the channel equal that epoch in this fixture only.
The peer opens only the role and its sibling `pixel-v1.sock` and compares
their same-user, visible process credentials. The harness owns the private
directory and launch identity.
This check alone cannot authorize a desktop connection.

Without arguments the peer offers revision 18 alone with required mask `0x08000781`.
It requires revision 18 and exactly `0x08000783` in the welcome before
connecting the byte stream. There is no fallback or SFT negotiation.
Ordinary file records use the shared revision 8 layouts. The peer opens
`pixel-transfer-v1` after allocation and checks discovery before drawing.
The sole output and allocation are 1/1, scale one, full damage, 1920 by
24 pixels. Drawing follows the runtime `ring_workload/pixels.rs` vector.
No descriptors or shared mappings move.

Wait for ready, send go, wait for settled, release the final reader, wait
for returned and send exit. Each marker is one newline-terminated line.
Settled covers every retire submission receipt. Returned covers every
matching resource return and its ACK. No more than one producer loan is
outstanding. The source is reused only after successful status and ST1R.
Cancellation, rejection, malformed input, loss or timeout ends this run
without replay. Poll waits are bounded at five seconds, the entire process
at thirty seconds. The peer has no reconnect or recovery path.

## Two retained frames

Run `build/st1-peer --frames` with the same input and a frame count of
exactly two. This selects only revision 18 with masks `0x08040781` and
`0x08040783`. The peer uses the revision 13 codec for frame layouts and
their Submitted receipts after negotiation. It has no image or ring path.

After the first upload, Open grants one credit. Both commits require
Prepared and Presented on the same journal. Each Presented must renew
credit so the peer can issue the replacement and then explicitly close
the stream. Commit two names resource 1/1 as
predecessor. Release its last reader after replacement presentation,
before waiting for settled. The peer requires both Closed and the
predecessor return, in either order, before printing settled and
returned. Send exit to disconnect with 2/1 still displayed. These
events exercise the supplied Session fixture only.

## Private pull candidate

The separate Linux target `make pull-peer` builds
`build/pull-peer --pull FD [--frames]`. It keeps the stdin and stdout gates
above and connects only to the role. The harness must bind a single writable
memfd to this launch and account for all aliases. The peer checks the decimal
descriptor (at least 3), read/write access, the exact size of 184320 bytes
and the grow, shrink and seal locks. These checks cannot establish provenance.
It closes the descriptor after mapping and keeps the mapping until exit.

This target requires revision 19 alone, masks `0x10000781` and `0x10000783`
with bit 18 added to both only for `--frames`. It opens `pixel-pull-v1`.
SP1D, SP1O, SP1Q and SP1R use the corresponding ST1 layouts. The peer paints
the shared source from byte zero before submitting SP1O. SP1Q confirms the
requested rectangle. No pixel data follows it. Success status and SP1R must
both arrive before reuse. Run `make check-pull` for local controls.
The private contract and vectors are pinned in `spec/`. Public defaults stay unchanged.

The protected guest uses `--pull FD --protected [--frames]`. The
launcher also supplies a separate inherited Unix stream named by
`SOPHIA_LAUNCH_AUTH_FD`. Before sending any 9P request, the peer checks
that both connected streams have the same live Session owner. If the
PID namespace hides that owner, both process handles must identify the
same pidfs object. The peer leaves the launch stream open and silent.
Any failure ends the attempt. The ordinary fixture still requires a
visible role peer PID.

## Private bar and popout control

The ordinary library now includes the Linux x86-64 adapter in
[`sophia_shell_panel.h`](../sophia_shell_panel.h). It requires revision 19
with exactly `0x30040781` and welcome `0x30040783`. Ordinary SFT still
requires one surface. Run `make check-panel-pair` with the matched golden
fixture or pass its path as `PAIR_VECTOR=...`.

The caller owns authentication, the 4 MiB exclusive mapping, validated
grants, the open pixel-pull-v1 fid, and the normal journal, deadlines and
stream. Drive queued 9P operations without blocking. Route matching replies
before consuming them. Supply the next journal sequence and ACK in order.
End the writable borrow at offer or abort. Neither dismissal nor presentation
permits another fill before both the write receipt and matching source return.
Keep the accepted predecessor until a successful hide or replacement and
wait for ResourceReleased before reuse. Assign new IDs in increasing order
across both targets. Cancellation consumes a generation.

These are socket-pair and record controls with supplied allocations and
frame credit. They do not exercise a live Session, launch, input or display.
