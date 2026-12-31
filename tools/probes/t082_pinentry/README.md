# t082 dummy pinentry probe

This is a diagnostic, not a pinentry repair or a replacement GPG pinentry.
The first delivery isolates the native completion boundary. Floating/dialog
hints and UTF-8 encoding remain separate work. No Sophia runtime code changes
are required for this probe.

## Build and check

`build.py` verifies the archived crate hashes, extracts private copies and
builds baseline and instrumented binaries with the same registry dependency
versions. It refuses an existing output directory. The generated projects have
their own Cargo workspaces; they never patch the Cargo registry cache or this
repository's workspace. Only the instrumented copy receives tracing hooks.

From the main Sophia checkout, the reproducible build is:

```sh
python3 -B tools/probes/t082_pinentry/build.py \
  --sources .artifacts/pinentry-egui-20260912/sources \
  --output .artifacts/t082-probe-v8
python3 -B tools/probes/t082_pinentry/test_probe.py
```

The prepared bundle already exists at that path on this host. For a new build,
choose an unused output directory and deliberately retarget `capture.sh`.
`--target DIR` can reuse a Cargo build cache. Builds default to offline operation;
any missing locked dependencies must be fetched explicitly before retrying.
`identity.json` records archive hashes, generator hashes, generated Rust/manifest
hashes, source base commit and both executable hashes. Generator hashes, rather
than the base commit alone, identify an uncommitted diagnostic build.

The six upstream in-memory UI tests can be run with `cargo test --locked --release
--bin pinentry-egui` from the generated instrumented project. They test egui
controls, not native closure, Present feedback or GPG integration. Harness tests
compile the real trace helper against a stand-in process; they do not open a GUI.

## Operator capture

The first physical run exposed a session-fatal peer-write classification gap.
The peer-write and destroy repairs are now installed. The capture pins verified
release `0.1.0-702efef161dd`, which contains both and the initial t077 recovery.
No installation or sudo is needed for this run. The manifest, release checksums
and generated wrapper syntax have been checked against this installed build.
An exact pin keeps the specimen reproducible; if that release is removed,
verify and deliberately retarget rather than accepting an arbitrary newer build.
Installation is not physical acceptance: the attended dummy run remains needed.

End the old desktop normally. From a local VT, as the ordinary user, run:

```sh
/tmp/sophia-pinentry-trace/capture.sh
```

The capture command takes no arguments and needs no sudo. It verifies the exact
release manifest and checksums, copies the session wrapper into its private
capture directory and checks all shell syntax before supervision. It never edits
installed release files, the user's profile, installed pinentry or GPG config.
The exact packaged Hagia/Narthex binaries are used with the existing desktop
profile. Source checks in `prepare.py` refuse an unexpected wrapper.

A normal interactive terminal and one instrumented dummy prompt start automatically.
Type only the public word `test`, then press Enter once. The fixed launcher selects
`--case instrumented-enter`; `runner.py --case full` retains the six-case baseline
and instrumented matrix for separately chosen runs. Each case uses a fresh process
and a direct `SETDESC/GETPIN/BYE` exchange. Inherited Wayland endpoints are removed.
No real GPG operation is involved.

Stay on the same VT during a specimen. Each process has a 60-second total limit;
instrumented submission also starts a 15-second limit. The baseline has no submit
telemetry, so only its total limit can be enforced. Later frames/heartbeats never
refresh deadlines. Timeout sends TERM, then KILL after one second if necessary,
only to the exact child created by the harness. Timeout cleanup is explicitly
recorded and must not be mistaken for normal window closure.

Verify ordinary typing and focus in the terminal. After this single specimen finishes or its watchdog cleans it up, use
Ctrl+Alt+Delete for normal logout. Do not switch VTs during the specimen. Ctrl+Alt+Backspace remains the existing independent emergency
input guard. A controlled capture does not prove that emergency recovery works
unless the operator actually exercises and records it.

## Evidence and interpretation

The trace uses a dedicated inherited nonblocking pipe, not stdout or stderr.
Each write is below PIPE_BUF; simultaneous writer records cannot interleave.
At most 65,536 ordinary records are emitted, plus heartbeat/exit diagnostics.
The independent 100-ms heartbeat reports accumulated drops even when the GUI
thread is stuck. Missing sequence IDs, invalid records, overflow, or absent
heartbeat/exit evidence make the result inconclusive. A fresh heartbeat confirms
a recent prefix of the trace, not events after that heartbeat or after cleanup.

Markers name channel send, close enqueue, paint, swap, viewport handling, close
observation/acceptance, event-loop exit/return, native return and protocol writes.
They contain timestamps, sequence IDs, PID/thread ID, numeric status and the
actual X11 window handle, never entered data or password length. The harness
validates the dummy response in memory and retains only its outcome. Arbitrary
child stderr is discarded, with only a presence flag retained. Session logs use
existing protocol metadata and redacted input diagnostics; there is no global
trace-level logging or process-memory inspection.

