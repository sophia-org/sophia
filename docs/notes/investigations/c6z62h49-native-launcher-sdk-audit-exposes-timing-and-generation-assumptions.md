---
id: c6z62h49
date: 2026-09-27
kind: investigation
status: investigating
tags: [investigation, shell, 9p]
---
# Native launcher SDK audit exposes timing and generation assumptions

## Question

Can the extracted C SDK implement native launcher lifecycle authority using
only its pinned contract? Its author reported thirteen gaps. A read-only trace
through production owners and existing tests found incorrect assumptions about
permit time, generation ownership and acknowledgement order.

## Evidence

The trace uses Sophia `e4f9abcc` (production code unchanged from the `987cfd39`
integration base). Claude's survey reported all thirteen items; the director
cross-checked grant timing, interaction generation, Accept eligibility, close
settlement and the existing file-wire acknowledgement-before-activation test.
This is source/test inspection, not a new physical or latency run.

- `crates/sophia-session/src/live_session/metadata_shell/content/native_service.rs`
  samples elapsed time at line 108, before servicing incoming content, then
  grants demands at lines 141–146 using that sample. Candidate owner
  `crates/sophia-runtime/src/shell_content/candidates.rs` computes its deadline
  from that time and echoes the lifetime without an issue timestamp. Expired
  permit use propagates Stale and terminates the component.
- That Session service supplies `interaction_generation: 1` at line 118.
  Runtime fixtures may supply other values; those values are not production
  protocol authority. Facts and interaction generations are checked again when
  pending native work is taken for renderer submission; a mismatch there
  propagates an owner error rather than producing a Rejected outcome.
- `crates/sophia-runtime/src/shell_transport/native_launcher/control/activation.rs`
  checks that an Accept receipt is unattempted and within its deadline, without
  requiring it to be unacknowledged. `control.rs` retains acknowledged Accept
  receipts. `crates/sophia-runtime/tests/shell_native_launcher_files.rs` already
  submits an ack before activating the same event.
- `crates/sophia-runtime/src/shell_content/candidates/native_close.rs` cancels
  unsubmitted work but retains submitted renderer obligations. Session's
  `native_service/closing.rs` invalidates allocations after old pixels are gone.

## Finding and resolution

Sophia clarification commit `436fb1ac` changes the KDL comments and lifecycle
document, with no field-layout or runtime change. C SDK `3e34a6d` pins those
inputs. The trace also established:

| Area | Current production behavior |
| --- | --- |
| Catalog | One generation-1 publication per grant; an opening cannot adopt a republished generation. |
| Keyboard activation | Ack order and disposition do not themselves determine eligibility; each Accept permits one attempt. |
| Pointer activation | Uses the Action event ID and visible row slot, current focus/revision and the action ledger. |
| Action kind 3 | Cancellation, with no ack obligation. |
| Input deadlines | Host CLOCK_MONOTONIC; overdue input or held Enter closes the opening with reason 6. |
| Close | Immediately disarms focus/input; allocations, submitted candidates and resources settle separately. |
| Admitted activation | Disarms focus, then Session closes the opening; it does not prove application startup. |
| Bounds and IDs | Demand and candidate IDs increase within their owner; allocation request IDs increase; transactions need only be nonzero. |
| Demand reason | Withdrawal (3) takes priority; 1/2 are dirty or animation work and behave alike. |

Neither receipt-plus-TTL nor enqueue-plus-TTL guarantees permit validity at
server ingest. The server sample can precede ingestion, and transport or
scheduling delay has no protocol bound. A client margin is advisory. A client
also cannot eliminate facts-generation races merely by fetching the newest
announcement. These are current behavior limits, not SDK implementation defects.

## Validation and remaining work

The clarification awaits a second trace review and the updated SDK gates.
Native lifecycle implementation proceeds from pinned normative rules, with no
claim that advisory timing prevents revocation. Add production Session coverage
for its fixed interaction generation; current runtime fixtures alone do not
pin it. The C convenience path remains keyboard-only until pointer activation
has its own integration evidence.

The permit timestamp/failure policy and stale-generation renderer handoff belong
with t262's existing role-outcome consistency decision. This audit does not
promote that planning task or silently change server behavior. t263 and t252
remain open in [the task file](../../../todo.md).

## Connections

- [SDK plan](../plans/9cd1ie0x-publish-independent-sophia-client-libraries.md)
  owns extraction and consumer adoption.
