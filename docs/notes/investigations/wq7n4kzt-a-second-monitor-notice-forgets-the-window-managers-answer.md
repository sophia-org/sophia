---
id: wq7n4kzt
date: 2026-12-31
kind: investigation
status: implemented
tags: [investigation, output, session, window-manager]
---
# A second monitor notice forgets the window manager's answer

## Question

Why did one monitor return under lock take eleven seconds when the others took
less than one?

## Evidence

A private guest with two heads on one virtual card, Sophia 39c4d44fd, in
`~/.local/state/sophia/development-evidence/t297-kleis-stale-image-b3de46f5/214029-fix1/console`.
The times are the guest's own.

- 02:41:16.409 Transition 7 is published with `policy_required=true`. The
  window manager's layout (transaction 9) commits directly after it.
- 02:41:16.661 Transition 8 has drained the old native owner. Its notice is the
  second for the same return, and the outputs are the same. Transition 7 never
  logged `policy_settled`.
- 02:41:16.784 Transition 8 is published with `policy_required=false`.
- 02:41:26.785 The wait ends with `reason=window_manager_silent`.

It was one of 64 monitor changes in four guests.

## Cause

Session asks the window manager for a layout when it publishes changed outputs,
and holds application input until an answer commits. An answer counts when the
commit serial has passed a baseline taken at publication.

A second notice takes the topology out of `Published`, and the wait is looked at
only in that phase. An answer that commits during the second rebuild is
therefore not seen. The next publication keeps the wait, as it must, but it also
moved the baseline past the answer. The same outputs ask the window manager
nothing, so no further commit comes and the wait can end only by its time.

## Change

Only a publication that asks the window manager moves the baseline. The ten
seconds for a silent window manager, and the rule that an answer for the outputs
before does not settle changed ones, stay as they were.

The tests are in `crates/sophia-session/tests/support/output_answer_wait.rs`.
They drive the real window manager owner and topology owner with a captured
transport and a given clock. The owner loop itself has no device-free driver, so
a source check covers the call in `topology_phase.rs`.

With the old rule the answered case waits the full time and reports the window
manager silent, as in the guest. With a baseline that never moves, an old answer
settles changed outputs. Each of the two breaks exactly one test.

## Linux checks

On Bean, Sophia `59bf3325a` passed strict workspace Clippy, layout and the
offline gate. The log contains 12,515 Rust passes across 1,039 groups
(including helpers), 422 ignored and no failures. The 24 Python runs cover
306 tests, with 21 skipped. All four tests above passed. Gate log SHA-256
`1962b59b432029cd0cb56de40bb1e0cc6c28a39eb2c7e4bcfe3ad85d627f249e`.

On Crunch the same 29 panel tests failed on both `39c4d44fd` and
`59bf3325a`. All 29 passed on Bean. Replaying those binaries on Bean with
both memory lock limits set to 1 MiB in the child still passed. At 256 KiB
all 29 failed. This shows sensitivity to the limit, but leaves the difference
between hosts unexplained.

## First combined guest

Sophia `187534e37` joins this change with the lapsed frame demand fix
`056906348`. Its 89 focused Linux tests and strict Clippy passed. The
read-only agent kit started and stopped with one virtual output and two
surfaces. It cannot exercise a monitor change under lock.

The scratch release `niltempus-f019f9d54a3c76d9cc28` paired that join with
Kleis `b3de46f53`. Guest one of three **failed** and the series stopped.
The evidence on Crunch is
`~/.local/state/sophia/development-evidence/t297-joint-187534e37-failed`.
Its SHA256SUMS digest is
`e67d7e79eff52312241fa8aa7ed2964173e0f9008e0179f976be54eb10c1beb0`.

All 16 changes on two virtual heads settled with a layout answer. The
longest return took 0.762 s. No lock connection ended and no picture
stood still. Every publication asked for a layout, so this run did not
repeat the second notice in the original failure.

On the first unplug, head 2 left and Kleis reported a refused record for
output 1, allocation 1, generation 2. Head 1 changed picture 21 times in
the next three seconds. The log identifies neither the record kind nor
the generations Session published. The startup policy advances output
generations, while a fresh scan projects every group at generation 1.

The guest rejected the wrong password and unlocked with the right one.
The driver judged the refusal before checking the restored wallpaper or
asking for logout. It stopped the guest on failure, so the missing clean
exit does not establish a logout fault.

## Why the connected output lost its allocation

The first five regression tests in `output_realization/generations.rs`
reproduced both errors on the original join. The survivor fell from
generation 2 to 1 on the first unplug. A resized output or one that had
left and returned could reuse an earlier allocation. Both errors came
from adopting the counters of a fresh scanout owner.

In `18356947b`, Session compares the new groups with the last publication
before deciding whether the topology changed. An unchanged output keeps
its allocation even if a neighbour's departure moves its desktop origin.
A changed or returning output takes the new topology epoch as its
generation. The previous lock object still expires. The new object can
grant the same allocation again to an unchanged survivor. This preserves
the identity used by a frame demand without making an old image valid on
a new topology.

