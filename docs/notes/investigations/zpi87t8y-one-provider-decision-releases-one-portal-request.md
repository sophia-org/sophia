---
id: zpi87t8y
date: 2026-12-19
kind: investigation
status: investigating
tags: [investigation, portals, native-components]
---
# One provider decision releases one portal request

## Current resumption

The [policy file](../../portal-policy-files.md) can hold one clipboard
conversion for a separate decision. The [Session test](../../../crates/sophia-session/tests/support/policy_provider.rs)
exercises an independent grant with each SDK. The [X11 check](../../../crates/sophia-x-authority/tests/x11_wire/clipboard_files.rs)
exercises both selections with a supplied provider. Neither check
displays a real prompt. The [t360 exit](../plans/queue-16-portals-and-confined-applications.md#t360)
still depends on the edge role. Keep installed acceptance separate.

## Owner and provider

A [configured direction](../../namespaces-and-portals.md#configuring-confined-application-groups)
names a registered issuer and its independent observer recipe.
The [edge component](../../../crates/sophia-session/src/live_session/metadata_shell/component_session/policy.rs)
must be connected and hold a presented action target. A reservation alone
cannot qualify it. Its successor cannot recover the old provider's file.
The issuer needs its own grant and authenticates through Factotum.

The [owner](../../../crates/sophia-portal/src/coordinator/prompts.rs)
keeps one request outside the transfer worker for up to 30 seconds.
It supplies the direction from the namespace registry. It sends no
program label, MIME string, path or content. The provider can deny the
request or release it once. The ordinary 9P admission still checks the
original lock interval, permissions and owner generation. A prompt
does not consume the transfer's two seconds. Existing requesters still
receive Submitted and Decision together.

## Queued reads

The same fid can serve two questions. The first implementation guarded
a queued reply by looking up the question currently open on that fid.
When the next question appeared, the previous reply could borrow its
authority. The [regression](../../../crates/sophia-portal/tests/support/policy_files.rs)
got success where it expected ESTALE. Each guarded reply now carries
its own question number through the authenticated 9P export. Even a
partial write checks the original number again. Other exports keep
their original node unless they supply a more specific identity.

## Independent checks

Both peers received four requests from namespace 41 to 42. They allowed
one, denied the second, allowed the third and disconnected with the
fourth unanswered. Only two reached the source. While the Rust peer held
the fourth question, the edge acknowledged an action and presented its
next frame. Namespace 43 also completed an unrelated transfer to 42.
The joining test supplied the clipboard data and simulated completion
of a native frame. The issuer, launch authentication and portal server
ran in the protected test domain.

The X peers used the coordinator and an owner-side policy file. Denying
one paste did not authorize the next. Both CLIPBOARD and PRIMARY needed
a fresh decision. The owner tests also exercise pressure, a short read,
a malformed or replayed answer, source replacement, loss of the grant
or authenticated root, cancellation, expiry and a lock followed by
unlock.

The [finite model](../../../validation/tla/PortalPolicyPrompt.tla)
visited 590 states. Its controls broke exact approval, buffered
disclosure, the original security interval and independent progress
one at a time. The last property checks whether unrelated work can run.
The Session test observed the actual progress.

## Candidates and checks

The signed contract was `917c3ee6c`. Signed Session `6ace2990e` pins C
`1066d2f` and Rust `28f72e0`. Each provider passed three consecutive
protected runs. The previous C `e7b9dfc` and Rust `6e759b6` observers
also passed against the new host. These are local candidates.

One run of the eight affected packages recorded three allocations
where the journal encoding check requires zero. The same binary passed
40 repeats with four test threads and 40 with one. The cause is
unresolved. No threshold or test was changed. A full single-threaded
rerun with all features passed 6,080 tests with 166 ignored, including
cases with separate prerequisites. Clippy, formatting, source layout,
both SDK export checks and the full model suite passed. The Rust SDK
passed 1,060 tests. The C suite and Nim binding smoke passed.

Local evidence in `~/.local/state/t331/t360-qYVOu3Rb/` includes
the failed runs, controls and final checks. Verify its manifest with
`sha256sum -c EVIDENCE.SHA256SUMS` from that directory.

## Scope

The [trusted labels requirement](u399qgtv-kitty-protocols-as-interoperability-evidence-for-sophia-portals.md)
is met by exposing only the owner's identities. These checks do not
establish how an application draws them or whether a person clicked
the answer. The edge, provisioned file and credential entry remain
separate. No installed session, physical input or hardware was used.
