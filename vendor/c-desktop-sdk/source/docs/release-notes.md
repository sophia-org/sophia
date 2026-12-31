# Release notes

## 0.10.0-dev, unreleased

The current development candidate is **0.10.0-dev, unreleased**. Reservation
tokens now identify the issuing session address and epoch as well as their
serial. Previously two live sessions with matching serials could accept each
other's tokens. The public `sophia_ss_reservation` layout has grown: recompile
C consumers and foreign-language bindings before adoption. Do not mix old
headers with this library or move/reinitialize a session with a live reservation.
The wire contract is unchanged. [API parity](parity/api.md) maps the Rust controls.

Adds the native launcher over shared pixels, shell revision 19 with exactly
`0x100009a0`: `sophia_shell_launcher.h`. It has
not run against a live Session yet. No existing public layout changes.

Adds host services clients: a provider publishes processor and memory use, or
battery charge, and a reader receives them (Sophia t110). See the
[guide](guides/service-session.md). Contract revision 3 adds `volume` and the
actions that change it. Revision 4 adds `network`: the kind and
speed of the main connection. Revision 5 adds `session` and `power`: lock, log
out, restart and shut down. Sophia serves `session`, but not `power` yet. Revision 6
adds `theme` and `settings`, the bytes of two files that the operator names.
`struct sophia_service_session` has grown, so rebuild every consumer. `examples/system` prints the figures from a
program that a namespace recipe started.

Adds `SOPHIA_SF_FOCUSED_LABELS`, the focused-window labels a revision 10 bar
receives with capability bit 22 (Sophia t043). `struct sophia_ss` has grown, so
C consumers and foreign-language bindings must be rebuilt with the new headers.

Adds `SOPHIA_SF_WHEEL_STEPS` and `SOPHIA_SF_INDICATOR_STEP`: a revision 10 bar
with capability bit 21 can answer wheel movement over an indicator with one
step (Sophia t040). WM clients can state what a step does in
`ProjectionIndicatorStep` rows with capability bit 27.

Adds experimental shared-memory storage in a separate archive that no role
client links. On macOS it lacks the Mach handoff between separately started
programs that the Rust SDK has; see [API parity](parity/api.md#experimental-shared-memory-2026-12-25).

## 0.9.0

Release 0.9.0 provides a generic nonblocking 9P2000.L client, shell file
records and sessions for bar (r6), native launcher (r7) and persistent
catalog/dock (r8), WM and output file codecs and sessions, and an experimental
lock provider codec and client. WM and shell socket
compatibility is removed; recovery uses a complete compatible older desktop release.
WM file record codecs and a bounded WM session pass scripted-peer tests and
Sophia's production WM export gate, and Hagia uses them through thin Nim
bindings. The WM session requires the exact `api` file naming the output role's
9P2000.L transport and refuses the retired `current_ipc` value. The WM codec
also carries the additive chord lifecycle (`action_lifecycle`): Configuration
rows declaring lifecycle actions and the ActionLifecycle cause, plus, with
`chord_actions`, the ChordAction cause that marks a chord's own activations, and
`held_capture`, which lets an Overlay presentation carry a keyboard output and
bindings while a chord is held. The codec carries presentations unchanged; the
session negotiates `held_capture` only with `surface_instances` and
`presentation_actions`, and it is tested against scripted peers only.
The output file
codec and session pass scripted-peer tests, Sophia's production output export
exchange and Sophia's attended native output acceptance on one card with two
heads (see provenance for its scope). The output default rollout and other
physical configurations are not qualified here. The developing admin file client
now provides startup, retained catalogs, command custody and status snapshots;
its current qualification is recorded in [API parity](parity/api.md).