- [Shell file contract](../../sophia-shell-files.md) owns the clarified rules.
- [Extraction checkpoint](../milestones/i7pfnyzy-desktop-sdk-extraction-checkpoint-before-application-adoption.md)
  records tested SDK slices and their remaining limits.

## Typing during launcher startup

On 2026-12-31, a software guest based on `niltempus-1bd464f84e2aad54240b`
sent a letter about 60 ms after the opener. The previously focused window
received the letter on three of 15 openings with one launcher and one of
15 with another. Each client had one run. These results establish that
both clients can encounter the problem. They do not compare their speeds
or establish where in the routing path the problem occurs.

[Launcher focus](../../sophia-shell-files.md) requires an actual presentation.
The interval between acceptance and presentation led to a
[controlled check](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t548).
The trial predates the native namespace package on Crunch. Its evidence is
in `~/.local/state/sophia/development-evidence/launcher-trial-20261231/` on
Crunch, with SHA256SUMS digest
`4aa6ceb2e46ef3592e26a21a8f2e7419f489b259141fb9a103f55f78ffd869b6`.

### Acceptance and the first focus

At `e612a381b`, the deterministic Session test accepted an opening and
sent key 30 while the picker was still unavailable. Surface 13, the
previously focused application, received the press. At `c07499425`, the
same route delivered nothing to either side. The tests also held the
first picture back and separately withheld focus after presentation.
The replacement test checked the close at the ten-second limit before
pixel removal, which needs a native display in that fixture.

### Disposable guests

Crunch built both fixes as `sophia-pull-popout` with the pins of
`niltempus-2e57c3b729ff51fb59a3`. Each launcher ran in its own KVM guest
with scripted input and software rendering. These are failures among the
same 39 input checks per run.

| Launcher | Released `6b4d68c4a` | First fix `c07499425` | Renewal fix `7cfaba598` |
| --- | ---: | ---: | ---: |
| Packaged launcher (Bemenu) | 9 | 0 | 0 |
| Development launcher (Konche) | 9 | 0 | 0 |

The original baseline scoring reported nine and seven failures. Applying
the updated input checks to those recordings gave nine for each launcher.
Both first-fix guests passed the input checks but failed teardown with
three tasks left. The final harness stops its own helpers and checks for
clean shutdown. Both final runs drained the login group and powered down.

For each launcher, the harness sent 20 letters after the acceptance log
in the first run and 19 in the final run. None reached the old window.
In the final Bemenu run, two letters sent 19 and 31 ms after the shortcut
did reach the window before the acceptance log arrived at 53 and 46 ms
respectively. The log can lag acceptance. The deterministic test above
establishes the route on either side of the actual decision.

The held key and Escape stayed private. The menu still opened and matched
the control with only a fresh `p` typed. A click reached the window. Typing
resumed after dismissal, unlock and expiry. The guests did not timestamp
focus, force a later stall, switch seats or exercise physical devices.

| Commit | SHA256 of the Sophia binary |
| --- | --- |
| `c07499425` | `b72aa33a24bb40e0c96f7d8c7377dc0a3bf321b91842493e046408f391667943` |
| `7cfaba598` | `882a6588f22793a327c3dc693cc010f0bee81f0d6d831f676bc370bb79fa397a` |

Crunch retains the recordings under `~/.local/state/sophia/development-evidence/`.

| Directory | SHA256 of `SHA256SUMS` |
| --- | --- |
| `t548-early-keys-20261231-baseline-2` | `e3791712658143696618f649ea1583988193874368a6ade4d0275981fc5e4e52` |
| `t548-c07499425-guests` | `bcc28a18ae8c6abbe25bcc8de8c66c8bd07b0aa4ccb707ae026f996f4c2fecb7` |
| `t548-7cfaba598-guests` | `e30dac8a47b6f0c2db2727edc485db207a6a3082b74e12f83d10e1ef42fbb021` |

### Losing focus on a later picture

A second picture was ready to display when the launcher acknowledged
a text edit. That picture still showed the previous revision. On display
it invalidated the old focus and could not receive a new one. The
acknowledgement left no input waiting to time out.

A Linux Session test on `c07499425` serviced that opening every 100 ms.
After 5.066 seconds the launcher was still connected without focus and
typing was still blocked. A separate control with a full queue lost its
connection after 2.024 seconds. The wire reported `queue_full`.

