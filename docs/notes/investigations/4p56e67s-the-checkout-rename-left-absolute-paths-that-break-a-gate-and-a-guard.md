---
id: 4p56e67s
date: 2026-09-22
kind: investigation
status: resolved
tags: [investigation, tooling, paths]
---
# The checkout rename left absolute paths that break a gate and a guard

## Question

The checkout moved from `~/dev/sophia-stack` to `~/dev/sophia`. Which tools
still name the old path, which of them fail because of it, and which references
are historical evidence that must not be rewritten?

## Evidence

Found while running the X11 conformance gate for
[t057](wzxlxbok-independent-x11-socket-conformance-exposes-missing-client-completions.md),
which died in its regression phase before building its host. That one is
repaired in `564b56c0`; the remainder are recorded here.

Functional, in order of consequence:

| site | consequence |
| --- | --- |
| `tools/run_current_lom_panel_gate_tty4.sh:45` | a fail-closed sibling guard compares `realpath "$PROVLITA_SOURCE/../sophia-stack"` with `$ROOT_DIR`; the sibling is gone, so dock-mode runs exit 2 with "Dock sibling dependencies do not match selected sources" |
| `crates/xtask/tests/dock_launcher.rs:22` | builds its temporary fixture as `directory.join("sophia-stack")`, mirroring that guard; repairing the script without this moves the test out of sync with what it pins |
| `tools/probes/t082_pinentry/capture.sh:16` | exports `T082_BUNDLE` to an absolute path under the old checkout; belongs to t082 |

Documentation a reader would copy and run: `docs/live-session-bootstrap.md:79`,
`docs/quickshell-x11-panel.md:22`, `docs/validation.md:197`, and a comment in
`tools/run_native_output_gate_tty4.sh:7`.

Deliberately excluded. `docs/notes/investigations/kwhei4x4-preflight-setup-disconnect-precedes-an-authority-exit.md:42`
records that a run was "Executed once from `/home/niltempus/dev/sophia-stack`":
that is a true statement about where a measurement happened, and rewriting it
would falsify retained evidence. `docs/research-log.md` and the 2026-08 source
note refer to the `sophia-stack-project` GitHub organization and the
`sophia-stack.org` domain, which the rename did not touch.

## Resolution, December 20

The September sibling guard and its test moved out of Sophia in
`be0ed2ff6`. The integration checkout now checks a clean signed Sophia
revision before staging its exact Git tree. Product artifacts have their
own commit and digest checks. Changing the name of a directory no longer
selects a dependency.

At niltempus `c6e44e56a`, the real `check_sophia_source` accepted a
detached checkout named `replacement` at the pin `58a481ebc` and refused
its clean parent `c3c2ae9ec` for a revision mismatch. All twelve tests in
`dock_launcher`, `physical_inputs`, `product_artifact` and
`session_tty3_launcher` passed offline with devices hidden. The dock fixture
checks the profile, artifact identities and refusal paths with supplied
session effects. No physical launcher ran.

The probe now finds its bundle from the script directory. The bootstrap
instructions use the integration checkout for both Kitty commands. The
output gate example runs from the Sophia root. The old panel document
is gone and validation no longer uses the renamed path. The repository's
optional cache service now links the tools of the checkout that installed
it. The pruner protects that checkout's own target by directory identity.

A fixture under a checkout name containing a space checked the bundle,
the service arguments, refusal on a missing keep file and a dry run with
two protected targets and one stale disposable target. A separate install
fixture used private service directories and stand-in privilege and service
commands. Crunch already runs dev-hygiene. No service was installed or
changed and no live capture ran. The logs and checks are under
`~/.local/state/t331/t151-153-kgrQ7c8c/` on crunch.
