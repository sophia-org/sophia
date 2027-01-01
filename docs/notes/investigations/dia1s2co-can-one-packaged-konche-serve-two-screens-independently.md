---
id: dia1s2co
date: 2027-01-01
kind: investigation
status: investigating
tags: [investigation, shell, graphics]
---
# Can one packaged Konche serve two screens independently?

## Question

Can one Konche bar connection draw and handle workspace clicks on two
unequal outputs? The [earlier one-output trial](ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#one-bar-on-a-desktop-with-several-outputs)
used a bar on only one of the available outputs.

## Evidence

Three disposable guests on Crunch ran the private desktop
`niltempus-73b6d3e362ae91be2cf7` on 2027-01-01. The inputs were
Sophia `d98cdc57e`, Niltempus `74afa1af2`, Konche `6cf670942`,
Quickshell `7560c6ad6`, C SDK `8d2097f3f` and Hagia `e02b88e6b`.
The build selected the two-source host and client. Only the panel
requested `outputs "each"`. All three guests added a logout shortcut.

The evidence is under `~/.local/state/sophia/t543-clients/` on Crunch.
The SHA-256 digests of the verified lists are

| File | Digest |
| --- | --- |
| `guest/out/142121-two-bars/SHA256SUMS` | `bebf0f3ad8adcf0de4e05703feb655a0cb3c09b9e9a39c38020e246ee4f290c2` |
| `guest2/frozen.sums` | `b6738c4a2ce17f29004cd24741656c3a5277011de32348f4364670d419497a3d` |
| `guest2/out/143006-two-bars/SHA256SUMS` | `72c02099315c9e4fe2af7281203f14fcb26e509cb58dba407d102071a54a3be8` |
| `guest3/frozen.sums` | `4fe69c68affb6270f5a34b97e6e7c673882337c9a3180b714e01d32c01a2ebf4` |
| `guest3/out/144227-one-card/SHA256SUMS` | `af9642e70106d56b5d1c8324dadee24a6dc717ac8f3a9d62bcfcb7220adef4bf` |

## Finding and resolution

The first driver calculated relative motion for a flat pointer while the
profile used adaptive acceleration. It hit workspace 3 instead of 2 on
the left and an ordinary target on the right. It timed out waiting for a
workspace action. The guest also lacked the application cgroup. Session
refused to launch the sound helper. The driver stopped QEMU before logout.

The second fixture used flat acceleration and the package candidate's
matching test init with the application cgroup. Sound started. One panel
process and one bar connection served two virtual cards. The left output
was 1280×800 and the right was 1600×900. Both reserved 26 rows.
Session admitted action 12 on output 1 and action 13 on output 2.
The pictures showed workspace 2 on the left and 3 on the right.
Each click left the first 400 columns of the other bar unchanged.
Lock covered both heads, neither click under lock reached a bar and
both bars returned on unlock.

Both components exited successfully. Session returned 0, scanout
drained, the guest init reaped nine orphaned children and the guest
powered down. Three wait statuses were 9 and one was 256. The log
does not identify those children. The display test passed, but those
records fail the stricter check in
[`desktop_check.py`](../../../tools/probes/t461/linux/pull/desktop_check.py).

### Two connectors on one virtual card

The third guest repeated the clicks, lock and unlock at the same sizes
and with the same flat pointer settings. Session mapped Virtual-1 and
Virtual-2 to different heads on card 0. One panel process used one
connection. The action records and pictures again agreed on which
workspace changed. Lock covered both heads and intercepted both clicks.
Both bars returned after unlock.

This fixture ran its sampling helpers outside the login group and took
a process census before logout. Immediately after Session exited, the
guest init counted zero live processes across 103 groups. It matched
six exited children to that census before reaping them.

| Child | Wait result |
| --- | --- |
| WirePlumber and pipewire-pulse | Exit 0 |
| Kleis | Exit 1 |
| Battery, volume and network providers | Signal 9 |

The guest then had no children left to reap, all 103 groups were empty
and it powered down normally. The fixture accepted these six known
children. The unchanged `desktop_check.py` rejected the same console
because it requires zero orphan records. The census identifies the
children in the third guest only.

## Validation and remaining work

This is interaction and lock evidence for [t543](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543).
The guest supplied the login environment and synthetic input. It did not
test the installed login, adaptive motion, hotplug, popouts or a
physical dock. Keep strict shutdown verification open. Trace who
stops and reaps the providers, Kleis and the two sound processes
before changing the shutdown order.
