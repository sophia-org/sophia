---
id: ldrcw6um
date: 2026-12-30
kind: investigation
status: closed
tags: [investigation, shell, protocol, sdk]
---
# What the pull path ships by default and how many outputs a pull bar can use

## Question

Before [t534](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t534)
starts, what do the two SDKs and Session build and install by default for the
component pull path, and which independent clients already use it? Before any
trial on two monitors, how many outputs can a bar on that path present on?

## Current resumption

Answered by reading, on 2026-12-30. Nothing was built or run. Two findings
need an owner's decision and are listed under "Who needs the second output".
No task, scope or exit was changed by this note.

## Evidence

Sophia `4ee5691ad`, with the SDK copies it vendors (import `72b8b3c98`). The
SDK checkouts on the reading machine were older, so newer commits on the SDK
remotes were not read. The client is Lom at `11d0125`, whose base `b8e22f1` is
the commit pinned for release `niltempus-9151749b60886c305c21`.

## What ships by default

**C SDK.** The default target builds `libsophia-9p.a` and
`libsophia-desktop.a`. `install` copies them, their pkg-config files and the
headers in `src/`, except `sophia_shared_memory.h`
(`vendor/c-desktop-sdk/source/GNUmakefile:187-191`). The pull code in
`src/st1/` is added only when `LAUNCHER_PULL=1`, and that build refuses
`install` (`GNUmakefile:18-24`). The bar and popout interface is in
`src/st1/panel.h`, which is not installed. Special targets build and check it:
`pull-peer`, `check-pull`, `check-launcher-pull` and `check-panel-pair`.

**Rust SDK.** The pull path is behind the feature `experimental-panel-pull` in
`sophia-shell-client` (`vendor/rust-desktop-sdk/source/crates/sophia-shell-client/Cargo.toml:29`).
No default feature enables it, and it compiles on Linux x86-64 only. A crate
that depends on the SDK with default features does not get it.

**Session.** `native-pixel-pull` and `native-pixel-popout` are in no default
Cargo feature set (`crates/sophia-cli/Cargo.toml:43`,
`crates/sophia-session/Cargo.toml:131`). The Nix default package does enable
`native-pixel-pull` (`flake.nix:129`). The popout is only in the package
`sophia-pull-popout` (`flake.nix:154`). So "default" has two answers: off for
a plain Cargo build, on without the popout for the packaged desktop.

**Clients.** The C `pull-peer` (`src/tests/st1_peer.c`) and the Rust
`private-panel-st1` example present a bar alone, against a Session test binary
in a guest (`tools/probes/t461/linux/pull/shell.sh`). A bar with a popout
exists only against a socket pair (`src/tests/panel_pair_test.c`) and against
golden records (`tests/support/panel_pair.rs`). No independent C or Rust
client presents a bar and a popout against a live Session. The `sophia-agent`
launcher takes a WM, a layout and an application, and has no option that
starts a shell component (`tools/disposable_agent.py`, checked against its
`--help`). Its build is pinned at `ede5d5085`, from before the pull path was
qualified. Whether its trial installation could carry a component in its own
profile was not checked.

The present pull tooling under `tools/probes/t461/linux/pull/` and two Session
test supports name particular clients. The
[independence rule](../../style-guide.md) treats those as debt. A proof for
t534 needs generic SDK clients and must not extend them.

## One output

A bar on the pull path presents on exactly one output.

- The profile record "describes one allocation and output"
  (`docs/sophia-shell-pull-v1.md:48`). Its second entry is the popout, which
  must be on the same output.
- The runtime joins exactly one panel for a pull binding
  (`crates/sophia-runtime/src/shell_transport/files/panel/listener.rs:245-267`).
- The client refuses to start at revision 19 unless Session publishes one
  output (Lom `src/service.rs:382-387`).
- The login that qualified t461 on crunch used one output
  ([host checks](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)).

The structures around it are already per output: Session publishes facts and
keeps work-area claims for each output, and Engine builds bindings for each.
Memory is not the limit. Two 24-pixel bars need about 420 KiB of the 4 MiB
source. The limits are the one-target record and the join.

The installed profile enables two outputs, DP-2 and HDMI-A-2. With a second
monitor attached, the bar is expected to refuse to start. What the desktop
shows then was not determined.

The earlier pixel path presented a panel on every output. The
[shell files contract](../../sophia-shell-files.md) still lists "Panel
allocation per output with its reservation" among what the bar must do
(`docs/sophia-shell-files.md:1333`). No note records the loss on the pull
path.

## Who needs the second output

No trial on two monitors should run until these are settled. Evidence from the
earlier pixel path, or from any other transport, does not count as acceptance
of the pull desktop.

- **t101 and t081.** Their exits ask for two outputs on the installed release
  and for native panel presentation on every output
  ([plan](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)).
  The installed release cannot do that for the bar. Their owner must either
  wait for a pull path with a panel on each output, or have niltempus change
  the exit. Lom's t006 and t008 are the peer tasks.
- **t492.** The old ring may go only when no supported client or installed
  desktop still needs it
  ([plan](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t492)).
  A desktop with two monitors still needs it for the bar. Its owner must name
  the per-output panel as a condition, or record that it is dropped.
- **t537, stage 2.** "More than one target for a component, and a source sized
  to its targets" is the nearest existing scope. A panel on each output is not
  in its accepted stage 1 and has not been added to stage 2. Adding it is a
  decision for niltempus, with a record of its own, since two bars also raise
  the question of which one owns a popout.
- **t297 and t387.** Their two-output and hotplug cases concern the lock cover
  and the grant. They do not need a bar on the second output, but the bar must
  not fail the session when a second monitor appears. That behavior is the
  undetermined item above and should be read from the code before a run.

## Not determined

- Anything newer than the vendored SDK import.
- Whether the C pair code builds inside the default archive.
- Whether any live run has shown a popout.
- What a user sees when the pull bar refuses two outputs.
