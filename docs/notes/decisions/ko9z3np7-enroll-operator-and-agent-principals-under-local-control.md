---
id: ko9z3np7
date: 2026-12-20
kind: adr
status: accepted
tags: [adr, security, authentication]
---
# Enroll operator and agent principals under local control

## Context

Two agents can run the same application under the same Unix user. The
desktop owner needs to recognize each across launches and withdraw access
from either without consulting the application's publisher.

## Decision

For [t364](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364),
Sophia recognizes a locally enrolled human device or confined agent as a
principal. The owner controls enrollment and the credentials that can prove
that identity. Factotum verifies fresh proof. Session decides what the
principal may do on this connection and when that authority ends.

Keep the principal, its replaceable credential and each short-lived grant
distinct. Enrollment, authentication, authorization, key replacement,
recovery and revocation must work without any vendor account, trust service
or network call to a vendor. Exclude vendor identity even as an optional
condition on a Sophia grant.

## Alternatives

A grant to an executable would cover other agents using it. A grant to
a service account would let its provider influence who controls the
desktop. A key alone cannot express consent, confinement or scope.

## Consequences

The owner must have a trusted way to check a new credential and withdraw
it locally. Sophia cannot distinguish people or services behind one
credential. Use separate principals and separate key custody wherever
independent consent or revocation matters.

## Acceptance and connections

On 2026-12-20 niltempus endorsed first-class cryptographic principals and
ruled out vendor-dependent identities. This accepts that boundary. The
[admission design](../../sophia-operator-security.md) details the proof,
consent and remaining integration work. The private Session trial verifies
the principal through Factotum before passing it to the
[grant owner](../../sophia-operator-files.md).

On 2026-12-27 niltempus decided one exception: a program of the same user that the
person lets in by [key chord](../../sophia-operator-security.md#access-by-key-chord)
is not enrolled and proves no identity. The desktop profile sets its limits: listed
native applications, or the whole desktop with `reach="desktop"`, for at most 60
minutes, until the chord, Pause or a lock ends it. It is no operator grant.
