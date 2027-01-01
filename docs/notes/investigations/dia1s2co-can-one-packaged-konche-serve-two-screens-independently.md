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

## Mixed scale and unplug

Guest 5 used the guest 4 package with the first output at (0, 0),
1280×800 at scale 1. The second was 1600×900 at scale 2, configured
at (40, 800). Three things went wrong.

* Startup rejected the rollback layout and placed the second output at
  (1280, 0). The published layout described both outputs at scale 1.
* The second bar used 26 physical rows, reserving only 13 desktop rows.
* After the second clock opened and its output went away, atomic
  validation failed with `EACCES` four times. The driver logged out.
  The incomplete run gives no interaction, lock or teardown verdict.

On Crunch, `t543-clients/guest5/frozen.sums` has SHA-256
`89e877c1dcd0cd3029c41e14e41dd2410de9aca74f8821054338a79e2af5b383`.
The digest of `guest5/out/154829-one-card/SHA256SUMS` is
`8c788e56a22e7a9b89d88d327b8195cbaec8d71652df3a1494cf3571589d187b`.

### Isolating the two Session failures

The rollback and frontend tests failed before the scale change.
`startup_rollback_keeps_the_installed_scale_when_the_second_output_moves`
reproduced the rejected rollback. In
`startup_keeps_native_scale_and_stacked_position_through_frontend_publication`
the frontend got 800×450 at scale 1 instead of 1600×900 at scale 2.
Both passed when startup kept the installed scale and pixel dimensions
with the logical rectangle. The private build used `6055b6ac6`.
The independent change is `3eab437ff`.

Three diagnostic guests used the old clients, the same monitor settings
and one virtual card. Each removed the second monitor without clicking
or opening a popout. The first attempt to prepare the recorder failed
unpacking the guest image and supplied no desktop evidence.

| Run | Sophia | Result |
| --- | --- | --- |
| 2 | `72af4dbb6` | Second output beside the first. Four validation refusals. |
| 3 | `6055b6ac6` | Second output below the first at (40, 800). Four validation refusals. |
| 4 | `e6ec07d12` | Same placement. Transition 2 drained, published one output and enabled input. No validation refusal. |

In run 3 the kernel still listed Sophia as DRM master after the old
owner closed. The recorder saw no open card descriptor or card mapping
then. This does not identify what kept the old file alive.

In run 4 the active seat kept its broker entry for the drained card
until the synchronous probe returned. Discovery could share the card
on a fresh admission. A revoked or abandoned owner leaves no such hold.
The old launcher connection ended with a failure at the rebuild. A new
launcher connected, and the bar retained its connection. Sophia and the
desktop exited with status 0. The seat backend was `noop`. These runs
did not exercise logind, physical removal, replug or the new clients.

The SHA-256 digests below cover the lists and logs under
`~/.local/state/sophia/t543-p4-preference/` on Crunch.

| File | SHA-256 |
| --- | --- |
| `card-hold-1/out/SHA256SUMS` | `40f56668f7a430c4815403d45d8b953074b3f7e63ad511406131b9c1bde6ded0` |
| `card-hold-2/out/SHA256SUMS` | `14b54adc4e39acb6b5627f239034abe1890c5f00c4dfba1d0f84cf44ce529284` |
| `card-hold-3/out/SHA256SUMS` | `2fdbb3aa35f4b20dba9a23e00b17f1c222f46ea5d1033746600bebafffd3e2b7` |
| `card-hold-4/out/SHA256SUMS` | `a90f02b5371d8a234254af96cf4e7adbdf9ec28547fe3413d5c43e3a356bd9df` |
| `t543-scale-1/scale-red1.log` | `39b240a2bb2e48b76ef67045509c8eeadbb15f9a8e6ff7222832b8547a2e37c6` |
| `t543-scale-1/session-scale-red1.log` | `c21338d06af337adc9611f3686c56f56a788fead9fb7072e6fc88c08f9b15420` |
| `t543-scale-1/scale-suites-1.log` | `49e19ecdbda47d7fd34cc53d71bdc9d8dd3b4d8db463c7d669bbf89a302c3c52` |
| `t543-scale-1/scale-main.log` | `e08cdfd84d9e85d83e69ea30bc806e08e664c213903bcdfd61257e950f77dc82` |
| `t543-scale-1/hold-suites-1.log` | `1da54017834dc9bb1f3918c636972a55404a4ab18cc81a68857904e4375dcd28` |
| `t543-scale-1/card-main.log` | `355b216694c09c3a934abe2e5bbfd892961af1fd8cfdfc525c9fb1ac29ab2204` |

