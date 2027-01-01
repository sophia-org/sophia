# Sophia

Sophia is a desktop inspired by Plan 9. It aims to be cross-platform and
runs on Linux first. Engine owns input, the scene, transaction commits,
rendering and scanout. A native X11 server written in Rust serves ordinary
applications. The portal owner and coordinator run inside Session. Window
managers, shells and other role clients run as separate processes. They use
role exports on the shared 9P2000.L core, each with its own endpoint, file
tree and permissions.

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Its rules bind agents too,
especially the boundaries: a protocol-neutral Engine, a blind window manager,
one 9P core for every public role, both SDKs changed together and no direct
edits to `vendor/`. This file adds what an agent needs beyond it.

## Testing desktop behavior

Use **Sophia's own agent interface by default** when developing and testing
Sophia's desktop behavior. Follow the [agent development workflow](docs/agent-context.md#disposable-development).
On Linux, set the trusted WM and layout, then run
`cargo-slot sophia cargo xtask agent-kit` from the checkout. It builds the
working tree and grants only `inspect` on a fresh disposable 9P desktop.
The pinned launcher on crunch is a comparison baseline.

Exercise the behavior you changed and check the result. Grant only the
operations that check needs. Keep personal sessions and grants out of the
test. Record the build, grants, observation and shutdown. If the interface
cannot exercise the change, say what is missing and use the closest focused
test or guest. Keep the usual code checks and physical acceptance separate.

Before writing a harness, driver or probe, read
[what already exists](docs/agent-context.md#check-what-exists-before-building-a-test-tool).

## Finding your way

- New to Sophia? Start with [Building on Sophia](docs/building-on-sophia.md).
- The [documentation map](docs/README.md) says which document wins when
  prose disagrees.
- Each role's contract in `docs/` is normative, such as
  `docs/sophia-wm-files.md`. Some roles also have a wire layout in
  `protocol/*.kdl` with golden fixtures in `protocol/golden/`. Admin has a
  variable-width token grammar in `protocol/sophia-admin-files-v1.kdl`.
  Developer launch has no KDL. A contract change updates the
  contract and any matching layout and fixtures in the same patch. The
  [Protocols page](https://sophia.gg/docs/protocols/) lists the contracts.
- Clients can use the
  [C SDK](https://github.com/sophia-org/sophia-desktop-sdk-c) or the
  [Rust SDK](https://github.com/sophia-org/sophia-desktop-sdk-rs). Each has its
  own AGENTS.md. Neither covers every role yet, so check an SDK's coverage
  notes before relying on a role. Public changes need C and Rust parity.

## Finding and tracking work

- Start with [agent context](docs/agent-context.md). Load a task's scope with
  `cargo xtask context task ID`, then read its plan and exit criteria before
  acting. A short context packet is not permission to skip them.
- [Work tracking](docs/work-tracking.md) says which file owns which fact.
  `todo.md` is the task ledger, plans own scope and exits, and investigations
  own evidence. Do not start a second ledger.
- Agree on file ownership before editing beside another agent.

## Branches and worktrees

- Reuse the current checkout and branch when safe. Check `git status -sb`,
  `git worktree list` and branch ownership before creating anything. Keep
  related fixes, review revisions and test runs on the same branch.
- Create a branch only when independent work needs its own history. For
  read-only comparisons, prefer `git show` or `git diff`. If a test needs
  a separate checkout, prefer a detached worktree.
- Keep temporary worktrees, clones and build directories outside `~/dev`.
  Use a private scratch directory such as `~/.local/state/sophia/`.
- Clean up your own temporary worktrees once they are clean and their work
  is preserved. Delete only your own fully merged scratch branches. Never
  force removal or clean up another agent's work.

## Landing completed work

- As soon as a change is complete and verified, merge it into `master`
  and push it to GitHub `origin/master`. Do this for each independent fix,
  even while the larger task or release is still in progress.
- Check the diff against current `master` and run the relevant checks on
  the integrated code. Keep unfinished work and unrelated edits out of the
  merge. If another change lands first, integrate it and recheck. Never
  force-push `master`.
- Verify that GitHub `master` contains the landed commit before closing
  the task. Report the commit and the checks that passed. If verification
  or publication is blocked, keep the task open and record the branch,
  commit, blocker and next step in the existing task notes.

## Checks

```sh
cargo test
cargo xtask check
```

Report what you ran and what you could not run. A check you did not run is
not a pass.
