---
id: 3g6vzokc
date: 2026-09-22
kind: investigation
status: resolved
tags: [investigation, tooling, qemu]
---
# The QEMU verifier's page-flip coverage check can fail a sound run

## Question

`tools/verify_qemu_session_evidence.sh` fails a two-xterm QEMU run that the
harness itself completed cleanly. Is the run unsound, or is the check?

## Evidence

Found under t119 on `12cdc647` while proving the QEMU gate catches a no-WM
routing regression. Two runs of **byte-identical** healthy code
(`git diff` on `wm/layout.rs` empty between them), same image, same host,
same `SOPHIA_QEMU_TWO_XTERM=1 tools/qemu_session_harness.sh`:

| run | harness | `sophia_live_page_flip_clock … source=kernel_monotonic` | verifier |
| --- | --- | --- | --- |
| first | exit 0, `status=complete` | `timestamps=1 fallbacks=0 pending=0` | pass |
| second | exit 0, `status=complete` | `timestamps=0 fallbacks=0 pending=0` | **fail** |

The check at `verify_qemu_session_evidence.sh:178-181` requires the clock
line to match `timestamps=([1-9][0-9]*) fallbacks=0 pending=0`, so a run with
zero kernel page-flip timestamps is refused as lacking "complete kernel
page-flip timestamp coverage". Both runs are retained under
`.artifacts/t119-qemu-gate/` as `green-unmutated.log` and `green-restored.log`.

The count is marginal, one against zero, on a 300-tick software-GPU guest.
Nothing about the second run was otherwise unhealthy: the harness completed,
`runtime_max_surfaces=2`, and the persistent live-session verifier passed. Only
this assertion turned it red.

## September hypotheses

The original runs admitted two explanations.

- The assertion is too strict for the software-GPU guest, where a kernel
  page-flip timestamp within the window is a matter of timing rather than
  correctness, and the check should either accept `timestamps=0` when
  `fallbacks=0 pending=0`, or require a longer run before asserting it.
- The second run genuinely produced no kernel flip timestamp when it should
  have, which would be a presentation defect the check correctly caught.

The first is the parsimonious reading given identical code and a one-versus-zero
margin, but it has not been shown, and a gate check should not be loosened on
parsimony alone. Re-run several times on unchanged code and read the
distribution of `timestamps=` before deciding which reading holds.

## Decision, December 20

Keep the positive timestamp requirement and both zero error counts. Zero
fallbacks and zero pending events alone are also possible when the clock
has no samples. Such a run cannot prove kernel timing coverage. The old
zero remains a failed observation. Its cause is unknown.

On crunch, runs 02–19 used one unchanged image and verifier. The Sophia
binary came from the overnight release build at production source
`e5132c4b9` (SHA-256
`73f0fcb42065a93d86c62305d896b4fb5cedfb54e9feddb486dc815ca64ec8cb`).
The harness, guest init and verifier were from `a525ffa1f`. The guest
used Linux 6.18.65_1, KVM, two virtual CPUs, 4096 MiB, two software
virtio GPUs, two xterms and the normal 300 ticks. The first attempt
with 2048 MiB failed to unpack the image and supplied no clock data.

| Kernel timestamps | 25 | 26 | 27 | 28 | 29 | 30 | 32 | 34 | 35 | 36 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Completed guests | 1 | 2 | 2 | 3 | 3 | 1 | 2 | 1 | 1 | 1 |

All 17 completed guests recorded positive kernel counts, median 29,
with no pending events or fallbacks. Run 02 passed unchanged. Independently
substituting zero timestamps, one fallback or one pending event made the
same verifier reject that record for incomplete clock coverage.

Eleven runs passed the full verifier. In 08, 10, 11, 13, 17 and 19,
CPU composition peaked at 44–48 ms against the 25 ms limit. In 09 the
input pipeline flushed 14 events but the terminal received zero of six
expected bytes. The guest exited before pointer readiness and produced
no final clock record. Neither issue is resolved by the clock decision.
Keep both input and composition checks intact. These are virtual runs.

The exact input hashes, commands, full logs, status codes, replay controls
and distribution are in `~/.local/state/t331/t151-153-kgrQ7c8c/` on crunch.
The earlier t119 discrimination depended on the harness and pointer
proof, independently of this clock check.

## Connections

- [A no-WM session never routes its window to an output](z2pghbxr-a-no-wm-session-never-routes-its-window-to-an-output.md) --
  owns t119, where this was found.