The card change in `8ef520a3e` is byte-identical to the patch on the
private candidate. The Linux run on the private build passed 300
focused tests with five ignored. The independent build passed 272
with one ignored. Both ran the broker lifetime test and both startup
regressions. The selected Clippy checks passed.

### Scaled client candidate

The private desktop `niltempus-5c8f129a2a822aafbf4d` uses the same
Sophia executable as run 4, with Quickshell `91e9a9fed` and Konche
`79b449f1f`. The bar requests its thickness in desktop units.
The clock pages through content to stay within 2 MiB per picture.
Konche also confines clicks to the clicked bar's window. The equal-width
case was exercised against a scripted Session only.

All 96 listed files and the six reviewed client hashes matched. The
SHA-256 of the manifest is
`8528ff83488cbfdc819c336d327c7af314f41eb0d83bd9f567c4489a51a0e05f`.
The digest of the package's `SHA256SUMS` is
`a92ad6a0e5b05e1308853065c18b61adf77dfec194301aeae2d4bf51b3c272ad`.

### Launcher loss after the second unplug

Guest 6 ran the scaled candidate once. The second bar reserved 26 desktop
rows. Its work area started at (40, 826) and measured 800×424.
Session accepted the second clock click and the page click. Monitor
changes 2, 3 and 4 settled. A took a workspace click after B left.
B returned under its original output number and took another click.

The driver finished. **Interaction and teardown failed. Lock passed.**
Launcher connections 2, 3 and 4 ended at the three changes. Attempts
5, 6 and 7 all reported `shell intake unavailable: Budget` after the
last removal. The bar kept connection 1. Both desktop processes exited
with status 0 and the guest powered down. The separate strict check
refused the early shell exits.

The judge also required every picture to belong to the bar. During the
launcher step there was one binding on connection 3, the launcher on A.
The next check must allow the launcher's own picture only on A while
it is open. Neither that correction nor a replay changes the verdict.

The 64 MiB account explains the failure. The two bar sources and their
eight destinations cost ten charges. A new launcher needs three.
Retiring a launcher leaves its exposed source charged, since exit alone
does not prove that all aliases are gone. After three such launches a
fourth would need sixteen charges in total. Each costs at least 4 MiB
plus 4096 bytes. The fourth exceeds the limit even with every unused
destination released.

Private change `04d12dd09` keeps an idle launcher only alongside a
connected bar serving each output. During a topology pause neither
component can serve requests. A pending or visible opening, outstanding
actions, unsettled close, seat loss or shutdown still stops the launcher.
The lifetime of an exposed source and the 64 MiB ceiling are unchanged.

With the final tests on the parent, the idle launcher was lost on the
first pause. The change passed five consecutive pauses and both seat
loss and shutdown. The focused Linux checks passed 236 tests with output
bindings and 217 without, with 10 and 5 ignored respectively. Both
Clippy runs passed. A broader run also found seven private-panel progress
failures on Crunch. All seven reproduced on the parent. Six returned
`WrongContentGrant` and one reported errno 12 at `register_buffers`.
That login allowed 1 MiB of locked memory.

On Bean, the same private revision passed all nine runnable panel
progress tests in serial with 64 MiB of locked memory and the real
intake helper. Three SDK peer cases were ignored. The hosts also
differed in their test setup, so this comparison alone does not
identify the cause of each Crunch failure. The Mini copy of
`~/.local/state/sophia/t547-p5.qSHhLr49/gate-04d12dd09/gate.log`
has SHA-256
`6cd449f8ca56cdd2f657c049e9e773e4a70af20c6c7058ca7d8c3eddf9fd8b81`.

