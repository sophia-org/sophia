---
id: avnxhod5
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, portability, containment]
---
# Give components a 9P namespace and enforce isolation on the host

## Context

A window manager needs its policy and a way to resume after a restart.
Giving it a candidate pathname and a writable directory turns those two
operations into host filesystem grants. The [launcher trials](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#wm-resources-over-a-private-stream)
show how much platform support that requires. A client can also call the
host directly. Controlling what it sees over 9P cannot prevent those calls.

## Decision

Sophia will own the policy for protected launches. Use the Plan 9 idea of
giving each component a small namespace assembled for its work.

- Session selects the principal, role, operations and lifetime. It gives
  a native client access to the resources it needs through the existing
  role export and shared 9P core. Prefer a connected stream to an ambient
  socket path. Keep launch authentication on its own channel. Check the
  admitted grant on access and retire it with the launch. A walkable
  name or an inherited stream alone confers no role authority.
- Put common launch constraints in `sophia-containment`. Keep the
  supervisor responsible for process identity, descriptors, launch
  order, cancellation, reaping and evidence. A host backend must enforce
  every required restriction before untrusted code runs. Fail closed
  when it cannot. Never retry a protected request unconfined.
- Target existing facilities from userspace on stock systems. Require
  neither a new kernel interface nor a system 9P mount. Qualify each
  host and process kind separately. The development guest remains an
  experiment where the stock kernel lacks a required operation.
- Keep pixels, physical devices and platform handles on their existing
  paths. Applications that open ordinary files and sockets still need
  an enforced host view. Moving a native client's policy onto 9P does
  not qualify arbitrary X11 applications for a simpler sandbox.

## Alternatives

Keeping path grants everywhere preserves compatibility but makes every
backend reproduce filesystem semantics for resources Session already
owns. Relying on 9P alone leaves ambient host access unchecked. Making
a portable desktop depend on one launcher or a patched operating system
would tie every port to the facilities that implementation provides.

## Consequences

Keep the current Linux Bubblewrap launch and Darwin Procage paths until
an alternative passes their controls. Linux should need a single
enforcer per protected launch. The first change extracts shared checks
and tries one immutable policy file in a private guest pair. Validation
alone supplies no enforcement. No new public WM file is approved here.

## Acceptance and connections

The project owner approved this direction on 2026-12-30. The
[namespace policy](../../namespaces-and-portals.md#policy-and-compiler-boundary),
[launch handoff](../../factotum-launch-authentication.md#protected-channel-handoff)
and [WM files](../../sophia-wm-files.md) remain authoritative. The
[portability plan](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#native-resources-and-containment)
owns the progression from private trials to a possible default change.
