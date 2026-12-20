---
id: k1opar43
date: 2026-12-19
kind: investigation
status: investigating
tags: [investigation, input, native-components, protocol]
---
# Presented text focus and scoped composition

## Current resumption

The [t111 trial](../../native-text-files.md) now has [joined checks](#joined-checks)
for presented focus, composition and held keys. The ordinary root stays
empty. No desktop starts the trial. Keep the [t106 dependency](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t111)
and physical acceptance separate from these device-free results.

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
