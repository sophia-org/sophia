---
id: pyoghtg5
date: 2026-12-25
kind: investigation
status: investigating
tags: [investigation, shell, validation]
---
# Guest evidence for descriptor recovery and the two-component desktop on Sophia 59997fe69

## Why Narthex sometimes exited during login

Several windows starting together can replace an announced object
before the shell opens it. In a guest Narthex reported
`desktop SDK refused value: 1` immediately after connecting. A fresh
peer arrived about one second later, but the startup reference sheet
never appeared. The earlier two failures lost the client's diagnostic
because the guest forwarded only selected output.

Narthex at `11eb033` treated the SDK's `AGAIN` from the object result
as fatal. The SDK has already finished that read and keeps the earliest
acknowledgement pending until it verifies the newer object. In
[Narthex 0d960d7](https://github.com/sophia-org/narthex/commit/0d960d7c6de9cde791a588cbc3ea523a317ba8fb),
the client goes back to reading events. It does not acknowledge the
old object or repeat the old request. The scripted peer changes the
qid, changes the generation or returns EAGAIN on walk. Each case failed
on the earlier client and passed on the fix, including the check for
acknowledgement of the replacement. An unrelated SDK error and a
different walk failure still end the operation.

## Release and evidence

The two signed records are under `~/.local/state/t331` on Crunch.
The hash prefixes identify their signed SHA256SUMS files. Both use
Sophia `59997fe69`, Hagia `d045bf3`, Lom `dd1f45a`, Bemenu `c5c7be160`
and Kleis `192c6cb43`. These five program hashes were identical across
the rebuild. The private integration locks and machine profiles stay
local.

| Directory | Release suffix | Integration | Narthex | Hash prefix |
| --- | --- | --- | --- | --- |
| `t039-59997fe69` | `8b0aa4ac4791bcd4a923` | `379599eb` | `11eb033` | `39aaceb55d7a` |
| `t039-59997fe69-retry` | `c1f3bb4fc7107d1c0c85` | `de6140b0` | `0d960d7` | `867c12737ae2` |

Both packages passed source signature, executable, manifest, private
configuration and profile checks. The controls rejected changed Hagia
and Narthex hashes, a missing policy asset, duplicate bar role,
obsolete GPU quota and a writable profile. The checks and isolated
drivers are in [niltempus](https://github.com/sophia-org/niltempus/commit/e2cbed9763a6afb2791f6e9599c939d5de8a7d35).

The rebuilt Narthex passed the protected descriptor, bar, tab, shortcut
and launcher conformance exchanges. Each packaged Narthex passed
`supplied_descriptor_client_authenticates_and_recovers` through two
epochs. This last test also passed before the fix. It does not expose
the announcement race on its own.

The [WM contract](../../sophia-wm-api.md) withholds application metadata.
The eight reviewed snapshot sections at this revision contain no shell
labels, classes or titles. Action names come from configuration. The
signed records bind the schema digest, role separation and section
decoder tests. They do not capture a running WM's traffic. The full
isolated Sophia check on Bean passed on its second run. The first
failed the Rust SDK test
`snapshot_open_retries_do_not_extend_the_original_deadline`. Four of
30 repetitions failed. No vendor code or deadline changed.

## Startup regression

All 40 two-output guest starts with the rebuilt client reached the
reference sheet on epoch 1. Each log supplied the expected Sophia,
Narthex and Hagia hashes. No early exit, reconnect, timeout or 500 ms
flip stall appeared. `STARTUPS.SHA256SUMS` in the second record
has prefix `ba02b9af5b0a`. It binds the checker, individual log hashes
and the series index in `t018-matrix-rehearsal.XQQWzYeh`. These short
runs end after startup and do not establish shutdown or recovery.

An earlier comparison saw the flip stall in five of ten boots on the
older Sophia binary and two of ten on the first package. With less
traffic through the emulated serial port the next 14 boots showed no
stall, but two lost Narthex. The logging conditions ran in sequence
and no blocked-task stack was captured. This leaves the stall's cause
unresolved. The watchdog stayed at 500 ms.

## Component guests

Two setup attempts lacked keyboard or graphics support in the guest.
With the overlay fixed, the first package passed terminal reload with
different terminal markers across generation 2. Both original panel
outputs and the launcher presented. On launcher loss the process
revocation arrived without a catalog failure, so the original
disconnect-first check refused that run. A separate check required the
revocation reason, signal exit, endpoint release, fresh grant, original
bar on both outputs and Enter delivered to the newly focused terminal.
A second guest, with both orderings declared in advance, passed the
original disconnect-first check. GPU access was denied in these guests.

## Preparing the installed visits

The [driver checks](https://github.com/sophia-org/niltempus/commit/d555884b22d36fe756c79087a10be908ed0019a2)
bind the shell selection to the session command and require both the
inert click and the second click's terminal receipt. The launcher test
uses a separate login. It changes only the synthetic terminal command
during reload and records the two providers before replacing each in
turn. An initial harness rejected the unlock agent's startup message
as a lock. The guest journal supplied the regression. The new guard
accepts that exact startup row and still stops on a lock transition.
The [workload verifier](https://github.com/sophia-org/niltempus/commit/58651704dfe65bb979aee876dcd93e5bcd96521c)
now allows one unlock agent failure strictly after completed logout
(t380). Two guest journals contained this sequence. A crash at teardown
can look the same. A failure during the workload still fails the check.
The current signed preparations are in `VISIT5.SHA256SUMS` in the
second record, prefix `fe31c5d354b3`. Both tty4 preflights were read-only.

The pinned Lom revision still lacks a native calendar allocation.
[Sophia t099](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t099)
proved the protocol with a diagnostic peer. Calendar opening and
dismissal need Lom t005. Neither a preview image nor a workspace
action proves that interaction.

## Three terminals starting together

In four two-output guest rehearsals, the wrapper started three xterms
together in a frame-tree cell. The WM kept one window placed. The final
snapshot had three surfaces and two unassigned. Each run ended with
`pre-admission authority-group capacity exceeded` and bounded cleanup.
The two surfaces other than the last focused one accounted for 257
CPU buffer selections in each log. The counts are observations of
selection. The logs do not measure queue occupancy per surface.

| Guest | First output | Layout commits | Selections on the two other surfaces |
| --- | --- | ---: | ---: |
| ref6 | 2560×1440 | 145 | 171 + 86 |
| ref7 | 2560×1440 | 176 | 158 + 99 |
| sm1 | 1280×800 | 126 | 151 + 106 |
| s3a | 1280×800 | 117 | 151 + 106 |

The owner stops if the layout reports a full 256-group queue.
The source and counts suggest that windows hidden during admission
retain drawing work while the WM continues committing. The cause of
the repeated updates remains open under [t407](../plans/queue-14-native-wm-and-shell-product.md#t407).
The signed `PENDING.SHA256SUMS` record beside the second build
(prefix `655de08671cb`) covers the profiles, driver and session logs
and the count check. These runs establish neither a hardware result
nor a regression relative to the installed release.

Four workload rehearsals (`s6f`, `s3f`, `lc1`, `lu1`) also recorded
the same fatal capacity error without the switcher restart option.
The count table above covers only the four reference runs.

## Installed wrapper in a guest

Opening the terminals one at a time let each receive Enter before the
next opened. The first such run (`ref8`) passed its driver steps, but
the archive included a named pipe and extraction stopped before the
profiles. The driver now removes its pipes before export.

The complete run (`native/ref9` under the same rehearsal directory)
used the rebuilt release at its normal path inside the guest. The
wrapper ran on guest tty4. Both heads completed, the wrapper returned
zero, and the recovery report recorded restored terminal settings.
The profile digest starts with `6607fc1f92c8`. The signed record
`REFERENCE.SHA256SUMS` beside the second build starts with
`7ea49df44713`. It includes the hash of the guest manifest, driver
revision, profiles, log hashes, checker and terminal receipts.

Hagia and the metadata broker stayed up. Each had its own mount
namespace distinct from the live Narthex peer at both observations.
The revision 8 peer at epoch 1 exited after presentation 31. Peer
581 replaced peer 352 at epoch 2. The old click left focus on Third.
After presentation 35, the broker validated activation 4 and the WM
committed transaction 17 for surface 4194316. Right received Enter.
Six altered copies failed the same checker when the inert click,
activation, epoch, peer retirement, terminal receipt or selected
executable disagreed.

This tests the script, process identities, recovery and input with
virtual devices. It does not test the host installation, host PAM or
the simultaneous launches in t407.

## Short workload rehearsal

The guest ran the first release with two 1280×800 outputs. The five
programs in use matched the rebuild byte for byte. The first three
boots failed during setup. On the fourth, the driver finished 27 ms
after the idle block and neither output had another completed frame.
The last frames preceded the cutoff by about 812 ms. Trimming that
block would invalidate the result.

The [driver fix](https://github.com/sophia-org/niltempus/commit/b715d36b452996cc8672f234f6018e988ab71090)
waits one panel gap budget after recording the final block. It leaves
all measurement boundaries and checks unchanged. Boot five kept the
60 s workload, 40 s interaction and 20 s idle blocks. Both outputs had
a completed frame after the cutoff. All 60 clicks changed workspaces,
both launcher opens succeeded and no panel gap exceeded 1.04 s.
The logout reply was unknown. The journal confirmed completed logout
and the session exited zero.

Both strict checks stopped at the denied bar GPU permission. The fifth
guest passed a separate functional check that excluded that requirement
and the timing, CPU and context switch limits. One idle block cannot
establish memory growth. Each guest recorded 300 Bemenu context
switches in about 15.005 s between idle samples. Its 50 ms poll timeout
leaves little margin against 20 switches per second. The measure
includes involuntary switches. The installed limit is unchanged.

See `t081-guest-8b0aa4ac/boot4` and `boot5` under the same evidence
root. The signed `SOAK.SHA256SUMS` beside the second build, prefix
`f02654190656`, covers both journals, measurements, frame checks and
verdicts. This guest did not run the installed wrapper or use host
hardware.

## Remaining evidence

Keep the [installed checks](4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md)
separate. [t039](../plans/queue-14-native-wm-and-shell-product.md#t039)
still needs a signed installed reference session with distinct peer
identities, retirement, inert input and successful recovery.
[t101](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)
needs the installed component visit and independent reference rollback.
[t081](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t081)
still needs installed visual and workload evidence. Virtual input
exercises software only. The earlier launcher startup failure and the
[guest flip stall](3v4qwldr-rare-qemu-native-page-flip-hard-stall-after-successful-unlock.md)
remain open.