| File under `t543-p4-preference/` | SHA-256 |
| --- | --- |
| `p4-guest6/frozen.sums` | `d6977d4546f25f96d9c058ad58d11bcb9f7a7eccae315e160ea76362ff84b81e` |
| `p4-guest6/out/162503-one-card/SHA256SUMS` | `5cdd5bfb244c46e1929ee4c82803918701b3bc1cc4f69390a1c11b2e0f75f317` |
| `t543-scale-1/quiet-red2.log` | `f3adabee01134f4e05d514cc14050e8dce4370834e247b9c6e9e938dd7876fc2` |
| `t543-scale-1/quiet-suites3.log` | `e419ae48ecd81e429d96240e74aa6c74f0d73ea80c31773dd528e6e34f3c6285` |
| `t543-scale-1/launch-before.log` | `64a3e8a2ffc7984b84f85cb89f966bacbda55e08c1c44cb296ef0c8c5375ccaa` |

### Wider checks on the scale and card changes

On `8ef520a3e`, the first offline workspace run on Crunch lacked a
runtime directory. With a private runtime directory the lifecycle
test passed. The workspace run then stopped in Runtime. Of 512 tests,
453 passed and 37 were ignored. Five failed at buffer registration
with errno 12 and 17 reported errno 95. The hard locked-memory limit
was 1 MiB. The SHA-256 of `t543-scale-1/main-gate2.log` under
`t543-p4-preference/` is
`b5196b93a56e668e8325c55304c435ac19b9e99c7da50017630c421cb87e4972`.

The serial Runtime library run on Bean passed 475 tests with 37
ignored at the same revision, with a real intake helper and a 64 MiB
locked-memory limit. The SHA-256 of the Mini copy at
`~/.local/state/sophia/t547-p5.qSHhLr49/gate-8ef520a3e/runtime.log` is
`273efeec1fe305fd4d615a876d3d4488f43ea58c57664d9488a4a68843f53bd7`.

Bean's first workspace run also passed Runtime. Session had 2,080
passes, 199 ignored tests and one failure in
`native_resolution_has_its_windows_and_no_x_or_inspection`.
The test requires a reviewed executable and every directory above
it to have the owner of the filesystem root. The wrapper had copied
`/usr/bin/env` under a user-owned directory. With the actual system
path mounted read-only, the exact test passed. The first workspace
log has SHA-256
`354c4b329535b6b9af8403e73351aca40e077c1160226575557afad9dce48026`.

### A used launcher still belongs to the old layout

Guest 7 ran once with Sophia `04d12dd09` in
`niltempus-265742c6e948a4b04be5`. All 19 steps ran. **Interaction
and teardown failed. Lock passed.** The separate strict check
refused an early shell exit. The kit checked the launcher's own
connection only while it was visible on A and opened it again after
the final removal.

The first removal kept launcher connection 2. It opened and closed on
A. When B returned, Session sent facts generation 3, then reported
`service_failed` with `cause=wire_io` for that launcher. It exited
with failure. Connection 3 survived the final removal and drew the
second opening. Neither source admission nor a group limit failed.

