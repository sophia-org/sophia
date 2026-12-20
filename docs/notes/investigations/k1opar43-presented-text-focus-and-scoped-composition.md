---
id: k1opar43
date: 2026-12-19
kind: investigation
status: closed
tags: [investigation, input, native-components, protocol]
---
# Presented text focus and scoped composition

## Current resumption

The [t111 trial](../../native-text-files.md) covers presented focus,
composition and [keys held between editors](#keys-held-between-editors-december-20).
The [t106 software checks](faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#placement-and-input-december-20)
cover the launcher and component handoff. The ordinary application root
stays empty. No desktop starts the text trial.

## Keys held between editors, December 20

At `ecdaee0d1` a consumed Control press could coincide with loss of
editor focus. [Session](../../../crates/sophia-session/src/native_text.rs)
retired the previous lease, found no current binding and forgot the
press. Pressing E while Control was still down queued an edit for the
new editor. The earlier test pressed Control while the old editor still
had focus, so retirement already knew about the held modifier.

Session now keeps the device and keycode in its bounded set of suppressed
presses until release or device removal. The [regression tests](../../../crates/sophia-session/tests/support/native_text.rs)
check that Ctrl+E queues nothing across the gap, a fresh E commits once,
and a press before first focus produces no duplicate press or release
in the new editor. The wire format and SDK grants are unchanged.

At `2bb289a6c` all nine text cases passed with `native-session` alone
and again with all features. The default build omits the trial. Its
Session library and keyboard suites passed 75 tests with one ignored.
The offline `cargo xtask check` passed, including Clippy and the SDK
checks. The first attempt caught a mismatch in the separate shell
contract. Commit `515634d68` moved that guidance to the configuration
guide and restored the contract shared by both SDKs.

The [joined checks](#joined-checks) used C `444bdc45` and Rust
`3e6eb9e1` on real 9P streams with supplied admissions, deterministic
input and simulated presentation. The focus model again visited 380
states and rejected all four controls. The two new Session tests cover
presses outside a lease, which the model omits. See the signed evidence
in `~/.local/state/t331/t111-close-NeQ4rdRg/` on crunch. This satisfies
the [trial exit](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t111).
Installed keyboard routing and input-method UI remain outside its scope.

## Joined checks

The [Session owner](../../../crates/sophia-session/src/native_text.rs)
checks the focused surface, client admission, completed output, generation,
presentation epoch, security interval and optional method before dispatch.
Engine owns XKB and the repeat clock. The launcher and lock retain their
own input paths. A retired press keeps its release. A held modifier from
the previous focus cannot turn a shortcut into an unmodified letter.

The [export](../../../crates/sophia-9p-authority/src/text.rs) takes
dedicated, preauthenticated streams. A peer cannot choose another role
at attach. Each Ack replaces the editor's context, even when empty.
Only the next Compose carries that snapshot. A method can answer once.
The owner reserves the physical transition and edit together. A queue of
16 records, a two-second deadline from admission and a separate terminal
record bound a stalled lease. The core rechecks each partial send.

The [client test](../../../crates/sophia-session/tests/support/native_text/join.rs)
pairs a C editor with a Rust method, then swaps roles. Both editors
replace the selected two-byte character of a five-byte UTF-8 string,
report an eight-byte result and end on output loss. Both methods
receive only the admitted context and two composition requests.
The tests use real socket pairs and the shared server, supplied
admissions, simulated presentation and deterministic physical packets.
They establish no installed focus, input method UI or injection grant.

Both pairings now hold the last key through output loss. The new editor
receives neither a duplicate press nor the old release. Its first fresh
press produces one key record and one commit. A separate
[Session test](../../../crates/sophia-session/tests/support/native_text.rs)
leaves a composition request outstanding, then disconnects the method,
replaces it, withdraws focus, removes the output or overflows the queue.
The original request occupies one of 16 slots. A late reply cannot
replace the terminal reason or reach the next editor. The
[component checks](../../../tools/check_native_components.sh) repeat
both tests on fresh connections.

The [owner tests](../../../crates/sophia-9p-authority/tests/support/text.rs)
cover stale revisions, replay, UTF-8 boundaries, pressure and a revoked
partial send. The [Session controls](../../../crates/sophia-session/tests/support/native_text.rs)
include a prepared frame, a modal cover, press and repeat, shortcut
consumption, release after replacement, method disconnect and a second
seat editing while the first expires. The [model](../../../validation/tla/NativeTextFocus.tla)
explores two leases and two revisions. Dropping each check separately
admits an old answer, a late read, an extended wait or a release at the
wrong editor.

Sophia `fa80b87269a1da69bd6f2ef9586def761ed24f43` imported
Rust `6e759b64093e92f041ff59002cc53e4bba33e6d9` and
C `e7b9dfc35a361cca27f20134ef6842a1d292de71` against the
contract in `339c29c531d1e68466078add2132999688d8ffa7`. Both checksums match.
The three all-feature host suites passed 2,473 tests and ignored 108.
The seven native text tests also passed with just `native-session`.
Default Session passed 60 library checks with one ignored and 15 keyboard
checks. Both SDK export checks, strict Clippy, formatting and layout
passed. The C tests include the binding smoke test and generator checks.
The focused model reached 380 states and all four controls failed on
their named invariants. Retained logs are in
`~/.local/state/t331/t111-aZNFnRw0/`.

## Audit on December 19

At Sophia `24cd2d9cb`, the [launcher](../../sophia-shell-files.md)
receives semantic input only after presentation. Its binding includes
the grant, opening, output, allocation, presentation and revision.
[Runtime controls](../../../crates/sophia-runtime/tests/support/native_launcher_focus.rs)
already cover obsolete openings, stale edits, bounded receipts and
replacement. The [launcher keyboard](../../../crates/sophia-engine/src/chrome/launcher_keyboard.rs)
keeps compose state across a candidate refresh. It exposes only commits,
resets on replacement and carries no preedit or surrounding text.
A consumed launcher key cancels ordinary repeat.

[Engine](../../../crates/sophia-engine/src/input/repeat.rs) already
times repeat per seat. [Session](../../../crates/sophia-session/src/session_keyboard.rs)
accounts for keys held through focus changes and teardown. The X authority
maps routed evdev transitions through its own keymap. These paths establish
neither an editor receipt nor permission to read a native editor's selection.

The [9P application root](../../sophia-9p-authority.md) grants no keyboard
or presentation. The trial therefore needs an explicit focus from the
presentation and input owners. Its only writer of changes to an editor is
that editor. A method can supply a response for a single outstanding
composition. It cannot simulate keys. No launcher, edge, lock or injection
grant implies either role. XIM, cross-namespace input methods for X and
lock secret entry remain separate.
