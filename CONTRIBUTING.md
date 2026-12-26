# Contributing

Sophia is still young, but it is not a dumping ground. Keep patches small. Make the change easy to review. If a change touches Engine, a role contract, admission, portals or the X server, say what behavior changed and why. New to Sophia? Start with [Building on Sophia](docs/building-on-sophia.md).

Prefer boring fixes over clever ones. Sophia owns the user's input and display. A cute abstraction is not worth a frozen screen or a leaked clipboard.

## Before a Patch

Run the checks that match the work:

```bash
cargo fmt
cargo test
cargo xtask check
```

`cargo xtask check` is the slow pass and the canonical offline gate. It runs formatting, workspace tests, Clippy and the repository checks, and needs no display hardware. Use it before sending anything broad. It must finish with no compiler or Clippy warnings. A change that adds one is not finished. [Development tooling](docs/development-tooling.md) describes the other checks.

Docs-only changes need review, not a build.

## Code

Write Rust that can be read under pressure. Keep state changes explicit. Keep protocol boundaries plain. Avoid helper layers that only rename the thing underneath them.

Read the [style guide](docs/style-guide.md) and the [data-oriented design rules](docs/dod.md) first. They are binding. Every change keeps these boundaries:

- **Engine is protocol-neutral.** It speaks no client protocol. X11 and any future frontend translate into Engine transactions. See the [architecture](docs/architecture.md).
- **The window manager is blind.** It receives opaque layout nodes and returns proposals. Never pass it XIDs, namespace IDs, titles, classes, process IDs, pixels or portal data.
- **One 9P core serves every public role.** Add a role as an export on that core with its own file tree, not as a private socket or protocol. File descriptors never travel on the 9P stream.
- **Records stay passive.** IDs, packets, snapshots and records carry data, not authority or callbacks.
- **Grants come from Session.** A path, an attach name or an open file grants nothing by itself.
- **Sophia is independent of any particular shell or window manager**, in production code, tests, fixtures and build tooling. See the [style guide](docs/style-guide.md#shell-and-wm-independence-required).

In practice:

- Keep data apart from logic.
- Do not repeat logic. Put a shared pattern in one place.
- Put tests outside production `src` files, in crate integration tests and `tests/support/`.
- Split files by domain when they grow. Around 800 to 1,000 lines, check that a file still has one owner and one reason to change.
- Touch only what the change needs. No speculative features, abstractions or options.

When fixing a bug, add a focused test. If a bug appears only on real hardware, say what manual check you ran in the commit or PR.

## Protocols and SDKs

A change to a role contract is also a spec change. Update the normative contract in `docs/` in the same patch, along with any matching layout in `protocol/*.kdl` and fixtures in `protocol/golden/`. Not every contract has a KDL layout. Admin and developer launch, for example, have none. Follow the [9P2000.L profile](docs/sophia-9p-profile.md).

The [C SDK](https://github.com/sophia-org/sophia-desktop-sdk-c) and the [Rust SDK](https://github.com/sophia-org/sophia-desktop-sdk-rs) implement the client side of Sophia's roles. Neither covers every role yet. C and Rust parity is required for public changes, so a public contract change needs matching changes and equivalent tests in both. C must stay usable without Rust or a Sophia checkout.

`vendor/` holds pinned snapshots of both SDKs. Do not edit them here. Change the SDK in its own repository, then update the pin.

## Dependencies

Keep device-facing code out of `sophia-engine`. Real backend dependencies belong in the live backend crates. The [backend dependency policy](docs/live-backend-dependency-policy.md) says where each kind may live.

## Docs

Docs should tell the truth without ceremony. Use active verbs. Cut filler. If a feature is unfinished, say so. If a trade-off is ugly, name it. Write in the manner of *Dreyer's English*, and preserve exact contracts and evidence limits.

Put docs in `docs/`, and start from the [documentation map](docs/README.md). Keep the root README short enough for a first-time reader.

If a change affects how developers build on Sophia, update
[Building on Sophia](docs/building-on-sophia.md) in the same patch.

If a change adds a reusable test tool, add its row to
[the list of existing tools](docs/agent-context.md#check-what-exists-before-building-a-test-tool)
in the same patch.

## Commits

Use direct commit messages:

```text
Drain the last shell presentation before revoking the reader
x-authority: route cross-namespace Xdnd copy through the portal
Record the hotplug drain and the pending cable check
```

No slogans. No process notes. The commit should describe the tree after the change. Add the task ID in parentheses when there is one, as in `(t361)`. Do not add `Co-authored-by` trailers, including for AI tools.

## AI Agents

Agent-written patches are welcome and held to the same rules. [`AGENTS.md`](AGENTS.md) adds what an agent needs beyond this file. You answer for what your agent sends: read the diff and run the checks yourself.
