---
id: k1opar43
date: 2026-12-19
kind: investigation
status: investigating
tags: [investigation]
---
# Presented text focus and scoped composition

## Current resumption

The [t111 trial](../../native-text-files.md) specifies a focus that ends
with its presentation. Check both sides of each transfer against the
same lease, event and edit revision. Preserve physical releases even
when an output disappears. The [exit](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t111)
calls for independent clients and deterministic input, without a
production input method or a desktop rollout.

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
