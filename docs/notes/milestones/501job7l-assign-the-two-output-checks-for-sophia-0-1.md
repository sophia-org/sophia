---
id: 501job7l
date: 2027-01-01
kind: milestone
status: recorded
tags: [milestone, shell, acceptance]
---
# Assign the two-output checks for Sophia 0.1

## Change of exit

The 2027-01-01 review split the [33 cases](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix)
by the behaviour under test. The output and binding rules are unchanged.
[t543](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543)
owns the bar lifecycle. The named opening and keyboard cases m22–m24
require features that [the current host tests](../investigations/4nde1mkl-what-the-revision-21-host-and-key-lease-tests-prove.md)
leave disabled. They now belong to [t540](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t540)
and [t536](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536).
Both tasks require independent C and Rust clients on two outputs in a
guest before 0.1. Every case retains an owner.

The original plan required the two clients against a live Session on
every row. Six rows allow more direct tests of the relevant boundary.
The host sorts its binding rows, so m16 requires sending the changed
order to each real client from a scripted peer. For m18 a controlled
publication failure distinguishes an unpublished change from a
retirement the client could already see. In m26 a successful refusal
prevents a client from starting. For m27, m28 and m30 a 9P peer offers
a deliberately incompatible mask. A codec round trip cannot establish
the launch, refusal or settlement behaviour.

## Evidence and remaining work

The [fixed-output trials](../investigations/dia1s2co-can-one-packaged-konche-serve-two-screens-independently.md)
include Sophia `72af4dbb6` in desktop `niltempus-50fef0d1425f563d5dfa`.
One panel served two independent bars. The guest init reaped two
sound helpers and the strict shutdown checker still refused the run.
The [combined unplug check](../plans/queue-01-critical-path.md#first-two-output-candidate)
and the changing Konche desktop remain separate observations. Neither
the private package nor this change of exit closes a [task](../../../todo.md).