All 168 focused Linux tests passed on that commit. The full offline
gate on Bean also passed, with 12,524 Rust passes and 422 ignored.
The gate log SHA-256 is
`62968a1d3ae1e283c6c6862e38253177d399ff6ad01742d0d171d2c5fe8976fd`.

The second guest series **failed** in its first guest. It used the same
checker and Kleis with release `niltempus-4c8a84cd2574aa3aca14`.
Output 2 received refusals for generations 9, 13 and 17 when head 1
returned. Again all 16 changes
settled, the pictures kept moving, and the driver stopped after unlock
before requesting logout. The evidence on Crunch is
`~/.local/state/sophia/development-evidence/t297-gen-18356947b-failed`.
Its SHA256SUMS digest is
`4517672843dc88b9d2331635e3709505da3c50bdfd23f87afef72c44ea131201`.

The original fixture used the output number as the head number.
Production numbers heads from one on each rebuild. In the console,
output 2 used head 2 alongside output 1 and head 1 when alone. Comparing
the raw head numbers retired the allocation on every such change, even
when the connector and all its pixels stayed the same.

## Comparing two native owners

Sophia `69692fc16` resolves each head against its own owner's connector
table. For each logical output it compares logical size and the set of
connector keys, mappings and active pixel sizes. The connector key
includes the GPU identity when available. Head numbers remain local to
their owner. The comparison requires no new field in a public record.

With a fresh head allocator on every scan, the earlier build failed
three cases. The survivor lost its allocation when its number changed.
A different connector, or a connector of the same name on a different
card, could take over an allocation. All 20 tests in the output
realization group passed in a Linux VM with the change.

On Bean, all 170 focused tests passed on `69692fc16`, including both
connector substitutions, as did strict Clippy for the Runtime and
Session libraries and tests. The log SHA-256 is
`077eb36fd5544953ccea5d4dd90350ae59adb19bf5d6031d04d2a25ac355ce27`.
The full offline gate above covers the earlier commit only.

## Three guests with the connector fix

All three guests passed with Sophia `69692fc16`, Kleis `b3de46f53` and
scratch release `niltempus-2ccf0570d32c76a47607`. The driver and the
checks were the same as in the two failed series. The evidence
on Crunch is `~/.local/state/sophia/development-evidence/t297-conn-69692fc16-passed`.
Its SHA256SUMS digest is
`fbadc39c206eb476ef516343c52cc879ff7b196b8131c66eaf2b3380dd0bcdb2`.

Each guest started with two virtual heads on one card, 1280 by 800 and
1920 by 1080. Each head was unplugged and returned four times under lock.

| Observation | Guest 1 | Guest 2 | Guest 3 |
| --- | ---: | ---: | ---: |
| Changes covered and settled | 16 | 16 | 16 |
| Connected outputs blocked | 0 | 0 | 0 |
| Refusals for the output just removed | 5 | 6 | 6 |
| Stale images discarded | 1 | 0 | 3 |
| Samples of the locked desktop | 952 | 1058 | 1042 |
| Longest return in seconds | 1.10 | 0.75 | 1.00 |
| Longest unplug in seconds | 1.13 | 0.88 | 0.72 |

Two changes produced the second notice from the original failure.

- In guest 2, transition 14 asked for a layout. Transaction 16 committed.
  Transition 15 published without asking for another layout. Input resumed
  47 ms after that publication.
- In guest 3, transition 11 asked, transaction 13 committed and transition
  12 published without asking again. Input resumed 120 ms later.

The provider dropped four stale images without blocking. No window
manager timed out. The lock provider stayed connected until
after unlock. All connected heads kept drawing, and no sample showed
desktop colours. The guest rejected the wrong password, accepted the
right one and restored both personal wallpapers pixel for pixel each
time. All three logouts returned zero and the guests powered down.

## A separate mirror case

After a mirror splits, a hardware rescan can form the mirror again and
reset the allocator for logical output numbers. On the next split, the
new group could get the same output number and generation as the earlier
one. The test in `live_output_authority.rs` got (2, 1) twice. In
`a0c57f040` a newly minted group starts at the topology epoch. Existing
groups keep their policy commit rule. All ten tests in that target
passed in a Linux VM. The three guests above predate this change.

## Not settled

The cause of the second notice remains unknown. Sampling cannot rule out
a brief exposure between frames. The guests did not exercise two cards, mirrors,
scale changes, loss of every output or GPU drawing of the lock picture.
A separate Kleis test still blocks if a delayed refusal arrives after a
return with identical allocation numbers. The guest results concern
Sophia's handling of those identities. They do not establish how other
output clients handle a change of head numbers.

The attended checks for t297 still require an installed release and
physical monitors, including the terminal switch and provider restart.
