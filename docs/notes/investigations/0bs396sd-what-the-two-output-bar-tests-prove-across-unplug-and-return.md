---
id: 0bs396sd
date: 2027-01-01
kind: investigation
status: investigating
tags: [investigation, shell, outputs]
---
# What the two-output bar tests prove across unplug and return

## Result

One Session connection served both bars while an output disappeared
and returned during a copy. The surviving bar stayed interactive.
Both independent clients passed in two disposable Linux guests on
Sophia `4d0ffd421` and again on [public Sophia `7231040bd`](#public-sophia-repeat).
The fixture supplied the outputs, flips, held copy and input.
The clients, connection, allocations, composed pictures and Session's
routing were real.

The [t543 exit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543)
also requires the [packaged Konche desktop](dia1s2co-can-one-packaged-konche-serve-two-screens-independently.md)
through a connector change and public, matching inputs. Neither
follows from these software guests.

## One connection through the whole change

The first horizontal run on `a615dd68a` failed. Rust omitted its
popout line. The fixture could remove B immediately after the flip,
before Rust processed the presentation notice. The partial console
cannot prove the order within the client. The failed run is
`unplug-series-1-failed`, with checksum list
`c8da2d09c6afe9f9ed5d47852e10737ad7b2b99eba40651b83b18432a14501b0`.

The only change was to service the connection for 150 ms after the
flip while keeping the copy outstanding. The checker still required
the popout line and the hold still had to end within 1.5 seconds.
C `8d2097f3f` and Rust `34db354cd` each ran once per guest in
`unplug-series-2`. Both guests reported empty groups at shutdown.

1. A started alone at 640×360. Adding B at 800×600 preserved A's
   binding, allocation and picture. The base run placed B beside A.
   The pointer run placed B at (40, 360) with scale 2.
2. A click opened B's popout. A second click on the bar before the
   popout flip requested a repaint. Immediately before removal the
   popout pixels matched the presented picture, 200×120 or 400×240,
   and the repaint copy was issued and held.
3. A took one click and repainted while B was retiring. B returned
   with its original output number and no bar or reservation.
4. Releasing the copy produced one settlement. B went from binding 2
   to 3 on source 2. The only picture before its next action was a
   fresh bar. The test observed the pixels and settlement count.
   It could not read the cancellation reason from this guest.
5. Session refused both old targets at removal, early return and
   replacement. One target was captured after the popout flip.
   A current target activated and a separate routed click repainted
   the new bar. The six old activations were injected into Session.
   Removing B again left A alone and able to repaint.

## Limits of the two failure cases

**m13.** On `7407a6d33` the Runtime test
`an_unconfirmed_copy_on_unplug_faults_without_releasing_the_source`
withheld confirmation of an issued copy across removal and return.
One nanosecond before the deadline the owner waited. At the deadline
it reported the transfer number and a deadline fault. Neither that
fault nor file close added a release to the journal. Retirement still
returned `LoanHeld`. Allowing one more wait or ignoring the loan
independently failed the test. The test supplied file close after
the fault. It did not observe Session stopping the client process.

On `ba3808632` the same deadline test passed again. The normally
ignored test
`two_output_pull_helpers_copy_independently_and_retain_unconfirmed_sources`
ran on Bean with two real intake helpers. They copied independently.
After both helpers had been reaped, both source charges remained
because producer exit had not been confirmed.

**m14.** In `two_grants_and_streams_cross_the_socket_then_only_the_departing_bar_ends`
on `f75622d49`, the 9P peer opened binding 3 and submitted a commit
with binding 2's allocation and pacing permit. Runtime refused that
record as stale. The new stream still closed normally. In
`retirement_returns_only_the_neighbours_credit_and_stale_close_cannot_retarget`,
the closing stream received no renewed credit and its neighbour
kept presenting. Both tests also passed on `ba3808632`.

Commit `3564e70b6` added the Runtime test
`a_retired_permit_alone_cannot_spend_the_returned_bars_credit`.
It opens a stream, removes its output and brings it back with the same
output number. The new stream has one credit. Runtime refused a commit
using the new binding, allocation and picture with the retired permit.
Changing just the permit to the current one admitted the commit. In a
scratch copy, substituting the current permit before validation made
the test fail with `Accepted` at the stale check. All 36 tests in
`output_admission` passed before and after the control. This exercises
Runtime directly. The socket test above covers the wire. Both passed on
the published `7231040bd`, as did the late reply test below. The unplug
guest replays old targets. It never sends that stale permit.

Under `~/.local/state/sophia/t543-p4-preference/t543-scale-1/` on Crunch,
the SHA-256 of `permit-control.log` is
`a1d4596e87f341769aa824f2636c6523229e8f02664a880da857a1c93b130ff6`.
The SHA-256 of `permit-final.log` is
`ddddc85525e61fc575c0cddb6ec7dcd4782b06c53af1bbd6d3ba6cca64c1fb53`.

The first version of `a_late_reply_after_replug_cannot_acknowledge_the_new_bar`
on `af0c88e7b` assumed the output generation would stay 1. It became
3. On `ba3808632` the test requires a higher generation with the same
output number and target id. It injects a late reply, then separately
crosses the old output generation and the old allocation into a reply
for the new event. Only the matching reply settles it. Removing either
identity check independently changed the pending state to rejected.
These are decoded action replies at the Session boundary. Pointer
acknowledgements use connection-wide sequences.

## Row order and rollback

**m16.** In C, `reordered` in `src/tests/r22_change_test.c` swapped the
binding rows while a copy was outstanding. Rust did the same in
`rows_that_change_places_change_nothing_else`. Both scripted peers ran
on `cfb43fd11` with and without pointer support. Each client kept both
allocations. Live Session always sorts the rows by output ID. Its move
guests on `2060e61c7` kept each binding and source with its output
when the positions changed. Those receipts claim m15 only. In the same
series, Session test `a_bar_is_clicked_only_where_its_output_is_now`
rejected a click at the old location and delivered one at the new one.

**m18.** Session tests
`a_change_taken_back_before_its_publication_settles_nothing_and_restores_input`
and `a_change_taken_back_after_its_publication_still_ends_the_old_binding_once`
distinguish when the old binding must end. Runtime test
`a_returned_output_ends_its_old_bar_once_before_its_new_binding`
checks the wire order. All three passed on `f75622d49` and `7231040bd`.

## Cases and evidence

The [matrix](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix)
has 33 rows. The guest manifests cover several revisions. A case
number identifies the behaviour exercised, including the limits below.
Each guest result names C and Rust and records shutdown and empty
groups. The manifest lists the precise receipts and client hashes.

| Rows | Check | What it establishes |
| --- | --- | --- |
| m01–m03 | Fixed guests | Equal and unequal sizes, side by side and stacked |
| m04–m07 | Layout guests | Offset, negative origin, gap and mixed scales. The trial uses 24 logical rows where the example uses 26. |
| m08, m10 | Capacity guests | Refusal while a source is free, then exhaustion. Three eligible outputs share two sources. The example has four eligible and three sources. |
| m09 | Mirror guests | Two logical outputs and three supplied heads. Both mirrored heads eventually show the same picture. |
| m11–m14 | Change and unplug guests, supplemented above | Addition, removal, copy and same-number return |
| m15 | Move guests | Reservations and clicks follow the placement |
| m16 | [Scripted C and Rust peers and Session move checks](#row-order-and-rollback) | Binding identity follows the output, regardless of row order. |
| m17 | Change guests | Scale change on one output |
| m18 | [Session and Runtime tests](#row-order-and-rollback) | Rollback before and after publication |
| m19 | Lock guests | Both idle bars return |
| m20 | Pressure guests | Injected cancellation and independent repaint |
| m21 | Fixed guests | A press on the other bar dismisses without activating it |
| m22–m24 | Pending under [t540](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t540) and [t536](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536) | Named openings and leases require two clients in a guest |
| m25 | Change guests | Second bar without a second launch |
| m26 | `m26_no_source_for_first_bar` | Launch refused before the first source |
| m27, m28, m30 | `m27_legacy_client_multi_selection`, `m28_capable_client_existing_entry`, `m30_legacy_on_other_build` | Incompatible offers refused over 9P, helpers reaped and charges drained |
| m29 | Fixed legacy guests in `legacy-series-5-passed`, `legacy-1` and the [public repeat](#public-sophia-repeat) | Both clients use a single output. |
| m31 | Both vertical runs in `legacy-1` and all three vertical fixed runs in the [public repeat](#public-sophia-repeat) | With DP-3 absent, both clients chose the committed primary on output 2. |
| m32, m33 | Loss guests | Losing the selected output causes a new launch. A neighbour change preserves the bar. |

### Selection and legacy fallback

On Bean the first selection run stopped at m26 because its temporary
directory was read-only. With a writable private temporary directory
on the same `ba3808632` tree, m26 passed. The three normally ignored
cases m27, m28 and m30 each ran explicitly and passed. Session used
`experimental-linux-shell,experimental-output-host`.

On Crunch, four more guests on `ba3808632` ran the two legacy clients
with and without output bindings. In both vertical runs the profile
named absent DP-3, the first output was active, and the second was the
committed primary. Both panels used only output 2, with an 800-pixel
bar on source 1 and no reservation on output 1. Both horizontal controls
selected output 1. The receipt checker rejected 7,972 altered transcripts.
The four guest runs used the same client hashes as the loss series.
The SHA-256 of `~/.local/state/sophia/t543-p4-preference/legacy-1/SHA256SUMS` is
`b521965008011229e26c7c42cb8b45721f3f300238819855ee953f29ad544fdd`.

## Public Sophia repeat

On 2027-01-02 Crunch ran signed Sophia
`7231040bde05c88da9872354476d16c37f9f7d2d` on Linux `6.18.71_1`.
The SDK trees matched the earlier run on `79ee86a24`. We reused its six
binaries built from C `d6945183573de4c69fb05979fb771178ee7e5de7`
and Rust `d236c0e248e598ae551e34dc0b553b5e9285a109`.
The kit at `~/.local/state/sophia/t543-in/final-7231040bd/` records
the script, source bundle, tree and digests of the binaries and build
logs in `../clients-final-2/`. Its `frozen.sums` has SHA-256
`adcc638f194e6da9229a3ab26daed1552c63e7f81d37c9030a3248fe969f87ce`.

Each series first checked an `inspect` grant on a disposable desktop
and confirmed shutdown. All 12 guests passed on the first run with
both clients and empty process groups. Every JSON receipt matched
its counterpart in `final-2` on `79ee86a24` byte for byte.

| Series | Guests | Cases | SHA-256 of SHA256SUMS |
| --- | ---: | --- | --- |
| `unplug` | 2 | m11–m14 | `2fad114c227f3d21b7432cda5288c03b42329a304928398109bce3ee3c8fe4c8` |
| `fixed` | 4 | m29 in both layouts, m31 in vertical | `18ace403d80ef1104fb24d8420dce3d15405dd88bd102615a5a49ca996513b9f` |
| `loss` | 4 | m32, m33 | `0831eb9a908da4ed646c022369ac2addc9992cdbaf7a9606bb05ec9b36f74afb` |
| `host` | 2 | m29, m31–m33 | `7a275312ed85f98a1d729527e3373bb549e90e69c9b37dde677d44bd7a102f51` |

The horizontal base and vertical pointer runs repeated the unplug
sequence with revision 22. While the second output was retiring in
the vertical run, its entire 400×300 logical area remained available.
Its new bar reserved 24 rows only after the held copy settled.

The revision 20 clients ran both layouts with output bindings
(`legacy`) and without them (`legacy-off`). The vertical fixed case
chose output 2 despite output 1 being active. The loss case kept the
same bar through changes to its neighbour. Losing the selected output
revoked the bar and a new process drew it on the survivor.

The `host` series repeated both vertical cases with the two-output
host compiled in (`legacy-host`). Only the profile name changed in
each receipt relative to both other builds. This checks compatibility
in the fixture. The packaged Konche bar uses revision 22.

## Receipt index

The following 29 passing guest receipts are under
`~/.local/state/sophia/t543-in/` on Crunch. Each directory has its own
`inputs` and `SHA256SUMS`. The revisions identify private test builds.

| Directory | Sophia | SHA-256 of the checksum list |
| --- | --- | --- |
| `fixed-series-2-passed` | `3403c0ffc758` | `8650fdbf88e119a27ea3567093cdf1b40000014af9e3e613af6c678f2081a81c` |
| `layout-series-1-passed` | `9c30720c33eb` | `3491d2d5f1027c69f8f9469f60b139457d64f19c626b2b31e58e6898dde64470` |
| `legacy-series-5-passed` | `be95219bc78f` | `76f49511d462dfc24838d6b47d0fa9a875ba9024a3876f456089aaf3fad712af` |
| `lock-series-1-passed` | `62ce7eb552c6` | `23fc917a6665b2ec627889f0d15bec05c18de8874f3955aaf0180825f0f5aeb5` |
| `move-series-1-passed` | `2060e61c7e69` | `271fecce19af228f6ef2881d509041da9506795b400749d782823e6dd1df8fce` |
| `pressure-series-1-passed` | `8ef8be8e17f5` | `2bd0e4eb4c5dbc52e703e5396ae8fe3e3cd9b52f78d28f83e26a5a7e400e8ebe` |
| `three-series-1-passed` | `7f0fd1ba7ab4` | `6885b0ca4a8227c17be13115b1d8cc0b48f8a8bfe88903e96d023a9c8a1f98d2` |
| `loss-series-2` | `6a06f1c3a05a` | `d1cd07b48e9ede09d479a7d538b43295fca90ee954a7fcf72f7265a7f6b240cc` |
| `unplug-series-2` | `4d0ffd421ff6` | `32e24a1fb4933ffcbbbce3d3256455a07c1e5692e4eb929aa495e96994bb7cd0` |

The two logs in `rollback-checks-1` on Crunch have SHA-256
`604eebe5f7a437cc8b9b03eb6e31003b2f7613c4faeceb75e7ed1bfc1d8a1eee`
for Runtime and
`17721687c40fdaac78e3fda2a85723896254b0b8b240afb495494a2db95700ac`
for Session. The Mini holds the Linux receipts under
`~/.local/state/sophia/t547-p5.qSHhLr49/`.

| Log | SHA-256 |
| --- | --- |
| `gate-7231040bd/gate.log` | `cd5932046b92ef6bf7ed8adba5001ab6fa8e55ef981e9e69f2f666bdcba6c09b` |
| `gate-cfb43fd11/gate.log` | `de6825f0dd685dae8a1a0960c7058290759a6fba21fb66dce473682559a8c3ec` |
| `gate-7407a6d33/gate.log` | `87eb278bd0dc744fb6daaae9dca6d4b718a732a474ccc60b67e15d0e2e952b1a` |
| `controls-7407a6d33/gate.log` | `35a0e94d09b7afe5a1ff8d54386a756616fb63596832ac703741caa9d4f99092` |
| `gate-af0c88e7b/gate.log` | `c0706527715ca4205b36a6b33593b8e71b4f41bae7525349b543f3ff4577b825` |
| `gate-ba3808632/gate.log` | `2ef8243b210bfe87a6d575b318cb6873600d33f00c6c110472b46b4fe91b562b` |
| `selection-ba3808632/gate.log` | `03a60bb766ab3756a7de7b9f1741944a72beb476c5c60ec4a5445c28f1ba8ae7` |
| `selection-tmp-ba3808632/gate.log` | `b9fa57a8dfdcd7aba0c10417841fdb65345ebe39f62a984cdc1da882269436a4` |
| `runtime-intake-ba3808632/gate.log` | `a1e5071bdc9c3ec05b7c6986df293f4a3071c40f330d5e2a7346f5af091f9975` |

## Remaining work

Verify the [selected desktop](../plans/queue-01-critical-path.md#first-two-output-candidate)
and its nested pins separately. Repeat the affected checks if those
sources change. These guests used software displays and supplied input.
They cannot establish physical connector mapping, scanout or DisplayLink
operation.
