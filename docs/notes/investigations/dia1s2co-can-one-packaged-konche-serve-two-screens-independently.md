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

The first three disposable guests on Crunch ran the private desktop
`niltempus-73b6d3e362ae91be2cf7` on 2027-01-01. The inputs were
Sophia `d98cdc57e`, Niltempus `74afa1af2`, Konche `6cf670942`,
Quickshell `7560c6ad6`, C SDK `8d2097f3f` and Hagia `e02b88e6b`.
The build selected the two-source host and client. Only the panel
requested `outputs "each"`. All guests added a logout shortcut.

The evidence is under `~/.local/state/sophia/t543-clients/` on Crunch.
The SHA-256 digests of the verified lists are

| File | Digest |
| --- | --- |
| `guest/out/142121-two-bars/SHA256SUMS` | `bebf0f3ad8adcf0de4e05703feb655a0cb3c09b9e9a39c38020e246ee4f290c2` |
| `guest2/frozen.sums` | `b6738c4a2ce17f29004cd24741656c3a5277011de32348f4364670d419497a3d` |
| `guest2/out/143006-two-bars/SHA256SUMS` | `72c02099315c9e4fe2af7281203f14fcb26e509cb58dba407d102071a54a3be8` |
| `guest3/frozen.sums` | `4fe69c68affb6270f5a34b97e6e7c673882337c9a3180b714e01d32c01a2ebf4` |
| `guest3/out/144227-one-card/SHA256SUMS` | `af9642e70106d56b5d1c8324dadee24a6dc717ac8f3a9d62bcfcb7220adef4bf` |
| `guest4/frozen.sums` | `c3f36d02f82402b29c36a982aad4d156b75affa44d27bfaf13614fbc9a44ed22` |
| `guest4/out/145757-one-card/SHA256SUMS` | `2a1311b0657e4f5f46ddeb6209a3b4543032eedb29cfc21e85e61a8e88d09cf9` |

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
children in that guest. The second guest did not take a census.

### Provider shutdown order

Session used to signal a namespace monitor before it could reap the
provider it launched. In `d9bd0427f`, Session sends `SIGKILL` through
the provider's pidfd and leaves its monitor alive to collect it.
The existing termination deadline and direct launch path remain.

Two Linux regressions stopped the monitor and watched both process
handles. On `b7faec8a8`, neither provider exited during the one-second
wait. On `d9bd0427f`, both exited while their monitors were still
stopped. The full supervisor target passed 49 tests. Strict Runtime
Clippy and the Session provider logout and lock replacement tests
also passed. Crunch holds the logs in `~/.local/state/sophia/term-fix/`.
The SHA-256 digests are

| List | Digest |
| --- | --- |
| `SHA256SUMS` | `30163586664ec8b96ba0826c815ae788d886ace7bc70d1baa9b9c2e0f7c99365` |
| `SHA256SUMS.green` | `efcbef445da6f3f6fe539c0ce2c9237b861f30a72fccae80b732614f98607279` |

The fourth guest used `niltempus-50fef0d1425f563d5dfa`. Sophia
`72af4dbb6` applied the same two files to `d98cdc57e`. The clients,
guest init and one-card layout stayed the same. Independent workspace
clicks and lock coverage passed again. The new teardown checks also
rejected the third guest's saved console.

The census found Kleis and the three service providers before logout.
After Session exited, none was alive or waiting for init to reap it.
Init collected only WirePlumber and pipewire-pulse, both with exit 0.
All 103 groups were empty and the guest powered down. The unchanged
`desktop_check.py` still refused the two orphan records.

The full locked, offline workspace check on Bean passed on public
Sophia `01abbb17b717b0824499f82353fe85fd821688b4`, which includes the
provider fix. The Mini receipt at
`~/.local/state/sophia/t547-p5.qSHhLr49/gate-01abbb17b/gate.log` has
SHA-256 `6cd383f3b0011c95ae401bed0b91928e6603e712bb13958752050ab4059b3820`.
This run had no display device. The private two-bar package above has
a different revision.

### A detached helper in the managed login

The guest init and the managed login wait for different children.
The login's `supervise` loop can collect children other than the
desktop while the desktop is still running. The fourth guest used
the test init, so it could not demonstrate this.

Niltempus test `fa23fe985` on `private/t543-detached-helper` uses
the login code from `74afa1af2`. A helper becomes the login's child
and exits with status 3. The desktop waits until the login collects
that helper, then exits with status 7. The test requires the login
to return 7 and have no remaining child. The test is private because
public Niltempus `6e947e15` lacks the function and test harness.

The login harness passed on Crunch, as did 100 repetitions of the
guard test. Restricting the wait to the known desktop and guard
left the old test green and failed the new case. The receipt is
`~/.local/state/sophia/t543-guardtest/SHA256SUMS` on Crunch, SHA-256
`3c170015727f3360b0241d936db31dc4ab164343ae4d76bfc31d9f8080232d8c`.
This test used a synthetic helper. It does not cover a helper that
outlives the desktop.

## Validation and remaining work

This is interaction and lock evidence for [t543](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543).
The guest supplied the login environment and synthetic input. It did not
test the installed login, adaptive motion, hotplug, popouts or a
physical dock. Keep strict shutdown verification open. Check the
installed login with the actual sound processes, including any that
outlive the desktop.
