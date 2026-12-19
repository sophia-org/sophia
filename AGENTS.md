# Sophia

Sophia is a secure desktop inspired by Plan 9. It aims to be cross-platform and
runs on Linux first. Engine owns input, the scene, transaction commits,
rendering and scanout. A native X11 server written in Rust serves ordinary
applications. Window managers, shells, the screen lock, output control and
portals are separate processes. Each talks to Sophia over one shared
9P2000.L core, through its own endpoint, file tree and permissions.

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Its rules bind agents too,
especially the boundaries: a protocol-neutral Engine, a blind window manager,
one 9P core for every public role, both SDKs changed together and no direct
edits to `vendor/`. This file adds what an agent needs beyond it.

## Finding your way

- The [documentation map](docs/README.md) says which document wins when
  prose disagrees.
- Each role's `docs/*-files.md` contract is normative, with exact wire layouts
  in `protocol/*.kdl`. The [Protocols page](https://sophia.gg/docs/protocols/)
  lists them.
- Client code goes through the
  [C SDK](https://github.com/sophia-org/sophia-desktop-sdk-c) or the
  [Rust SDK](https://github.com/sophia-org/sophia-desktop-sdk-rs). Each has its
  own AGENTS.md.

## Finding and tracking work

- Start with [agent context](docs/agent-context.md). Load a task's scope with
  `cargo xtask context task ID`, then read its plan and exit criteria before
  acting. A short context packet is not permission to skip them.
- [Work tracking](docs/work-tracking.md) says which file owns which fact.
  `todo.md` is the task ledger, plans own scope and exits, and investigations
  own evidence. Do not start a second ledger.
- Agree on file ownership before editing beside another agent.

## Checks

```sh
cargo test
cargo xtask check
```

Report what you ran and what you could not run. A check you did not run is
not a pass.
