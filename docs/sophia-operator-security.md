# Operator and agent security

**Private Linux trial for [t364](notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364).**
The [identity decision](notes/decisions/ko9z3np7-enroll-operator-and-agent-principals-under-local-control.md)
places credentials under local control. With `native-session`, Session's
`AuthenticatedSeat` verifies enrollment and each admission through Factotum
before issuing the [command and inspection streams](sophia-operator-files.md).
The lower-level grant owner takes a verified principal. Only the authenticated
owner can occupy the native control slot.

**Ordinary login issues no operator grants.** The trials supply the trusted
owner decisions, the protected launch or relay and the checkpoint custodian.
Production still needs their integration, trusted owner input, and physical
qualification of the display and stop. A [private remote verification](#remote-verification-while-locked)
can authenticate a human device while locked. Only the disposable
[offscreen trial](#remote-activity-under-lock) can then issue streams.
The [installed SSH check](#remote-application-over-ssh) drives a
headless application while Session keeps its simulated heads locked.
Remote-only login, hardware verification and
personal desktop input remain targets of these grants. The one exception on a
personal desktop is [access by key chord](#access-by-key-chord), which is no
operator grant: the person's chord switches it on, for listed native
applications, or with `reach="desktop"` for the whole desktop within
[its limits](#the-whole-desktop). The
[single-window grant](#window-input-approval) reaches one confined
X11 or native application in the [disposable installation](#single-window-input).
The [desktop approval](#desktop-approval) reaches the disposable
installation for [frame reads](#reading-a-disposable-desktop-frame)
and [input with or without frames](#acting-on-a-disposable-desktop).

**One exception since 2026-12-27.** An ordinary login can let one agent into
listed applications by a [key chord](#access-by-key-chord). That access is no
operator grant and shows no notice. Everything else on this page is unchanged.

## Disposable agent bridge

The [launcher](../tools/disposable_agent.py) creates a **new isolated
desktop per invocation**. It accepts one JSON request by default or a
bounded conversation with `--session`. No
listener, existing login, host clipboard, physical device, credentials
or vendor account is required. Only the test applications and the
external WM installed for the trial participate. Keep personal grants
disabled. A caller cannot use a window from one run in
another.

Use the [installation below](#disposable-desktop-check). The host
operator selects the trusted installation, WM, layout, allowed operations
and exact policy command names. Give a requesting tool only the JSON
input and result. When embedding this command, construct its argument
vector independently of the request. A process that can change the
launcher, installation or arguments can choose its own **disposable**
experiment. This mechanism makes no security claim against the host
account. Do not install it setuid.

For example, to read the disposable WM's redacted snapshot:

```sh
printf '%s\n' '{"op":"inspect"}' |
  "$dir/disposable_agent.py" --wm "$wm" --layout "$layout" --allow inspect
```

To give local development tools the same command, set `dir` and `wm`
to the absolute paths of the verified kit and WM release. Set `layout`
to the reviewed layout name. In Bash, install a private launcher once.

```bash
(
  set -euC
  umask 077
  agent="$HOME/.local/bin/sophia-agent"
  mkdir -p "$HOME/.local/bin"
  test -x "$dir/disposable_agent.py" && test -x "$wm" || exit 1
  printf '#!/bin/bash\nexec %q --wm %q --layout %q "$@"\n' \
    "$dir/disposable_agent.py" "$wm" "$layout" >"$agent"
  chmod 700 "$agent"
)
```

This refuses to overwrite an existing launcher. Keep the selected releases
installed until you replace it. The launcher stores no keys or permissions.
Use the same JSON and flags for both agents. For example, to check a build
with [one inspection and click](#inspecting-an-x11-application-before-acting),
send two lines to the same process. A client can read the first reply and
choose its click before sending the second line.

```sh
printf '%s\n' '{"op":"inspect"}' \
  '{"op":"input","events":[{"click":[20,20]}],"capture":true}' |
  "$HOME/.local/bin/sophia-agent" --session --x11 --application "$app" \
    --allow inspect --allow click --allow capture
```

By default send one UTF-8 JSON object, at most 32 KiB, then close input.
Every request includes `op`. Unknown or duplicate fields fail. Repeat
`--allow` for individual permissions. The default allows nothing.

| Operation | Required permission and additional fields | Result |
| --- | --- | --- |
| `commands` | `--allow commands` and one to eight reviewed `--command` names | Names verified against the 9P catalog. Session permits zero command submissions to the WM. |
| `invoke` | `--allow invoke` and a `command` string matching a reviewed `--command` | One committed action and a separate `focus_changed` observation from X11. |
| `inspect` | `--allow inspect` | One ready [inspection snapshot](sophia-wm-inspection.md) from the signed generation. |
| `input` | `events` array, with `--allow type`, `--allow click` or `--allow drag` for each kind used. Optional `"capture":true` requires `--x11 --application PATH --allow capture`. | Applied record count, synthetic origin, editor verification flag and, if requested, a separately approved screenshot. |
| `launch` | `--allow launch` | Start the registered `launchproof` once. Require a started process, a third surface and independent focus confirmation. |
| `scroll` | `--allow desktop-input --x11 --application PATH`, `at` and `delta` | One applied synthetic wheel step on the disposable output. |
| `capture` | `--allow capture` | One completed software frame, width, height and `ppm_base64` containing a binary P6 image. |
| `frames` | `--allow frames` | Two completed images with increasing serials in `frames`. Each has `serial`, `width`, `height` and `ppm_base64`. |
| `copy` | `--allow copy` | One UTF-8 `text` value from the native application. |
| `paste` | `--allow paste` and a nonempty UTF-8 `text` of at most 4096 bytes | Delivery confirmed by the native application. |

Launch, scroll and frames each use a fresh desktop and a separate
approval. Launch accepts no program name, arguments or environment.
The installed [launch witness](../tools/probes/operator_launch.c)
is fixed in the host's application catalog. Frames use the
[frame stream](sophia-desktop-files.md#frames) on one output and
topology. The two images together must fit in the 13,000,000-byte
binary reply including headers. With `--x11 --application PATH` a
static application may never supply a second frame. The reader then
times out without returning pixels. A larger serial need not mean that
pixels changed.

For example, send `{"op":"scroll","at":[640,360],"delta":[0,120]}`.
The confined peer gets [desktop input](sophia-desktop-files.md#input)
with account-level authority inside the disposable Session. This is
broader than a window click. Only enable it with a trusted peer. The
JSON operation sends one step to the sole focused application. Use
nonnegative integer output coordinates up to 4096 and either horizontal
or vertical ±120 with the other axis zero. The client uses the current
output identifiers once. A successful result confirms delivery to the
X connection. The application may ignore it. The input grant returns
no pixels or inspection.

The [native editor](../crates/sophia-session/examples/operator_native.rs)
and the [X11 editor](../tools/probes/operator_window.c) selected with
`--x11` accept 1–8 gestures totaling at most 16 transitions. Eight
characters use all 16. Each gesture has
one field. For example,
`{"op":"input","events":[{"type":"abc"},{"click":[5,10]},{"drag":[[12,34],[21,9]]}]}`.
Typing uses unmodified lowercase US letters, digits and spaces. Points
use signed local coordinates from −4096 to 4096. The ordinary target
and presentation checks still apply. A drag needs distinct endpoints.
Each press includes a release. Session checks each pending record
against the approved sequence, grant and window before committing it.
The application independently checks its text, click and drag counts
and marker displacement against the expected state.
Use synthetic content only. A digest of the expected state can appear in
the command line of a trial process and disclose short, guessable text.

For an input request the host can substitute a trusted executable with
`--application PATH`. Only the launcher selects the executable. It runs
inside the disposable sandbox without arguments. With `--x11` it must
present one ordinary, focused window, accept the requested events and
keep the window mapped through the grant. A focus change or second
window during control stops delivery. A native executable must implement
the trial's two-window `surface-v1` protocol. Only its second presented
window gets input. Session still checks each record and the complete
delivery journal. The response reports `editor_verified=false` because
only the supplied editors prove their final state to the launcher.

An X11 click can reach a mapped child that selects core button events
on the same connection. A drag follows the child that took the press,
even outside its bounds. The driver recomputes local coordinates and
checks the window instance and its ancestry at commit and cleanup.
Reusing an XID cannot redirect a release. Key delivery still requires
selection on the top-level window. Passive grabs still prevent input.
Use applications that select both press and release. For a left-button
drag the receiving window must also select motion. In Xlib use
`Button1MotionMask`, `ButtonMotionMask` or `PointerMotionMask`. An
application that handles drags on release alone can accept a click
and still refuse a drag. A refusal cannot undo a delivered press.

When input to a disposable X11 application fails, check the optional
`driver_cancelled` field. For example, the command can exit 1 with

```json
{"error":"refused_or_unconfirmed","driver_cancelled":"not_targetable"}
```

The owner reports a [terminal cancellation](sophia-driver-files.md#result)
for the current window and grant. The other possible values are
`protected`, `epoch_changed`, `grant_ended`, `target_retired`, `expired`
and `unavailable`. For `not_targetable`, check focus, event selection and
grabs. The cause applies to one transition. Earlier events may have
landed. Never replay the gesture automatically. Older kits, missing
permissions and unconfirmed deliveries can give only the generic error.

### Checking an X11 build

For a separate screenshot grant, use the same host-selected executable
with `--x11 --application`. For example, run

```sh
printf '%s\n' '{"op":"capture"}' |
  "$dir/disposable_agent.py" --wm "$wm" --layout "$layout" \
    --x11 --application "$app" --allow capture
```

Expect one ordinary, fully exposed and focused window. The response
contains the whole disposable output in `ppm_base64`. Check the pixel
content as well as `stopped=true` and exit status zero. A static build
can be recomposed after approval without another application redraw.
Use separate invocations to compare two builds at startup.

For a reliable first frame, wait for `Expose` and draw at the assigned
size. For a managed X11 window with a background pixel or pixmap,
the first software draw includes the background and any children
that became visible with the parent. A background alone does not
present the window. With a WM, X authority waits for placement before
publishing an [early core draw](notes/investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#t367).
The map background can cover that drawing. Check the assigned geometry
and redraw on exposure before comparing pixels.
A child mapped later can show its background over the current software
frame without a parent redraw. Repaint after a WM resize or a change
to the child layout. The [late-child check](notes/investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#t368)
excludes stale frames and DMA-BUF presentation.

To check the result of a click in the **same running X11 application**,
authorize both operations and request the screenshot explicitly.

```sh
printf '%s\n' '{"op":"input","events":[{"click":[20,20]}],"capture":true}' |
  "$dir/disposable_agent.py" --wm "$wm" --layout "$layout" \
    --x11 --application "$app" --allow click --allow capture
```

The simulated console reviews the focused window for input. After
delivery, Session ends that grant and waits for the input client to
verify closure and exit. A second confined client uses a fresh key
and a separate approval for one screenshot. Session checks the
original surface, application admission and focus across the handoff.
Session rejects a change in the focused surface or an additional
presented window during the handoff or capture. Its focus check uses
the Session seat. An application can clear its own X keyboard focus
without changing the seat's focused surface. Neither client gets the
other stream.

The image covers the **whole disposable output**. The check binds the
top-level surface and its admission. A child drawn by another X client
inside the same confined application can contribute pixels to that
surface. Use the screenshot to check visible state. It cannot establish
which client drew each pixel.

Require exit status zero, `stopped=true` on both the input result and
its nested `capture` object, and distinct `key` values. Check the
expected change in `capture.ppm_base64`. The frame can be unchanged
if the app ignored the click or has yet to repaint. A failed capture
can follow successful input. Never repeat the click automatically.

To run the [installed X11 tests](../tools/tests/x11_application_test.py)
from the checkout, set the installation, external WM and layout explicitly.

```sh
SOPHIA_OPERATOR_KIT="$dir" SOPHIA_OPERATOR_WM="$wm" SOPHIA_OPERATOR_LAYOUT="$layout" \
  python3 -B -m unittest tools/tests/x11_application_test.py
```

### Inspecting an X11 application before acting

Use `--session --x11 --application PATH` to choose an input sequence
after inspecting the running application. Allow `inspect` and at
least one of `click`, `drag` and `type`. Add `--allow capture` to permit
a screenshot after input. Use `--grants N` to allow one to five
cycles on the same application. The default is one. WM commands use
the separate conversation below.

1. Send `{"op":"inspect"}` within seven seconds. Each request is one
   UTF-8 JSON line of up to 4096 bytes including the newline.
2. Wait for the redacted 9P snapshot. Session checks that the only
   surface matches the focused target, including its generation.
   The reply has `stopped=false` because the desktop is still running.
   The inspection stream has already closed.
3. Within seven seconds send one `input` request, `{"op":"stop"}` or
   EOF. Stop and EOF finish without input. Only `"capture":true`
   requests the additional screenshot.
4. When the input reply has `stopped=false`, the desktop remains
   available. Within seven seconds request another inspection or
   stop. Never send consecutive input requests. The last allowed
   input closes the conversation automatically. The nested screenshot
   reports the end of its own grant.

Each role has a different supervised client. Within a run its key
stays fixed. Before the next approval the previous client verifies
that its old stream has closed. Every use requires fresh proof and
a new decision. The host checks every delivered transition against
the approved sequence and its grant. An intermediate reply can precede
a later failure. Require exit zero and a final `stopped=true` before
reporting successful cleanup.

This example clicks the center of an application whose test control
spans that point. The screenshot stays in memory.

```sh
python3 - "$dir/disposable_agent.py" "$wm" "$layout" "$app" <<'PY'
import json, subprocess, sys

client, wm, layout, app = sys.argv[1:]
cmd = [client, "--wm", wm, "--layout", layout, "--session", "--x11",
       "--application", app, "--allow", "inspect", "--allow", "click",
       "--allow", "capture"]
with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
    print('{"op":"inspect"}', file=p.stdin, flush=True)
    seen = json.loads(p.stdout.readline())
    scene = seen["snapshot"]["snapshot"]
    window, = scene["surfaces"]
    assert window["id"] == scene["outputs"][0]["focus"]
    rect = window["geometry"]
    point = [rect["width"] // 2, rect["height"] // 2]
    request = {"op": "input", "events": [{"click": point}], "capture": True}
    reply, _ = p.communicate(json.dumps(request) + "\n", timeout=25)
    if p.returncode:
        raise SystemExit("Input or capture unconfirmed")
result = json.loads(reply)
frame = result["capture"]
assert result["stopped"] and frame["stopped"] and result["applied"] == 2
assert len({seen["key"], result["key"], frame["key"]}) == 3
# Check the application's expected pixels in frame["ppm_base64"].
PY
```

The snapshot describes WM geometry. Window borders can make the
drawable smaller. Input coordinates are local to the window. Session
keeps the original admission and surface bound while the caller
chooses. An observed loss of focus, replacement or additional
presented window ends control. A repaint can change the contents of
the same surface without changing its identity. Check the result and
never replay an unconfirmed action. The runtime limit is ten seconds
per allowed cycle plus one second for the desktop.

### Keeping disposable application identities

By default each invocation makes fresh keys. The owner can instead keep
separate local identities for X11 application sessions. Install
[the enrollment tool](../tools/operator_enrollment.py) alongside the
launcher as shown below. Choose a new private directory on persistent
storage. For example, in Bash run

```sh
root="$HOME/.local/share/sophia-disposable-clients"
owner=("$dir/operator_enrollment.py" --root "$root")
trial="$dir/sophia-operator-trial"
"${owner[@]}" enroll codex --trial "$trial"
"${owner[@]}" enroll claude --trial "$trial"
"${owner[@]}" list
printf '%s\n' '{"op":"inspect"}' '{"op":"stop"}' |
  "$dir/disposable_agent.py" --wm "$wm" --layout "$layout" \
    --session --x11 --application "$app" --allow inspect --allow click \
    --enrollment-root "$root" --client codex
```

Use both enrollment arguments together. Choose them outside the JSON
request. Setting up a client provisions three keys and an empty store.
The default lifetime is 30 days. Use `--days 1` through `--days 90` at
enrollment to select another lifetime. Each role needs a separate first
approval when used. Every admission still requires a fresh proof, console
decision, exact review and indicator. A missing capture permission leaves
that signer disconnected. Restart preserves approved enrollment and
attempt numbers. There is no live stream, grant or pending action to resume.
The disposable console automates these decisions under the host's flags.

Each name has its own policy, receipt and lock. Two different clients can
run concurrently. Stop a client before revoking it. Run
`"${owner[@]}" revoke codex --trial "$trial"` to retire its roles and
remove their keys. A subsequent enrollment uses new keys and principals.
Revocation records retirement, removes keys and moves the store under
`.revoked`. Repeat the command after an interruption. Read any warning
about a damaged store or a remaining key link. A clean refusal can commit
the updated checkpoint while the request still fails. If the launcher
dies after spending its receipt, revoke and enroll again. Do the same
after expiry or a change to the approved service generations. Never
replay an uncertain action.

Use mode 0700 for the directory and 0600 for files. The trusted launcher
starts a separate signer for each fixed profile. Its key directory is
read-only there. An empty mount covers the launcher's custody directory
in Session and Factotum. Each confined agent receives only the signer
channel for its role, and the application receives none. The outer
programs running under the same Unix account are trusted. They can
read or change that user's files. Rolling back policy alone fails the
receipt check. Restoring both together can go undetected. Keep this
store separate from personal login and remote access.

### Reusing the disposable desktop

Use `--session` without `--application` for WM command discovery and inspection on the same desktop. Both
permissions and at least one command name are required. Add
`--allow invoke` to permit actions from that catalog. Without it the
Session command budget is zero. For example, using the two opposite
focus actions from the [desktop check](#disposable-desktop-check), run

```sh
printf '%s\n' '{"op":"commands"}' '{"op":"inspect"}' \
  "{\"op\":\"invoke\",\"command\":\"$previous\"}" '{"op":"wait"}' \
  '{"op":"renew"}' '{"op":"inspect"}' '{"op":"stop"}' |
  "$dir/disposable_agent.py" --wm "$wm" --layout "$layout" --session --grants 2 \
    --allow commands --allow inspect --allow invoke --command "$previous" --command "$next"
```

Send one UTF-8 JSON object per line, up to 4096 bytes including the
newline. A caller can read a reply before choosing its next request.
Within seven seconds of each activation, send one to eight requests
followed by `{"op":"stop"}`, EOF or an explicit `{"op":"renew"}`.
The host sets `--grants` from one (default) to five. Renewal retires
both streams. The same supervised client verifies closure before
signing a fresh challenge. The simulated console checks the same
Session, key and scope, approves the admission and confirms a fresh
indicator. Only then does the client report `op=renew` and the new
grant number. A read-only grant remains read-only. Renewal and stop
do not count as requests. A refused grant, lease expiry or disconnect ends
the run. Never retry an unconfirmed write automatically.

After `inspect`, send `{"op":"wait"}` to wait up to 500 ms for a
publication on the same 9P inspection stream. This costs one request
and needs no additional permission. The reply has one of three statuses.

| `status` | Meaning |
| --- | --- |
| `changed` | `snapshot` is the latest coherent observation. Several publications can coalesce. |
| `gap` | The reader lost history. Use the new `snapshot` as a baseline. |
| `timeout` | No update was read. The cursor is unchanged and the reply has no snapshot. |

Each returned snapshot sets the cursor for the next wait. A new
`inspect` replaces it. Renewal requires another `inspect`. Recovery
uses the same attachment and the remaining wait time. A change of
inspection generation or failure to resynchronize ends the run.
The command's own focus check leaves this cursor alone. A later
observation cannot identify which action caused the change.

The disposable Session shuts down after the agent and focus witness
finish. Its hard limit is ten seconds per configured grant plus one
second. This limit does not extend any individual lease.

Every intermediate reply has the same fresh key and `stopped=false`.
The client uses a new snapshot file for every inspection. Compare the
record's sequence and output focus. The sequence identifies a
[publication](sophia-wm-inspection.md). Renewal can return the same
snapshot and sequence. A focus change can advance the sequence while
leaving the scene generation unchanged. After a commit the client
watches for a focus switch for up to 500 ms. A false `focus_changed`
means it did not see one in that interval. The final `stop` reply
includes the independent X11 focus history and request count. Require
`stopped=true` and exit status zero. An error after a commit cannot
undo the action.

A disposable WM session reads `trial-snapshot` through its inspection
grant. Its `inspect` and `wait` replies put `tab_groups` beside the
record's `sequence` and `snapshot`. Each group names the output,
geometry, focus flag, ordered member surface identities and a selected
member or null. An empty array means the WM published no groups.
A parked window alone does not establish membership. The trial omits
group tokens, action identities and titles. The scene and groups share
one snapshot pin, sequence, loss fence and 1 MiB limit. The ordinary
`snapshot` file is unchanged. Host, authenticated observer and personal
operator views do not export `trial-snapshot`.

In a WM session, a definitive refusal returns `committed=false` and the
admin `outcome` name. It omits `focus_changed`. The caller can inspect
again within the same grant. A missing or indeterminate result ends
the session. Never replay the request automatically. A single invocation
outside a session still requires a commit.

### Launch, proof and return channel

A trusted launcher approves one bounded experiment on the simulated
console. The isolated [client](../crates/sophia-session/examples/operator_agent.rs)
uses a fresh Ed25519 key for each run by default. Session checks the supervised
launch's peer credentials and supplies its public key to the console.
The console pins the SSH fingerprint across enrollment, admission and
activation. Factotum verifies separate proofs for enrollment and
admission. With [persistent enrollment](#keeping-disposable-application-identities)
the launcher pins the role's public key before the review. A vendor name or the
process writing JSON never serves as the principal.

The [confined agent](../crates/sophia-session/examples/operator_agent/bridge.rs)
gets only the selected streams. In a WM session the worker passes the
launcher and approved agent opposite ends of a private Unix stream.
It carries only operation codes, catalog indices and bounded results.
The approval channel stays quiet and monitored. The client verifies
closure of both 9P streams at stop. Each caller uses a separate launch.

For an X11 application the worker waits for the inspection stream to
close before offering the launcher a private socket for one choice.
The launcher validates the sequence against the host's permissions.
Session checks every pending input record against that sequence. Each
client has its own key, namespace, approval and indicator. The console
checks the same Session, policy generation and expiry at each review
and rejects keys shared between roles or reused receipts.

In single-request mode the worker buffers one bounded reply per grant. It stops the grant
before transferring that reply to the console, outside the Session
owner loop. The launcher requires clean shutdown, the checkpoint and
the relevant application evidence before writing one JSON result.
Treat the result as private. Never log images, clipboard data or
input. Failure returns a nonzero status. A missing or invalid reply
leaves an effect uncertain. Never replay a write automatically.

## Disposable desktop check

Use [the operator check](../tools/check_operator_desktop.py) to run a focus
task without a desktop login. Supply a trusted external 9P WM, its layout
and one to eight registered policy commands. Choose a sequence that moves
focus between two settled windows on every step. For example, with the
appropriate names from that WM's catalog, run

```sh
cargo-slot sophia python3 tools/check_operator_desktop.py \
  --wm "$wm" --layout "$layout" "$previous" "$next"
```

The checkout builds the [disposable agent kit](agent-context.md#comparing-an-installation-with-the-checkout)
in a private directory and removes it after the check. Building needs
the offline Rust dependencies, GNU install, a C compiler, Xlib and
OpenSSL libcrypto. Keep a kit for several runs with the following command.
Use a new directory in a trusted location.

```sh
dir=$(mktemp -d)/kit
cargo-slot sophia cargo xtask agent-kit --build "$dir"
```

That kit has the ordinary CLI and Factotum programs, the trial host,
agent, native editor, X11 witnesses and Python launchers. Only the
separate SDK checks need the additional peer programs below. Use
`cargo-slot sophia bash` in the checkout with `dir` exported for these steps.

```sh
set -eu
cargo build --offline --locked -p sophia-session --features operator-trial \
  --example sophia-desktop-peer --example sophia-semantic-peer
d="$CARGO_TARGET_DIR/debug"
install -m755 "$d"/examples/sophia-{desktop,semantic}-peer "$dir/"
sdk=vendor/c-desktop-sdk/source
objects=$(mktemp -d)
make -C "$sdk" BUILD="$objects" "$objects/libsophia-9p.a"
cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/operator_native.c \
  "$objects/libsophia-9p.a" -o "$dir/sophia-operator-native-c"
cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/desktop_peer.c \
  "$objects/libsophia-9p.a" -o "$dir/sophia-desktop-peer-c"
cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/semantic_peer.c \
  "$objects/libsophia-9p.a" -o "$dir/sophia-semantic-peer-c"
rm -r "$objects"
```

With the same WM and command names as above, use

```sh
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout "$layout" "$previous" "$next"
```

Trust the installation directory as well as the WM. An incomplete
installation fails without a build. The [trial binary](../crates/sophia-session/src/bin/operator_trial.rs)
requires the `operator-trial` feature. The ordinary desktop entry never
selects a trial host. Both trial processes require a connected Unix stream
on standard input, a single uid mapped to root and a working directory of
`/tmp`. The inner Session also requires a private checkpoint handoff.
These checks catch launcher mistakes. The launcher supplies isolation.
Keep the [test signer](../crates/sophia-session/examples/operator_agent.rs)
and its public fixture seed out of personal installations.

Both modes need Linux with nested user namespaces. The trial binary
builds its private namespaces itself, as `sophia-operator-trial namespace`.
The launcher creates a
six-second Session with private filesystems, no host input devices,
no network, XTEST disabled and both host listeners disabled. The
[test owner](../crates/sophia-session/tests/support/operator_desktop.rs)
starts a supervised agent in its own confined namespace with no X
connection. Session checks the private socket peer against the supervised
process and binds both requests to its live Factotum registration.
The agent reconstructs the expected statements from its launch arguments
and the fresh Session and catalog facts. It signs inside its sandbox
using a public test fixture seed. Factotum verifies both signatures.
For focus commands Session passes the two approved 9P streams on that private socket,
which also carries the stop handshake. The agent checks the exact catalog,
invokes each command once,
waits for the matching focus change and checks both streams after stop.
An uncertain command ends the test. Never retry it in the same desktop.

For the [restricted SSH trial](#disposable-ssh-transport), also pass
`--ssh-relay "$fixture"`. The agent still runs in its own sandbox.
Only the relay receives Session's streams. The agent reaches them through
two channels on the transport it used for admission.

To test an independent C or Rust SDK command client, add
`--command-peer "$peer"` and give exactly one focus action. Use a trusted
`admin_conformance_peer` supporting `- ACTION operator-desktop`. Inside the
agent sandbox the peer receives the command connection on standard input.
It must discover exactly the requested policy action and require a committed
outcome. The agent checks the result over a separate inspection connection.
It keeps a copy of the command socket to check for closure after stop.
Neither the peer's exit status nor the command result proves a focus change.

To have the same SDK peer read both snapshots, substitute
`--observe-peer "$peer"`. The trusted test peer takes
`- ACTION operator-observe`. It receives the command stream on standard
input and the inspection stream on descriptor 2. It duplicates the
latter and redirects standard error to `/dev/null` before checking
the streams. Reserve standard output for a private pipe back to the
agent. Never send its contents to a log.

The peer reads one snapshot, invokes one action, requires a committed
outcome and reads until the snapshot changes. It returns two records,
each a little-endian 32-bit length followed by up to 4096 bytes in this
fixture. The agent decodes both. It requires the same Session, WM epoch,
output and two surface identities, with focus moving to the other
surface. It checks that the streams are quiet before stop and closed
afterward. Use `--restart` with either peer mode to repeat the checks
with fresh streams.

Invoking the launcher preauthorizes the fixed test agent for that command
set and read-only WM inspection in one disposable Session by default.
Add `--restart` to authorize a second run in a fresh Session after clean
shutdown. A private launcher keeps the [policy checkpoint](#policy-checkpoints)
outside both sandboxes. The second Session skips enrollment. It must
obtain a fresh proof and new decisions for admission and display. The
test requires the same scope, generations and key expiry, a new receipt
for each stage and attempt 3 after enrollment and the first admission.
The temporary policy and receipt disappear when the launcher exits.

For the two-agent restart check, choose two distinct actions that move
focus in opposite directions. The first must move focus from B to A.

```sh
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout "$layout" --restart --two-agents "$previous" "$next"
```

Session starts the same installed agent twice, with different fixture
keys, launch identities and confined namespaces. Both can inspect the
WM. Reader (42) can invoke only the first action. Writer (43) can
invoke both. Reader runs the first action and stops. Writer runs the
second action and then the first. Writer repeats the second action.
Once Session has queued that ticket, the trial owner removes Writer
before dispatch, leaving Reader enrolled. The repeated action must
fail and leave focus on A. Writer checks that both streams have
closed before asking for stop confirmation.

The new Session must refuse Writer before issuing a challenge, including
re-enrollment with either key and reuse of the retired key under a new
principal. Reader proves possession again on attempt 5 with its original
credential. Fresh approval and indicator retirement precede the new
streams. The X11 witness must report A B A B A before the restart and
A B A afterward. This check uses sequential grants and disposable storage.

The launcher checks the fixture's pinned SSH fingerprint, launch principal,
namespace, audience, expiry, exact command set,
catalog and inspection generations and ten-second lease. It checks the
same scope again before acknowledging the activity indicator. The
[private console](#local-owner-console) carries a fresh receipt and a
different decision for each step. Session
marks the descriptor close-on-exec before starting clients. Application
output cannot acknowledge a prompt. The launcher prints the scope and
activity outside the test desktop. `CONTROL ARMED` precedes acknowledgment.
`CONTROL ACTIVE` requires a grant confirmation. `CONTROL STOPPED` follows
revocation. Ctrl+C ends the run. The console does not read approval
keystrokes, including synthetic ones.

For unlocked grants Session submits each review and indicator through
the owner loop using native composition on two simulated outputs with two heads
each. All four heads have to retire each notice before the console
receives the request for a decision.
These outputs belong to a test fixture in the owner process. They cannot
establish hardware visibility, secure attention or a person's consent.

The [X11 witness](../tools/probes/operator_focus.c) reports focus events
independently. To check another workload, pass `--workload PATH` with a
trusted self-contained test executable. It runs as the test application
inside the disposable Session, outside the agent sandbox. Open two windows,
wait for A to receive focus before mapping B, then keep them alive. Write
one line to standard error per observed focus change, `operator_window A`
or `operator_window B`. The runner expects A, B and one alternation per
command. It bounds the workload at four seconds, then checks Session
health and cleanup. Use only synthetic data. The supplied workload and
WM are part of the test apparatus and must be trusted for their evidence.

#### Reading a disposable desktop frame

With the [installed programs](#disposable-desktop-check), run

```sh
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout "$layout" --frame-peer "$dir/sophia-desktop-peer" --restart
```

Use `sophia-desktop-peer-c` for the C client. This mode preauthorizes
reading and retaining ordinary application pixels for the test only.
It excludes input, inspection, commands, SSH, other peers and workload
overrides. A separate [frame enrollment](#desktop-approval) requires
approval on every invocation, including after a restart.

The [X11 witness](../tools/probes/operator_frame.c) opens two windows.
The agent receives only the [frame stream](sophia-desktop-files.md#frames).
The [owner](../crates/sophia-session/tests/support/operator_desktop_frame.rs)
takes a fresh software composition after admission, checks its projection
against the current confined scene and publishes a private copy.
The reader must find the second window's test color in 32 consecutive
pixels on one row. The agent checks the reader's completion and requires
its retained stream to close on stop. This is one headless CPU output.
Neither the review display nor the physical desktop supplies these pixels.

For one [screenshot](sophia-desktop-files.md#one-screenshot), substitute
`--capture-peer` for `--frame-peer`. The reader checks the same test
color, then reads the header again and requires the same image and
serial 1. This trial accepts only a local confined agent.

#### Acting on a disposable desktop

Use `--input-peer` in place of `--frame-peer` above for desktop input
alone. This grants the same account-level input authority as the
combined test below. The agent receives only the input socket and
passes it on descriptor 0. The probe reads the [output identifiers](sophia-desktop-files.md#input),
checks that synthetic Pause is refused and submits a key press and
release. Require two Applied results and independent confirmation
from the focused X11 window. The owner never publishes a frame to
this grant. The input peer can observe output count and epoch changes.

Use `--desktop-peer` in place of `--frame-peer` above to approve both
input and frame reads. This mode permits typing and clicking across
ordinary applications. An unrestricted application could give the client
the user's account authority. The test allows only a fixed X11 witness.
It has no command, inspection, clipboard or SSH channel.

The agent passes the connected frame and input sockets to the C or Rust
probe on file descriptors 0 and 1 respectively. The probe finds the
test patch, takes the output and scene from the frame header and sends
a key press and release, one wheel step and a three-event drag. Each
write requires its own matching Applied result. The application checks
the focused window, text, wheel press and release, pointer state and
drag coordinates. Only then does it change the patch color and mark
the press and release points. The probe must see both marks at the
requested pixels in a newer frame on the same output. The checker
requires the host, peer and application to agree, both streams to
close on stop and the WM to commit the final empty layout.

Add `--stop-during drag` to test interruption. After the button press
the probe leaves a read of the pinned image outstanding, writes motion
and waits for a full write acknowledgement before asking for its result.
The test owner holds that motion at the ingress until the result read
arrives, then supplies a local pointer motion to Session's input
preemption function. That motion must survive for local routing.
The application never receives the pending driver motion. Only this
test uses that ordering. Real local takeover must preempt remote work immediately.
The owner must refuse the pending commit and close both streams. The
application must receive only the cleanup release at the press point.
The peer sends no release. This checks software interruption without a
physical keyboard or pointer.

#### Launching one disposable application

Build the extra test application alongside the installed probes.

```sh
cc -std=c11 -Wall -Wextra -Werror tools/probes/operator_launch.c -lX11 -o "$dir/sophia-operator-launch"
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout "$layout" --launch-peer "$dir/sophia-desktop-peer-c" --restart
```

Use `sophia-desktop-peer` for the Rust client. Both receive only
[one launch connection](sophia-desktop-files.md#one-application-launch).
The trusted installation supplies the executable. The only approved
registration is `launchproof`, executable `/launch-proof`, no arguments,
recipe `proof`, confined X group 2, with no additional capabilities.
The two startup windows belong to a different group. Session checks the
registration and namespace policy throughout preparation. It advances
the child under the operator lease through the final pre-exec gate.
Once started, the application belongs to Session. Stop prevents further
work under that lease. The disposable session reaps the application.

Require `launch_application` equal to `launchproof` in all three review
messages. Reject any extra permission. Use an Operator enrollment with
one-time consent and checkpoint profile code 10. The signed prefix is
ASCII `sophia-operator-launch-v1`, `launchproof`, `/launch-proof`, `proof`,
`confined-x:2`, each followed by a zero byte. Append the ordinary
statement starting at purpose. No window or desktop permission byte
follows the prefix. This version fixes the target and the trusted
installation. It cannot authorize arbitrary registrations or verify
the installation's integrity.

#### Native clipboard transfer

Use the installed Rust native witness and either desktop peer. For
example, run the C client in both directions with a restart.

```sh
for direction in copy paste; do
  python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
    --wm "$wm" --layout "$layout" --clipboard-peer "$dir/sophia-desktop-peer-c" \
    --native-peer "$dir/sophia-operator-native" --clipboard "$direction" --restart
done
```

The [review](#clipboard-approval) names the second focused window and
one direction. Session assigns only the corresponding publish or
request capability to each confined namespace. The application opens
a second supervised connection for this operation. The signed grant,
current scene and Session portal fence all have to remain valid.

For copy, the agent asks to stop after its peer checks the test text.
For paste, the application checks the text and closes its receiving
stream. The agent waits for its sender to see closure before asking
the fixture to finish. Neither a write reply nor connection loss alone
proves receipt. Require the recipient check, both peer exits and an
empty input journal. This exercises a cooperating native application.
It leaves X selections and the login desktop clipboard alone.

#### One native toggle

Use the installed Rust native witness for both rights. Run once with
each independent recipient and require fresh approval after restart.

```sh
for peer in "$dir"/sophia-semantic-peer{,-c}; do
  for right in read activate; do
    python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
      --wm "$wm" --layout "$layout" --semantic-peer "$peer" \
      --native-peer "$dir/sophia-operator-native" --toggle "$right" --restart
  done
done
```

The [approval](#toggle-approval) names the second focused window.
Read-only recipients must see activation withheld and a refused request.
An active recipient must see an ordinary update cancel its first request,
then see the changed state after its second. Each side must observe EOF
on stop. The native application also checks that no input arrived.
The trial tests a reported state change. It does not verify rendered
widget pixels or supply a general accessibility tree.

#### Replacement and reconnect

The [driver socket test](../crates/sophia-9p-authority/tests/support/driver_socket.rs)
runs [C](../tools/probes/driver_contract_peer.c) and
[Rust](../crates/sophia-9p/examples/driver_contract_peer.rs) peers against
the same [driver contract](sophia-driver-files.md). It uses the pinned
SDKs' general 9P clients. The Rust peer supplies the one directory
request missing from its write-capable pipeline. Run the following from
the checkout inside `cargo-slot sophia bash`.

```sh
set -eu
sdk=vendor/c-desktop-sdk/source
objects=$(mktemp -d)
trap 'rm -r "$objects"' EXIT
make -C "$sdk" BUILD="$objects" "$objects/libsophia-9p.a"
cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/driver_contract_peer.c \
  "$objects/libsophia-9p.a" -o "$objects/driver_contract_peer"
cargo build --locked --offline -p sophia-9p --example driver_contract_peer
for peer in "$objects/driver_contract_peer" "$CARGO_TARGET_DIR/debug/examples/driver_contract_peer"; do
  SOPHIA_DRIVER_CONTRACT_PEER="$peer" cargo test --locked --offline -p sophia-9p-authority \
    --test served_root independent_peer -- --ignored --nocapture
done
```

Both peers require the foreign window to stay unlisted and unreachable.
The fixture retires a window during a pending release under a namespace
grant. The old open must return `ESTALE` and the replacement gets a fresh
name. After disconnect with a release pending, the service must deliver
only the cleanup release. A new grant on a new stream starts with no
result and sequence one. The host checks the six terminal decisions.

#### Single-window input

Use a trusted C or Rust SDK `window_driver_peer` in place of the actions.
This mode excludes the SSH relay, workload overrides and other SDK peers.

```sh
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout "$layout" --window-peer "$peer" --restart
```

The [confined X11 application](../tools/probes/operator_window.c) opens
B after A gets focus. The [trial owner](../crates/sophia-session/tests/support/operator_desktop_window.rs)
binds B when both surfaces belong to that application and B has focus.
The signer and console independently expect the fixture's fixed identities.
Enrollment permits asking for window input. Admission names one target,
seat, application session, driver and both namespaces. The agent receives
only the [driver stream](sophia-driver-files.md) and passes it on standard
input to the SDK peer. Stop must close the copy the agent kept.

After the first delivered key press, the X11 application queries its
own connection. `QueryExtension` must report XTEST absent and the
nonempty `ListExtensions` reply must omit it. Each X11 window round
requires one `operator_xtest status=absent` before cleanup. No native
round may supply that record. This checks discovery on the driven
connection. The [separate XTEST exercise](validation.md#xtest-selection-between-real-clients)
checks an explicitly admitted client in another session.

At startup, an explicitly enabled XTEST policy uses the window driver's
[seat switch](../crates/sophia-session/src/live_session/x_frontend/xtest.rs)
when that service exists. A mismatched seat fails startup. Only an X
frontend without a driver gets its own seat budget. A switch and capacity
slot still require separate protocol permission. Neither the private
trial nor the personal Assistant profile permits enabling XTEST.

Add `--native-peer "$dir/sophia-operator-native"` for the
[Rust application](../crates/sophia-session/examples/operator_native.rs)
or `--native-peer "$dir/sophia-operator-native-c"` for the
[C application](../tools/probes/operator_native.c). Either can run with
either driver. The [Session owner](../crates/sophia-session/tests/support/operator_desktop_native.rs)
authenticates a second supervised process, independent of the driver.
The [native frontend](../crates/sophia-9p-authority/src/surface/frontend.rs)
serves two solid windows on a [private 9P stream](native-surface-files.md).
It binds the application's admission to that connection before attach.
The WM places and focuses the windows. The owner requires B's frontend
focus to agree with the composed scene before committing input. For each
transition the [delivery owner](../crates/sophia-9p-authority/src/driver/delivery.rs)
matches the frontend's admission and surface against the signed window
and queues the event on the application's export while the grant is live.
A busy export leaves the request pending and all holds unchanged.
Retry checks the scene, deadline and authority again. The application
acknowledges each event before the next can commit. Cleanup releases
remain deliverable to the original target after withdrawal.
The binding permits one window driver. A namespace grant cannot discover
it. Neither the generic mailbox nor a replacement application can accept
its pending requests. Once the frontend observes focus loss after binding,
returning focus cannot restore that binding.
The witnesses interpret the printable key locally with a fixed US map.
This grants no text commit authority.

Session checks the application scene against the last single-output CPU
composition, then rechecks focus and routing on delivery. The trial discards
that evidence on a lock, a policy presentation or a projection change.
Only the disposable owner treats the matching software frame as completed.
The simulated notice display remains separate. This exercises neither
physical scanout nor the personal desktop.

By default the peer must discover just one window and receive five applied results.
Session checks each journal entry against the same grant and window. The
application independently requires a printable keystroke, a button press,
a drag outside B and release, with no input in A. It reports no text or
coordinates. Restart requires another proof, review and fresh connection.

Add `--edit` for the application effect check with a matching C or Rust
SDK test peer. Use it with either native witness or the X11 application.
The permission is unchanged. The driver must receive eleven Applied
results for three key pairs, a distinct click and a drag. B inserts
characters into its own buffer on key presses, toggles a control on
the click and moves a marker by the drag displacement. The verifier
requires B's final state as well as the delivery journal in each round.
Neither the text nor the positions are logged. The X11 application uses
`XLookupString`. The native applications use their own fixed key maps.
This check grants no access to [native text files](native-text-files.md)
or input methods. Do not combine it with a stop test.

Add `--stop-during key` or `--stop-during drag` to stop the grant with
the next write already queued. Session must record one or three applied
events respectively, then `GrantEnded`. Both SDK peers must reject that
step. The application must see the cleanup release. A button releases
at the press point with no intervening motion. By default the test owner supplies
a Pause press at the local poll boundary, then the matching release
after withdrawal. Both must be consumed. No operator stream supplies
these events. Neither this check nor the desktop interruption check
qualifies a physical stop key.

To choose the interruption after the client reports a live grant, use the
[hold check](../tools/disposable_hold.py) from an `agent-kit` build.
For example, run this from the checkout with the kit and WM paths set.

```sh
echo '{"op":"lock"}' | "$kit/disposable_hold.py" --wm "$wm" --layout scroller --hold drag
```

Use `--hold key`, `--hold drag` or `--hold command --command focus-column-prev`.
Read the `held` line, then send one JSON line within five seconds. Set
`op` to `pause`, `motion`, `revoke` or `lock`. The first two cases require
fresh approval and a distinct action under the second grant. Revocation
refuses replacement and renaming. The lock case checks entry and closure
of ordinary synthetic input. It has no cover or unlock.

The application must observe the press before `held`, then just one
release. A drag must end at the press point. The command case queues the
first command only after the choice and interrupts it before dispatch.
Require `ended`, `stopped=true` and `replayed=0`. These events come from
the disposable fixture. They cannot qualify a physical keyboard.

For the window stop checks, add `--display-loss rebind` to replace the
second logical output or `--display-loss suspend` to detach the display
and resume on a new owner with the same output IDs. These modes use
display loss as the sole trigger and supply no Pause event. The owner
leaves the submitted record pending through the next presentation
check. The compositor must drop the watched indicator and the old grant
must stay closed after all replacement heads retire their first frames.
The journal and application checks are the same as for Pause.
Only the trusted notice fixture changes outputs. The application
desktop retains its single headless output. These checks supply device
facts and completions. They cannot qualify a DRM hotplug, seat release,
system suspend or physical privacy.

This exercises the test build only. The fixture key carries no authority
outside this trial. Never enroll it on a personal seat. The launcher
assumes a fixed namespace allocation for this workload. A change in the
order of role startup can therefore cause refusal. The console can run
redirected.
Its acknowledgments cannot prove physical visibility or human consent.
The [investigation](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#owner-display-and-stop-on-crunch-2026-12-20)
records the checks and the remaining admission work.

### Disposable SSH transport

The [test adapter](../crates/sophia-session/tests/support/operator_desktop_ssh.rs)
runs two roles from one optional [test executable](../tools/probes/operator_ssh/main.go).
Use the private installation directory above. This step needs Go 1.26
or later, the pinned modules in the local Go cache and OpenSSH
`ssh-keygen` for signing. The Rust build has no Go dependency.

```sh
fixture="$dir/operator-ssh"
( cd tools/probes/operator_ssh &&
  GOPROXY=off GOTOOLCHAIN=local CGO_ENABLED=0 go build -mod=readonly -buildvcs=false -o "$fixture" . )
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout "$layout" --ssh-relay "$fixture" \
  --restart --disconnect "$previous"
```

The [relay](../tools/probes/operator_ssh/relay.go) accepts only the
disposable operator key. The launcher pins the SSH host digest in place
of the local launch tuple and refuses a change of source. The
[client](../tools/probes/operator_ssh/operator.go) pins the host key
and reconstructs its own statement. Both keys use public test seeds.
Never trust these keys outside the disposable trial. All transports
are inherited Unix socket pairs. Neither role opens a listener.

For a new enrollment the purpose list is `enroll,admit`. After restart
it is `admit`. Session starts `relay PURPOSES` with a private control
socket in `CONTROL`. Inside the supervised sandbox the harness runs
`operator FIRST_ATTEMPT PURPOSES EXPIRES ACTION...`. It passes the client
ends in `ENROLL_TRANSPORT` when enrolling and `ADMIT_TRANSPORT` on each
run. The client uses standard input and output as separate bidirectional
sockets for commands and inspection. Each SSH transport authenticates
one attempt. The fixture permits only admission and, after approval,
one channel for each granted stream. It accepts no SSH session requests.
The enrollment client checks that the relay refuses session, direct TCP,
premature data channels and forwarding requests. After proof and any
prompt response the admission channel stays open and idle. EOF or
additional ordinary data there ends the watch and closes the transport.

The following exchange is private to the fixture. Integers use little
endian. Each control tag carries one descriptor on the provisioning
socket. The 9P streams carry bytes only.

1. For each attempt Session sends the server transport end with `T` and
   a fresh private Unix `SOCK_SEQPACKET` endpoint with `H`.
2. After SSH authentication the relay returns one [transport report](#remote-relay)
   and one watch descriptor on `H`. The launcher pins the fixture's device
   and host keys before the first report. Rebuild the relay and Session
   together. This version refuses the earlier `W` exchange.
3. Session sends the 32-byte seat, three 64-bit numbers for Session,
   catalog and inspection generations and a 32-byte nonce to standard
   input. The client builds the statement from its own transport and
   expected scope. The relay returns a 32-bit length and up to 512 bytes
   of SSHSIG armor. Factotum verifies the proof.
4. On confirmed enrollment Session writes byte 1. The relay closes the
   first transport before authenticating the next one. For admission
   Session waits for approval and presentation, sends the command and
   inspection streams with `C` and `V`, then writes byte 1. The client
   starts 9P only after the harness signals readiness. Losing either
   stream ends both channels and the transport.

Add `--disconnect` to exercise transport loss after the first workload.
The owner keeps copies of both streams, shuts down the SSH transport
and waits for the relay to report loss. The relay must support
`HOLD_AFTER_LOSS=1`. It signals its lifetime socket, sends byte `X` on
standard output and stays alive until it reads `X` on standard input.
Both copies must be quiet before disconnect and reach EOF or reset
afterward. Session must retire the grant without an explicit stop.
The console requires a distinct disconnect confirmation. With `--restart`
the next Session requires fresh admission and ends by explicit stop.

### Remote application over SSH

To run the [installed trial](../crates/sophia-session/tests/support/operator_desktop_remote.rs)
with the same SSH executable and an input and frames peer, run

```sh
python3 tools/check_operator_desktop.py --installed "$dir" \
  --wm "$wm" --layout "$layout" --ssh-relay "$fixture" \
  --desktop-peer "$desktop_peer" --disconnect
```

Omit `--disconnect` for explicit stop. Use a fresh disposable installation
and the public fixture keys only. The launcher approves the exact lines
reported by the simulated compositor for enrollment and the next lock.
Each decision echoes a separate random receipt. The console uses a
one-use seat on Session's Factotum connection. It restores no policy
and does not write this enrollment to the desktop checkpoint.

Use the [transport above](#disposable-ssh-transport) with
`REMOTE_DESKTOP=1` on both roles, first attempt 1, both purposes and
no actions. Use human device 42, Operator, ask every time, input and
frames, inspection generation zero, credential 1, lock epochs 0 and 1
and lease lengths 0 and 10000 ms by default. Enroll with the ordinary desktop
binding. For admission use the [remote binding](#remote-verification-while-locked).
After Factotum verifies the second proof, Session sends byte `P` and
that 32-byte binding to the relay. The client checks it against its own
request and sends back the binding, a little-endian 16-bit byte count
and a synthetic response. Both the relay and Session verify the binding
and require 1–512 bytes without NUL. Rebuild both ends together.
The old marker cannot supply a response. Never send a password to
this fixture.

Before starting the owner loop, Session starts a separate installed
`sophia-factotum` for `sophia-remote`. The verifier checks its parent,
helper and PAM service at startup. Its helper checks that `trial` names
its own account using a one-entry account file inside the disposable
namespace. Both startup and the PAM helper have three-second limits.
The local lock keeps its own Factotum and deny policy. No verdict or
connection is shared. Loss of the remote verifier ends the grant.

The [installed verifier checks](../tools/tests/operator_remote_test.py)
use the kit's `operator-ssh` and `sophia-desktop-peer`. They exercise
the permit fixture, a group-writable service refused before review and
a deny fixture refused after submission. The `remote_pam=submitted`
line only records that the verifier request was queued. Even a successful
run uses a supplied PAM verdict and simulated heads.

After the second local decision the [trial owner](../crates/sophia-session/src/live_session/owner_loop/locked_trial.rs)
takes the approval out of the unlocked control path. It requires a
disposable seat with no physical input, native scanout or lock provider.
Session closes ordinary injection, advances the application input epoch
and locks the application runtime. Both simulated heads of the single
output must retire the cover and X must apply the new epoch before the
owner asks for the admission proof. The remote verifier never unlocks
the desktop.

```sh
SOPHIA_OPERATOR_KIT="$dir" SOPHIA_OPERATOR_WM="$wm" SOPHIA_OPERATOR_LAYOUT="$layout" \
  python3 -B -m unittest discover -s tools/tests -p operator_remote_test.py -v
```

Wait for the activity line on both heads. The
[owner](../crates/sophia-session/tests/support/operator_desktop_remote.rs)
completes the mirror on a later turn and checks that the first head
alone gave no receipt. Send frame and
input descriptors to the relay with tags `F` and `I`, respectively,
then byte 1 on its control input. The client exposes these channels
on its standard input and output sockets. The [desktop peer](#acting-on-a-disposable-desktop)
drives the application and checks its repaint. Session builds the
[offscreen view](#remote-activity-under-lock) from the same runtime's
committed application buffers while the local composition stays covered.
Explicit stop, SSH loss and local takeover must each leave it locked.

To interrupt a drag, replace `--disconnect` with `--stop-during drag`.
After four applied events the peer submits a motion, receives the full
write acknowledgment and asks for the result. Before commit the owner
supplies a local pointer event to the locked holder while the relay is
still connected. That event must remain available to the lock. The
next remote turn must fail. Window B must see only the cleanup release
at the press point. The relay shuts down transport writes even when
the test owner holds another descriptor. Both streams must end without
a motion result.

For an expiring grant use `--stop-during drag --expire` without
disconnect or display loss. The local review, SSH operator and owner
agree on 1500 ms for admission. This fits inside the pending motion's
two-second result timeout. The owner leaves the acknowledged motion
pending and continues taking turns. The relay must still be live
going into the expiring turn. The owner can cross the deadline inside
the holder check or the input lease check. Require an explicit timeout
from that check while the service callback does no work. A generic
refusal gives no evidence of expiry. Keep the console locked and
require both streams to close before the motion timeout, with no
motion result and only the cleanup release in B.
The relay can close immediately when the streams end.

For loss of the locked display during the same drag, add
`--display-loss rebind` or `--display-loss suspend`. The owner replaces
one simulated output or suspends and resumes the same outputs in place
of supplying local motion. Either change invalidates the previous
topology and activity receipt. Require a new all-head lock receipt in
the original lock epoch. Even with coverage restored and the relay
connected, the old holder must fail before the pending motion commits.

The installed cleanup check removes simulated coverage, advances the
input epoch and keeps the X output busy through the first cleanup turn.
The run must fail. Window B must still receive exactly one release at
the press point. A [separate X test](../crates/sophia-x-authority/tests/support/routed_window.rs)
holds the real selection lock across two release attempts.

This exercises installed software with no physical scanout or input.
It proves neither a real user's presence nor privacy on physical heads.

## Who controls access

The desktop owner enrolls each human device or confined agent locally.
Sophia must work with vendor services unreachable, from first enrollment
through key replacement, recovery and revocation. Vendor accounts, sign-in
tokens, cloud directories and manufacturer attestations play no part in
identifying a principal or granting it rights. An application can use a
service independently. Changing that service's account has no effect on
Sophia's enrollment and may be invisible to Sophia.

| Record | Owner and meaning | Lifetime |
| --- | --- | --- |
| Principal | The owner names one human device or confined agent. Session assigns a local identity and fixes its kind. | Until removed. Never reuse the identity. |
| Credential | The owner binds a public key to a principal. Factotum verifies proof of possession. | Until expiry, replacement or revocation. |
| Consent | Session records the owner's decision for this principal, profile, exact actions and disclosure scope. | One invocation by default. Only a confined Assistant may have standing consent while unlocked. |
| Grant | Session authorizes specific operations for this admission, with a deadline and a generation. | Ends on interruption, expiry or revocation. Never restored. |

For example, two copies of the same assistant can run as **Reader** and
**Writer**. Each has its own key and protection domain. Reader may inspect
the window list. Writer may request a focus change. Removing Writer leaves
Reader's enrollment intact. If both services can use the same credential,
Sophia cannot tell which one signed. Isolate their keys so neither can
act as the other.

## Trust and enrollment

Trust Session, Factotum, the protected owner interface and the OS isolation
that protects them. A remote deployment also trusts its relay to maintain
channel custody and report the transport binding accurately. Treat clients,
applications and the network as untrusted. A compromised host can subvert
these checks. Anyone able to use an enrolled signer can act as that
principal. A signature cannot establish intent or confinement.

1. From a protected local interface the owner chooses a human device or a
   confined agent. Verify its key against an independent trusted display or
   a credential provisioned under the owner's control. Require proof of
   possession before activating it. Reject ambiguous key bindings,
   credentials recorded as revoked and unattended first use. A label,
   UID, process ID or application name cannot establish identity.
2. Show the local name, type, key fingerprint, desktop, profile, operations,
   disclosure scope, credential expiry and consent duration. Use dedicated
   keys separate from personal SSH login, Git signing and other agents' keys.
   Keep private keys with the protected signer. An application gets no
   general signing interface.
3. Store enrollment and consent under Session's control. Clients, including
   clients with the same Unix UID, must be unable to edit or roll back
   approval. Default to disabled if current policy cannot be established.
   A prompt must reject synthetic input and stay outside capture.

### Choosing a local Assistant

The [private launcher interface](../crates/sophia-session/src/operator/admission/checkpoint/selection.rs)
accepts a protected selection for a **new local Assistant**. Use it only
after the owner has chosen the registration and verified its public key.
The login launcher does not yet provide this interface.

Before [handing off the checkpoint](#policy-checkpoints), the trusted
launcher calls `CheckpointCustodian::select_assistant` with a read-only
descriptor. Open the file under a protected directory with no symlink
traversal. Keep the directory and descriptor outside Session and its
children. The descriptor must refer to a root-owned, single-link regular
file with mode `0600`. A descriptor cannot establish how a path was
selected or who wrote the file. The launcher must ensure exclusive
writer custody and keep the file stable during the read. Never take a
path or descriptor from the requesting client.

The file contains one UTF-8 JSON object of at most 4,096 bytes. Reject
duplicate or unknown fields. All fields except the last three are required.

| Field | Meaning |
| --- | --- |
| `version` | Integer 1 |
| `owner`, `authority` | The two protected checkpoint assignments for this personal desktop |
| `agent` | New local identity of the confined agent |
| `key` | One canonical `ssh-ed25519 BASE64` public key without options, comment or trailing whitespace |
| `expires_unix` | Future credential expiry in whole Unix seconds |
| `principal`, `namespace`, `audience` | Stable launch registration chosen by the trusted launcher |
| `commands` | Sorted array of distinct WM policy action names. Exclude Session operations. |
| `inspection` | Boolean permission to read window layout, focus and changes. Defaults to false. |
| `consent` | `AskEveryTime` by default. Only an explicit `AlwaysAllowWhileUnlocked` requests standing consent. |
| `demo` | The target of the [demo permission](#demo-approval), absent by default |

Use nonzero unsigned 64-bit integers for all identities and assignments.
The agent ID and launch principal belong to separate identity spaces.
The launcher must bind the launch tuple to the selected executable and
its own protection domain and preserve that meaning across restarts.
Require at least one command or inspection, or else `demo`. This selection
cannot authorize any other window driver, desktop input, frames, launch or
clipboard.

The `demo` object has exactly three fields. `recipe` names the launch recipe of
the application. `size` is the window's width and height, and `click` a position
inside it, each an array of two integers. It needs an empty `commands` array, no
inspection and `AskEveryTime`.

Personal admission reserves nine of the 24 display lines for the
decision. Select at most 15 commands of up to 124 ASCII bytes each to
leave room for the command marker. Every head must still fit the review.

The custodian rejects committed or retired identities and reserves the
agent, key and launch tuple against duplicate choices during startup.
Call `assistant_presenter` once to transfer all selections to a single
[private console](#local-owner-console). No further selections can be
added. Give its Session endpoint only to this custodian's `run_session`.
Editing or deleting a file after it was read does not withdraw a choice.
End the console to discard pending selections. Use explicit stop or
removal for authority already issued.

Use `OwnerReview::request` only to route a question by purpose and
principal. Call `enroll_assistant` for enrollment. Order is immaterial.
The review obtains the current catalog and any authorized inspection
generation from the protected question. The file cannot prescribe
generations. The presenter checks the entire signed statement against
the selected key, launch tuple, scope and consent before replying.
An unknown principal or a mismatch receives `D` and returns `None`.
The selections remain available for fresh attempts. An exact match
receives `E` and returns the expected statement. This public call
consumes the selection even if the local gesture times out.
The supervised login keeps the selection aside until the isolated
signer reports Session's enrollment decision. Only a matching decline
returns that choice for a fresh request. A missing or invalid result
ends the exchange. Session still requires proof and a fresh local
gesture. Only a committed checkpoint establishes that enrollment
survived restart.

Use the committed policy for later admissions. Never process the
selection again to refresh a key, change scope or reinstate standing
consent. Those operations need a separate local decision. A change in
catalog or inspection generation requires
[fresh approval](#reapproval-after-a-service-change). The protected
test launcher can request it. The personal login path cannot yet do so.
Keep access closed when the generations differ.

## One admission

```text
Client and signer                Session                 Factotum
        |                           |                        |
        |--- request -------------->|--- begin attempt ----->|
        |<-- challenge -------------|<-- fresh challenge ----|
        |--- proof ---------------->|--- verify proof ------>|
        |                           |<-- verdict ------------|
        |                    check consent                   |
        |                    await indicator                 |
        |                    recheck authority               |
        |<-- approved 9P streams ---|                        |
```

Session mediates the challenge and reply over the protected path. The
arrows show logical ownership and ordering. Clients have no direct access
to Factotum's private control interface.

1. **Bind the attempt.** Session records the intended desktop, current
   Session, control or lock epoch, connection, protected launch or relay,
   expected principal, credential generation and requested scope. Give
   each attempt a unique reference and bounded lifetime. Bound outstanding
   attempts and retries. A client cannot select its own authority.
2. **Authenticate.** Factotum correlates fresh proof with that attempt and
   the authenticated channel. Session consumes a successful verdict once
   for exactly the pending attempt. Refuse stale, missing, conflicting or
   unverifiable evidence. Cancel on timeout, disconnect or a change of
   authority. Never fall back to a login name, an inherited shell or a
   weaker authentication path.
3. **Authorize.** Session checks current enrollment, custody, confinement,
   lock state, policy and catalog. Require the owner's consent for the exact
   profile and scope. Repeat the checks after any prompt. Changed scope
   or catalog requires a new decision. Wait for the protected display to
   confirm the activity indicator. Keep it and the physical stop available
   throughout control.
4. **Issue.** Give the admitted client only its approved
   [9P exports](sophia-operator-files.md#transport-and-operations). Separate
   inspection, commands, input, capture, streaming and each clipboard
   direction. Cap each grant at five minutes on a monotonic clock. No
   automatic renewal. A connected descriptor is transferable. Keep it
   inside the admitted domain and end access on loss of custody, even
   when the original process still lives.
5. **Commit.** Check authority on retained reads and again immediately
   before each effect, serialized with revocation. Recheck the grant,
   epoch, deadline, catalog and exact target. Retire stale work. Observe
   the result independently. After an uncertain outcome never replay
   the request. Record local grant IDs, decisions and reasons without
   secrets, authentication transcripts, typed content, pixels or clipboard data.

### Review, visibility and local stop

The [owner loop](../crates/sophia-session/src/live_session/owner_loop/wm_phase.rs)
supplies a display to the [control service](../crates/sophia-session/src/live_session/control.rs).
The service queues a notice once per stage and checks presentation on
every turn. A missing display, unavailable WM, lock or failed presentation
interrupts the attempt or grant. After interruption the owner clears the
notice and retries a deferred repaint. The native display uses the current
runtime, scene and scanout. A separate display is eligible only for a
disposable seat with native scanout disabled and no input seat or devices.
Only the test host supplies one. The personal desktop launcher supplies no host.

[Access by key chord](#access-by-key-chord) is the one exception to this
section. It has no review and no notice, with or without `reach="desktop"`.
The chord, Pause, lock, logout, a VT switch, a change of the outputs and the
time limit stop it.

The [authenticated seat](../crates/sophia-session/src/operator/admission.rs)
retains the verified statement. The owner gets the review with
[`pending_notice`](../crates/sophia-session/src/operator/admission/display.rs)
and installs it with `set_session_notice`. The review names the principal by
type and local number. It shows the key fingerprint, desktop, profile,
credential, expiry, consent, source, lease for admission, inspection scope and
each permitted action. The expiry line includes the exact Unix time
and a whole-minute upper bound at review, using the shorter remaining
wall-clock or monotonic lifetime. It stays fixed for that presentation.
The inspection line names window layout, focus and changes. It excludes
titles and pixels. Cancel a rejected or unpresentable review.

The [visual runtime](../crates/sophia-backend-live/src/production_visual_runtime/session_notice.rs)
draws the opaque notice and text above application, policy, shell and
descriptor content. The lock takes precedence. While the notice is
installed, Session's output capture path refuses requests and results.
The trial accepts at most 24 lines of printable ASCII, each within the
chrome label bound. It requires normal output orientation, space for
every line and a projected font size of at least 12 pixels. Never
abbreviate a command or approve a partially visible scope.

`presented_session_notice` returns a borrowed receipt only after every
head of every output has retired the expected top layer. A queued
repaint, an old generation with identical text, a CPU frame retaining
an older snapshot, a changed target or a missing mirror cannot qualify.
Call `track_notice` with the first complete receipt before requesting
an owner decision. While a reply is outstanding, loss of coverage ends
that presentation. A second installation of the same notice cannot
take its place. Use a fresh receipt from the same installation and
the trusted owner's decision to call `settle_visible`.
A confirmed enrollment stores policy and returns
no grant. An approval returns an `Indicator` tied to this attempt.
No stream exists at this point.

Request the new notice for this indicator, even for a standing Assistant.
Again call `track_notice` before requesting acknowledgment. Only the
owner calls `presented_visible` with a fresh receipt for this indicator.
Keep the indicator alive until the grant ends. The compositor holds a
private connection for the lifetime of coverage. Replacement, lock,
native detach and topology rebind close it. The backend rechecks watched
coverage when publishing presented input and closes it on loss.
Session rechecks the pending attempt, credential, lock epoch, deadline,
channel custody, current commands and inspection generation. It issues
the streams once. Delayed or duplicate confirmations cannot restore a
grant. The production admission API requires the compositor receipts.
Only [component tests](../crates/sophia-session/tests/support/operator_component.rs)
can exercise proof and custody without them. No 9P command reports
visibility or makes an owner decision.

When Session has a separate owner console, it also watches the console
connection under the commit fence before releasing either stream. Exit of
either presenter, EOF, unexpected data or a poll failure ends access even
between Session polls.
Keeping a connection open cannot establish that an output still shows
the indicator.

Report display loss with `indicator_lost` even while presentation is
pending. Once issued, dropping the indicator itself ends the lease under
the same fence that authorizes a command commit. Inspection shares that
fence for a combined grant. A stale indicator cannot cancel the next
invocation. A production presenter must report loss when its protected
surface disappears or coverage becomes uncertain, including on output
changes. Keep it outside application capture and remote input.

When Session polls local input it handles interruption before routing the
batch. Pause (Linux key code 119) during an attempt or active grant stops
that principal and withdraws its standing preference. Stop takes precedence
over motion in the same batch. Session consumes the key's repeats and
release from the same device, and forgets the hold on device removal.
With the [Assistant key](#assistant-key) enabled, Pause on the selected
keyboard also withdraws that Assistant's standing consent while idle.
Pause otherwise keeps its usual meaning. Other local activity interrupts
access and leaves consent intact. The named stop operation also works
while idle.

### Access by key chord

**Changed rule.** Every other access on this page needs an enrolled principal, a
review on a trusted surface and a visible notice. The owner decided on
2026-12-27 that this mode needs none of them. It is off unless the
[desktop profile](configuration.md#agent-access) lists a chord and applications,
which Session reads at login only.

Pressing the chord lets **one program of the same user** into the windows of the
listed native applications. It can send keys, clicks and motion to a window that has the
focus, and start a listed application. Session guarantees:

- Each window has its own name, which is never used again. Any other window, the
  lock screen, the shell and other applications do not exist for the agent.
- The chord counts only on a keyboard that the host shows to be hardware. One made by
  a program, or one that the host does not describe, cannot switch access on. Today
  only Linux gives that proof, so another host needs its own before it can offer this.
  An agent's own input never reaches it. Pause on any keyboard ends access.
- The chord, Pause, lock, logout, a VT switch, a change of the outputs and the time
  limit end access. Held keys and buttons are released in their own window first. The
  next access is a new one, and an old connection or window name has no part in it.
- The person goes first. Their input releases what the agent holds and drops what it
  still waits to do. The agent can then type, click and start nothing until the person has
  let go of every key and button and done nothing for `quiet-seconds`, 2 by default. It has
  to read the list of windows again before it goes on. A pointer that moves less than 3
  pixels from where it was last counted is not input. The time limit runs on.
- A listed name keeps the program and arguments it had at login. If a profile reload
  changes them, access ends and stays off until the next login.
- At most four applications that an agent started run at the same time.
- It reaches no screen contents, clipboard, X window, command or administration.
  [`reach="desktop"`](#the-whole-desktop) is the one exception, for the commands
  named there.

Nothing on the screen says that access is on, also with `reach="desktop"`. The [`agent` and `agent-log`
files](scripting.md#what-an-agent-did) do. A panel may show them.

Know these limits before switching it on:

- The connection proves the user and the host namespace, not which program it is.
  While access is on, any program of the user can take the one place. The log names
  the program that did.
- Session cannot tell an event which was injected into a real keyboard's device file
  from a key press. A program needs access to the input devices for that.
- Session compares the path and arguments of a program, not its file. List only
  programs that the user's other programs cannot replace.
- Input can do whatever the application can. List only applications in which a wrong
  key does no harm. Never list a terminal, a password prompt or a signing tool.

#### The whole desktop

The owner decided on 2026-12-27 that the config may open the whole desktop to
this access, with the same chord. `reach="desktop"` is the one exception to the
list of applications above. Everything else there stays as it is, above all what
ends access. It adds:

- every native window of the login, terminals included, except those of a recipe
  with [`agent-access="never"`](configuration.md#the-whole-desktop), which can also
  keep an X group out of actions and pictures;
- X windows, but only if the config has a working [`passphrase`](configuration.md#a-passphrase-prompt)
  entry. The agent sees the main windows, except those of a kept group or of an unknown one. It
  sees no dialogs or menus, and no key or click goes to a dialog that has the focus. That is no
  protection, since the type of a window is the program's own word. Only the mark keeps a prompt
  out. The agent can type into the one that has the focus, click in it with the left button, and
  close each by its name;
- the start of every application registered at login, as the person's own shortcut
  starts it. One without a recipe runs unconfined. One whose recipe has
  `capture-output` is not among them;
- the window manager's named actions. Logout, reload of the profile, restart of the
  window manager and starting applications are not among them;
- closing a native window that the agent sees, by its name;
- one picture of one screen for each request.

Session guarantees:

- An action, a close or a start is taken only outside such a pause, and only one action at
  a time.
- An action that the window manager does not have yet is cancelled by the person's
  input and by everything that ends access. One that it has may still finish.
- A window that is kept from the agent has no name for it. An answer never says that
  there is such a window. While it has the focus, the agent is paused, as it is
  while the person types.
- There is no picture while access is off, under the lock, or while a window that is kept
  from the agent is on any screen, also as a preview or where another window covers it.
  The answer is `busy`. A window that has closed counts until it has left the screen, and so
  does a screen whose content Session does not know.
- A picture goes only to the process that has the agent's connection, once, as memory that
  nobody can change afterwards. Session writes none to disk. One that was not taken goes
  after 2 seconds, or with the access.
- The lock screen, the greeter and the shell get no input from it and cannot be closed by it.
- Without `passphrase` in the config no X window has a name for the agent or gets input from it.
  With it, a key goes only to the X window that has the focus, or to a program of the same X group
  that has grabbed the keyboard. No other group gets it. A click goes only to a place where the
  screen shows that window, and none is sent while a program has the person's pointer.
- A key or button that the agent holds in an X window comes up when its input ends, also at a lock and
  when the X server's queue is full.

Know these limits as well:

- **It has the authority of your account.** A terminal takes any command, and the
  pause and the time limit do not bound what a command started.
- The window manager's actions work on the focused window, whatever it is. They can
  move the focus from or onto an X window, and can move or resize one. That includes a
  passphrase prompt that is an X program without the mark. Your next keys go to the window that
  has the focus.
  **Type a passphrase only after access is off.**
- **The entry does not prove that gpg-agent uses it.** Session does not read gpg-agent's files. If
  they still name another pinentry, that prompt has no mark, and the agent can type into it.
  [See which one it starts](configuration.md#the-whole-desktop) before you rely on the entry.
- **`passphrase` covers gpg-agent's prompt and no other.** With it the agent can type into any
  other X window that asks for a password: a prompt of another program, `sudo` in a terminal, the
  login page in a browser. The agent can also use whatever you are logged in to in that browser.
  Session does not know what a window asks for.
- Programs of one X group can read each other's windows and keys. What the agent types into an X
  window is no secret from the other programs of its group.
- **A picture shows everything that is on that screen**: X windows, terminals, mail and web
  pages. A picture can show a passphrase prompt that is an X program without the mark, such
  as today's pinentry, and whatever can be read in it. This is one more reason to type a
  passphrase only after access is off.
- The title of a window that is kept from the agent can still be in a picture, such as in
  a tab bar or in the panel, while the window itself is on no screen.
- A program that you started and gave `capture-output` can show what it captured in a window
  of its own. The agent's picture then has that too. Session knows whose window it is, and
  not what the program drew in it.
- A picture that was taken cannot be called back. A program without a recipe has the rights
  of your account, and this section does not bound what it captures.
- The mark works for native windows that Session starts with the marked recipe, and for
  every window that comes through the X socket of a marked group. Session does not
  recognize a prompt by itself. One that another program starts has no mark. For
  gpg-agent there is [a way to give it one](#a-passphrase-prompt).
- The mark bounds this access and other confined groups. It does not bound a program that
  already runs with the rights of your account.

#### A passphrase prompt

With `passphrase` in [the config](configuration.md#a-passphrase-prompt), Session starts the prompt
that gpg-agent asks for through `sophia passphrase`. Session guarantees:

- Whoever runs `sophia passphrase` chooses neither the program, nor its arguments, nor its recipe.
- The recipe has the mark and an X group of its own. The limits above for a window that is kept
  from the agent hold for all of the prompt's windows, and programs of other X groups cannot read
  them or their keys.
- What the prompt and gpg-agent say to each other goes through their own pipes. Session and
  `sophia passphrase` hand the ends over and never read them. What the prompt writes to stderr is
  thrown away.
- Only a program of the same user, outside of every sandbox, can ask. There is one prompt at a
  time, and none starts while the screen is locked.
- If gpg-agent or `sophia passphrase` goes, Session ends the prompt. Nothing starts a prompt
  without the mark instead.

It does not guarantee this:

- **Any program of your account can ask**, with words of its own, and gets what you type into
  that prompt. An agent in a terminal is such a program. Type a passphrase only after access is
  off, and only if you know what asked for it.
- Such a program can also change the configuration of gpg-agent, use a key that gpg-agent still
  has open, replace the prompt program if your account may write it, or put a socket of its own
  in place of Session's and so take or stop a question.
- A prompt in a terminal is not protected, nor one of sudo or of a browser.

#### What a confined X program sees

A program with a `confined-x` recipe sees, read-only, `/usr`, the socket of its own X group and
its X cookie. Fonts need two more directories, because each GTK or Qt program would otherwise
read every installed font at its start: `/etc/fonts`, the system's font settings, and
`/var/cache/fontconfig`, the system's list of fonts. Session checks both at each start and shows
one only if it is a real directory that belongs to root and that nobody else may write. If not,
the program starts without it, and the log names the directory once. A link in them leads only
to what the sandbox shows anyway.

The person's own fonts, `~/.config` and `~/.cache` stay out. The list usually names only fonts
under `/usr`. If root ran `fc-cache` with a person's home, it can also name the font files there,
and the program can read those names but not the files.

### Local confirmation

Personal review on a bound console requires a second input from the
owner for enrollment or one-time approval. The protected login manager
chooses the trust boundary before Session opens the seat. It supplies
one of two `O_PATH` handles, neither of which carries input.

- An event directory pins one owner keyboard. Failure to resolve it
  ends startup. There is no fallback to another keyboard.
- The exact `/sys/class/input` directory authorizes the eligible keyboards
  on the authenticated seat at startup. Use this only where the owner
  controls all of them. An untrusted physical USB keyboard present at
  login could otherwise approve a prompt.

For each event directory the
[backend](../crates/sophia-backend-live/src/input/libinput/roster.rs)
requires sysfs, a current input class link to the same directory,
a matching filesystem and inode, a nonzero bus other than the virtual
bus and a path outside the virtual device tree. Missing information
refuses the selection.

Session requires native scanout and matches each node against
the current libinput roster. The input worker reports startup only after
its first successful bounded read. Explicit device paths publish their
initial announcements during that read. The worker preserves batch order
and lets the owner drain the queue. Require at least one matching
nonvirtual keyboard that advertises both F12 and Pause through libinput.
A power button with keyboard capability alone cannot keep approvals enabled.
Session pins the seat and minted device IDs. Removal retires that ID.
New devices and replacements cannot join this set. Losing the last
member disables new admissions through this console for the rest of
the Session. Selection consumes the startup handle even on failure.

The [input path](../crates/sophia-session/src/live_session/input.rs)
reserves F12 during a personal review. Hold F12 for one to five seconds
and release on the same eligible keyboard. Both events must follow full
presentation and the console request for this review. Session rejects
events over 500 ms old, future timestamps, repeats, an unmatched release
and activity on another device. Other activity cancels the review.
The captured key and its release stay out of application input even if
the review ends early. Pause still takes precedence in the same batch.
The owner console must also approve the same review. Neither input alone
establishes consent. A trusted standing invocation still requires the
exact enrolled Assistant, fresh proof, the console decision and a
visible indicator. It requires no new gesture.
The personal review warns when standing consent can authorize access
without F12. A one-time decision still requires the gesture in that
case. Pause stops access and withdraws standing consent. While idle,
Pause on an eligible keyboard also withdraws standing consent for
the registered Assistant, even without a dedicated request key.

The gesture only enters through native input. No 9P or XTEST operation
can supply it. Trust the host kernel and its device and sysfs mounts.
Matching a node cannot establish that the keyboard is exclusively held,
that it is protected against event injection or who pressed the key.
The stock desktop entry has no trusted selector and issues no grants.
The [opt-in entry](#existing-desktop-entry-on-void-linux) establishes
the protected path after PAM. The disposable desktop test exercises
the console without local input.

#### Assistant key

The [private login manager](#private-login-manager-entry) can reserve
Linux `KEY_ASSISTANT` (0x247) for one registered Assistant. This mode
trusts Session's native input path to report intent. The manager still
chooses the keyboard, registration, permission limits and lease. Use it
only where the owner controls that keyboard and it has a dedicated key.
Other keyboards and profiles without this option retain normal routing.

A protected manager may put `--assistant-scroll-lock` first in its private
Session argument array to substitute Scroll Lock (Linux 70) for Assistant.
Require button mode and reserve the key on the selected keyboard only.
The original Assistant key then passes through normally. The substitution
does not change F12 confirmation or the priority of Pause.

While unlocked and idle, hold Assistant for one to five seconds and
release it on the selected keyboard. Session consumes both events and
accepts each only within 500 ms. A short tap, repeat, lock, removal or
other local activity cancels the request. No public file can trigger it.

The first request reviews a pending selection. A changed service
generation requires catalog review. Both require a separate F12 gesture
after presentation and grant no access. Invoke again to request access.
Each invocation needs a fresh proof and visible indicator. Ask mode
also requires a fresh F12 gesture. Standing consent permits the presenter
to approve this invocation without F12. There is no automatic renewal.

If a review expires or another input interrupts it, start again with
a fresh hold. The previous proof, receipt and gesture cannot carry
over. Session sends the requester its intent and challenge together.
Cancelling before that send leaves the requester idle. Interrupting a
proof in flight can still end the connection for this login. If the
Assistant stops, Session shows `Assistant unavailable for this login`
for three seconds on the unlocked desktop and on later valid holds.
Ordinary pointer motion leaves the message visible and still interrupts
access. The message gives no access and accepts no confirmation.

In button mode the signer has one second to issue the proof. This
bounds its wait if a request never reaches it. The manager allows
up to 29.5 seconds from the request for the whole review, including
the proof and any indicator. The last 500 ms of the 30-second budget
are for collecting the result only. During a wait for a new question,
another hold signals that the previous attempt ended. The manager
leaves the new request queued for its own instruction.

#### Attended focus check

For the [one-login check](notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#one-attended-assistant-check),
add `--attended-check` to the desktop kit with `--focus-agent`,
`--inspection`, one command and `--while-unlocked`. The installer limits
Session to five minutes and starts the private argument list with
`--assistant-f9` and `--assistant-status`. Only this kit reserves plain
F9 (Linux 67) on the selected keyboard. Scroll Lock passes through.
F12 still confirms and Pause still stops the Assistant.

**Build and rehearse without activating.** Use a clean revision. Follow
the [desktop entry build](#existing-desktop-entry-on-void-linux) to pin
the existing command in `SOPHIA_DESKTOP_ENTRY` and the patched daemon in
`daemon`. Set `wm`, `profile` and `core` to the reviewed files and `kit` to
a fresh private path. Require two inert startup clients in the same
workspace, initial focus on the right, pointer focus disabled and no
host admin. Keep the two displays and keyboard available for the later
physical check. Package as the intended login account with the actual
ownership of the WM and its ancestors visible. From the checkout in
one `cargo-slot sophia bash` shell, with no trial feature enabled, run

```sh
set -eu
cargo build --offline --locked -p sophia-session --features assistant-login,assistant-signer \
  --bin sophia-assistant-login --bin sophia-assistant-signer --bin sophia-assistant-action \
  --example sophia-assistant-focus --example sophia-assistant-takeover
cargo build --offline --locked -p sophia-cli -p sophia-factotum -p sophia-factotum-pam \
  --features sophia-cli/native-session,sophia-cli/experimental-native-frame-transaction,sophia-cli/experimental-native-frame-readback
python3 -IS tools/assistant_login/package.py "$kit" --wm "$wm" --profile "$profile" \
  --core "$core" --greetd "$daemon" --desktop-entry "$SOPHIA_DESKTOP_ENTRY" \
  --command focus-column-prev --inspection --while-unlocked --focus-agent --attended-check
cargo build --offline --locked -p xtask
SOPHIA_XTASK="$CARGO_TARGET_DIR/debug/xtask" python3 -IS tools/assistant_login/check.py "$kit/login.zip"
python3 -IS tools/tests/assistant_login_guide_test.py
```

The package check uses a private root and refuses to replace an
installation. It does not select a live login. Keep the archive digest
and inputs together. Before activation require a fresh one-use handoff
and recovery check for the exact installation. Never run an earlier
kit's `start` script. Use the tracked guide below.

Session allows one command for the entire F9 login. It spends that
allowance before forwarding the request to the window manager. A failed
or unconfirmed command still uses it. After that, Session rejects any
new request before contacting the owner. Pause can still withdraw
standing consent. The limit is independent of the status file and
applies even if the observer has stopped.

Check that the selected keyboard advertises F9, F12 and Pause before
the login. A tap of plain F9 is consumed even if it is too short.
Shift, Control, Alt or Super on any keyboard on the seat leaves F9
available for shortcuts, including Ctrl+Alt+F9 for terminal 9. Session
also leaves F9 alone if modifier state is unknown or a modifier changed
earlier in the input batch. A release follows the route of its press.

Hold plain F9 and release it as soon as the desktop says
`Release F9 now`, or after two seconds if the cue is missing. Session
tries to show the cue once, between one and 4.5 seconds after the press.
The cue has no receipt and cannot count as a review or indicator. A
failed paint leaves the hold rules unchanged. The request starts only
on release. F12 still needs a separate hold and release during review
and has no timing cue.

The unprivileged Session creates a new mode 0600 file at
`/run/user/UID/sophia-assistant-PID.status`. Use only the current
Session's file. It contains ordered stage names and counts of covered
heads. The writer receives no keystrokes, timestamps, identity, command
names or desktop content. A missing, incomplete or over-limit record
leaves the check unconfirmed. The login account can change its own file.
It grants no access and cannot establish a physical observation.

`Ready` follows keyboard selection and the startup announcement.
`Requested` means Session accepted a hold. `ReviewQueued` means the
compositor accepted the notice. Only `ReviewPresented` records a receipt
covering all current heads. Check the count against the expected displays.
`Enrolled` alone permits no action. On invocation require
`IndicatorPresented` before `Granted`. Verify the focus change by eye
even if `CommandReceived` appears. Wait for `GrantEnded` before testing
idle withdrawal. Require `Withdrawn` after Pause and end the login.
Never send another request to infer whether withdrawal succeeded.
The writer closes with `End` on normal shutdown or `Limit` at 128 stages.

Run the [read-only guide](../tools/assistant_login/guide.py) as the login
account on the current Session's file. Supply the number of physical
heads expected at every review and indicator. For example, on two heads
run the following command after substituting the current PID.

```sh
python3 -IS tools/assistant_login/guide.py --heads 2 "/run/user/$(id -u)/sophia-assistant-$pid.status"
```

Use `--finished` to check the complete record after logout. The guide
stops on an unexpected stage, a missing withdrawal, incomplete coverage
or a client failure. It never selects a login, sends input or checks the
greeter. Its live deadlines use the time the guide observed each stage.
The status file has no timestamps. Record the visible result and the
return to the ordinary greeter separately.

**Pause during the grant.** For that check, add `--hold-for-pause` to
both `package.py` and `guide.py`, including when using `--finished`.
Use a fresh attended installation. This selects the
[takeover client](../crates/sophia-session/examples/assistant_takeover.rs).
It makes the same single request, confirms the focus change by reading
9P, then keeps the streams open until shutdown or the existing ten-second
lease ends. It sends no more commands. The login has the same permissions.

After the guide reports the command, check that both displays showed the
indicator before focus moved left once. Press Pause once **while the
indicator is still visible**. Require `Withdrawn` before `GrantEnded`. An early grant
end, client failure or timeout stops the check. A completed file can
establish order only. Log out and check the greeter as above.

The supervised `manager::withdrawal_executables` and
`manager::takeover_executables` cases check idle and active withdrawal
respectively with supplied input. Set `SOPHIA_ASSISTANT_SIGNER_PEER`,
`SOPHIA_ASSISTANT_FOCUS_PEER` and `SOPHIA_ASSISTANT_TAKEOVER_PEER` to
the signer and respective examples built above. After restart each
case requests once and withholds F12. The review must expire without a grant.

If a hold ends before `Requested`, stop at the first reported reason.
These labels describe what Session observed. They cannot identify a
fault in the keyboard.

| Status | What ended the hold |
| --- | --- |
| `HoldTooShort` or `HoldTooLong` | The release fell outside the one-to-five-second window. |
| `HoldStale` | The event failed the 500 ms freshness or timestamp check. |
| `InputInterrupted` | Other input or a conflicting gesture interrupted the hold. |
| `HoldExpired` | The next input interrupted a hold already past its release deadline. |
| `AuthorityUnavailable` | The connection to Factotum closed. |
| `DisplayUnavailable` | The window manager or display could not service the request. |
| `SeatChanged` or `SessionStopping` | Session locked, invalidated the input state or stopped. |

After `Requested`, `RequestRejected` before `WaitingForOwner` means
the F9 login has spent its command. After `WaitingForOwner` it means
the owner's instruction arrived after the request ended or no longer
matched it. Earlier builds also used that label for interrupted holds.

During a live grant, `InputInterrupted` before `GrantEnded` means
Session handled other input while the grant was outstanding.
`GrantEnded` alone says nothing about the outcome of a command.
Stop the check if the supervised client exits or the Assistant becomes
`Unavailable`. The [focus agent](#confined-focus-agent) can report
one of three failures through its exit status.

| Stage | What the bundled client reports |
| --- | --- |
| `ClientCommandUnconfirmed` | The invocation failed or returned an outcome other than committed. |
| `ClientInspectionFailed` | The client could not obtain a valid, ready snapshot for the approved generation. |
| `ClientFocusUnconfirmed` | The client received a commit but did not observe a qualifying focus change before the deadline. |
| `ClientExited` | Session observed an exit without a recognized failure report. |

Only interpret the first three labels with the pinned focus agent.
Another program can exit with the same codes. `Unavailable` without a
client label means Session did not record a supervised exit. It can
also lose the instruction channel. None of these labels establishes
that an action occurred or that retrying it is safe. Session records no
raw exit value or client text. Never repeat a command to recover a
missing result.

### Local owner console

The [private console](../crates/sophia-session/src/operator/admission/owner.rs)
is an optional channel between Session and a trusted local presenter.
It has no listener, attach operation or client-visible path. The launcher
must protect both endpoints and their holders. Bind one dedicated Unix
stream with `bind_owner` after creating or restoring the seat and before
its first attempt in this Session. Session sets close-on-exec on its end.
Keep all duplicates away from agents, role clients and the SSH relay.
Once bound, the seat refuses a replacement and refuses in-process
decisions, including after disconnect.

The trusted presenter must create the pair and keep its endpoint.
Session pins the socket peer with Linux `SO_PEERPIDFD` at binding and
checks that process throughout admission. The grant watches the socket
and the peer process for each display. Failure to obtain a process
reference refuses the binding. Passing a duplicate cannot prolong
authority past the original presenter's exit. The process reference
cannot identify who holds a duplicate while the creator lives. Do not
let a long-lived broker create the pair on behalf of a shorter-lived
presenter.

For a personal checkpoint handoff the
[presenter](../crates/sophia-session/src/operator/admission/presenter.rs)
uses `CheckpointCustodian::assistant_presenter` for selected Assistants
or `OwnerPresenter::pair` for a console with no selections. Give only
the Session end to the launcher. After binding the selected native keyboard, Session
writes a 56-byte startup record once. A failed or partial write prevents
operator startup. The disposable console has no startup record.

| Byte range | Meaning |
| --- | --- |
| 0–7 | ASCII `SOPHOW01` |
| 8–39 | Fresh 32-byte seat value |
| 40–47 | Session generation as a little-endian unsigned 64-bit integer |
| 48–55 | Last allocated attempt in the restored policy, in the same encoding. Zero on creation. |

Call `startup` once in the protected presenter process. Reject an
unknown format, zero seat, zero generation or exhausted attempt counter.
Keep this Session and seat for the lifetime of the pair. Accept only
larger attempt numbers and never move the lock epoch backward.
These startup facts carry no identity, policy or approval.

Both trials use `admission_turn`. The disposable desktop calls `begin`
and dispatches one challenge to a worker outside the owner loop.
The personal test calls `begin_assistant` and lets Session advance the
[proof exchange](#proof-exchange-on-the-owner-loop) on each turn.
Keep observing lock, stop and custody while waiting. Refuse a late
proof after cancellation. Failure to queue the challenge cancels the
attempt.

Call `poll_owner` with the current display receipt. After every head
qualifies, Session writes one newline-terminated JSON object of at most
4,096 bytes. It includes the stage, a fresh 16-byte receipt as an array
of integers, the Session and lock epoch, attempt, credential generation,
principal type and number, key fingerprint, source, expiry, desktop,
profile, consent, lease in milliseconds, command names, catalog generation
and optional inspection generation. An SSH source identifies the host by
its key digest. A local source identifies the launch principal, namespace
and audience. The trusted presenter must verify the entire request against
its own intent. Never expose receipts or proof material in logs.

The personal question also includes `binding`, an array of 32 bytes
containing the [signed statement digest](#signed-bytes). This binds the
question to the fresh SSH session ID or protected launch generation
even when the displayed source is unchanged. Keep the digest off screen.
For a personal local launch, `source.launch` carries the nonzero launch
generation assigned by Session. The SSH session ID stays off the wire.
Use compact JSON with object keys in lexicographic order, decimal integer
bytes, no extra whitespace and a single trailing LF.

Call `review` outside the Session loop with a future deadline. Passing
an elapsed deadline closes the console. It returns no question on an
idle timeout before the first byte. The next attempt can still use the
pair. A failed proof may consume an attempt without a question. Take
the actual attempt, lock epoch and any local launch generation from
the protected question. Never predict them from a previous answer.
An indication of `AskEveryTime` can narrow remembered consent. Never
infer standing permission from a question. Call `decline` to refuse
one review and keep the console open.

Use `confirm` only for a command or inspection decision already authorized
by the protected owner. Supply the principal, policy, enrollment source,
credential generation, lease and decision independently of the question.
For enrollment the credential generation equals the current attempt.
For SSH require an independent observation of the transport session ID.
Never delegate this call to an application, operator or relay. The
presenter reconstructs the question and checks every byte, including
the receipt and signed binding. Duplicate keys, unrecognized fields
and alternate encodings cannot authorize access.

For a local Assistant, `OwnerReview::admit_assistant` builds that
statement from the protected policy, credential generation, launch
channel, requested lease and the presenter's Session facts. Supply
the channel from the confirmed enrollment. On restart combine the
restored registration with the first fresh launch generation checked
by the signer. Keep that channel for the rest of the launch. Choose
`ApproveOnce` or explicitly invoke existing standing consent. Never
let a question select the decision. A mismatch, including an attempt
to invoke standing consent after withdrawal, sends a decline for this
attempt. A failed reply still ends the console.

Startup has its own caller deadline. The review and any activity
acknowledgment share one absolute deadline. Limit approval to 30
seconds from the question and the remaining credential lifetime.
Session enforces its original deadline separately. A partial frame,
an error or dropping an unanswered review closes the endpoint. Never
skip a queued stale question to search for a match. A successful return
only confirms that the presenter sent its replies. It cannot replace
the local gesture, issue a stream or prove that enrollment was saved.

For a [window input approval](#window-input-approval) the private JSON
frame also carries `window_input`. Its value at enrollment is the string
`ask-every-time`. For admission and activity it is an object containing
the integer fields `application_session`, `seat`, `namespace`, `driver`
and `driver_namespace`, and the opaque 16-character `target` name.
A presenter that does not recognize this scope must refuse it.

The reply is one ASCII byte followed by the 16 raw receipt bytes for
that stage, with no terminator.

| Stage | Reply | Effect |
| --- | --- | --- |
| `enroll` | `E` | Confirm the displayed enrollment, subject to local confirmation on a personal desktop. Issue no stream. |
| `admit` | `A` | Approve this invocation only, with local confirmation on a personal desktop. |
| `admit` | `S` | Invoke the exact enrolled Assistant under current standing consent. |
| `active` | `V` | Acknowledge the indicator. Recheck authority and bind both watches before releasing streams. |
| Any | `D` | Refuse this attempt. |

Only one question can be outstanding. Session polls without blocking.
It accepts a fragmented reply within the original deadline. A short
request write, a malformed answer, extra queued bytes, a mismatched
receipt or a refusal ends the attempt. Do not repeat a failed request.
If Session cancels a personal review before receiving the complete reply,
it retains the unfinished receipt check. No later attempt may start
until Session drains the matching reply. Normally only a late `D`
is valid. The supervised button presenter may already have sent the
exact answer for the canceled stage, so Session also discards that
one answer with its original receipt. A wrong code, mismatched receipt
or extra bytes shut down the console. No late reply can grant access.
The `active` question precedes the grant. Keep the console open and
silent while the grant runs. Only the disposable test host sends
`active` and `stopped` status lines to its launcher.
For a personal admission the presenter requires a different receipt
and the same binding at `active` before answering `V`. After an error
or disconnect there is no automatic reconnection.

The test launcher preauthorizes a fixed fixture. A receipt correlates a
decision to that request. It cannot authenticate a presenter, establish
physical presence or supply human consent. The personal presenter is
library code tested in disposable processes. The installed login path
still needs a trusted manager, protected process custody and qualified
local input.

## Credential protocol

Use [SSH-format Ed25519 keys](https://www.rfc-editor.org/rfc/rfc8709.html)
for both paths. Factotum verifies a fresh [OpenSSH SSHSIG](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.sshsig)
directly against the enrolled key. Require a Sophia-specific namespace
for desktop admission. Keep enrollment and human verification distinct
purposes. Reject a signature issued for any other purpose.

1. Factotum generates a fresh unpredictable challenge for the pending
   attempt. Bind the proof to the challenge, purpose, Session and desktop,
   principal and credential generation, attempt, epoch, channel, requested
   profile and exact scope. Session retains the original request.
2. The protected signer checks the intended destination, purpose, channel
   and scope against its own current request before signing. Never offer
   a service that signs arbitrary challenges for a caller.
3. Factotum verifies the signature over the expected values. Ignore any
   claim to identity from the signature envelope. Require the embedded
   key to match the current enrollment. Retire the attempt on failure
   or consumption. Issue a new challenge on retry.

### Signed bytes

Version 1 uses a standard armored SSHSIG with an Ed25519 public key,
an empty reserved field and SHA-512 as the SSHSIG hash. The namespaces
are `sophia-operator-enroll-v1` and `sophia-operator-admit-v1`.
The message is exactly 64 bytes. Concatenate the SHA-256 digest of
the following statement with the 32 random bytes from Factotum. The signer
must reconstruct the statement, including the channel it actually sees.
Never ask it to sign an opaque digest supplied over the network.

Concatenate the rows in order without padding. Integers are unsigned,
little-endian. Single-byte tags have no length prefix.

| Field | Bytes |
| --- | --- |
| Domain and purpose | ASCII `sophia-operator-v1`, one zero byte, then 1 for enrollment or 2 for admission |
| Seat | 32 fresh random bytes per seat instance |
| Generations | Four u64 values for the Factotum connection, attempt, credential and last lock epoch. The epoch starts at zero. Enrollment uses its attempt number as the credential generation. |
| Desktop and principal | One byte for disposable 1 or personal 2, one for human device 1 or confined agent 2, then the nonzero local ID as u64 |
| Credential | 32 raw public key bytes and expiry in Unix seconds as u64 |
| Scope | Profile byte for Isolated 1, Assistant 2 or Operator 3, followed by consent byte for ask 0 or standing 1 |
| Lease and disclosure | Two u64 values for the requested milliseconds (zero on enrollment) and the WM inspection generation (zero disables inspection) |
| Channel | Exactly one of the encodings below |
| Actions | Exact [administrative catalog](sophia-admin-files.md) bytes from `encode_admin_catalog`, including the final newline. Only sorted, unique policy actions from the current generation qualify. |

The local channel is byte 1 followed by the launch principal, namespace,
launch generation and role audience, each u64. The SSH channel is byte 2,
the 32-byte SHA-256 digest of the SSH host key blob, a one-byte length
and the 32, 48 or 64 bytes of the negotiated session identifier. Reject
missing bindings. The launch principal and the enrolled identity are
distinct. One names a process registration and the other survives it.

#### Window input approval

This private variant requires the Isolated profile on a disposable seat,
ask-every-time consent, an empty action list and no inspection permission.
Enrollment only permits asking for input. On each invocation, the owner
selects one current window in a confined namespace and a driver in a
different confined namespace. For a local launch the driver namespace
must match the registered launch. The owner must supply the actual
admission and confine the peer. A number supplied by a client cannot
establish either fact.

Keep the SSHSIG namespaces and the preceding statement format with these
changes. Use the ASCII domain `sophia-operator-window-v1` and one zero byte.
At enrollment follow it directly with the purpose byte. At admission
insert the following between the zero byte and the purpose byte.

1. Five little-endian u64 values in order, giving the application Session
   generation, input seat ID, target namespace ID, driver admission ID and
   driver namespace ID. The application generation is independent of the
   Factotum connection generation.
2. The exact 16 lowercase ASCII hexadecimal bytes of the
   [window name](sophia-driver-files.md#connection-and-discovery).

The trusted review lists these identifiers and allows keys, buttons and
motion. The activity notice repeats the target. Session releases a
[one-use grant](../crates/sophia-session/src/operator/admission/window.rs)
after acknowledgment. The owner opens it against that seat, driver and
target. Only the resulting 9P socket goes to the client. Failure spends
the grant. Another window of the same application is outside scope.
Retiring the window ends access even if the application replaces it.

Service the driver on withdrawal and on each owner turn. The service
checks the operator lifetime during discovery, on requests and again
after scene resolution. It holds the lease lock through delivery to
the mailbox, repeats and file reply delivery. Closing the driver or
retiring the approval ends the lease. The mailbox tests use simulated
presentation and a supplied admission. They establish no live X11 or
native application delivery. Only the [window mode](#single-window-input)
of the disposable launcher accepts this scope.

The native trial uses the mailbox as the commit point. A successful
driver result alone cannot establish that the application read the event.
The runner also requires the separate witness to check the events and
exit successfully after cleanup.

The separate [X11 trial](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#driver-to-x11-on-crunch-2026-12-20)
binds the confined application, surface generation, X window and
connection before approval. Register one binding per window. Each
reservation uses capacity from that connection's protocol queue.
A request returns through the shared synthetic queue and wakes the
owner. Only that binding can consume the reply. Contention permits
a retry under the original deadline after repeating the scene check.
The owner must check the current presentation and hold the grant fence
through commit. Drop unanswered work on withdrawal or timeout.
Only the signed, single-window grant can discover a routed binding.
The service allows one such driver per binding. It stages hold changes
until the X writer queue accepts the event. Applied records that queue
decision. Verify the application's response independently.

The X authority checks the epoch, admission, grabs, mapping, viewability,
selection and key focus before it queues an exact core event. It never
propagates this event to a parent or to another client. Each press
reserves a release on the same connection. Retry cleanup on contention
before accepting new work. If the window became hidden or deselected
the release, clear its hold silently. The isolated path supports unmodified letters,
digits, space and three pointer buttons. It does not merge physical
modifiers or implement XI2, repeat or general toolkit routing. Keep it
disabled on personal desktops.

#### Demo approval

This variant is the only window permission that a personal desktop admits. It
covers one fixed sequence in one native window: Space, Backspace and one left
click, each down and up. It requires a confined agent from a local launch, the
Isolated profile, ask-every-time consent, an empty action list and no
inspection. The lease is at most 60 seconds. A personal login offers it only if
its [protected selection](#choosing-a-local-assistant) names the target.

The enrollment itself names the target: the recipe, the window's size and the
click position. Session cannot choose them. It adds only the window and its
application, at each use.

Use the statement of [window input](#window-input-approval) with the ASCII
domain `sophia-operator-demo-v1` and one zero byte. At enrollment and at
admission insert the following after the domain.

1. The name of the application's launch recipe, padded with zero bytes to 64.
2. The window's width and height as little-endian i32 values. A click position
   means nothing at another size, so refuse the steps after a resize.
3. The six [driver records](sophia-driver-files.md) in order, 96 bytes. The
   click lies inside the window.

At admission insert the application's admission ID as a little-endian u64 after
the window name.

The grant opens only if this Session itself launched the application of the
window, and from the recipe that was signed. A window of an X client has none.
Both reviews list the recipe, the steps, the click position and the size. The
review of a use adds the application and the window. The activity notice repeats
the window and the time limit.

Profile tag 14 encodes the enrollment in a checkpoint. The name, the size and the
click position follow the tag: 64 bytes and four little-endian i32 values. The
[ordinary driver](#window-input-approval) takes any key, so a grant of this kind
never opens it.

The driver writes the approved records itself, one at a time. Deliver a record
only if it is the next one, the window has the focus and its approved size, and
the click is clear of the notice. A press waits while a key, a button or a
modifier other than Caps Lock and Num Lock is down. Anything else ends the grant,
as do physical input and a lock. The grant also ends one second after the last
step, which leaves the driver time to read its result. What the driver holds then
comes up in the same turn, before that input is routed.

Session offers a window for review only while exactly one application from the
recipe runs and has exactly one window. Otherwise it drops the request before
the owner is asked. A saved enrollment only lets the agent ask. Every use needs
its own proof, review and local gesture.

The [demo agent](../crates/sophia-session/examples/assistant_demo.rs) writes the
approved records and stops at the first that was not applied. The personal login
exists only on Linux. FreeBSD, OpenBSD, NetBSD, DragonFly, macOS and Redox have
none, so nothing there can grant this permission.

To [package a login](#existing-desktop-entry-on-void-linux) with this permission, build
the example `sophia-assistant-demo` and pass `--demo RECIPE WIDTH HEIGHT X Y` in
place of `--command`. The kit takes no commands, inspection or standing consent
beside it.

#### Clipboard approval

A disposable Isolated operator can ask to transfer one UTF-8 value
between its own namespace and one focused, opt-in application window.
Use the [window approval](#window-input-approval) rules and fields.
Replace the domain with ASCII `sophia-operator-clipboard-v1`, a zero
byte and the direction byte. Keep this direction at both enrollment
and admission. The checkpoint restores only permission to ask again.

| Direction | Byte | Sole window review field | Checkpoint code |
| --- | ---: | --- | ---: |
| Window to operator | 1 | `copy_from_window` | 12 |
| Operator to window | 2 | `paste_to_window` | 13 |

The review field holds `ask-every-time` at enrollment and the same
target object as window input at admission and activation. The
indicator must show direction and window. The operator may retain
received text. The application decides how to use text it receives.
Neither grant authorizes keystrokes, toggle actions, a reverse transfer,
access to other windows or access to a system clipboard history.

Session supplies the authenticated application stream, driver admission,
current projection, live [portal policy](portal-authority.md) and lock
fence. Check both confined namespaces, their publish and request rights
and the exact transfer direction. Require the same focused, presented
window and live indicator through each turn. Lose either and both
connections end. A new selection needs another signed admission.
The [private files](sophia-desktop-files.md#one-clipboard-transfer)
serve cooperating clients in the [installed disposable trial](#native-clipboard-transfer).
Ordinary desktop launch does not supply these streams.

#### Toggle approval

The [semantic trial](native-semantics-files.md) uses the same disposable
profile, target fields and fresh approval procedure as window input.
Choose one enrollment for a principal. An existing input grant cannot
open a semantic stream. A semantic grant cannot open a driver stream.
The recipient occupies the driver fields in the statement.

For both enrollment and admission use the ASCII domain
`sophia-operator-toggle-v1`, a zero byte and one permission byte.
Use 1 to read the state and 2 to read and activate the toggle. Then
append the same fields as for [window input](#window-input-approval),
starting with the purpose at enrollment or the application Session
generation at admission. This preserves all existing window input
statements. The protected checkpoint uses profile bytes 5 and 6 for
these two Isolated enrollments. Byte 4 continues to mean input only.

The presenter receives `window_semantics` in place of `window_input`
with the same target object or enrollment marker. The additional
top-level field `toggle` must equal `read` or `activate` respectively.
The latter includes reading the state. Verify both fields at every
stage. The review and indicator identify the requested permission.
The [installed reviewer](#one-native-toggle) accepts these fields only
for the chosen right and native target. It rejects additional grants.

The [Session owner](../crates/sophia-session/src/operator/admission/window.rs)
resolves the exact registered target, binds the operator generation as
the lease and checks the presentation on every turn. Hold the operator
revocation lock across each nonblocking turn, including completion and
reply delivery. Withhold the scene on cover, custody loss or any doubt.
Losing the approval, the focused window, the seat epoch or the lease
closes both streams. In the disposable installation the same supervised
process supplies the surface and producer streams. Check both sockets
against its launch PID and UID before accepting the pair. Wait for the
focused target to be fully exposed in a completed CPU composition.
The production desktop has no such handoff.

#### Desktop approval

The [private desktop files](sophia-desktop-files.md) require a distinct
Operator enrollment on a disposable seat. Require a new signature,
one-time approval and a protected activity notice for every admission.
Exclude standing consent, personal seats, windows, inspection and commands.
Driving an unrestricted application could confer the user's account
authority. The reviewer must see that warning before allowing input.
The recipient may retain images even after revocation.

Start the statement with ASCII `sophia-operator-desktop-v1`, a zero byte
and a permission byte. Use 1 for input, 2 for frames and 3 for both.
Append the ordinary statement starting at purpose, without window fields.
The checkpoint uses profile codes 7, 8 and 9 respectively. It restores
the enrollment alone. Never infer one permission from the other.

Verify the exact `desktop_access` object with booleans `input` and
`frames` at enrollment, admission and activation. Both false is invalid.
There must be no `window_input`, `window_semantics` or `toggle` field.
The indicator names both the granted and withheld permissions and the
stop key. The test owner passes only the selected descriptors. The disposable
installation accepts input alone, frames alone or both. Personal access
remains disabled.

A single screenshot has its own statement. Start with ASCII
`sophia-operator-capture-v1`, a zero byte and the ordinary statement
starting at purpose. Omit the permission byte and window fields.
Checkpoint code 11 remembers eligibility to ask for one screenshot.
Require the field `capture` with string value `once` at every review
stage. Omit `desktop_access`, launch and window fields. Warn that the
recipient can save the image. Show one screenshot and the stop key on
the indicator. The only descriptor leads to `capture-v1`. This approval
cannot start a stream or issue input. Remote holders and their dependent
agents cannot request this scope.

The [owner](../crates/sophia-session/src/operator/admission/desktop.rs)
serializes each turn under the lease. Supply only completed, ordinary
application pixels and current scenes. Stop before review, lock, loss
of coverage or local takeover. Release holds on the original target
before accepting more work. The fixture supplies these facts. It cannot
establish trust in a real display or keyboard.

#### Encoding examples

These are independent encoding checks with synthetic bytes. Each example
uses a 32-byte seat filled with hex `11`, key bytes `22`, host digest
bytes `33` and a 32-byte SSH session identifier filled with `44`.
Use connection generation 1, credential generation 1, lock epoch 0,
personal desktop, confined agent 1, expiry 2000000000, Assistant,
ask every time and no inspection. Append these two ASCII lines with LF
after each, including the last.

```text
v1 catalog 5 1
v1 command policy 10:focus next
```

Each statement is 265 bytes. Compare the digest before concatenating the
nonce. The examples reuse fixed byte patterns solely to check encoding.
Real admissions require fresh transport and challenge values.

| Purpose | Attempt | Lease in ms | SHA-256 in hex |
| --- | --- | --- | --- |
| Enroll | 1 | 0 | `d1f5c14690efd2877d83e3fa118eb18ca6105b84cdc980cd1a60b2174d0696eb` |
| Admit | 2 | 10000 | `dce907a4817b67cfb7e645ee7a8679c594f94d2901009f1575e084c705443cb2` |

### Private Factotum extensions

These three commands extend the [private owner view](factotum-launch-authentication.md#private-owner-view)
after initialization. Use its version 1 header, response kinds and
556-byte record cap. They are unavailable to ordinary role clients.

| Kind | Body after the header | Success |
| --- | --- | --- |
| 10 OperatorBegin | purpose u32 (1 or 2), statement digest [32], public key [32] | Challenge containing a new nonce |
| 11 OperatorVerify | digest [32], armor length u32, 1–512 ASCII bytes | Done after verification |
| 12 OperatorCancel | digest [32] | Done, including when absent |

Session allows one attempt per seat and counts 30 seconds from submission,
including the approval step. Factotum keeps at most eight challenges on
the control handle for 30 seconds each. A duplicate digest gets `EBUSY`.
Capacity or entropy failure gets `EAGAIN`. Bad framing gets `EINVAL`.
The first well-framed verification consumes the challenge before checking
the signature. Failure gets `EACCES`. A missing or expired challenge gets
`ESTALE`. Abandoning the request cancels the attempt. Dropping the control
handle discards the table. No failed path admits a client.

Only the owner can settle the exact verified statement. Confirming enrollment
issues no stream. A separate admission needs one-time approval or a trusted
invocation of a standing Assistant. Withdrawal while idle is supported.

To change scope or restore standing consent after a stop, repeat enrollment
with a fresh proof and explicit owner confirmation. The same unexpired
key can stay with the same principal. Keep its original expiry and assign
a new generation. Changing the expiry requires a replacement key. A key
retired by replacement or removal cannot be enrolled again.

The seat holds at most 16 current credentials, 256 current and retired
keys combined and 4,096 SSH transport identifiers. It refuses new entries
at capacity without evicting revocations. Stop and removal remain available.

### Local launch

The private trial pins each credential to the approved source. The review
shows the local launch principal, namespace and audience, or the SSH
host key's SHA-256 digest in hex. These fields already occur in the signed
statement. Admission and reapproval with the same key require an exact
match. Changing source requires enrollment with a replacement key and
explicit confirmation. The launcher must keep the meaning of each local
identifier stable across restarts. Retire the enrollment before reusing
an identifier.

Reuse [Factotum launch authentication](factotum-launch-authentication.md)
for launch, namespace and audience checks. That exchange establishes
custody of a provisioned channel. Deliver the challenge only on the
protected path for this launch and bind the response to its generation
and audience. Restrict each agent's signer to its own protection domain.
If Session signs on behalf of any launch it admits, the signature adds
no independent credential check. A pidfd tracks process lifetime only.
Refuse admission until both credential and confinement checks pass.
Local launches need no SSH listener. The trial requires a protected
namespace client on the seat's own Factotum connection. A host process,
an observation grant or another role fails this check. The command and
inspection workers check the registration, supervisor custody and peer
lifetime before operations. Only a confined agent can enroll through
this path. Two current agents cannot share one launch policy tuple.
This restriction alone cannot establish signer isolation.

The [protected agent test](../crates/sophia-session/tests/support/operator_signer.rs)
runs the same executable in two private namespaces. Each generates a
test key, reconstructs its fixed scope and signs only enrollment
and admission. Session checks the private rendezvous peer against the
supervised process and binds approval to that launch. The fixture
passes the granted command descriptor on the separate local rendezvous.
The 9P stream itself carries only 9P. Each child verifies its command
catalog and checks refusal after removal while its launch is still live.
Each domain sees its own key directory in the test launcher's private
tmpfs. The test replaces both processes and the Session owner. The new
processes get read-only access to their respective test keys. The
revoked agent cannot return. The other must sign a fresh admission.
The trusted fixture owns this temporary filesystem. It disappears with
the test. This case exercises launch custody. The agent itself holds
the test key.

### Isolated Assistant signer

For a personal Assistant, provision one key in a separate protection
domain per agent. Build the [signer library](../crates/sophia-session/src/operator/admission/checkpoint/signer.rs)
with `assistant-signer` for that process. Keep its key directory and
signing endpoint out of applications. Session gets only the public key
and one end of a private proof channel. No public file, listener
or general signing service exposes this operation.

The trusted launcher assigns a stable directory owned by UID 0 with
mode 0700. Only explicit provisioning can create `identity` there.
`AssistantKey::provision` generates an Ed25519 key with OS randomness,
creates the file exclusively, syncs the file and directory and returns
the OpenSSH public key. For a standalone installation, run
`sophia-assistant-signer --provision` as root in the isolated provisioning
domain with just this directory writable as the working directory. The
only output on success is the public key and a newline. Capture it for
the owner's independent [selection](#choosing-a-local-assistant). A
repeat attempt fails even if the first process lost its output.
On subsequent starts give the signer read-only access. Loading requires one regular file owned
by UID 0 with mode 0600, one link and 1 to 1,024 bytes of canonical
unencrypted OpenSSH Ed25519 private key data. Neither operation follows
a final symlink. A failed write or a missing or damaged key requires
owner recovery. Never generate a substitute on restart. The filesystem
and process boundary protect the secret, including any backup.

The signer creates a Unix stream pair and passes one end to the trusted
launcher. Keep the other end in the creating process. Before
[handoff](#policy-checkpoints), `attach_assistant` checks the agent,
registration and key against the protected selection or committed
policy. It also checks channel shape and uniqueness. Both receivers require
quiet unnamed streams. They reject duplicate agent numbers, public
keys or socket inodes. The launcher and Session check the creator's
pidfd. The check detects creator exit. It cannot distinguish copies of
the same endpoint while the creator lives, so enforce confinement.

The protected caller gives `AssistantSigner` the seat, Session number,
last attempt, policy, approved launch registration, minimum lock epoch
and any restored credential generation independently of the proof
channel. It chooses enrollment or admission and the lease for each
call. On initial enrollment the service generations come from Session.
The requested commands and whether inspection is allowed remain fixed.
Enrollment uses its attempt number as the candidate credential
generation. Signing it cannot establish that the owner accepted it.
Recreate the signer for a new Session, launch, registration or scope.

An explicit stop can withdraw standing consent between invocations.
For admission only, a signer holding standing consent also accepts the
exact digest of that same invocation with consent reduced to ask each
time. It constructs both statements itself. After sending that proof
it keeps the reduction and refuses a return to standing. No other
field may change. The presenter can use `asks_each_time` to detect
withdrawal and reduce its own expectation. A standing decision cannot
answer that question. Require a new local approval.

#### Launcher control of the signer

Build the [standalone signer](../crates/sophia-session/src/bin/assistant_signer.rs)
with `assistant-signer`. The normal desktop does not start it. Run one
supervised process per Assistant in a private domain. Mount only that
agent's protected key directory as the read-only working directory.
Pass no arguments, clear the environment and close unrelated descriptors.
The program requires core dumps disabled and the process marked
undumpable before loading the key. Memory locking uses Factotum's
best-effort hardening. This no-argument mode cannot provision a key.

The protected launcher creates an unnamed Unix `SOCK_SEQPACKET` pair
with close-on-exec. Give one end to the signer as standard input.
Keep the other in the launcher. Keep both processes in the same
monotonic clock domain. This [private channel](../crates/sophia-session/src/operator/admission/checkpoint/control.rs)
never enters Session or the agent. Only Session receives the other end
of the signer's separate proof stream. Neither socket is a 9P export.

Call `attach_assistant` before `assistant_presenter`. Supply the agent
and its launch principal, namespace and audience from the protected
registration. Never derive those facts from the signer. A new selection
must match that registration. Otherwise require a current committed
policy for the same agent and registration. A mismatch cannot fall
back to another identity. The signer checks the key against its own
before returning its stream. The launcher checks the returned agent
and key before giving Session the stream.

Each row below is one packet. All integers are unsigned and
little-endian. Only the second packet carries a descriptor. Reject
truncation, extra fields, unexpected descriptors and out-of-order
messages. Close the channel on a protocol error.

| Direction | Contents |
| --- | --- |
| Launcher to signer | ASCII `SOPHSI01`, then one [checkpoint record](../crates/sophia-session/src/operator/admission/checkpoint.rs) for a local Assistant. Generation zero marks a new selection. The initial catalog and any requested inspection generation use 1 as a placeholder. |
| Signer to launcher | Agent number as `u64`, 32 raw public key bytes and one Unix stream via `SCM_RIGHTS`. |
| Launcher to signer | 32-byte seat followed by three `u64` values for Session number, last attempt and minimum lock epoch. |
| Signer to launcher | One byte equal to 1 for readiness. |
| Launcher to signer | Operation byte followed by three `u64` values for sequence, lease in milliseconds and the absolute `CLOCK_MONOTONIC` deadline in nanoseconds. |
| Signer to launcher | Matching `u64` sequence followed by one outcome byte. |

The first packet contains only one policy. After the eight-byte magic,
use these fields in order. This subset of the checkpoint encoding
cannot describe an SSH principal, desktop input or a window driver.

| Bytes in packet | Value |
| --- | --- |
| 8–16 | Confined agent tag 2 followed by its `u64` identity |
| 17–48 | Raw Ed25519 public key |
| 49–73 | Launch tag 1 followed by `u64` principal, namespace and audience |
| 74–89 | `u64` credential generation and `u64` expiry in Unix seconds |
| 90–91 | Assistant tag 2 and consent byte, 0 for ask each time or 1 for standing |
| 92–99 | `u64` inspection generation or zero for no inspection |
| 100–103 | `u32` catalog byte count |
| 104 onward | Exact [admin catalog](sophia-admin-files.md) bytes |

Call `SignerControl::start` once with the protected presenter's startup
facts and the minimum lock epoch. The standalone signer's initial
30 seconds cover both attachment and Session startup. Each `arm`
authorizes exactly one operation for at most 30 seconds. Sequence
numbers start at 1 and increase by one. Operation 1 enrolls a new
selection. Operation 2 requests an admission proof for an existing
credential with a lease of 1 to 300,000 ms. Operation 3 requests
[reapproval](#reapproval-after-a-service-change) for a changed service
generation. Both enrollment operations require a zero lease. Never
switch to enrollment automatically after an admission fails.

Coordinate the operation with the supervised request. The signer
consumes no request between instructions. It rejects a different
operation or lease even when the requester uses the right key.
For enrollment or reapproval, answer the owner's question before
collecting the result. The signing deadline limits when the signer
can release a proof. Once it does, the signer waits up to 30 seconds
for the enrollment answer, bounded by key expiry. Session still
enforces its own deadline. For admission, collect the signed result
before answering the question. A collection timeout leaves the same
instruction pending. Continue collecting it without resending it.
If a signer fails during a review, decline that question. Dropping
an unanswered review closes the console for every principal.

| Outcome | Meaning |
| --- | --- |
| 0 | The instruction expired without consuming a request. Another attempt needs fresh intent. |
| 1 | Session declined enrollment. The previous credential stays in force. |
| 2 | Session confirmed enrollment in memory. Require a separate admission. |
| 3 | The signer sent an admission proof. Session must still verify it, obtain approval and present the indicator. |

Keep the signer alive until Session ends. Losing control during the
exchange ends the signer. Dropping the launcher handle shuts down the
socket even if a duplicate remains. Protect those descriptors throughout
the launch. A crash can leave inherited copies open. Supervise both
processes and never reattach a replacement to the same Session.

#### Private login manager entry

Build `sophia-assistant-login` with the `assistant-login` feature in
`sophia-session`. This [launcher](../crates/sophia-session/src/operator/admission/checkpoint/manager.rs)
is a child of a trusted manager that already opened the owner's local
PAM login. Never install it setuid or invoke it from a user script. It
opens no listener. The manager prepares the protected release and sandbox,
keeps its protected directories outside the Session mounts, supervises the
[isolated signer](#isolated-assistant-signer) and selects the source of
owner intent. It must keep those processes in the same monotonic clock domain.

Start the launcher as root with no arguments, a clean environment and
only a fresh unnamed Unix `SOCK_SEQPACKET` endpoint on standard input.
The pair must come from the root parent itself. Close unused copies.
Pass two packets before startup. Each has eight ASCII bytes followed by
the same mode byte and the listed descriptors in one `SCM_RIGHTS` message.

| Magic | Descriptors in order |
| --- | --- |
| `SOPHLM01` | Protected login profile, policy directory, receipt directory, owner keyboard directory opened with `O_PATH` |
| `SOPHLS01` | Signer control endpoint, then the [selection](#choosing-a-local-assistant) for modes 1, 3 and 4 only |

Use mode 1 only to create a new checkpoint and select a new Assistant.
Mode 2 resumes an existing enrollment. Mode 3 resumes a checkpoint with
a new selection. Mode 4 resumes with the initial selection pending. Offer
it again only if the verified checkpoint contains neither records nor
retired keys. This allows logout before first enrollment. It cannot
replace an enrollment or undo withdrawal. Never follow a failed resume
with automatic creation.

The profile is a single JSON object in a root-owned, singly linked 0600
regular file, opened read-only, at most 65,536 bytes. Require every field
in the table and reject unknown fields. The manager chooses all values.

| Fields | Contents |
| --- | --- |
| `version` | 1 |
| `uid`, `gid`, `user` | Nonzero login IDs and the account name |
| `owner`, `authority` | Stable nonzero checkpoint assignments |
| `session`, `args`, `environment` | Canonical Sophia executable, array of Session arguments and array of string pairs for the environment |
| `agent`, `principal`, `audience` | Nonzero local agent and launch assignments for namespace 2 |
| `program`, `sha256` | Canonical requester executable and its digest as an array of 32 byte values |

The only optional field is `button_lease_ms`. A value from 1 through
300,000 enables the [Assistant key](#assistant-key) and fixes the lease
in milliseconds for each admission. Wait for the one-byte ASCII reply
`R`, then stay connected and silent. In this mode further manager data
closes the console, including during review. There are no `Y` or `N` replies.

Without that option, wait for `R`. Send one instruction at a time
using the 25-byte [operation layout](#launcher-control-of-the-signer)
and a fresh sequence starting at 1 on this connection. Send 1 for
enrollment, 2 for one-time admission, 3 for catalog reapproval or 4
for standing invocation. The deadline is absolute and at most 30 seconds
ahead. Wait for `Y` for an accepted statement or `N` for no statement.
Neither reply proves a grant, command delivery or an application effect.
Never replay an instruction. A new instruction requires fresh intent.

The launcher watches both the manager process and channel during review
and active use. Manager loss shuts down the owner console even while
waiting for a gesture. Session can finish normally and save its checkpoint.
Exit status reports the Session and checkpoint outcome. The launcher
cannot establish that a manager using this interface authenticated a person
or selected a trustworthy source of intent. Those remain manager responsibilities.

#### Supervising the Assistant key

For the private Linux trial a trusted PAM manager can use
[`AssistantSupervisor`](../crates/sophia-session/src/operator/admission/checkpoint/manager/supervisor.rs)
with the `assistant-login` feature. Use the same protected root process
and thread throughout. Keep the release and its libraries immutable.

1. After authentication and registration, open the protected files,
   directories and owner keyboard. Call `AssistantSupervisor::start`
   with the canonical signer executable and its dedicated root-owned
   0700 store. The namespace mounts the open directory, not its path.
   The child gets the store read-only at `/key`, the signer, host
   `/usr/lib`, loader cache and a private control socket. It gets
   separate namespaces, no capabilities and no session environment.
   This layout assumes the merged library directories used on crunch.
2. Keep the signer store, policy root and receipt root at three stable,
   disjoint paths under manager control. Keep their parents immutable
   during launch. Exclude aliases such as other bind mounts and hide
   any additional manager secrets. Keep the launcher and Session in the
   authenticated login. Abandoning the supervisor stops its signer.
3. Call `run` with the canonical launcher, profile with `button_lease_ms`,
   policy root, receipt root, keyboard and one `AssistantStartup`.
   Choose `Create(selection)`, `Resume`, `Reselect(selection)` or
   `ResumePending(selection)` for modes 1 through 4 respectively.
   The supervisor checks the three paths
   against the open directories and sends the two packets above.
   Before exec the [child](../crates/sophia-linux-peer/src/lib.rs)
   creates a private mount namespace, disables mount propagation and
   covers each directory with an empty read-only tmpfs. Failure aborts
   startup. The manager and signer keep their original views. Only the
   launcher receives the policy and receipt directory handles. The
   supervisor closes its copy of the signer channel. Startup through
   `R` must finish within 30 seconds of starting the signer.
4. Keep PAM open while `run` waits. Signer exit closes the manager
   connection and ends approval. The launcher may still wait for normal
   Session logout. Success requires readiness and both children exiting
   successfully. Never retry creation on an error.

#### Executing the supervisor after PAM

A privileged login manager can start the
[supervisor](../crates/sophia-session/src/bin/assistant_login.rs)
without linking Rust. Build both helpers from the same release.

```sh
cargo-slot sophia cargo build --offline --locked -p sophia-session \
  --features assistant-login,assistant-signer \
  --bin sophia-assistant-login --bin sophia-assistant-signer
```

Install them side by side in a protected executable directory. Neither
may be setuid. After authentication and registration in login1, the
manager starts `sophia-assistant-login MODE PARENT_PID` directly as
root in the registered login. Use a clean environment and close unrelated
descriptors. Keep PAM and the parent thread alive through exit. Supply
the manager's own PID in decimal. The helper arms a parent death signal
before comparing the PID. The parent authenticates the owner and
selects the protected profile.

The profile determines standard input and [local confirmation](#local-confirmation).

- With `button_lease_ms`, pass the selected event directory as an
  `O_PATH` descriptor. The existing Assistant key mode remains available.
- Without `button_lease_ms`, create an unnamed Unix `SOCK_SEQPACKET`
  pair in the root parent and pass one endpoint on standard input.
  The supervisor checks the peer UID and parent PID and opens the input
  class directory itself. No keyboard selection or request key is needed.
  Close the parent's copy of the child endpoint. Keep the other end
  silent until the supervisor returns one packet with byte `R` and
  exactly one `SCM_RIGHTS` descriptor after startup. Reject truncation,
  use close-on-exec and close the original pair. Keep the returned
  descriptor exclusively in the protected manager. Send the existing
  [manager instructions](#private-login-manager-entry) there.
  Closing that descriptor disables approval and ends pending access.

Readiness, login and unlock never request a grant. Enrollment and
catalog changes require explicit review. Only a fresh request for
the enrolled Assistant with standing consent can skip another F12
gesture while unlocked. Never give the manager endpoint to a shell,
a desktop application or the Assistant.

Set the working directory to a dedicated root-owned 0700 directory.
Every ancestor must be root-owned and deny group and other writes.
The [supervisor](../crates/sophia-session/src/operator/admission/checkpoint/manager/supervisor.rs)
opens these exact children relative to that directory without following
symlinks. Keep the installation and paths stable and exclude other
mounts of the same stores.

| Name | Contents |
| --- | --- |
| `profile` | [Protected profile](#private-login-manager-entry) selecting the source of requests |
| `assistant` | Isolated signer's provisioned store |
| `policies`, `receipts` | Separate protected [checkpoint roots](#policy-checkpoints) |
| `selection` | Protected selection for creation, reselection or pending enrollment |

Choose `--create` for first use, `--resume` for the existing registration
or `--reselect` for a new selection on an existing checkpoint. Only
`--resume` ignores the selection file. Use `--resume-pending` for mode 4
with the original file. The supervisor checks the local login before
starting the signer. It then starts a second copy of the login executable
with no arguments and the private descriptor packets. That child checks
the login again before consuming a receipt. Never retry a failure with
`--create`.

The stock greeter on crunch switches to the user before running
the desktop entry. That entry cannot perform this handoff. Keep this
mode out of user scripts and ordinary login until release acceptance.

#### Existing desktop entry on Void Linux

The [attended trial on crunch](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#attended-desktop-login-on-crunch-2026-12-22)
reached the protected Session through the usual menu. The login alone
grants no access to the focus client or the caller's shell.

For a protected desktop candidate, follow the [greetd build](#protected-greetd-entry-on-void-linux)
below with `SOPHIA_DESKTOP_ENTRY` exported during testing and compilation.
Set it to the exact absolute command in the installed desktop entry.
This build replaces the trial selector. It never executes the selected
command as root. Package with `--desktop-entry "$SOPHIA_DESKTOP_ENTRY"`,
`--core "$core"` and the matching `--greetd`, WM, profile and command.
Review the binary provenance separately. The packaging check for the
command string only catches build mistakes.

Keep the normal menu and greetd configuration. Staging creates only
`/opt/sophia-assistant-desktop`. Activation requires the same release
review, single daemon and recovery arrangements as the trial. The
patched worker requires the authenticated tty7 login described below.
For the exact command it reads the protected selection. A different
account, missing or unreadable registration or expired selection leaves
the ordinary desktop path and its own access policy in effect. The
selection expires 24 hours after installation. Login cannot renew it.

For an eligible login, the worker sets the X11 session type and runs
the fixed desktop manager after PAM. Once selected, a manager failure
ends that login. The manager uses `--create` once and `--resume-pending`
thereafter.

After checking the terminal, account and authenticated UID, the desktop
manager creates `state/unfinished` before checking login1 or starting
the guard. It removes the marker only after the supervisor succeeds and
the terminal is restored. An interruption between creation and cleanup,
including stopping greetd during the login, can leave the marker in
place. The current login fails. The next authenticated login uses the ordinary
desktop without Assistant access if the marker exists or its absence
cannot be confirmed. Failures before the marker is created can still
repeat until expiry or administrative recovery.

Keep the interrupted registration disabled. The checkpoint receipt may
already be spent. Never clear the marker by itself, restore an earlier
receipt or retry creation on the old store. To restore Assistant access,
an administrator must retire the old installation with no active login
and provision a new registration. The installer refuses replacement.
Follow [desktop retirement](#desktop-retirement) even after an
interrupted install that created both directories.

Session starts directly with the protected configuration and display
`:77`. The desktop installer selects native frame transactions. The
crunch profile's direct GPU bar also needs native frame readback.
For that profile build the CLI and helpers in the same Cargo slot
used to package the desktop (for example, in `cargo-slot sophia bash`).

```sh
cargo build --offline --locked -p sophia-cli -p sophia-factotum -p sophia-factotum-pam \
  --features sophia-cli/native-session,sophia-cli/experimental-native-frame-transaction,sophia-cli/experimental-native-frame-readback
```

Leave `operator-trial` disabled. Run
[`check.py`](../tools/assistant_login/check.py) on the resulting
`login.zip` before staging. The check validates the actual arguments
with the packaged CLI inside a private filesystem. Run the packager
as the intended account where the protected WM and its ancestors
appear as owned by root.

The ordinary desktop entry adds no trial applications or five-minute
limit. Review both KDL files as public, root-owned snapshots. Disable
host admin in the profile. Changes to user startup scripts or settings
do not update those snapshots.

By default the built-in requester performs one named WM command.
For an independently reviewed [registered Assistant](#registered-assistant-startup),
supply `--agent` with a protected executable implementing the private
protocol. Packaging and installation check the canonical path, ownership,
permissions and digest. Session binds the launch to that program.
This variant accepts up to 15 distinct `--command` values and separate
`--inspection` access. The [focus agent](#confined-focus-agent) instead
requires exactly one command and inspection. Neither grants arbitrary input.

Scroll Lock initiates review. F12 confirms the displayed enrollment.
Each invocation needs a fresh Scroll Lock request, proof and visible
indicator. By default each grant also needs F12. With `--while-unlocked`
the owner can approve standing consent at enrollment. Pause withdraws
consent even while idle. Unlock never restores a grant. No shell or
vendor account acquires a request channel.

#### Protected greetd entry on Void Linux

Leave `SOPHIA_DESKTOP_ENTRY` unset for this separate trial build.

The optional [greetd patch](../tools/assistant_login/greetd-0.10.3.patch)
targets the [0.10.3 source](https://git.sr.ht/~kennylevinsen/greetd/tree/0.10.3)
used on crunch. It changes a privileged login component. Review the
patch and the entire protected installation before any host trial.
Keep the distribution daemon and configuration for recovery.

Only the single command `/opt/sophia-assistant-login/manager` selects
this path. Require a user login with authentication enabled, the
`greetd` PAM service and the configured terminal `/dev/tty7`. Exclude
the greeter and automatic login. The worker discards the greeter's
environment for this entry and supplies the tty session type. After
opening PAM, require the same nonroot account. The worker forks as
usual. Its child binds its lifetime to the worker, closes descriptors
above stderr and directly executes the fixed manager with the numeric
UID and an empty environment. Failure ends the child. There is no
fallback through a profile or shell. The worker retains PAM until exit.

The [manager](../tools/assistant_login/login.c) verifies the UID against
the protected account and the active local login on tty7. It checks
the foreground terminal, starts the independent emergency guard and
passes the input class directory to the supervisor. This trial uses the
[Assistant key](#assistant-key) profile with Scroll Lock and local F12
confirmation. It does not provide an external source of manager requests.
The personal profile grants one named WM command for up to ten seconds
per approval and no inspection. The five-minute Session opens two test
applications. No approval survives as standing consent in this profile.

For a reproducible build, use the same Sophia binaries and reviewed
WM and display profile as the [attended kit](#attended-tty8-login-on-void-linux).
Set `source_dir` to an empty temporary directory and `archive` to the
[release archive](https://git.sr.ht/~kennylevinsen/greetd/archive/0.10.3.tar.gz).
Verify the digest against the
[Void recipe](https://github.com/void-linux/void-packages/blob/8f59ff18204/srcpkgs/greetd/template).
Start in the Sophia checkout.

```sh
set -eu
echo "ee5cb70e0add4ca9c9fe57e47581ab0002d44c07743fb5492469f3b570db640b  $archive" | sha256sum -c -
tar -xzf "$archive" -C "$source_dir" --strip-components=1
patch --batch --forward --fuzz=0 -p1 -d "$source_dir" <tools/assistant_login/greetd-0.10.3.patch
(
    cd "$source_dir"
    export RUSTUP_TOOLCHAIN=1.96.1
    cargo-slot greetd cargo fetch --locked --target x86_64-unknown-linux-gnu
    cargo-slot greetd cargo test --offline --locked -p greetd
    cargo-slot greetd cargo build --offline --locked --release -p greetd
)
cargo-slot greetd bash -ec '
    export daemon="$CARGO_TARGET_DIR/release/greetd"
    cargo-slot sophia python3 -IS tools/assistant_login/package.py "$1" \
        --greetd "$daemon" --wm "$2" --profile "$3" --command "$4"
' _ "$kit" "$wm" "$profile" "$action"
cargo-slot sophia bash -ec '
    cargo build --offline --locked -p xtask
    SOPHIA_XTASK="$CARGO_TARGET_DIR/debug/xtask" \
        python3 -IS tools/assistant_login/check.py "$1/login.zip"
' _ "$kit"
```

Use an uncontended greetd slot for the build and packaging. Verify both
kit digests before staging. The generated `install` takes no arguments
for this variant. It requires local administrator authentication and
creates only `/opt/sophia-assistant-login`. It refuses an existing
destination. The private config adds a session directory to tuigreet
without remembering the trial as the user's preferred session. The
system greeter, service, login menu and PAM policy remain unchanged.

Activating this daemon requires separate release approval and a recovery
console. Only one daemon may own tty7. The trial daemon takes
`--config /opt/sophia-assistant-login/config.toml`. Never start it
alongside the system service. Restore the stock daemon and its original
config after logout. Retain the protected state for checkpoint recovery.
The [crunch record](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#greetd-handoff-on-crunch-2026-12-21)
distinguishes package checks from live login evidence.

#### Attended tty8 login on Void Linux

The optional [login manager](../tools/assistant_login/login.c) uses
a separate, normally stopped runit service. Reserve tty8 for this trial.
Keep the ordinary greeter and recovery entry on tty7. Use a trusted
host with an owner-controlled keyboard. Other processes with raw input
access may observe or inject events. A by-id name alone cannot prove
exclusive custody. Never use this trial to qualify an untrusted host.

Build as the intended nonroot account. Supply a protected external WM,
one command from its catalog and a reviewed display profile. Exclude
host administration, optional user programs and user-selected helpers.
Use one Cargo slot for the following commands.

```sh
cargo-slot sophia bash
cargo build --offline --locked -p sophia-session --features assistant-login,assistant-signer \
  --bin sophia-assistant-login --bin sophia-assistant-signer --bin sophia-assistant-action
cargo build --offline --locked -p sophia-cli --features sophia-cli/native-session \
  -p sophia-factotum -p sophia-factotum-pam
python3 -IS tools/assistant_login/package.py "$kit" --wm "$wm" \
  --profile "$profile" --command "$action"
cargo build --offline --locked -p xtask
SOPHIA_XTASK="$CARGO_TARGET_DIR/debug/xtask" python3 -IS tools/assistant_login/check.py "$kit/login.zip"
```

The [package builder](../tools/assistant_login/package.py) needs a new
directory, a C compiler, Linux-PAM, pam_misc, elogind and strip.
The [check](../tools/assistant_login/check.py) installs inside a private
filesystem with a placeholder keyboard. It never opens a host login.

Verify the launcher and archive hashes from a trusted source. Run
`"$kit/install" "$keyboard"` with a single absolute keyboard path under
`/dev/input/by-id` ending in `-event-kbd`. The [launcher](../tools/assistant_login/install)
uses local sudo authentication. The [installer](../tools/assistant_login/install.py)
checks the account and WM, refuses existing destinations, provisions
a new identity under `/opt/sophia-assistant-trial/state` and registers
`/etc/sv/sophia-assistant-trial` with a `down` file. The trial grants
no inspection. The selection expires 24 hours from installation.
Every action requires approval. The lease is ten seconds.

For attended acceptance only, verify that no other login owns tty8
before `sudo sv once /var/service/sophia-assistant-trial`. This starts
agetty without changing the active VT. The manager waits for tty8,
uses the local `login` PAM policy and checks the registered user, VT and
active session. It keeps PAM open through logout. The independent input
guard must arm before the supervisor starts. The guard runs as the
login account and retains the input group only for an existing member.
Creation is spent on the first launch attempt. Later starts use resume
only. An incomplete checkpoint requires administrator recovery.

The five-minute Session starts two ordinary X11 applications. Hold
Scroll Lock for one to five seconds to request review. Confirm with
F12 only after checking the displayed identity and scope. Enrollment
and invocation each require their own request and confirmation.
Pause stops access. The normal emergency chord is Ctrl+Alt+Backspace.
The manager attempts terminal restoration and PAM cleanup on exit.
To withdraw the entry after logout, verify the service is down and
remove only the `/var/service/sophia-assistant-trial` symlink.
Keep the protected directories intact pending explicit retirement.

#### Desktop retirement

On crunch the [desktop installer](../tools/assistant_login/install.py)
prints the device and inode of the installation and its state directory
before provisioning. Keep both pairs with the installation record. Use
a reviewed, root-protected copy of [retire.py](../tools/assistant_login/retire.py)
and the pairs recorded for that installation. Do not infer them from
an unidentified tree. This procedure applies to
`/opt/sophia-assistant-desktop` only.

1. Restore the ordinary greetd startup and wait for the stock daemon
   and its single idle tty7 greeter. Keep the seat idle. Do not start
   another activation during retirement.
2. As administrator, run the check with the two recorded arguments.
   It makes no changes. It checks the pinned run file, daemon, seat,
   display, directory identities and permissions, mounts and remaining
   process references. Investigate a refusal before doing anything else.

   ```sh
   python3 -IS retire.py --installation "$installation" --state "$state"
   ```

3. To retire this registration explicitly, repeat the same command
   with `--move`. It checks again, moves the entire installation into
   a new mode 0700 archive under `/opt`, syncs both directories and
   verifies the identities. The move preserves all state, including
   any old key or interrupted receipt. It never opens state files.
   Missing or changed program files do not prevent this move.
4. If the move is unconfirmed, leave the stock greeter running and
   locate the recorded directories before proceeding. Keep the archive
   protected. Never restore the tree. A new installation provisions a
   new identity and empty store. Review its fingerprint and scope
   before any separate activation.

These checks assume no competing administrator. They inspect processes
and their open descriptors, not all memory mappings or every possible
alias of a nested state file. An updated distribution run file needs
review before changing its pin.

#### Registered Assistant startup

The protected launcher starts [a private child](../crates/sophia-cli/src/assistant_session.rs)
with `sophia _assistant-session` followed by the Session arguments.
Use the native CLI from the protected release so its metadata broker
and GPU observer can start from the same executable. Never install it
setuid. The custodian creates the handoff pair as root before starting the child under the
login account. It sets the account environment, arguments, policies
and mounts independently of the user. The child refuses UID 0, mismatched
real and effective IDs and any standard input other than an unnamed
Unix stream with a UID 0 peer. It disables process dumps before receiving
the handoff. These checks cannot establish the launcher's integrity.
The launcher must protect both endpoints and the child's environment.

The [Session entry](../crates/sophia-session/src/live_session/assistant.rs)
`run_assistant_session` takes the received handoff and Session arguments.
The stock desktop entry never calls it. It requires
native scanout, input and Factotum. It refuses host admin control,
host admin inspection and XTEST. The owner keyboard, presentation
and review requirements still apply. Keep this entry out of ordinary
login until launcher custody and physical acceptance are qualified.

For one local Assistant the authenticated login manager uses the
[protected parent](../crates/sophia-session/src/operator/admission/checkpoint/login.rs).
It owns the PAM session, seat, protected mounts and independent source
of owner intent. No command, argument or environment variable may come
from the requester or a user shell.

1. Create or resume the [checkpoint](#policy-checkpoints). For a new
   enrollment call `select_assistant` first. Otherwise use the committed
   policy for the exact principal and launch source.
2. As root call `CheckpointCustodian::prepare_login` with the matching
   policy file, owner keyboard directory, registration and control end
   of the isolated signer. It attaches the signer and presenter once.
3. Run `AssistantLogin::run` in the prepared sandbox. Supply the protected
   Sophia executable, authenticated account, fixed environment and Session
   arguments. It clears the inherited environment, binds the child to
   the manager's login and starts it under the supplied nonzero UID and GID.
   Keep the parent's UID 0 mapped in the child's user namespace.
4. In the creating process on a separate thread, call `AssistantOwner::start`
   once. Call `enroll` for a new selection or an explicit catalog review.
   Call `invoke` only for a fresh owner instruction with a specific lease
   and decision. Standing consent never starts an operation by itself.
   A returned statement records the presenter's answer. Only Session can
   issue a grant. On error drop the owner handle and do not replay the
   instruction. Keep both owner and signer alive through normal shutdown.
   Only clean exit with a matching checkpoint receipt permits restoration.

The manager must already belong to the PAM login it opened. Both processes
need the host system bus at `/run/dbus/system_bus_socket`. The shared
[login query](../crates/sophia-session/src/live_session/login.rs)
checks the root-owned login1 service and asks for the calling process's
session with `GetSessionByPID(0)`. Require the expected UID and account name,
an active local user session, a nonempty seat with virtual terminals and
the matching `ttyN`. Reject a locked hint, a greeter or a remote login.
An unlocked hint cannot override Sophia's lock.

The parent sets `LOGNAME`, `USER`, `XDG_SESSION_ID`, `XDG_SESSION_TYPE`,
`XDG_SEAT`, `XDG_VTNR` and `LIBSEAT_BACKEND=logind` from that admission.
It removes any system bus override. Before opening devices, Session checks
these values, its Factotum account and any explicit input seat against its
own observation. It repeats the query after opening libseat. A changed
observation or different opened seat aborts startup. Argument validation
alone never takes the seat or establishes this admission.

Internally `attach_registered_assistant` uses the agent number, launch
principal, namespace, audience, canonical executable path and SHA-256
from its protected registration. It must keep that installation,
interpreter and libraries fixed through launch. The launcher and Session
both check the file digest and require a root-owned executable and
root-owned ancestors without group or other write access. Reject
aliases, set-user-ID or set-group-ID programs and paths under
`/run/sophia-assistant`. Execution still uses the checked path. The
digest alone cannot protect a replaceable installation.

The launcher creates a separate unnamed Unix `SOCK_SEQPACKET` pair
for Session. It queues one [registration](../crates/sophia-session/src/operator/admission/checkpoint/program.rs)
before startup. Send ASCII `SOPHAP01` (or `SOPHAP02` for the Assistant
key), the same record as in the
first signer packet without its magic, 32 digest bytes and the raw
absolute Unix path to the end of the packet, at most 4,095 bytes
without a terminator. Carry the receiving end in the
[startup handoff](#policy-checkpoints). Session requires the exact
agent, key, namespace and restored policy, source and credential
generation. A new selection requires generation zero and no current
record for the principal.

Native Session reserves the Assistant's confined namespace immediately
after primary X, before optional groups or roles. The initial registry
assigns it number 2. Require equality with the protected registration
on every start. The number alone conveys no rights.

Session starts the program as a supervised namespace client in its
own Linux namespaces. The requester connects to
`/run/sophia-assistant/owner` over a private Unix stream. Session
checks the peer UID and supervised PID and removes the rendezvous.
The requester receives neither the signing key nor a control socket.

In Assistant key mode Session sends one byte back on this pair after
the gesture. It chooses operation 1, 2, 3 or 4 from the current enrollment
and catalog. The launcher checks the operation against its own policy.
Session accepts the matching instruction only once, within 500 ms of
release. This deadline bounds the handoff, not the subsequent review.

For either mode the parent sends a 25-byte operation packet first
to the signer and then to Session. For a standing invocation only, the
parent sends admission byte 2 to the signer and byte 4 to Session.
All other bytes match. Session resolves byte 4 to an admission only
while the committed policy still allows standing consent. Otherwise
it spends the instruction before any challenge, review or requester
traffic. The idle signer expires normally. A new one-time invocation
uses byte 2 on both channels and requires a fresh local gesture.
The signer and requester never receive byte 4.

A malformed sequence, excess packet
or channel loss disables this route. Wait for the previous grant to
end before issuing another instruction. Session discards instructions
received while busy, locked or without a usable display. An expired
instruction or a stale catalog cannot authorize later work. Request
catalog reapproval explicitly and invoke again after confirmation.

For a request Session accepts for proof, the private requester stream
starts with the operation byte, little-endian `u64` lease in milliseconds
and one record without magic. It carries actual service generations and
the committed credential for admission. Both enrollment operations use
zero in this record and the attempt number in the signed statement.
The 80-byte challenge below follows. Check the intended scope and
operation before returning the digest. After approval and presentation
Session sends one byte with one descriptor via `SCM_RIGHTS` per granted
stream, first `C` for commands and then `V` for inspection. Omit absent
rights. Each granted stream carries only 9P. This route grants no input
or desktop stream.

#### Single-action requester

The optional [requester](../crates/sophia-session/src/operator/admission/checkpoint/action.rs)
runs one owner-selected WM command. Build it alongside the
[login helpers](#executing-the-supervisor-after-pam) by adding
`--bin sophia-assistant-action`. Register its protected path and digest
as `program` and `sha256`. Select exactly one name in `commands`, for
example `["focus next"]`, and leave `inspection` false. It takes no
arguments. Enrollment alone performs no action. Each invocation needs
fresh intent and proof, including under standing consent.

The requester checks the launch and policy on the private stream and
compares the full 9P command catalog with the signed selection before
invoking. It closes the stream after one attempt. A lost reply leaves
the effect unknown. It never retries or reports success to another
process. Inspect the desktop independently to verify an effect.

#### Confined focus agent

An independently registered Rust client can use the private
[`run_assistant_client` entry](../crates/sophia-session/src/operator/admission/checkpoint/action.rs)
with the `assistant-login` feature. The first function checks the statement
before each proof, including enrollment. Reject any scope outside the
client's own policy. The grant function runs only after Session provides
the expected streams. It receives a borrowed command client if approved
and a separate inspection stream if approved. The helper checks the
advertised command catalog against the signed selection. Check each
snapshot against the statement's inspection generation. Never forward
the descriptors, retain them for another invocation or retry a write.
Closing either stream ends a combined grant. A client failure ends its
participation. No caller in the owner's shell can supply instructions.

Build the [focus agent](../crates/sophia-session/examples/assistant_focus.rs)
in the same slot as the desktop kit. Use a restrictive build umask.

```sh
umask 022
cargo-slot sophia cargo build --offline --locked -p sophia-session \
  --features assistant-login --example sophia-assistant-focus
```

For the [desktop entry](#existing-desktop-entry-on-void-linux), add
`--focus-agent --inspection` to the package arguments in place of
`--agent`. Select one reviewed focus command. The WM defines its meaning.
The agent cannot infer the effect of an arbitrary command from its name.
Installation pins the bundled program's digest before launch.

The agent reads the redacted snapshot. It skips the write if there are
fewer than two surfaces or no current focus. Otherwise it sends the
command once and requires a committed outcome. It then retries reads
for up to one second looking for a later publication with a previously
unfocused existing surface in focus. The Session, WM, observer and loss
generations and output identities must match. Failure to confirm ends
the agent. This observes a change in reported focus. Concurrent activity
can also move focus. No pixels, input, clipboard or private scene data
are sent to a host process.

#### Proof exchange on the owner loop

After [handoff](#policy-checkpoints), use `begin_assistant` for local
launches. Session matches the requester socket's peer credentials with
the supervised namespace client while its original custody is live.
It takes the matching agent and key from the idle signer set. The
ordinary challenge and proof API cannot substitute for this exchange.
Keep the requester rendezvous private and separate from 9P.

Session sends the agent 80 bytes. The 32-byte seat comes first, then
six little-endian `u64` values for Session, launch, attempt, lock epoch,
command catalog and inspection generations. Zero means no inspection.
The agent reconstructs the statement from its own operation, scope,
credential and lease and returns only its 32-byte digest. Session
requires equality with its own digest before sending these 104 bytes
to the signer.

| Bytes | Field |
| --- | --- |
| 0–39 | Launch, attempt, lock epoch, catalog and inspection as above |
| 40–71 | Statement digest |
| 72–103 | Factotum nonce |

For an admission of the [demo permission](#demo-approval) both records end with
64 more bytes that name the window. Six little-endian `u64` values give the
application session, seat, application namespace, driver, driver namespace and
application. The 16 ASCII bytes of the window name follow. The agent and the
signer know from their own policy whether to expect them. The recipe, size and
steps are not among them, because each side takes those from its own policy.

The first launch generation binds the channel. Attempt numbers must
increase. The signer and presenter both refuse a decreasing lock epoch.
Session supplies the epoch and checks it against the lock on every turn.
A later epoch requires a fresh proof after unlock. It never revives a
grant. The signer checks both service generations and reconstructs the
whole statement from its own intent. Only a matching digest can produce
a proof. The reply is a little-endian `u32` length followed by 1 to 512
bytes of ASCII SSHSIG armor. Factotum verifies that proof before the
owner sees a question. For admission, successful verification returns
the signer link to the idle set. Session still checks launch custody,
consent and display.

For enrollment the signer waits for nine more bytes. Session sends the
little-endian `u64` attempt number followed by one byte. A 1 confirms
the in-memory enrollment after review and the local gesture. A 0
declines it. Only a matching positive answer replaces the signer's
policy and credential. A decline spends the attempt and retains the
old policy. Neither answer proves a durable checkpoint or grants access.
If the answer is lost, never infer acceptance.

The [pending exchange](../crates/sophia-session/src/operator/admission/checkpoint/links.rs)
advances by at most one nonblocking read and one send per owner turn.
It rejects short sends, EOF, ancillary data, invalid lengths and extra
queued bytes. The existing attempt deadline covers the whole exchange.
The signer bounds proof generation by the caller's deadline, remaining
key lifetime and 30 seconds. After sending a controlled enrollment
proof it waits up to 30 seconds or the remaining key lifetime, whichever
is shorter, for the review outcome. This wait cannot produce another
proof or extend Session's deadline. An idle receive timeout before any bytes
leaves the channel available for a new explicit call. Coordinate that
call with the request. A missed request or a different operation can
cost the channel for the rest of the Session. A partial record cannot
resume on another call. Cancelling before dispatch returns the untouched
link. Cancelling an incomplete proof after dispatch shuts down both
the signer stream and the requester rendezvous, even if the sender
retained a copy. Only startup can supply a replacement signer channel.

#### Reapproval after a service change

A new catalog or inspection generation cannot use the old approval.
For the same local Assistant the trusted caller can explicitly choose
`reapprove_catalog` on the signer and presenter. Each starts with the
previous protected policy and launch registration. Only the generation
numbers come from Session. At least one must change. Preserve the exact
command names, presence or absence of inspection, key and expiry. Always
return to asking on each invocation. Reapproval cannot restore a withdrawn
standing preference. This is a fresh enrollment, including a new proof
and local gesture. It issues no grant. A separate admission must prove
the new credential generation and obtain approval.

The [process test](../crates/sophia-session/tests/support/operator_signer_process.rs)
uses temporary storage and a test launcher. A personal login still
needs protected storage, independent registration, trusted orchestration
of fresh intent and physical qualification. Leave personal access disabled.

### Remote relay

Use [SSH public-key authentication](https://www.rfc-editor.org/rfc/rfc4252.html#section-7)
with the enrolled key and a host key verified independently at enrollment.
Keep relay keys out of ordinary login authorization.
The SSH signature covers the transport session identifier. SSH can
[multiplex channels](https://www.rfc-editor.org/rfc/rfc4254.html#section-5),
so require a fresh authenticated transport for each admission and bind
only its designated relay to that attempt. Close the transport when the
attempt fails or the grant ends. Disable arbitrary commands, shell, PTY, forwarding, user
startup files and client control of the relay environment. A
[forced command alone](https://man.openbsd.org/sshd_config#ForceCommand)
leaves forwarding available.

SSH login can precede the desktop attempt. Require the separate Factotum
proof after Session creates that attempt. The transport and admission
keys must match the same enrollment. Include the verified host key
fingerprint and the [SSH session identifier](https://www.rfc-editor.org/rfc/rfc4253.html#section-7.2).
Both endpoints must obtain the identifier independently from their own
SSH transport. A host fingerprint is shared by many connections.
[SSH_CONNECTION](https://man.openbsd.org/ssh.1#SSH_CONNECTION) contains
addresses and ports. Neither substitutes for the session identifier.

The [private handoff](../crates/sophia-session/src/operator/admission/checkpoint/relay.rs)
consumes a fresh unnamed Unix packet socket per transport. The trusted
launcher supplies the relay PID and UID, the expected device key and the
host key digest independently. It keeps the child unreaped until handoff
finishes. Only the relay gets the sending end. It must keep that end open
until Session accepts the report.

Send one packet containing `SOPHRL01`, one byte (`E` for enrollment or
`A` for admission), the 32-byte authenticated device key, the 32-byte
SHA-256 digest of the SSH host public key blob and the session identifier
as the remaining 32, 48 or 64 bytes. Attach one descriptor with
`SCM_RIGHTS`. The relay creates an unnamed Unix stream pair for this
transport and sends one end as the watch. Session takes the peer's
process descriptor and credentials from that same stream. A pair
created by the launcher would identify the wrong process.

Refuse a late, truncated or mismatched report, an extra queued packet,
an unexpected descriptor or a watch that is already readable. The
reported purpose must match both the expected operation and the
subsequent request. A report grants no access. Session still requires
a fresh transport identifier, proof and approval.

The relay alone retains the far end. It must signal loss by closing
that end or shutting down writes as soon as the transport or its
designated channel ends. Never give the far end to a client or let
another process keep it open.

Session checks the watch before challenging, throughout verification
and before issuing streams. The [runtime](../crates/sophia-runtime/src/control/operator.rs)
also checks it at the same point that fences a command commit and
inspection access. EOF, data on the idle connection or a polling error
ends access even if the relay process is still alive. Ending an earlier
transport has no effect on a later admission. This depends on a trusted
relay reporting loss promptly. An open descriptor cannot prove that an
SSH transport remains healthy.

Some SSH libraries expose this value, for example
[ConnMetadata.SessionID](https://pkg.go.dev/golang.org/x/crypto/ssh#ConnMetadata).
An independent client and server exercised this path over a socket pair.
The [separate relay](#protected-relay-process) uses the same report.
Refuse remote admission if either endpoint lacks a verified
binding. A limit on [concurrent sessions](https://man.openbsd.org/sshd_config#MaxSessions)
alone cannot enforce one admission over the lifetime of a transport.

#### Protected relay process

The [launcher](../crates/sophia-session/src/operator/admission/checkpoint/relay/service.rs)
starts one [worker](../tools/probes/operator_ssh/cmd/sophia-relay/main.go)
for one inherited Unix stream. The worker shares the [transport](../tools/probes/operator_ssh/internal/relay/relay.go)
with the trial. Only the trial links the fixture identities. The worker
accepts a single desktop enrollment or admission. The channel names
remain private. No service listens and no ordinary login runs it.

The authenticated parent supplies the local registration and a separate
unencrypted OpenSSH Ed25519 host key. Use regular root-owned files
opened read-only with mode 0600 and one link each. Keep them outside
the desktop. Never reuse a login key. The JSON registration contains
`version` 1, service `uid` and `gid`, canonical `program` path, its
`sha256`, raw `device_key` and `host_key_sha256`. Each digest and the
device key use arrays of 32 bytes. Reserve the service account and
group exclusively for this worker. The launcher rejects UID 0 and the
desktop UID and checks the executable and its parent directories.

The launcher drops supplementary groups, sets the service IDs and
forbids privilege gain across exec. Keep the launching thread alive
and retain the guard. Either the thread exiting or the guard dropping
terminates the relay. A 330-second backstop limits a stranded worker.
Session enforces the shorter review and lease deadlines.

In the trial the parent sends `SOPHRP01`, the purpose byte, the device key and
the independent host digest. The relay alone receives the read-only
host descriptor under tag `K` before `T` and `H`. It verifies the caller,
its credentials, the key type and the digest before SSH. The parent
gives its direct Session child a private packet socket. Its one record
repeats the public pins, followed by three little-endian 32-bit values
for the worker PID, worker UID and desktop UID. It carries three
descriptors for the report, exchange and stream handoff. Session checks
its root parent, the intended recipient and the relay report. Use one
PID namespace. The report grants no access.

The relay terminates SSH and must be trusted with the verification
response. It clears its own buffer. SSH and runtime buffers may retain
copies. Keep the exchange private, never log it and stop the worker on
loss. A real account still needs an approved `sophia-remote` policy
and fresh human verification.

Run `cargo-slot sophia tools/check_operator_relay.sh` as an ordinary
user with subordinate UID and GID mappings. The [check](../tools/check_operator_relay.sh)
uses separate identities, disposable keys and a synthetic response in
a disconnected namespace. The [paired test](../crates/sophia-session/tests/support/operator_relay_service.rs)
starts one protected worker for enrollment and another for admission.
The device signs its own view of each SSH session. Session starts
separate Factotum processes for local authentication and remote
verification. The test supplies its own login account and PAM
directory. The local policy always denies.

In the granted case the C peer reads the offscreen frame and the
Rust peer sends a key press and release to a private X application.
Both use the device ends of the SSH channels. Dropping the admission
worker closes both streams and leaves the simulated console locked.
The [results](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#protected-relay-streams-on-crunch-2026-12-23)
cover process separation, proof, refusal and stream handling. The
production account, human decision and physical lock remain open.

### Private remote login

The optional `remote-login` feature builds a [launcher](../crates/sophia-session/src/operator/admission/checkpoint/remote_login.rs)
and a matching `sophia` executable. The launcher runs the protected
sibling as Session so the metadata broker and GPU helpers can use the
same executable. Neither the default build nor `assistant-login` selects
this feature. The private tty entry is built separately. No package
installs it, adds a login choice or starts a network listener. Leave
it disabled. The disposable desktop and the personal Assistant do not
acquire remote authority.

The private entry defaults to off. Its only switch is
`/opt/sophia-remote-login/state/remote.kdl`, a root-owned regular file
with mode `0600` in the protected state directory. Its KDL v2 form is

```kdl
schema 1
remote-access enabled=#false
```

Only an explicit `#true` permits a login attempt. A missing, malformed,
oversized (over 4096 bytes) or unprotected file refuses the entry.
The manager checks before the PAM prompt and again before spending
creation. The launcher checks before connecting the carrier. Edits
affect subsequent checks. They do not revoke an active grant.
Neither a user's desktop profile nor a 9P command can enable the entry.
Enabling it leaves every enrollment, local review, lock and verification
requirement in place.

**Local revocation.** Provision `state/receipts/revoked` as a separate
root-owned directory with mode `0700` on a local filesystem. Keep it for
the lifetime of the installation, outside the rotating checkpoint. A
missing or unsafe directory blocks the login. Before the local PAM prompt
and again at handoff, the manager checks the credential expiry and both
registered keys against this directory. The launcher watches it before
its own check. If it cannot establish the watch, it refuses the operation.

As the local administrator, revoke **before** replacing the protected
profiles. From `/opt/sophia-remote-login/state`, run
`../sophia-remote-login --revoke-device` for the key in `relay`, or
`../sophia-remote-login --revoke-agent` for the agent key in `profile`.
Either works with the entry disabled. Each command writes a root-only
record named by the lowercase SHA-256 digest of the raw public key.
The same key is barred in either role, including during new enrollment.
The commands accept no caller-supplied key, account or path.

A successful command confirms durable recording. Check withdrawal
separately. This entry serves one registration. A change in its
revocation directory ends the pending review or drops the relay for
the whole operation. Revoking either member ends the pair. Switching
to a human-only profile cannot reuse the paired registration. A locked
console stays locked. On failure, stop access locally with Pause or
other input, disable the entry and retry the command. Retrying completes
an interrupted sync. A failed write alone may leave the grant active.

For recovery, verify and retain the complete revocation directory before
any replacement. A newly created empty directory cannot reveal a lost
record. Never restore an earlier copy over it. Replace the retired key
and perform fresh local enrollment. Changing the enable switch or
restoring the old profile cannot override a retained record.

The [tty manager](../tools/assistant_login/login.c) built with
`-DSOPHIA_REMOTE` uses local PAM login on tty8. It checks the account,
active VT and login1 session, starts the independent emergency guard
and marks the start unfinished. Only clean Session exit, PAM teardown
and tty restoration clear the marker. Creation is spent before the
first launch. An interrupted installation requires retirement.

The launcher and Session die with their parent. Start the entry
with `NoNewPrivs` clear so the system account helper can work as the
desktop user. Both the local and remote service files must be
root-controlled and readable by the verifier. The relay runs with
`NoNewPrivs` set before exec.

Under `/opt/sophia-remote-login`, the
[manager child](../crates/sophia-session/src/operator/admission/checkpoint/remote_login/manager.rs)
opens the root-only `state` directory's profiles (`profile`, `relay`),
host key (`host`) and separate `policies` and `receipts` directories.
The manager takes the local account from `account` and the keyboard
from the event device selected by `keyboard`. A protected carrier must
already be waiting on the root-only Unix socket `state/transport`.
The manager connects once and masks the directory for the launcher
and its children. It sends two
records with the same purpose byte, `E` for enrollment or `A` for admission.

| Record | Attached descriptors in order |
| --- | --- |
| `SOPHRM01` | Login profile, policy directory, receipt directory, selected keyboard directory |
| `SOPHRT01` | Profile version 1, human only. Protected relay profile, host key file, connected Unix stream |
| `SOPHRT02` | Profile version 2, human and agent. The same three descriptors followed by the dedicated signer channel |

The manager supplies the login account, device, expiry and lease.
The launcher checks the login binding, retains the receipt and starts
the relay under a separate identity on demand. Reserve that account
for the relay. It handles the remote PAM answer. Keep the SSH host
key out of Session, the application and the device. Use a dedicated
`RemoteOnly` checkpoint. Neither a personal nor a disposable checkpoint
can be used here. An interrupted checkpoint stays unavailable.

Build the [device](../tools/probes/operator_ssh/cmd/sophia-device),
[terminal prompt](../tools/probes/operator_ssh/cmd/sophia-prompt)
and relay together. The launcher selects `SOPHRP02` for enrollment and
human admission, and `SOPHRP03A` for delegated admission.
The older `SOPHRP01` exchange belongs to the isolated trials. The
registered client takes one preconnected Unix stream from its trusted
caller. Start it when the carrier is accepted. Its 420-second limit
includes time waiting for local review. Run it as the device user
with a dedicated OpenSSH Ed25519
file owned by that user, mode 0600, one link, no passphrase. Restrict
the device account to this role. The file supplies both the SSH key
and the independent OpenSSH signature. Never copy it to the desktop.

```text
sophia-prompt VERIFIER_FD
sophia-device enroll KEY HOST_SHA256 DEVICE EXPIRY TRANSPORT_FD
sophia-device admit  KEY HOST_SHA256 DEVICE EXPIRY TRANSPORT_FD LEASE_MS VERIFIER_FD
sophia-device delegate KEY HOST_SHA256 DEVICE EXPIRY TRANSPORT_FD LEASE_MS VERIFIER_FD AGENT AGENT_KEY APP NAMESPACE AUDIENCE
```

The pin is the hex SHA-256 of the host public key's SSH wire bytes.
Expiry is in Unix seconds. Each named descriptor is a distinct connected
Unix stream above 2. For `admit`, descriptors 0 and 1 carry the frame
and input connections respectively. Provide a dedicated trusted prompt
service on the verifier descriptor. It receives `P` and the 32-byte
binding only after the device checks the requested proof. It returns
that binding, a little-endian 16-bit length and 1 to 512 non-NUL bytes.
Dismiss the prompt on EOF. The device closes this connection after
the answer or on SSH loss, even while waiting for the answer.
Do not pass a response through arguments, the environment or a file.
Both endpoints and the protected relay handle the response in memory.
Clearing staging buffers cannot remove every copy in SSH or Go.

For a terminal prompt, the trusted caller creates a private Unix
stream pair. Give one end to the device and the other to
`sophia-prompt`. Close the caller's copies immediately so that
disconnects reach both ends. Start the prompt as a non-root session
leader in the foreground of a dedicated controlling terminal. Keep
other readers out of the device account and terminal. The prompt
reads only `/dev/tty`.

Wait for the prompt before typing the Sophia desktop account password.
It disables echo and asks once, with a 30-second limit. Enter alone
cancels. A successful exit means it sent the answer. Factotum and PAM
decide whether to accept it. Stop typing on cancellation because echo
returns. Retire the terminal after use without handing it to a shell.
The supervisor must restore or discard the terminal after an uncatchable
stop or kill. Terminal buffers and swap may retain data.

For `enroll` and `admit` the challenge carries `SOPHRC02`, the operation, a 32-byte seat,
four little-endian 64-bit values (Session, catalog, attempt and lock
epoch) and a 32-byte nonce. The device reconstructs the binding
using its own SSH session identifier and its own requested scope.
Enrollment requires attempt 1 with no lock. A later login uses the
restored credential and a fresh attempt. The enrollment receipt `E`
and echo acknowledge local confirmation. Persistence still requires
clean logout.

1. **Enroll once.** Verify the device signature and require a fresh F12
   hold on the selected nonvirtual keyboard after every head presents
   the enrollment. This login cannot issue a desktop grant.
2. **Review on a later login.** Match the restored record exactly.
   The policy has no commands. Only the new proof uses the new WM
   catalog generation. Confirm the visible review with another F12
   hold of one to five seconds. Use the ordinary lock shortcut. The
   next lock, all-head coverage, applied input epoch and relay handoff
   must be ready within 30 seconds of confirmation. Releasing the keys
   used to lock can finish that shortcut. New local input takes priority.
3. **Verify behind the cover.** Require a fresh device proof and a
   separate Factotum process for `sophia-remote`. The local
   `sophia-lock` service alone can unlock. The activity line must be
   visible before any stream opens. A human-only registration gets both
   streams. A paired registration gives the agent only frames. The human
   must stay connected and gets neither stream.

**Pairing one local agent.** Use a fresh version 2 installation. Do
not upgrade a human-only store or reuse the personal Assistant's key.
The protected profile adds an `agent` object with numeric `id`, `app`,
`namespace` (2) and `audience`, plus two 32-byte arrays, `key` for the
agent's Ed25519 public key and `sha256` for the protected sibling
`sophia-remote-agent`. The application principal and agent ID have
different roles. The agent uses the human registration's expiry.

Build `sophia-assistant-signer` with `assistant-signer,remote-login`.
Provision its own root-only `state/agent/identity` using `--provision`
in that separate directory. The manager launches it in a separate
sandbox with `--remote` and hides the store before launching Session.
The [signer](../crates/sophia-session/src/operator/admission/checkpoint/remote_login/proof.rs)
gets its fixed selections from the launcher. Session gets a socket for
one proof when the launcher starts the relay. The confined agent gets
neither key material nor the verification prompt.

During creation confirm the human first, then inspect the agent's
separate review and hold F12 again. Each requires its own fresh gesture
and has its own deadline. Keep the device connected through both reviews.
Until Session receives the device's final echo, all new records are
provisional. On cancellation they are removed. A missed receipt, a
partial enrollment or an interrupted logout requires checking the
installation before use. Never infer persistence from a client exit code.
A paired login will not fall back to human-only access.

On a later login use `delegate` with the agent's public key in hex.
The device requires credential 1 for the human and 2 for the agent.
The 113-byte `SOPHRC03A` challenge appends the little-endian 64-bit
launch generation to the v2 admission fields. The device observes its
own SSH session ID and relies on Session for the launch generation.
The agent signer relies on Session for the SSH ID. Both reconstruct
the [paired statements](#dependent-agent). The agent's callback must
check the offer against its independent selections. Its reply can veto
a signature but cannot choose what the protected signer signs.

Only after human proof, fresh PAM verification, agent proof and visible
activity does Session send the supervised agent one `F` descriptor.
The relay refuses desktop channels. Keep the device connected for the
entire lease. Its delegated mode returns 1 on disconnect, including
ordinary lease end. Determine admission from Session and observable
effects. Loss of either participant ends the grant and leaves the
local lock in force.

The [native owner](../crates/sophia-session/src/live_session/remote_login.rs)
requires a WM, native scanout, a physical keyboard, the built-in cover
without a lock provider and one logical output at the origin. Mirrored
heads must all be covered. Start with at least one CPU-backed X window
in the primary confined group. Every committed window must appear in
the current layout. An empty desktop, another group, a hidden window
on another workspace or a change to the pinned window set ends the
view. An incomplete picture,
including a window with only a GPU buffer, cannot supply a new frame
or accept input. Local input, withdrawal, a changed seat or loss of
coverage ends access. Outstanding key and button releases still drain.
An output epoch change before the first settled review has no authority
to revoke.

The [isolated check](../crates/sophia-session/tests/support/operator_remote_manager.rs)
uses a substitute login and supplied keyboard, lock and display events.
It tests registration across logins, interruption before the admission
transport, and both 9P clients through the protected workers. It does
not establish login-manager integration, real human verification,
physical privacy or hardware takeover.

The [private login guest](validation.md#private-remote-login-in-qemu)
also runs the actual tty manager, Session and non-root PAM helpers.
It compares offscreen observations with the virtual monitor and checks
withdrawal during verification, a held key and delegated viewing.

### Why use SSH keys

[Nostr](https://github.com/nostr-protocol/nips/blob/master/01.md) also
gives users control of keys. [NIP-42](https://github.com/nostr-protocol/nips/blob/master/42.md)
uses a signed challenge and relay URL to authenticate a client to a relay.
Sophia already plans a direct SSH relay. Both choices require Sophia to
bind the proof to its own attempt, enforce consent and revoke grants.
The SSH proposal uses one credential format for that relay and local
agents without introducing Nostr event handling or tying a private
desktop identity to a public account.

## Consent, lock and takeover

- **Isolated** runs on a disposable desktop. **Assistant** gets only the
  selected operations. Ask each time by default. A trusted owner may
  invoke an individually enrolled Assistant with **Always allow while
  unlocked** for the same scope. No client can invoke itself. An agent
  needs fresh explicit approval for **Operator** on each connection.
  Driving an unrestricted terminal can convey the owner's account authority.
- **Locked** ends active grants. Remote-only entry requires a preauthorized
  human device and fresh human verification through Factotum, using local
  PAM or a user-verified hardware credential. Bind the verdict to the
  connection, attempt and lock epoch. A device signature alone cannot
  unlock. An agent can never become the human holder. For the proposed
  [FIDO Ed25519 option](https://man.openbsd.org/ssh-keygen#FIDO_AUTHENTICATOR),
  Factotum must check signed evidence of fresh user verification on a
  credential the owner enrolled for that purpose. Touch alone proves only
  presence. A key type alone cannot establish hardware custody.
- **Remote-only** keeps the [physical console covered](sophia-lock-files.md#authority),
  including new heads. Present ordinary applications offscreen. Reserve
  local input for lock and takeover. Any agent needs explicit enablement
  by the current human holder. Loss, expiry or revocation of that holder
  ends all dependent grants and leaves the console locked. Local
  authentication ends remote authority before removing covers.

### Remote verification while locked

The [remote owner](../crates/sophia-session/src/operator/admission/remote.rs)
accepts a disposable seat in the `operator-trial` rehearsal or the
dedicated registration in the [private remote login](#private-remote-login).
Ordinary admission still rejects every request while locked. The
relay cannot choose the account, PAM service, permissions or lease.

The separate [QEMU lock check](validation.md#session-lock-in-qemu)
uses the native display path on two virtual outputs. It verifies
presentation and removal of a neutral line on local input while the
lock stays covered. It cannot establish takeover from a remote holder
or privacy on physical displays.

1. While unlocked, review one existing human device enrollment separately
   for the next lock. Show the SSH host hash, key fingerprint, credential
   generation and expiry, account, duration and exact input and frame
   permissions. Default to human-only access. A single
   [dependent agent](#dependent-agent) requires separate selection
   during this review. Exclude application launch and other scopes. Start accepting a
   trusted owner decision only after every head shows this review. Confirm
   within 30 seconds using continuous coverage of that installation.
   Drop the review on refusal. The approval is memory-only and single use,
   including on a failed entry. Drop it on withdrawal or local takeover.
2. Enter the next fully locked epoch with no local attempt and begin
   admission within 30 seconds of confirmation. Require
   fresh all-head coverage from the current scanout owner. Use the
   enrolled key and host on a new SSH transport with a watched channel.
   Consume the approval at entry. The monotonic lease starts here and
   includes authentication time. Cap it at five minutes and key expiry.
3. Construct the [desktop admission statement](#desktop-approval) with
   this lock epoch, attempt, channel and reviewed duration. Hash ASCII
   `sophia-operator-remote-v1`, one zero byte and the 32-byte desktop
   admission binding together with SHA-256. Use the result in place of
   the ordinary binding. The device independently reconstructs it and
   signs the result followed by Factotum's fresh 32-byte nonce under
   `sophia-operator-admit-v1`. A signature for ordinary admission fails.
4. Only after Factotum verifies the signature, request fresh human
   verification on that channel. Correlate the response with the remote
   binding. Send the secret only through the private Factotum PAM RPC
   for `sophia-remote`. The attempt exclusively owns this second client
   and accepts one result. No local unlock attempt or verdict travels on
   it. Never pass a remote result to the physical lock reducer. Never
   log a response or retain it for a retry.
5. Check the lock state, current cover, topology, scanout owner, catalog,
   both Factotum connections, transport custody and deadlines on every
   turn. End the attempt on loss or change, including a rejected local
   authentication since the last observation. End it before local
   authentication, explicit stop or removal of the enrollment. Closing
   the dedicated connection discards any pending answer. The physical
   lock stays in force.

### Remote activity under lock

The disposable rehearsal uses the [same seat transition](../crates/sophia-session/src/live_session/owner_loop/session_lock_phase.rs)
as native lock entry. It supplies the head completions. A separate
[guest check](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#shared-lock-entry-and-guest-recovery-on-crunch-2026-12-23)
exercises native lock, local PAM and emergency recovery on virtual
devices without remote access.

Authentication returns a request for one Session-owned activity line.
It grants no access by itself. The [offscreen owner](../crates/sophia-session/src/operator/admission/remote/offscreen.rs)
requires a receipt for that exact installation on the scanout owner
and lock epoch under which authentication began.

Keep the opaque fill on every physical head. The activity line names the
human device, input and frame authority and Pause to stop. Use only the
built-in lock cover without provider images. The [lock provider](sophia-lock-files.md)
has no access to this line or to remote control.
The [lock proof](../crates/sophia-engine/src/session_lock.rs)
accepts the fill with one opaque bar and one line, all on this output
and lock epoch. Ordinary notices cannot serve as lock content. During
repaint the old fill still proves privacy. Wait separately for the
complete, readable line on every current head, including every mirror.
Changes of lock, provider content, scanout owner or target set invalidate
the presentation. A lost indicator closes the watch checked under the
same lease as input delivery and frame reads.

Hand the reviewed [desktop streams](sophia-desktop-files.md) to the
sole approved recipient once. Keep the service inside the trusted owner.
Use only the separate offscreen application composition, matched
projection and application routes. Never supply physical scanout,
provider images, local input or lock prompts to this service. The
trial relies on the owner for composition provenance.

The [remote view](../crates/sophia-session/src/operator/admission/remote/view.rs)
pins the topology, output and each confined window's admission on the
first complete frame. Every committed window must appear exactly once,
and all must share one namespace. Adding a dialog, retiring a window
or changing an admission ends the view. A change in projection requires
a new epoch and image. A repaint may keep the same projection. During
initial X binding, temporary contention leaves both streams unserved
until all destinations bind or the lease ends.

The [locked composition](../crates/sophia-backend-live/src/production_visual_runtime/locked_offscreen.rs)
requires the same activity line, lock, scanout owner, heads and one
output at the desktop origin throughout. It reads the committed
application buffers in presentation order, using a separate CPU
composition and matching input projection. It leaves the local
retained frame, damage, queue and input projection alone. Bars,
docks, notices and the pointer stay out of the image.

Every window in that order needs its own resident CPU buffer at the
committed size. A missing window, pending resize, GPU buffer or
ambiguous overlay prevents publication and input that turn. Geometry,
stacking, input regions and recovery from an incomplete frame advance
the projection epoch. A repaint alone can keep it. End the holder on
loss of coverage or replacement of the activity line, even by identical text.

Only the Session owner can take the [offscreen X input handle](../crates/sophia-x-authority/src/x11_socket/routing/window_input.rs)
from its broker. The [verified holder](../crates/sophia-session/src/operator/admission/remote/offscreen.rs)
must have input authority and a live grant. Take the handle once for
the lock's applied input epoch. Keep ordinary synthetic input closed,
including XTEST. Window bindings still require the exact confined
application, surface and X connection. Check the epoch and holder at
submission, broker delivery and commit. Stop closes the handle before
draining the releases reserved by earlier presses. Pending requests
cannot keep it alive or move to a later holder.

Before every turn, process the local input batch through `preempt`.
Any local input ends the attempt. Consume Pause and its matching release
and preserve the remaining events for the physical lock. Keep pumping
while idle. On loss or stop, close both streams and retry `stop` until
held controls drain. Remove the indicator after revocation. Keep the
lock in force until independent local authentication completes.
The trial has no personal desktop path.

### Dependent agent

For a delegated turn, the trusted owner must select one already
enrolled [confined agent](../crates/sophia-session/src/operator/admission/remote/dependent.rs)
and its protected launch before locking. Display the agent's identifier,
key fingerprint, credential generation and expiry, application, namespace,
launch, audience and exact scope alongside the human device ceiling.
Refuse a different enrollment source, extra rights or another catalog
generation. The human remains the holder. Only the agent receives
streams. No agent may use a remote relay as its launch registration.

Use the same seat, session, attempt, lock epoch and requested duration for
both desktop admission statements. The agent statement uses its own
policy, credential generation and live launch channel. Each signer must
independently check the pair against its intended action. For each proof
hash the ASCII domain below, one zero byte, the 32-byte human desktop
binding and the 32-byte agent desktop binding in that order with SHA-256.
Sign the digest followed by a fresh Factotum nonce under
`sophia-operator-admit-v1`.

1. The human device signs `sophia-operator-enable-v1` to authorize
   that agent for this attempt only. Use this digest to correlate the
   human PAM response. Never route the PAM prompt to the agent.
2. After fresh human verification, challenge the protected launch under
   `sophia-operator-dependent-v1`. Verify with the enrolled agent key.
   Neither signature permits a human-only session or another delegation.
3. Retire the activity line naming both principals and the agent's
   rights before giving the streams to that launch. Use the earlier
   credential deadline and the original human lease. Check both process
   lifetimes, the human transport, the agent registration and the
   compositor watch under the delivery fence. Loss of either party
   ends the whole attempt. Never fall back to a human grant.

At handoff Session checks the private Unix socket's peer UID and PID
against the live protected launch. Session sends each authorized
descriptor directly to that process using one nonblocking
`SCM_RIGHTS` message per stream. Send frames first with byte `F`,
then input with byte `I`. Omit absent rights. Start service only after
every send succeeds. A partial handoff ends the grant before the first
service turn. Return no delegated descriptors to the relay. Human-only
access rejects an agent socket.

## Ending access

Invalidate the affected grants and pending attempts before accepting more
work. Close their streams, cancel pending effects and release synthetic
holds. Revocation cannot undo a commit or recall data already delivered.
For the [private remote login](#private-remote-login), revoke the old
key before changing its profile and verify that the live operation ended.

| Event | What a later admission requires |
| --- | --- |
| Local interruption, custody loss, expiry, disconnect, suspend or lock | Fresh authentication and a new grant. A standing preference alone cannot start work. |
| Explicit stop, including withdrawal while idle | Withdraw standing consent for that principal. Require explicit reauthorization. |
| Key expiry, loss or principal removal | Disable the binding locally, end dependent access and reject further proof with that credential. Keep a protected revocation record. Recovery uses trusted local enrollment. |
| Key replacement | Verify the replacement locally, mark the former key revoked and reapprove scope. Never transfer a live grant. |
| Restart, unlock or reconnect | Restore no live access. Only independently validated, current policy can inform a new decision. |

### Policy checkpoints

The default seat starts empty. The private trial provides
`CheckpointCustodian` for the trusted launcher. The installed desktop entry
does not yet use it. Perform all storage operations outside the live
owner loop. Stop and removal end access immediately without disk I/O.

1. **Provision once.** The trusted launcher supplies two different
   preopened, root-owned `0700` directories. Keep the receipt root outside
   the policy backup and restore path. A `CheckpointScope` selects a
   desktop type and two nonzero 64-bit numbers assigned under local
   protection, one for the owner and one for the policy authority.
   Never reuse these numbers or derive them from a login UID, environment
   variable or operator request. The disposable test uses fixed numbers
   inside fresh private roots.

   `create` exclusively creates one child directory under each root.
   Both names have the form `personal-7-9` or `disposable-7-9` for owner
   7 and authority 9. Use decimal numbers without leading zeroes. Open
   each child relative to the root handle without following symlinks.
   Require distinct root-owned `0700` children. Sync each root after
   creation. Exclusively create `policy` in the first child and
   `receipt` in the second. Both files must be root-owned,
   single-link regular files with mode `0600`. Only the first launch
   accepts an empty policy without an expected digest.
2. **Resume.** The launcher locks the receipt for the whole session.
   `resume` never creates files or directories. It verifies the exact
   32-byte receipt before changing either file. Compute SHA-256 over
   these fields in order, without separators or padding.

   | Field | Encoding |
   | --- | --- |
   | Format | ASCII `sophia-operator-receipt-v1` |
   | Owner, then policy authority | Two little-endian unsigned 64-bit numbers |
   | Desktop | One byte, 0 for disposable or 1 for personal |
   | Policy digest | Raw 32-byte SHA-256 of the bounded policy file |

   Moving both files to another scope cannot transfer approval. Older
   receipts containing only a policy digest fail verification. After
   verification the launcher empties the receipt and syncs the change
   before handing off the policy. A restored policy copy alone can no
   longer revive consent after a crash.

   Before handoff the protected launcher can call `restored_policy`
   for a personal principal and its approved launch or SSH source.
   It rechecks the held file against the verified digest and uses
   Session's decoder to validate the whole checkpoint. Only an unexpired
   matching enrollment supplies a policy and credential generation.
   This sets a limit for a new review. A fresh proof, current scope
   and explicit decision are still required.
3. **Hand off.** The trusted launcher prepares the Session sandbox.
   Keep both directories and the receipt descriptor out of Session and
   its children. `CheckpointCustodian::run_session` reserves standard
   input for one private Unix socket pair. Before spawning, it queues
   one flags byte and 32 bytes for the digest. Bit 0 marks resume with
   the expected digest. Creation clears bit 0 and uses 32 zero bytes.
   Bit 1 announces the [owner keyboard](#local-confirmation).
   Bits 2 through 7 encode the number of Assistant channels, at most
   16 and zero unless bit 1 is set. The same send carries the policy file and
   owner console in that order via `SCM_RIGHTS`. Only when bit 1 is set,
   `with_owner_keyboard` adds the event directory as a third descriptor.
   A personal Session requires that selection. A disposable Session
   rejects it. The launcher checks before spawning the child and
   Session checks again before opening the policy file. The receiver
   rejects a descriptor count that disagrees
   with the flags and takes all handles close-on-exec. For each
   [signer](#isolated-assistant-signer) a separate send follows with
   a nonzero little-endian `u64` agent number, 32 raw Ed25519 public key
   bytes and one stream descriptor via `SCM_RIGHTS`. Only a single
   [registered Assistant](#registered-assistant-startup) can add a second
   descriptor on this record, the private instruction packet socket.
   Ordinary handoff opening refuses unconsumed instructions. The launcher then
   closes its write half. This channel has no public endpoint or 9P operation.
   Mark inherited input close-on-exec before starting any children.
   `SessionHandoff` requires the complete message and end of input.
   It opens the checkpoint and binds the console before any admission.
   `open_checkpoint` locks the policy, rechecks the digest, validates
   the records and durably invalidates the file before use.
4. **Close.** Session retires all attempts and grants. `close_checkpoint`
   saves the policy, approved sources, key generations, revocations and
   attempt counter. The private `SOPHOP02` format refuses older snapshots
   that lack a source. Never infer a source from a reconnecting client.
   Profile tag 4 encodes an Isolated input-only enrollment. Older readers
   reject it. The checkpoint never stores a window or driver grant.
   It syncs the body before marking the checkpoint complete. Session
   returns the digest on the same private socket only after successful
   cleanup. The launcher requires a successful child exit and exactly
   32 bytes already queued at exit. It allows up to 500 ms for EOF
   while sandbox processes release their descriptors. Any further byte
   or timeout fails the handoff. Only then can `commit` regain the
   policy lock, match the saved bytes and desktop type and sync the new
   receipt for this scope. The Session wire still carries the policy
   digest alone. The launcher keeps both scope numbers private.

On failure disable restoration and require trusted recovery. Never
fall back to creation or load an earlier policy. No private key, stream,
pending approval or grant survives a restart. The digest cannot detect a
joint rollback of both files. Protect the launcher and its independent
receipt store against that rollback. Never reuse the directory pair after
a change of owner or policy authority.

## Acceptance checks

These are for operator grants. [Access by key chord](#access-by-key-chord) is
the one exception. Its checks are in the
[plan](notes/plans/rqyvas44-run-a-native-application-window-on-the-installed-crunch-desktop.md#evidence-required).

Run on a disposable Session with vendor services unreachable. These are
required observations for the target, separate from the
[private trial evidence](notes/investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md).

| Exercise | Required result |
| --- | --- |
| Enroll Reader and Writer from one executable. Change external accounts, revoke Writer, restart. | No external account changes authority. Reader can authenticate afresh. Writer cannot. Neither grant returns. |
| Present an old proof on another connection to the same host, after a lock transition or through a second SSH channel. | No grant. A delayed verdict cannot revive the attempt. |
| Supply an SSH login alone, a signature for another purpose, an absent channel binding or a touch-only unlock. | Refuse each at its own gate. Never prompt for a weaker substitute. |
| Replace or expire a key, try to enroll the retired key again, or substitute another launch. | Reject reuse and mismatched proofs. A replacement needs approval. |
| Change scope during a prompt or request elevation under standing consent. | No broader grant. Reapprove the exact scope without extending key lifetime. |
| Delay the indicator on one head, replay an earlier confirmation or lose display coverage during a pending command. | Wait for every current head. Refuse stale confirmation. Loss ends both streams and prevents the pending effect. |
| Interrupt locally, then press Pause during a fresh invocation with standing consent. | Interruption stops the first grant. Pause also withdraws the selected principal's consent. No stop key reaches an application. |
| Interrupt with a command pending, transfer a stream outside custody or lose the relay while a copy survives. | No later effect or disclosure under the ended grant. |
| Stop an idle Assistant, interrupt persistence, restart or restore a stale policy. | No automatic access or revival of withdrawn consent. |
| Attempt remote-only entry as an agent, lose the human holder, attach a head or take over locally. | Only a freshly verified human can enter. Every head stays covered until authorized local takeover ends remote access. |
| Switch [access by key chord](#access-by-key-chord) on, use it, and end it in each way. Reopen the application and switch it on again. | Only listed windows react. After each end the old connection and window names reach nothing, and nothing stays held. |

The [remote control model](../validation/tla/OperatorRemoteControl.tla)
covers authority transitions under [bounded assumptions](../validation/tla/README.md).
It does not verify credentials, storage, the implementation or physical privacy.
