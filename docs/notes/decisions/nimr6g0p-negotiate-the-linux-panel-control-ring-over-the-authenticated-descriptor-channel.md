---
id: nimr6g0p
date: 2026-11-29
kind: adr
status: accepted
tags: [adr, shell, 9p, performance]
---
# Negotiate the Linux panel control ring over the authenticated descriptor channel

## Context

The [direct shipping comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#direct-comparison-result-and-release-review-november-29)
qualified conditional wake on the rev10 CPU panel. The private experiment
bootstrapped the queues by sending descriptors on the existing 9P socket.
The accepted [shell wire](../../sophia-shell-files.md#file-descriptors-and-gpu)
keeps descriptor transfer on a separate authenticated channel.

## Decision

Extend the [descriptor channel](../../sophia-image-channel.md) with an
explicitly negotiated operation for a pair of control queues. Limit the
first release to Linux peers with an authenticated rev10 owned panel ring.
Bind both queue descriptors to the live connection, channel and grant
generations. Verify custody, backing size, seals and queue bounds before
acceptance. The independent C and Rust SDKs must implement the same
negotiation and lifecycle.

Both sides continue ordinary 9P until the private queues are prepared and
the ordered cutover is acknowledged. Preserve outstanding reads and tags,
use conditional wake for shared traffic, and retain the connection for
notifications and hangup. A missing capability leaves the socket usable.
A failure after cutover closes the affected session and releases both
mappings. Specify the precise cutover order and recovery cases in the wire
contract before reserving an opcode or capability bit.

## Alternatives

The measured same-socket bootstrap would require changing the shell wire's
descriptor rule and its assurance for generic 9P peers. A dedicated
control socket could isolate descriptor handling but would duplicate peer
authentication already required for this workload. Retaining the shipping
socket keeps the simpler implementation and forgoes the measured gain.

## Release criteria

Require equivalent C and Rust cases for old host, old peer, successful
cutover with an outstanding read, disconnect on either side of the
acknowledgement and rejected mismatched custody. Verify the installed
producer actually selects the eligible path. Repeat the direct comparison
with the release binaries and the registered CPU, idle and latency gates.

## Acceptance

Accepted by niltempus on November 29 following the direct shipping comparison.
The [version 1 contract](../../sophia-control-ring.md) specifies bootstrap, custody and cutover. Niltempus approved RC1 for live desktop use after the implementation checks and native comparison. The [release result](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#current-resumption) records the CPU confidence interval and the outstanding desktop idle and latency checks.
