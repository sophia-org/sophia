# Release notes

## 0.3.0

The t317 development branch adds `Pipeline::auth` and `attach_with_afid`,
plus authentication qids and records. `sophia-launch-client` builds Sophia's
local launch conversation on those generic wire primitives. This is not a
claim that deployed roles require authentication.
New public enum variants require downstream exhaustive matches to be updated.
The profile copy describes Sophia's candidate opt-in export seam.

Adds the native launcher over shared pixels, shell revision 19 with exactly
`0x100009a0`: `ShellClientOptions::launcher_pull`
and the `pull_*` calls of `NativeLauncherSession`. It has
not run against a live Session yet. Existing calls are unchanged.

Adds host services clients: a provider publishes processor and memory use, or
battery charge, and a reader receives them (Sophia t110). See the
[guide](guides/service-session.md). Contract revision 3 adds `volume` and the
actions that change it. Revision 4 adds `network`: the kind and
speed of the main connection. Revision 5 adds `session` and `power`: lock, log
out, restart and shut down. Sophia serves `session`, but not `power` yet. Revision 6
adds `theme` and `settings`, the bytes of two files that the operator names.
`Service` has two new variants, so exhaustive matches need them.

Adds `ShellFileKind::FocusedLabels` and the focused-window labels a revision 10
bar receives with capability bit 22 (Sophia t043).

Adds `ShellFileKind::WheelSteps` and `ShellFileKind::IndicatorStep`: a revision
10 bar with capability bit 21 can answer wheel movement over an indicator with
one step (Sophia t040). `JournalRecord` gains `WheelSteps`.
WM clients can state what a step does in `PolicyProjectionIndicatorStep` rows with
capability bit 27.

Adds the experimental, unpublished crate `sophia-shared-memory`. Its Mach
handoff between separately started programs on macOS has no C counterpart; see
[API parity](parity/api.md#experimental-shared-memory-2026-12-25).

Adds `sophia-lock-protocol`, the lock provider's experimental file contract
codec (no client), and `Pipeline::write_secret` in `sophia-9p-client`, which zeroes
every copy of a secret request it leaves behind. Both are additive.

`sophia-isb`, `sophia-image-producer` and `sophia-shell-client` build on macOS,
where creating an image or ring is refused, as in the C SDK. `sophia_isb::SealFlags`
names the seals on every system; on Linux it is still `rustix`'s type.

## 0.2.0

The SDK uses the file wire exclusively. The socket compatibility crate,
feature, connection API and frame corpora are removed. `connect_from_env`
requires `SOPHIA_SHELL_9P_SOCKET` and refuses any `SOPHIA_SHELL_SOCKET` value.
Recovery uses a complete compatible older desktop release.
