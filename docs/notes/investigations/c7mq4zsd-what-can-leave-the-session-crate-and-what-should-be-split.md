---
id: c7mq4zsd
date: 2026-12-23
kind: investigation
status: investigating
tags: [investigation, architecture, session, tooling]
---
# What can leave the session crate and what should be split

## Question

Sophia's own Rust has passed 500,000 lines. `sophia-session` is one of its two
largest crates. Which parts can be deleted, which belong elsewhere, and what
makes the crate hard to review?

## Evidence

- Source: Sophia `8de28908d`, read on 2026-12-23. Nothing was built or run.
- Method: text scans for size, repeated ten-line blocks, module callers and
  feature gates, followed by reading the files named below. The scan scripts
  were not kept. This was not a line-by-line review.
- `src` holds 109,425 lines in 412 files, about 96,000 of them code. `tests`
  holds another 143,000. The tests were not checked for waste.
- Exact copies account for 0.8% of the scanned production lines, or 4.3%
  with identifiers ignored. Copied code is not the main cost. The scan cannot
  find logic that repeats in different words.

## Finding and resolution

Between 5,000 and 9,000 lines could be deleted or moved out. That is an
estimate and less than a tenth of the crate. The larger problem is the shape
of the owner loop. Each task below needs its own confirmation of callers and a
build before anything is removed. Status and order live only in
[todo.md](../../../todo.md).

## t371

**Also covers since 2026-12-27:**

- [t372](#t372): unused proof modes
- [t373](#t373): input code without a caller
- [t374](#t374): experimental features
- [t375](#t375): operator security and output planning

Split the owner loop into phases with their own state.

`run_session_loop_inner` in
[owner_loop.rs](../../../crates/sophia-session/src/live_session/owner_loop.rs)
appears to be 609 lines long. With its nested `include!` files expanded it is
about 11,000. It has about 236 `let mut` bindings, 28 local macros and 329
lines that can return early through `?`. Every phase can reach every binding.
The split into files satisfies the file-size guideline but gives no phase an
owner.

Take one phase at a time. Move its bindings into a named state type and turn
its included text into a function that receives only what it uses. Session
lock is a reasonable first phase, but t364 is changing that code now, so agree
the timing with its owner.

Exit: no owner-loop phase reaches the loop's bindings through `include!` or a
local macro. Phase order, early exits and cleanup keep their current behavior
under the existing Session tests and the QEMU lock and session scenarios.

## t372

**Merged into t371 on 2026-12-27** by decision of niltempus. The description below stays valid.

Retire built-in proof modes that nothing uses.

A search of `tools`, `sophia-cli` and `xtask` found no caller for these
options. Someone may still run them by hand:

- `--firefox-m8-proof` and the `--firefox-m10-*` family
- `--direct-cursor-proof` and `--direct-overlay-proof`
- `--inject-output-size` and `--inject-surface-resize-sequence`
- `--output-proof-peer-loss-after-apply`
- `--shell-proof-restart-after-visible`

The QEMU harness still uses `--inject-session-lock`,
`--inject-surface-resize`, `--expect-physical-text` and
`--exit-after-input-proof`. Keep those.

`gpu_content_proof` adds 1,190 lines and has a CLI command, so consider moving
it out of the production crate. The wrapper `run_shell_gpu_content_proof` in
`lib.rs` has no caller, because the CLI uses `run_for_component`.

Exit: each option above is deleted or has a named current user. Retained
evidence that cites a deleted option names the last commit that supports it.

2026-12-26: niltempus also approved retiring `live-session-composition-smoke`
and `session run --proof` without a client. Both skipped the admission step
that renumbers X authority updates, so the engine refused them as stale. The
last commit with both is `e132fbaff`. `--proof` with `--client` stays. The
options listed above are still to do.

## t373

**Merged into t371 on 2026-12-27** by decision of niltempus. The description below stays valid.

Decide where unwired input code belongs.

- `private_input` has 4,112 lines. Only tests and the
  `native_input_conformance_host` example use it. Its
  [plan](../plans/7xqjn8rp-private-native-input-authority-and-xtest-adapter.md)
  kept it out of the live session on purpose.
- `native_text` has 359 lines and only tests use it. It is recent work for
  t111 and may simply be waiting for its Session wiring.

Exit: each module has a production caller, a dated plan to gain one, or a home
outside the production crate. Conformance coverage survives any move.

## t374

**Merged into t371 on 2026-12-27** by decision of niltempus. The description below stays valid.

Give each experimental build an end date.

About 1,800 lines sit behind `experimental-shell-capture` and about 1,760
behind `experimental-native-frame-transaction`. The second figure includes 651
lines for `diagnostic-combined-witness`. The Assistant login installer passes
native frame transaction options, so check that use before removing anything.

Exit: each feature is accepted into the normal build, removed, or tied to an
open task that states what would settle it.

## t375

**Merged into t371 on 2026-12-27** by decision of niltempus. The description below stays valid.

Decide whether operator security and output planning should leave Session.

`operator` is about 9,000 lines. The `desktop_output_*` modules and
`live_output_authority` total about 2,900 and rely mostly on the protocol,
engine, config and live backend crates. Moving either would narrow what a
reviewer must hold at once. It would not reduce the total. Wait until t364 has
settled the operator code.

Exit: a recorded decision for each group. Any move keeps authority in Session,
adds no public API beyond what the split needs and preserves the crate
boundaries in the [architecture](../../architecture.md).
