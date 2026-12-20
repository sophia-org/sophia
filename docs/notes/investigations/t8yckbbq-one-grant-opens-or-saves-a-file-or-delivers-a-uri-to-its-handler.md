---
id: t8yckbbq
date: 2026-12-19
kind: investigation
status: closed
tags: [investigation, portals, handoff]
---
# One grant opens or saves a file or delivers a URI to its handler

## Current resumption

The [file and URI trial](../../portal-handoff-files.md) reached the
Session issuer with both SDKs. The [cancellation check](#cancelling-a-file-handoff-december-20)
also exercises a client that declines the offer after pairing its file
channel. Session supplied the object and both directions of authority
in a test. A [guest rehearsal](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#handoff-through-the-launcher-december-20)
then exercised a choice through the native launcher in a private test
build. The installed desktop still has no default selector.

## Cancelling a file handoff, December 20

The first guest at `c8022003b` passed all 116 checks. Its protected
clients always selected a type. The owner had a cancellation test for
a URI, which has no descriptor socket.

When the protected Rust client in `sophia-session/tests/support/portal_handoff.rs`
cancelled, four saves and one open ended in a protocol error.
The owner accepted the cancellation and dropped the descriptor socket
before returning the write count. The client checks that socket while
it waits for the 9P reply. A socket pair in `sophia-portal/tests/support/handoff.rs`
reproduced the early EOF without depending on the order of the two
processes.

In `sophia-portal/src/handoff/view.rs` the open file now holds the
idle socket after cancellation. The owner cancels the work
immediately. A second selection and a receipt read both return
`ESTALE`. Releasing the open closes the socket. The protected client
received the cancellation acknowledgement for both operations. The
source retained its contents and the save directory stayed empty.

Two fresh boots of the patched guest each passed 118 top-level checks.
These include the socket and protected cancellation cases. Both SDKs
also completed open, save, http, https, mailto and tel. The C suite
passed 126 scenarios, the Rust SDK passed seven handoff tests and the
model again visited 56 states and rejected all five controls. Replay
matched all ten program hashes in each guest and rejected nine altered
results per patched boot.

The fix is `b714e5508`. A separate C peer using the pinned library
also cancelled open, received no file or receipt and could not select
again. The offline workspace gate, default Session and portal tests
and both crates' documentation builds passed. The signed record is in
`~/.local/state/t331/t362-review-mQ2Xb0Ht/` on crunch. Verify the
manifest and run `python3 -IB verify.py` there.

## One effect per selection

The [portal owner](../../portal-authority.md) checks both
namespaces, the selected type, the source generation and the original
security interval. Open and save offer two types. The peers picked the
second. A caller can cancel or select once. Receipt delivery checks the
same lease even after publication. An old receipt cannot publish again.

The owner pins the source file and checks its directory entry. For a
save it stages a complete file privately and links it only if the chosen
destination is still unused. The first negative run showed that the
owner would publish a save after two descriptor packets arrived. The
regression in `sophia-portal/tests/support/handoff.rs`
now requires no destination in that case. The owner checks the queued
packet before selection, after receipt and before publication. A later
packet cannot serve another transfer.

The same checks cover zero and 65,536 bytes, overflow, text validation,
a missing or unsealed descriptor, links, directories, a replaced source,
a name collision and revocation after staging. A login under another
namespace, grant or authentication method fails even with a matching
file name. The bounded model in `validation/tla/PortalHandoff.tla`
reached 56 states. Each of five weakened checks produced its expected
counterexample.

## Independent checks

The protected peers in `sophia-session/tests/support/portal_handoff.rs`
ran open, save, http, https, mailto and tel three times apiece. They
compared the sealed snapshot and the published file with the supplied
bytes. The admitted URI recipient compared the complete value for each
scheme. No handler or file name came from the peer. No browser, mail
client or dialler ran.

* Sophia pinned the [contract](../../portal-handoff-files.md) at
  `d209bb0d4a3294ddb6b920e5114b266a182b177d`.
* The host and verified exports are
  `16ccdd9a280ff1bb9ec87e8779243b043431b09c`.
* Rust `a8138ff693943611b222d8c93d9dd597e062ca02` passed
  seven scripted checks and 1,067 workspace tests.
* C `9147560362eac19bf97ecd3a943d0358024a87c8` passed
  126 handoff scenarios and its binding check.

The all-features run of Session, runtime, portal and 9P passed 3,253
tests with 161 ignored. The two independent peers also ran explicitly.
Both feature profiles passed Clippy. Formatting, source layout and both
SDK export checks passed. The logs, negative runs, receipt checks and
hashes are in `~/.local/state/t331/t362-GHc9TbUi/`.

## Remaining evidence

The [release check](../plans/queue-16-portals-and-confined-applications.md#release-acceptance)
still requires [operator selection on an identified release](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#attended-checks-before-daily-use).
The [partial trial](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#partial-handoff-on-tty4-december-20)
verified one open. The trial has no default recipe.