At `7cfaba598`, Session starts a five-second wait when a later picture
loses focus. The test advances the clock to one nanosecond before the
limit, then to the limit. Expiry closes only the matching opening and
returns new typing to the application. Another test restores focus with
a third picture before the deadline. A fresh opening after expiry gets
its own clock.

The Mini retains the test-only patch against `c07499425` and its failing
run in `~/.local/state/sophia/t548-p5/` as `repaint-reproduction.patch`
and `renew-red4.log`. The patch recreates tree
`0c689e48e0d12428adf0f3be4928ee342f723f27`. All 56 focused Session tests
and strict Clippy for Engine and Session passed on x86-64 Linux. The
vendored portal client still warned about its use of `fetch_update`.
To repeat the tests, run

```sh
cargo test --locked --offline -p sophia-session --lib --features native-session -- \
  reconnect_tests::picker reconnect_tests::coordination launcher_input_routing \
  session_lock_route_tests session_question_route_tests
```

### No launcher in the profile

The desktop with a bar and no launcher used to accept an opening that no
component could answer. The guest lost keystrokes for about five seconds
before the request expired. At `8b8e8fd0c` Session checks the launch plans
before accepting. It reports `open_refused` with cause `unavailable` and
leaves the application’s keyboard and repeat state alone. A selected
launcher can still be starting or restarting. It keeps the original
bounded wait, including when its executable is missing.

The [keyboard regression](../../../crates/sophia-session/tests/support/component_reconnect/picker_keyboard.rs)
failed on `70bf517f6`. It checks the repeat due after refusal, then the
release and the next key pair. The control checks that a configured
launcher without a first connection still suppresses the repeat and the
next key pair. Both cases passed in 57 focused Linux tests with the
pointer extension enabled and again with it disabled. These tests use a
supplied component selection and exercise the catalog and keyboard route.

### Linux integration check

On 2026-12-31 the offline `cargo xtask check` on Bean passed at
`e1c76ea2e941df8cc5ca9544b5d9a702888f7f61`, tree
`0f160de96f25fd60f38baa7102230c2e8d8ae536`. The 1,028 test groups
reported 12,251 passes, zero failures and 419 ignored tests. The merge
kept the executable sources of the two final guest runs. The gate had no
physical scanout device. The Mini holds the log at
`~/.local/state/sophia/t548-p5/gate-e1c76ea2e/gate.log`, SHA-256
`0bc4303131fdd0b58a1f7efb14ef95fdd443287f8d2713b392bd69f0ec487229`.

## Public launcher clients