```sh
python3 -B /tmp/sophia-pinentry-trace/analyze.py /tmp/sophia-pinentry-trace/run.XXXXXX
```

`response_after_submit_ms` measures harness receipt times, not the exact client
execution interval. Per-case `summary.json` and `stages.jsonl` distinguish observed incomplete calls,
missing later transitions, protocol failure and harness cleanup. The analysis is
not a root-cause verdict. Correlate the probe's explicit PID/XID with the session
trace; do not infer application identity from surface ordering. Require an
explicit surface/client mapping before attributing input or Present records.
`session_present` denotes retirement, not receipt of an incoming Present.
Feedback routing is not proof of client consumption. If the baseline or traced
specimen does not reproduce, record that fact and keep t082 open.

After a physical run, retain its release identity and ordered timeline in the
linked investigation, identify the first missing transition and propose the
repair against that evidence. No live capture or GUI repair is claimed by the
offline tests in this directory.

### Shutdown trace (introduced in v6)

The private patches additionally cover locked winit 0.30.12 and x11rb 0.13.2;
their archives are copied into the source archive directory from Cargo's cache
and verified against the checksums in the original pinentry lockfile. No cache
source is modified. The earlier v5 build remains immutable and is not selected.

Markers bracket autosave, the minimized-state query, save_and_destroy, saving,
app on_exit, painter destruction and explicit drop of the taken running state.
The explicit drop occurs where that local previously left scope. Winit markers
bracket the existing Window::drop body and destroy_window call. The body-return
marker is **before automatic field destruction**, not proof that the entire
Window value has finished dropping. The outer running-drop marker covers that
larger interval.

Existing XPending, XCB flush, reply wait, checked-request wait and event wait
calls are bracketed. No flush, sync, event injection or exit is added. A request
call returning does not prove bytes reached the server; a flush returning does
not prove the server processed DestroyWindow. Correlate the actual XID with the
authority's dispatch trace. A wait marker describes an observed call interval,
not proof that its underlying call blocked for the entire interval.

Window-event kinds are fixed numeric categories: 0 other, 1 Destroyed,
2 CloseRequested, 3 RedrawRequested. A separate boolean records whether running
state still exists; the Exit-producing branch has its own marker. No event
payload is logged.

Connection IDs are bounded per-thread opaque ordinals (1..16), not addresses or
globally stable X client identities. Pointer reuse can reuse an ordinal; correlate
within an observed connection lifetime, not across reconnects. Zero means overflow
and makes the capture inconclusive. Reply and checked-request markers carry the
request sequence; analysis matches thread, connection and sequence independently.
All open spans remain in the summary rather than hiding outer teardown behind
a nested reply wait. Unmatched spans and absence of later events remain
observations, not automatic diagnoses.

### Clipboard teardown (v8)

The bundle now also patches checksum-verified arboard 3.6.1. Its hidden window
is identified separately from the GUI window. Markers bracket clipboard-lock
acquisition, clipboard-manager handoff, the existing destroy and flush, and
the worker join. The worker records the DestroyNotify window it actually reads.
No clipboard data is traced. No wakeup, flush or timeout is added inside arboard.
V7 failed the strict lock-identity check and is not a usable bundle. V8 pins the
private crate's broad Windows dependency range to the original lock's 0.60.2,
preventing path-patch resolution from choosing 0.52.0 instead; Linux behavior
and the full original package/version set are preserved.

The standalone `clipboard-probe` executable constructs and drops the same
patched arboard library without reading or setting clipboard data. Run it only
through the isolated fixture, never directly against the operator's DISPLAY:

```sh
cargo build --release -p sophia-linux-peer --example namespace_check
python3 -B tools/probes/t082_pinentry/clipboard_check.py \
  --namespace-check "$PWD/target/release/examples/namespace_check" \
  --host .artifacts/t082-clipboard-v1/fresh-after/host \
  --bundle .artifacts/t082-probe-v8 \
  --output /tmp/t082-clipboard-result
```

The output directory must be new. Sophia provides private network, /tmp,
device and process namespaces, with DISPLAY=:99 naming only the fixture's socket.
The host is the software-only production XServerFrontend example, not a full
Sophia session. No graphics device, VT, user clipboard, GPG or compositor is used.
The client has a five-second deadline, and the entire namespace a 15-second
deadline. Only fixture processes are cleaned up.

PASS requires exactly one matching hidden-window notification followed by one
successful join return, drop completion and clean exit, with no missing/duplicate
trace records. Timeout, absent notification, wrong XID, reordered evidence,
failed exit or absent fixture report returns nonzero. Reports preserve host,
client, fixture and parser hashes. A caller-supplied host path is not itself
proof of a source revision: retain its build source and commit separately.

