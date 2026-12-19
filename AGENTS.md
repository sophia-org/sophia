# Sophia

Sophia is a secure desktop inspired by Plan 9. It aims to be cross-platform and
runs on Linux first. Engine owns input, the scene, transaction commits,
rendering and scanout. A native X11 server written in Rust serves ordinary
applications. Window managers, shells, the screen lock, output control and
portals are separate processes. Each talks to Sophia over one shared
9P2000.L core, through its own endpoint, file tree and permissions.

Read `README.md` first, then the [documentation map](docs/README.md).

## Boundaries

These hold for every change. Discuss a change to one before you make it.

1. **Engine is protocol-neutral.** It speaks no client protocol. X11 and any
   future frontend translate into Engine transactions. Frontend state never
   moves into Engine. See [the architecture](docs/architecture.md) and
   [the X authority plan](docs/sophia-x-authority.md).
2. **The window manager is blind.** It receives opaque layout nodes and
   returns proposals. Never pass it XIDs, namespace IDs, titles, classes,
   process IDs, pixels or portal data.
3. **One 9P core serves every public role.** Add a role as an export on that
   core with its own file tree. Do not add a private socket or protocol. File
   descriptors never travel on the 9P stream. The
   [9P2000.L profile](docs/sophia-9p-profile.md) and each role's `*-files.md`
   contract are normative. Exact wire layouts live in `protocol/*.kdl`.
4. **Records stay passive.** IDs, packets, snapshots and records carry data,
   not authority or callbacks.
5. **Grants come from Session.** A path, an attach name or an open file grants
   nothing by itself.
6. **Sophia is independent of any particular shell or window manager.** That
   covers production code, tests, fixtures and build tooling. Tests of a named
   client's UI or policy belong in that client's repository. If an integration
   needs something from Sophia, add a generic protocol or test-support seam.
   See [the style guide](docs/style-guide.md#shell-and-wm-independence-required).

## SDKs

The [C SDK](https://github.com/sophia-org/sophia-desktop-sdk-c) and the
[Rust SDK](https://github.com/sophia-org/sophia-desktop-sdk-rs) implement the
client side of every role. A change to a public contract needs matching
changes and equivalent tests in both. C must stay usable without Rust or a
Sophia checkout.

`vendor/` holds pinned snapshots of both SDKs. Do not edit them directly.
Change the SDK in its own repository, then update the pin.

## Finding and tracking work

- Start with [agent context](docs/agent-context.md). Load a task's scope with
  `cargo xtask context task ID`, then read its plan and exit criteria before
  acting.
- [Work tracking](docs/work-tracking.md) says which file owns which fact.
  `todo.md` is the task ledger, plans own scope and exits, and investigations
  own evidence.
- Keep notes for human readers. Write clear, concise prose in the manner of
  *Dreyer's English* and preserve exact contracts and evidence limits.

## Code

- Follow the [style guide](docs/style-guide.md) and the
  [data-oriented design rules](docs/dod.md).
- Put tests outside production `src` files, in crate integration tests and
  `tests/support/`.
- Commits carry no `Co-authored-by` trailers, including for AI tools.
- Split source files by domain. Around 800 to 1,000 lines, check that a file
  still has one owner and one reason to change.

## Build and check

From the repository root:

```sh
cargo build
cargo test
cargo xtask check
```

`cargo xtask check` is the canonical offline gate. It needs no display
hardware. [Development tooling](docs/development-tooling.md) describes the
other checks. Docs-only changes need review, not a build.