The log does not identify the internal stop. Runtime checks the bound
topology before accepting a parked source. Both SDKs check the same
identity on reopening. The [launcher contract](../../sophia-shell-pull-v1.md#reopening-a-launcher)
requires a fresh protected launch when the topology changes. Closing
the menu settles its image but leaves the source bound. The five-pause
test never opened its launcher.

On Crunch under `~/.local/state/sophia/t543-clients/guest7/`, the
SHA-256 of `frozen.sums` is
`923c2e18af48008d8105212f62c81a1605e67266e83ae89aceb5173e94321f52`.
The SHA-256 of `out/164244-one-card/SHA256SUMS` is
`5161587de4ee60ae0c5f2dad86309322b8ab22785908cb9dc47991b5ec9b0e8e`.

### Replacing a used launcher

On the parent of `74d8fb013`,
`a_closed_launcher_is_replaced_at_the_next_topology_pause`
opened a launcher, returned its image and waited for the close to
settle. The launcher was still connected after the pause. With the
change, Session retains the unused launcher and stops a used one
before publishing the next layout. It withdraws both wires and asks
the supervisor to end the process as at logout. A test of a service
connection alone cannot establish the process exit status.

The guest fixture in `33d02bfcc` reads a pointer setting only in
builds that use it. This fixed an unused-variable error in the
configuration without target pointers. On that signed tree, the
focused Session checks passed 237 tests with output bindings and
221 without, with 10 and 7 ignored. Both strict Clippy checks and
the layout check passed.

| File under `t543-p4-preference/` | SHA-256 |
| --- | --- |
| `t543-scale-1/closed-red3.log` | `d677dd55d1787aef57621f2b1a5a1ec33fa9057c7c09bf1062a6f210bc308a58` |
| `t543-scale-1/closed-suites3.log` | `0770650e329282bd25d7ce82b89b2f3ab69ea56b8e68deabc5cf6f0909e1fbbf` |

### Packaged return and second launcher opening

Guest 8 ran once with `niltempus-dfb2f895a79a46c6a104` on Sophia
`33d02bfcc`. It used the same clients, driver and display layout as
guest 7. The new judge required one supervised launcher replacement
when B returned. Before boot it rejected 162 altered runs and gave
the expected results on 26 rehearsals with a simulated guest.

**Interaction, lock and teardown passed.** One panel process and
one connection served both bars. B was at (40, 800) with scale 2.
Its 1600×52 bar reserved 26 logical rows. Both bars accepted workspace
clicks. The clock on B opened a 1120×468 picture and the page button
worked. Removing B with that card open left A usable. B accepted
a workspace click after it returned.

Launcher 2 stayed connected across the first removal, then opened
and closed on A. Console line 1850 reported the new layout on B's
return. Launcher 2 received no notice of that layout. It exited
successfully at line 1854 and released its endpoint at 1855. The
next launch started at 1856. Launcher 3 signed in with grant 3 at
1996. It survived the last removal, then opened and closed on A.
Both openings changed 39,000 pixels in the same place. No service,
launch or budget failure was recorded.

The one remaining screen was covered on lock. Unlock restored the
bar. Both components exited successfully at logout. All 103 groups
emptied with no memory or task limit hits. The init collected
WirePlumber and pipewire-pulse, both with status 0, then reached
`ECHILD`. The guest powered down. The separate strict checker
refused the earlier supervised exit as premature. It stopped there.
Ten renderer stalls reached up to 140 ms in software drawing.

The SHA-256 of the package manifest is
`cd6dae4d1a6afd6e0818096fdd02464b167f91df51ac47c8dcc4623782abcd00`.
Under `~/.local/state/sophia/t543-clients/guest8/` on Crunch, the
SHA-256 of `frozen.sums` is
`2bf2539760783df6afb95bb6259e2b2e83265f7f80cc786ba4a837a45662ebc3`.
The SHA-256 of `out/170451-one-card/SHA256SUMS` is
`77d9934cd520bc21781e4efcc2b6804a8552c5c7dc8294c7d426d3e98077debd`.

## Validation and remaining work

The fixed-layout guests support interaction and lock on two outputs
for [t543](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543).
The guests supplied the login environment and synthetic input. They did
not test the installed login, adaptive pointer motion or physical
connectors. Keep strict shutdown verification open. Check the installed
login with the actual sound processes, including any that outlive the
desktop.

Guest 8 establishes the visible connector change with Konche. The
launcher ran on A at scale 1. An open, closing or still negotiating
launcher at removal remains untested. Repeated changes after use
can still exhaust the source account. A clean process exit alone
does not prove all copies of the exposed file have gone.