On 2026-12-31 the [C SDK](https://github.com/sophia-org/sophia-desktop-sdk-c/commit/eb74b371e0603c188ad29ec7504cab5147739650)
and [Rust SDK](https://github.com/sophia-org/sophia-desktop-sdk-rs/commit/141d86edfbf70ad680772233967fb082f265b639)
served the same [revision 19 launcher profile](../../sophia-shell-pull-v1.md#reopening-a-launcher).
The C client uses the existing panel pointer for the mutually exclusive
launcher role. The public client and session structures kept their sizes.

### Independent clients

Both clients passed 25 of 25 cases on Crunch against a scripted peer.
The C build consumed the installed SDK. The Rust build used an empty Cargo
home and pinned the public revision. Reopening while a loan is outstanding
must wait for settlement. A changed output, scale or topology requires a
fresh launch. The Mini holds the transcript in
`~/.local/state/sophia/launcher-sdk/public-check/eb74b371e-141d86edf/last.log`,
SHA-256 `fef78ce09266a7e4a86c468533c3528a55b9d4780b91ed6114996357eb186849`.

The first Sophia import at `aa351aae3` exposed a difference between the
installed SDK and six test builds. The latter compiled selected modules
and omitted the launcher code in `native_session`. Two Runtime tests
failed at link time before they could exercise their peers. Adding that
module to each list in `e4eccdbcf` restored the builds. The Linux recheck
passed 450 Runtime library tests with 35 ignored, the four related Runtime
test programs and five Session cases. The Mini holds
`~/.local/state/sophia/w3p7-focus-e4eccdbcf/harness.log`, SHA-256
`43592a51f580764acaccd15eaebeb11d5b41e0ab34b438f77261ebfef4feb131`.

### Protected launch and replacement

The C peer built against the installed SDK passed
`direct_launcher_logs_out_then_a_fault_kills_its_replacement` on all four
Mini QEMU boots at `aa351aae3`. The leaves and parent drained. Substituting
the wrong peer failed the control. These checks cover the process and
grant lifecycle. They have no display. The Mini holds
`~/.local/state/sophia/launcher-sdk/session-peer/guest-aa351aae3/proof`,
SHA-256 `ec7394f85b5e164890c533a65bbd4e022928688dca2ce55bf854f4d209756d00`.

### Desktop clients

The public Konche revision `f9cb2eb28` used Quickshell `adb4e780b` with
C SDK `eb74b371e` for both roles. The store path from the published source
matched the guest build. Three desktop runs passed on Sophia `6b4d68c4a`.
On `7cfaba598` the Konche launcher and the Bemenu control each passed
39 typing checks. The guests used injected keys. Crunch holds the runs in
`~/.local/state/sophia/development-evidence/konche-launcher-published-guests`.
The SHA-256 of `SHA256SUMS` is
`f04debc74b16aed193d28aec515d2be0c685dd986d902c9430153a3b9612ad64`.

The [desktop exit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t550)
required the selected Niltempus package with the matched Sophia
and SDK revisions. The guest comparison cannot establish an installed login.

### A desktop that drew but failed at logout

In Crunch guest `162542` on `2103dd887`, the bar and launcher exited
successfully but Sophia exited with status 1. Session reported 143 native
submissions, 142 retirements, zero submit and retire failures, no frame
in flight and no cleanup pending. The three counters in the retirement
error were all zero. The missing evidence was `native_nonzero_exports`.
At least one window had existed, so Session required a lit pixel.

All three full-frame reads returned black. Only 73.5 ms separated the
first read and the last. Later screenshots show a desktop. The log
cannot establish whether the startup fade caused the black samples.
The [earlier startup failure](../sources/2026-08/legacy-active-0464-the-pixel-proof-was-spent-before-there-were-any-pixels-to-prove.md)
used up the attempts on frames without layers. The current renderer
skips those frames. Its sampling code and the Session completion checks
were unchanged between `6b4d68c4a` and this run.

Keep this run as a failed logout. A repeat needs to distinguish a missed
sample from an actual failure to retire a frame. Crunch holds
`~/dev/tmp-konche/rel/out/162542/console`, SHA-256
`9e52d5ec13841bc4a99be2eded26c42da305d7b7a02c555aa20c8dfc136b96fa`.

At `70bf517f6` Session checks retirement separately from pixel evidence.
A normal interactive session can now end cleanly after black samples.
The count stays zero. A runtime limit alone asks for no pixel proof.
A run that requests proof and had a window still needs a lit sample over
the session. With a steady topology it also needs one on a current head.
Pending cleanup, unretired ownership and failed submissions still fail
the logout check in either mode.

The original 143 submissions, 142 retirements and 145 export attempts
are the control in the [Session tests](../../../crates/sophia-session/tests/support/native_session_evidence.rs).
The 145 attempts count exports, separately from the three pixel reads.
For desktop acceptance, check the displayed picture independently of
the exit code. The guest evidence on Crunch is in
`~/.local/state/sophia/development-evidence/t547-logout-proof-162542`.
Its corrected manifest `SHA256SUMS-2` has SHA-256
`0999720019a8e639a3c3890995cdf97e7971c1f95e698bec6487be226c42446b`.

### Package and controls on 2026-12-31

The package at `3816122f8` used Sophia `facd70285`, Konche `f9cb2eb`,
C SDK `eb74b371e` and Rust SDK `141d86edf`. It passed 35 normal checks,
three desktop runs and 39 typing checks with each launcher. All eleven
guests drained their login groups and powered down. Two negative cases
lost typing for 5.27 seconds. One lacked a launcher entry and the other
named a missing executable. Crunch holds the 177 files in
`~/.local/state/sophia/development-evidence/t550-package-3816122f8`.
The SHA-256 of `SHA256SUMS` is
`7f9cd19ffeede8d37a20360bc4eaaf7f53f5579eadbc80f58d307b3771b661ff`.

Replacing Sophia with `8b8e8fd0c` in the guest gave an immediate
`open_refused` with cause `unavailable` and no lost letter when the
profile omitted the launcher. A selected executable that could not
start still held keys for 5.27 seconds.

Two repeats of the logout drive at `70bf517f6` obtained lit samples.
A separate control forced all three samples black. With the same black
bar, `facd70285` failed after draining and `70bf517f6` exited cleanly
with zero nonzero exports. Requesting `--direct-overlay-proof` on the
latter still failed for lack of a lit sample. These substitutions test
the two fixes separately. The final packaged login still needs its own
check.

### Konche in both roles on Niltempus master

On 2026-12-31 Niltempus advanced from `dbe11cacc` to signed
`931b0d4cb97f7d3a14e5844357ae9a7a7340ddf2`. Release
`niltempus-b629c4c2a77c0b78cbf5` pins Sophia `164a19669`, Konche
`985dd2fe1`, Quickshell `397b0c089`, the focus client `3c7a5ab4e` and
the public C and Rust SDKs `eb74b371e` and `141d86edf` for Sophia.
Konche uses that C revision. Hagia keeps its own C pin `331c4aa5a`.
The desktop executable has SHA-256
`18b67db310f4f2995f774bd72e170efb71a421baf47ee40e8e0a68a9531323e8`.

The package matched all 95 installed checksums and all nine reviewed
client digests. The registered hashes and sizes matched all 292 paths
in Konche's closure. The desktop closure contained 322 paths, with no
Lom, Bemenu or Bubblewrap. The bar and launcher use the same Quickshell
build in separate processes with separate grants. The profile kept the
previous grants. Niltempus rejected stale clients in paths, symlinks,
profile selections and closure entries. Both projects remain available
separately. The repository check still found `HAGIA_POLICY_CHECKPOINT`
in `tools/puredarwin/session.py` at both the parent and the new tip.

Nine disposable guests ran the package on a 1280 × 800 virtual display
with injected input. Three desktop drives passed. In the launcher,
typing `gam` left Gamma Terminal as the only match and `gamzz` left
no matches. Enter and a click each launched the selection. Escape and
closing a started application returned typing to the previous window.
The click and Enter screenshots were identical. The console in
`desktop/174909` records the click activation, the process start for
transaction 2 and admission of surface 8388620.

| Guest profile | Observation |
| --- | --- |
| Both Konche roles | 35 checks passed. Killing the launcher open or closed renewed its connection and grant. Killing the bar kept the launcher usable. Both processes survived lock and unlock. |
| No launcher selected | Six checks passed. One immediate refusal and no lost letter. |
| No bar selected | Six checks passed. |
| No service grants on the bar | Seven checks passed. |
| Programs swapped between roles | Four checks passed. Session refused the swap. |
| Launcher selected but executable absent | Four checks passed. The immediate typing check failed. The selected role had 5.27 seconds to restart and letters during that interval were lost. |

The last result reproduces the bounded wait for a configured role.
Two additional typing guests used `niltempus-2e57c3b729ff51fb59a3` with this
package's Sophia and, for the Konche run, its launcher. Konche and
the Bemenu control each passed 39 checks. All eleven guests returned
status zero, drained the login group and powered down. The 184 files
on Crunch are in
`~/.local/state/sophia/development-evidence/t550-package-931b0d4cb`.
The SHA-256 of `SHA256SUMS` is
`fe2b27fd96578f5e95eeed953ee4a7b0915dac4a375670d3672c82a003a88d29`.

The sealed README predates publication. A subsequent read of the
remote master confirmed the four commits through `931b0d4cb`.

### Retrying a cancelled bar frame

A wake for an unrelated event could restart a full second of waiting.
Quickshell `397b0c089` limits the next wait to the remaining retry
interval. A due retry gets one immediate turn. A locked guest with a
clock change at the minute boundary supplied enough cancellations to
measure this. The drive and the 1.1 second limit were fixed in advance.

| Konche | Cancelled frames | Retries before unlock | Delays | Over the limit |
| --- | ---: | ---: | ---: | ---: |
| `f9cb2eb` | 15 | 14 | 1.141–1.312 s | 14 |
| `985dd2f` | 18 | 17 | 0.993–1.008 s | 0 |

Untimed rows inherit the preceding timestamp and can be off by 80 ms.
The first correct picture after unlocking took 1.233 s and 0.808 s
respectively, one observation each. The earlier six-lock drives saw
three old retries and one new retry. A further old run saw no
cancellations. The two minute-boundary runs replaced five planned
drives. All five completed guests are retained alongside the logout
and launcher controls in
`~/.local/state/sophia/development-evidence/t550-logout-launcher-retry-20261231`
on Crunch. The SHA-256 of `SHA256SUMS` is
`92f76616b4c75306f42ea34c553c185c1ebd936903015c08bbd6f3535ae3c382`.

These results cover the [launcher integration](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t550).
The [installed login](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#t547)
still needs the operator's keyboard, monitors, GPU and rollback check.
