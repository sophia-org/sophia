---
id: 072f5aie
date: 2026-12-01
kind: adr
status: proposed
tags: [adr, 9p, security, namespaces, authentication]
---
# An independent local client authenticates through a claimed grant channel

## Context

[t324](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t324) asks how
a client that Session did not start, such as a tool run from a terminal,
obtains and proves a credential. The answer may not be a UID check, a reused
password or a new cryptographic algorithm, and it must reuse the attach and
recipe boundaries that t317 and t318 delivered. This record is a design for
review at master `d0184faa4`. Nothing here is implemented, and the task is not
promoted by it.

Three facts from the delivered work decide most of the design.

The [t317 mechanism](../../factotum-launch-authentication.md) never gave a
client a secret. A launched child holds a private 9P connection to Session,
the channel `P`, on which the only reachable file is `rpc`. The child reads a
nonce from its own afid on the role transport, writes it to `rpc`, and
Factotum's verdict reaches Session over a connection the child cannot see.
What the child possesses is a kernel descriptor. Session chose its principal,
namespace and audiences when it reserved the launch, and Session checks live
custody again at attach and on retained operations.

The [t318 recipe layer](../../namespaces-and-portals.md#namespace-recipe-contract-target)
compiles a trusted policy recipe into a sealed endpoint directory and an
approved audience set, registered with Factotum by command 9
(`ReserveAudiences`). The [developer launch](../../developer-launch-files.md)
already accepts a request from a process Session did not start. It admits
that process through `HostDomain`: the same user, a live kernel peer, and the
same user, mount and PID namespaces as Session. It is published only when the
profile grants `host-admin` and marks a recipe for it.

The last fact is a limit of the platform. Two unconfined processes of one
user in the same namespaces can read each other's files and, subject to the
kernel's ptrace policy, each other's memory. No credential format separates
them. A secret in a file or an environment variable adds persistence and
nothing else, which is why the [t133 handoff](../plans/esnqxpqw-pidfd-and-namespace-admission-optimizations.md#scope-for-ordinary-tools-and-alternatives)
rejected both. What Sophia can enforce is the difference between an explicit,
scoped, recorded and revocable grant and ambient reach, and the difference
between the host domain and a confined one. Keeping untrusted software out of
the host domain is t142's work.

## Decision

An independent client authenticates with the t317 exchange, unchanged, over a
**grant channel**: a connection that an admitted host-domain process opened to
a Session provisioning endpoint and on which Session accepted a claim for one
policy recipe. The channel plays the part of `P`. The credential is the open
descriptor. Nothing is written to a file, an environment variable or the
Factotum key ring, and no new exchange or algorithm is introduced.

```text
 terminal: sophia run --recipe tools -- tool args
        |
        | connect (HostDomain admission at accept and at every use)
        v
 Session provisioning export            trusted policy: host-admin and a
   request / submit / result  <-------- recipe marked independent, with a
        |                               lifetime and eligible roles only
        | granted: grant generation G, sealed view, audiences
        | Session: ReserveAudiences(G) + Activate(G) with Factotum
        v
 the same transport now serves the relay view (rpc only)
        |
        | exec: the tool inherits the descriptor and the view's directory
        v
 tool SDK: discovery -> role endpoint -> Tauth -> nonce -> rpc -> Tattach
```

### The trusted authority

Provisioning has two parts and neither belongs to the client's request.
Trusted configuration declares what may be granted: the profile grants
`host-admin`, and a confined recipe carries `independent=#true` and an
explicit `independent-lifetime`. There is no default lifetime, so a recipe
without one cannot be claimed. The claim itself is an act by a process that
passes `HostDomain` admission. This is the authority the developer launch
already trusts, used for a narrower purpose: the developer launch asks Session
to start a process, and a claim asks Session to recognize one.

The consequence is stated plainly because the exit depends on it. Where the
profile enables these grants, any unconfined process of the user in Session's
namespaces can make a claim, exactly as it can run the developer launch. The
design does not pretend to tell the operator's shell from another host-domain
process. What an unprovisioned same-user client lacks is everything else: it
has no grant channel, so a role endpoint gives it a nonce and no verdict; a
claim for a recipe not marked independent is denied; a claim from a confined
domain fails admission; and with `host-admin` absent the endpoint does not
exist. A profile that wants an operator's confirmation for each claim needs a
trusted prompt, which Sophia does not have. The attribute `confirm=#true` is
reserved on the recipe and refuses every claim until one exists.

### Claiming a grant

The provisioning endpoint is a 9P2000.L export on the shared core, published
under the same conditions and with the same admission as the developer launch.
Its attach name is `sophia-provision-v1`. One connection may claim one grant.

| File | Access | Meaning |
| --- | --- | --- |
| `api` | read | The exact API text from `sophia-protocol` |
| `request` | write | One whole JSON candidate at offset zero |
| `submit` | write | Four bytes, the candidate's nonzero request ID |
| `result` | read | The immutable result; `EAGAIN` until it exists |
| `grants` | read | Live grants: ID, recipe, remaining lifetime, claimant PID |
| `ctl` | write | `revoke ID`, `renew ID`, `reset` |

The request is `{"version":1,"request":N,"recipe":"NAME"}` and has no other
field. It carries no principal, role, namespace, audience, lifetime, label or
executable. The result is `{"version":1,"request":N,"status":S,"grant":ID,
"directory":PATH,"lifetime":SECONDS}`, with status `granted`, `denied` or
`unavailable` and JSON null in the last three fields unless granted. The
directory is the sealed view's location for `SOPHIA_NAMESPACE_DIR`. Like the
grant ID, it is a name and authorizes nothing. Record sizes, the single
writer, exact retry of `submit`, and the five-second unsubmitted and unclaimed
deadlines follow the developer launch.

On an accepted claim Session takes a grant generation from the allocator that
issues launch generations, so a grant and a launch can never share an
identity. It compiles and privately materializes the recipe's view, registers
`(principal, namespace, G)` and the view's audience set with Factotum, and
activates it. The principal and namespace come from the recipe policy, as they
do for a launch. A failure at any step retires the generation and publishes
nothing. Factotum's owner protocol needs no new command.

After `granted`, and only then, the transport accepts an attach of
`sophia-launch-relay-v1` and serves the relay's `rpc` file bound to `G`, with
the relay's existing records, bounds and deadlines. From that attach on, the
transport refuses the provisioning view: a grant holder cannot open `ctl`,
read `grants` or claim again. `Tversion` resets fids on the channel and keeps
its grant, its budgets and its deadline.

### What a grant is and is not

A grant carries a new provenance, `FactotumGrant { principal,
grant_generation }`, beside `FactotumLaunch`. It is recorded in a Session
grant table and never in the supervisor's launch custody table.

Two independent rules keep authentication from becoming custody or a desktop
role. The recipe compiler refuses `independent=#true` on a recipe that names
an endpoint outside the independent-eligible set, so a custody role's audience
is never registered for a grant. Separately, every custody role's owner looks
up a live supervisor launch for the verified generation, and a grant
generation has none. The first eligible set is inspection and status, and the
portal requester with request-only capture participation: the observer recipe.
Window manager, lock, output, shell components, the developer launch, host
administration and the injection driver of t320 are not eligible. Widening
the set is a reviewed change to the catalog and never a recipe attribute.

The role endpoints of an independent view admit by afid alone, under the
existing unauthenticated transport budgets. Custody endpoints keep their
expected-peer filter and stay unreachable.

### Lifetime, renewal, revocation and reset

A grant ends at the first of these: its lifetime runs out; an administrator
revokes it; the claimant process exits, observed through the pidfd admission
already holds; the claimant leaves the host domain; the grant channel closes;
the recipe or profile is replaced with less authority; Session's control
connection to Factotum is lost; Session ends. Ending retires the Factotum
registration, cancels pending attempts and makes retained fids answer
`ESTALE` through the owners' existing live checks. Bytes already delivered
cannot be recalled. An ended generation never returns.

Renewal is an administrator's write of `renew ID` on a provisioning
connection that has not claimed. It sets the remaining lifetime back to the
recipe's value and changes nothing else. It is refused for an ended grant and
for a recipe whose policy no longer allows the grant. The holder cannot renew
itself, and a role transport cannot. `revoke ID` ends one grant. `reset` ends
every independent grant and is the response to a suspected leak; because no
credential is stored, restarting Session has the same effect. Each verb is
authorized by the writer's current host admission. The ID selects a grant and
proves nothing: a stale, foreign or guessed ID is refused by name, and a
request ID or a recent time authorizes nothing.

### Reconnect and delegation

A role transport may be closed and opened again within a live grant. Each
attempt is a fresh nonce through the same channel, and the first attach on
each transport pins the grant's principal, namespace and generation as t317
pins a launch's. The grant channel itself is not reconnected. A new claim is a
new generation with a new view directory.

The channel can be inherited and passed on. Every holder has the one
principal, namespace and audience set, cannot change them, and loses them when
the grant ends. A holder can relay a nonce read from another process's
transport, as a launched child can. Binding the grant to the claimant's
lifetime bounds this: a descendant that keeps the descriptor after the
claimant exits holds nothing. The wrapper therefore replaces itself with the
tool by `exec` and does not fork, so the claimant is the tool.

### Bounds

These are proposed policy limits for review and are measurements of nothing.
Provisioning accepts at most eight connections and eight queued claims, as the
developer launch does. At most 16 independent grants are live in a Session,
and at most eight for one recipe. They occupy Factotum's 64 delegation slots,
so supervised reservations are limited to the remaining 48; the review should
confirm that no profile approaches that. Of the 32 globally pending attempts,
independent grants may hold eight. The per-launch limit of two pending
attempts and the per-principal limit of eight apply to a grant as written.
Refusal for capacity is `unavailable`, evicts nothing and is never retried by
the SDK or the CLI.

### SDK flow

A tool started by `sophia run` receives `SOPHIA_LAUNCH_AUTH_FD` and
`SOPHIA_NAMESPACE_DIR` and runs the published t317 client flow with no
change: adopt the descriptor and set close-on-exec, read discovery, pick an
endpoint, authenticate, attach. The C and Rust SDKs each add one call that
performs the claim for a program that wants no wrapper. It connects to an
endpoint the caller names, checks `api`, submits once, reads the result and
attaches the relay view. It reports `denied` and `unavailable` as final, never
reconnects after a submitted claim, and never falls back to another endpoint
or to an unauthenticated attach. The CLI gains `sophia run`, `sophia grants`,
`sophia grants revoke|renew ID` and `sophia grants reset`.

## Alternatives

A bearer token in a file or the environment is readable by exactly the
processes the grant is meant to exclude and survives the session; t133
rejected it. A key in Factotum's ring with a ported challenge protocol such as
dp9ik would add storage, a way for an unadmitted client to reach the agent,
and a protocol port, and would still not separate two host-domain processes.
It is the right shape for remote authentication and is left to that work.
Giving every terminal Session starts an inheritable channel would authenticate
whatever runs in it with no explicit act. Peer credentials on the role
endpoints are the UID fallback the task forbids. Passing a descriptor from
Session to the claimant would keep `P` exactly as it is, at the price of
ancillary data on a core transport that carries none today.

## Consequences

Factotum, the afid transcript, the relay records and discovery are unchanged.
The new parts are the provisioning export and its Session owner, the grant
table and provenance, a recipe attribute pair and the compiler's eligibility
check, a Session-side partition of two existing quotas, one SDK call in each
language, and four CLI verbs. X application admission is untouched. An
authenticated grant establishes neither the application frontend nor anything
remote.

A confined application started by a host-domain launcher can be given a
channel across its sandbox boundary by inheritance and cannot claim one
itself. A tool that outlives its terminal keeps its grant until the lifetime
ends. A tool that daemonizes by forking and exiting loses it, which is
intended.

## Device-free controls

Each row needs a positive case and the named mutant or refusal. Tests with
supplied verdicts qualify the state machine only; the independent C and Rust
peers must run the real exchange.

| Control | Observation |
| --- | --- |
| Unprovisioned client | A same-user host process with no channel reads a nonce and gets no verdict; plain attach and a forged afid write are refused. A confined same-user process cannot connect to provisioning. With `host-admin` absent, or no independent recipe, there is no endpoint. |
| Explicit grant | A process started outside Session claims the observer recipe and reads status through the admitted view. A recipe without the attribute, without a lifetime, or with `confirm=#true` is denied. |
| Request carries no authority | Extra fields refuse. No principal, role, audience or lifetime in the request reaches policy. |
| Replay | A spent nonce, a nonce relayed twice and a late verdict after reset are refused at the exact attempt without consuming another. |
| Another transport or audience | A nonce from grant A's afid relayed on grant B's channel, on a launched child's `P`, or for an audience outside the view is refused. Removing each correlation field fails its own case. |
| Expiry | At the deadline a verified but unattached result, an open fid and a blocked read lose authority. Activity does not extend it. Removing the final live check discriminates. |
| Revocation | `revoke`, claimant exit, channel close and policy reduction each end retained authority while an unrelated grant and a supervised launch continue. An ended ID cannot be renewed or revived. |
| Reset | `Tversion` on the role transport destroys afids and keeps the pin; on the channel it keeps the grant and its budgets. `reset` ends all independent grants and no supervised launch. |
| Reconnect | A second role transport in a live grant authenticates afresh to the same identity. A new claim gets a new generation, and the old channel cannot authenticate for it. |
| Role escalation | A recipe naming a custody or ineligible role with `independent=#true` fails to compile. With the compiler check removed, the custody owner still refuses for want of a launch record. A grant holder cannot open `ctl` or `grants`. |
| Administration | `renew` and `revoke` from the holder's channel, from a confined peer, with a stale or foreign ID, or after the grant ended are refused by name. |
| Overload | The 17th grant, the ninth for a recipe, the ninth connection and the ninth pending independent attempt are refused while a lock-provider reauthentication completes. Counts return exactly once on every exit path. |
| Delegation | A forked holder and a passed descriptor authenticate as the same principal and stop when the claimant exits. |
| SDK | Each SDK claims, adopts with close-on-exec, relays only its own afid's nonce, treats `denied` and `unavailable` as final and does not retry an uncertain claim. An ordinary exec after adoption does not inherit the channel. |
| Storage | No file, environment value, log line or journal record contains a nonce. The journal records claim, renew and end with grant ID, recipe and reason. |

## Open for review

1. Whether `HostDomain` admission under explicit policy is an acceptable
   trusted authority for the first version, or the task should wait for a
   trusted prompt.
2. The first eligible set: observer roles only.
3. The partition of Factotum's 64 delegations and 32 pending attempts.
4. Ending a grant when the claimant exits, which excludes daemonizing tools.
5. One implementation fact to check before promotion: that both SDKs begin
   with `Tversion` on an adopted descriptor, so a channel the wrapper has
   already used is accepted unchanged.

## Connections

- [t324 plan section](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t324)
  holds the exit this design must meet.
- [Launch authentication contract](../../factotum-launch-authentication.md)
  and the [t317 record](../milestones/k4f1hsl4-authenticated-launch-admission-meets-the-t317-exit.md)
  supply the exchange and its limits.
- [Admission threat model](../investigations/1pv291te-namespace-and-client-admission-security-gaps.md)
  must be reconciled when this is implemented.
- [Kitty protocol review](../investigations/u399qgtv-kitty-protocols-as-interoperability-evidence-for-sophia-portals.md)
  is the source of the naming and cancellation rules.