For host rebuilds, export the intended source revision into a private directory,
add the unchanged `crates/sophia-x-authority/examples/x11_conformance_host.rs`
from the conformance fixture if the historical revision predates it, and build
`cargo build --offline --locked -p sophia-x-authority --example x11_conformance_host`.
Use a NEW CARGO_TARGET_DIR for EACH exported revision. A shared target reused
with historical git-archive timestamps yielded a stale included-source library
in the initial comparison. The fresh after-host contains destroy_window_subtree;
the invalid shared-target after-host did not. Never treat the latter's failure
as evidence about the repaired revision.

Retained final fixture results:
`.artifacts/t082-validation/clipboard-final-before` (1a59ab8c, FAIL at join)
and `clipboard-final-after` (fresh d9c49d85, PASS).
This proves the library failure/recovery, not that arboard was the destructor
blocked in the original full-GUI specimen. V8's GUI markers are for establishing
that identity or observing full-GUI recovery.

Capture run.0WbZgV still used the historical 1a59ab8c pin and reached
clipboard_join_enter without a return in the full GUI. It did not test the newly
installed server. The fixed capture has since been retargeted to verified
702efef161dd (manifest, checksums and destroy-repair ancestry checked).
The next run tests full-GUI recovery on that repaired release. No install or
native launch is performed by retargeting.


## Uninstrumented production acceptance

`capture.sh --production /absolute/candidate.json` selects the separate production
path. No v8 patch, trace pipe, GPG call, injected input or inspection feature is
used. The manifest must carry schema 1, an absolute executable `binary_path`,
SHA-256 `sha256`, full `source_commit`, and `instrumented: false`. Preparation
verifies and snapshots the binary; the runner checks its hash before each case.
`EGUI_INSPECTION`, T082 tracing variables and Wayland endpoints are removed from
the child environment. The installed Sophia release remains explicitly pinned.
Existing instrumented bundles and captures are unchanged.

The foreground matrix requires an attended terminal. Nine cases cover Enter,
OK, Cancel, Escape, normal WM close, Unicode `café🔑%`, CONFIRM OK/Cancel, and
three consecutive GETPIN/CONFIRM/GETPIN dialogs in one process. Use only the
printed public dummy value, never a password. Each dialog has a 60-second
response budget; setup and final exit are independently bounded. Cleanup targets
only the owned child. After each process exits, answer one observation at a time
in the terminal: actual requested action, floating placement, and Unicode label
rendering for the Unicode case. Missing observations do not count as acceptance.

The independent byte decoder concatenates Assuan D records and decodes percent
escapes without treating UTF-8 bytes as code points. See GNU's
[Assuan server responses](https://www.gnupg.org/documentation/manuals/assuan/Server-responses.html).
Raw response data and stderr contents are never written to capture files.
Cancellation requires an error with no data; CONFIRM success requires OK with no
data. GETINFO checks the actual process PID. BYE, exit status and lack of harness
termination must agree before protocol success is recorded.

`production/production-report.json` retains exact candidate/server identity,
per-case results and unexecuted cases. `action_acceptance` and
`placement_acceptance` are separate; overall acceptance requires both plus the
Unicode label observation. Placement is operator-observed behavior, not proof of a policy decision.
A bounded read-only xwininfo/xprop observer separately matches `_NET_WM_PID`
to the owned process and records the exact live XID, Dialog type and absent
WM_TRANSIENT_FOR. Wait for the live-hints message before acting. Missing hints
fail overall acceptance; a parser fixture is not live evidence. Standalone
unparented dialogs are the scope, not fabricated transient-parent support. No submission-to-exit latency is invented:
command-to-response time includes the operator's typing. This matrix does not
replace t077 recovery acceptance or real signing acceptance.

Offline verification: `python3 -B -m unittest discover -s tools/probes/t082_pinentry`.
Fake clients establish harness behavior only, never native acceptance.


For the currently requested existing-desktop run, use the separately materialized
`/tmp/sophia-pinentry-trace/accept-production.sh` from an ordinary foreground
terminal. **Do not log out or start another Sophia session.** This calls
`foreground.py`, which preserves the operator terminal's DISPLAY/XAUTHORITY,
passively reads the exact listener inode in `/proc/net/unix`, matches a unique
owned `/proc/PID/fd` holder, and checks the running executable path/hash
against the pinned installed release. Listener ownership and process starttime
are rechecked after hashing. Missing, ambiguous, inaccessible or changed evidence
fails closed. No socket is constructed or connected in preflight. It records
`running-server.json` beside
the copied manifest. It clears inherited opt-ins before executing the matrix.
It launches no session supervisor and returns to the same shell when finished.
The similarly named `capture-production.sh` is the separate VT/session capture
alternative and is not the command for this run.

The previous SO_PEERCRED preflight coincided with a fatal authority exit and is
retained only as incident evidence. The passive replacement is tested against
private filesystem fixtures, not the live desktop. Native acceptance remains
suspended pending containment; the materialized foreground launcher is disabled
until a newly authorized attended run. Application deployment alone is not
acceptance.
