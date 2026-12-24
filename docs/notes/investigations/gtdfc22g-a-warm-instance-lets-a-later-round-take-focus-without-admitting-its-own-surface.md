---
id: gtdfc22g
date: 2026-09-22
kind: investigation
status: not-reproduced
tags: [investigation, x11, input, focus]
---
# A warm instance lets a later round take focus without admitting its own surface

## Original question

On an instance that has already served a connection pair and seen it depart,
a second pair takes the focus and receives injected keys without admitting
its own window as a surface. On a fresh instance the same sequence cannot.
What does the second round inherit from the first, and should it?

## Evidence

Found under t134 on `428dfa51` while building
`a_key_after_a_departure_reaches_the_live_observer_on_a_shared_instance`
(`crates/sophia-session/tests/support/xtest_acceptance/departure_witness.rs`),
by mutating the witness rather than by observing a failure.

`admit_surface` in `tests/support/xtest_acceptance/groups.rs` documents the
rule it exists to satisfy:

> here nothing does unless the group does, and a key resolves its recipient
> through the focused window's surface, which only an admission creates.
> Without this a key is planned against no target and silently goes nowhere,
> which is not a delivery failure the wire can see.

Two mutations of the witness, each a single call removed:

| round the admission was removed from | instance state | result |
| --- | --- | --- |
| second | already served a departed pair | passes: focus is taken and both injected keys arrive at the new observer's window with the right keycode |
| first | fresh | fails in setup, inside `Client::reply` at `client.rs:224`, before any key is injected |

So the documented rule holds on a fresh instance and does not hold on a warm
one. The difference is not the byte order and not the keycode: it is whether
the instance had previously admitted a surface for a connection that has
since departed.

## Reproduction on crunch, 2026-12-23

Claude checked the committed witness on `8b39d9d04` and `99f3eff8c`
for t152. A temporary switch omitted `admit_surface` in just one round.
Each row gives the result at **each** revision.

| Setup | Observed in 30 runs |
| --- | --- |
| Both rounds admitted | 30 passes |
| First admission omitted | 30 refusals at `SetInputFocus` |
| Second admission omitted after departure | 30 refusals at `SetInputFocus` |

Every refusal was `BadMatch` (error 8, request 42). Using little-endian
order twice on `8b39d9d04` gave the same 30 second-round refusals.
An extra probe at `99f3eff8c` saw map state 0 after mapping and sync
in both rounds. Only admission made the window viewable (state 2).
That agrees with the viewability check in `validate_input_focus`.

Close t152 as unreproduced. The uncommitted draft from `428dfa51`
is unavailable. These runs cannot explain that observation. Reopen
if a witness can show a viewable second window before admission.
The production focus rules and committed witness are unchanged.

## Connections

- [Private native input authority and XTEST adapter](../plans/7xqjn8rp-private-native-input-authority-and-xtest-adapter.md) --
  owns t134, whose witness found this.
- [M5 XTEST adapter accepted and the one obligation left open](../milestones/vlcrn30a-m5-xtest-adapter-accepted-and-the-one-obligation-left-open.md) --
  records the focus-store distinction this resembles.
