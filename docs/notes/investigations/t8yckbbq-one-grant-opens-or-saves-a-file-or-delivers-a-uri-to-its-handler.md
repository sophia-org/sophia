---
id: t8yckbbq
date: 2026-12-19
kind: investigation
status: investigating
tags: [investigation, portals, handoff]
---
# One grant opens or saves a file or delivers a URI to its handler

## Current resumption

The [file and URI trial](../../portal-handoff-files.md) reached the
Session issuer with both SDKs. Each client used a dedicated,
authenticated portal root.
The operator supplied the object and both directions of authority in a
test. No installed desktop selected a file or opened an application.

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

Keep [t362](../plans/queue-16-portals-and-confined-applications.md#t362)
with the [integrated workflow](../plans/queue-16-portals-and-confined-applications.md#integrated-t046-exit).
An installed operator selection and attended use on an identified
release remain separate checks. The trial has no default recipe.
