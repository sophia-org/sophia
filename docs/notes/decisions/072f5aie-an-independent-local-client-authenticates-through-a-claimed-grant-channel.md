---
id: 072f5aie
date: 2026-12-01
kind: adr
status: accepted
tags: [adr, 9p, security, namespaces, authentication]
---
# An independent local client authenticates through a claimed grant channel

## Context

[t324](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t324) asks how
a client that Session did not start, such as a tool run from a terminal,
obtains and proves a credential. The answer may not be a UID check, a reused
password or a new cryptographic algorithm, and it must reuse the attach and
recipe boundaries that t317 and t318 delivered. The design was reviewed through `e22d81e21` and accepted on December 9.
Implementation still requires promotion under t324.

The [t317 mechanism](../../factotum-launch-authentication.md) never gave a
client a secret. A launched child holds a private 9P connection to Session,
the channel `P`, on which the only reachable file is `rpc`. The child reads a
nonce from its own afid on the role transport, writes it to `rpc`, and
Factotum's verdict reaches Session over a connection the child cannot see.
What the child possesses is a kernel descriptor. Session chose its principal,
namespace and audiences when it reserved the launch, and checks live custody
again at attach and on retained operations.

The [t318 recipe layer](../../namespaces-and-portals.md#namespace-recipe-contract-target)
compiles a trusted policy recipe into a sealed endpoint directory and an
approved audience set, registered with Factotum by command 9
(`ReserveAudiences`). An application that Session launches under a recipe,
shared or confined, is spawned in a protection domain and receives `P`,
whether or not it uses it. A terminal started that way passes the descriptor
to its shell and to everything the shell runs.

`HostDomain` admission, which the [developer launch](../../developer-launch-files.md)
uses, cannot be the authority here, for two reasons. It admits every
unconfined process of the user alike, so it cannot tell a provisioned client
from an unprovisioned one or keep the second from administering the first's
grant. And a tool run in a Session-launched terminal is inside that terminal's
protection domain, where the mount and PID namespaces differ from Session's,
so it would fail the check. The design does not use `HostDomain` at all.

## Decision

The authority to issue a grant is a descriptor that Session hands to a launch
it started, when trusted policy names that launch an issuer. A process that
holds the descriptor performs one explicit act to bind a grant to one
connection. That connection then serves the t317 relay and is the client's
credential. Nothing is written to a file or to the Factotum key ring, and no
new exchange or algorithm is introduced.

```text
 trusted policy: application "registered:terminal" may issue recipe "observer",
                 lifetime and maximum stated
        |
 Session launch L of the terminal: P, and an issuer descriptor I(L)
        |  inherited by the shell
        v
 sophia run --recipe observer -- tool args
   1. connect to L's provisioning endpoint; write the request; read ticket T
   2. send one datagram on I(L): Issue, T, "observer"
   3. close I(L) and the inherited P; read result on the connection
   4. exec the tool with the connection as its launch channel
        |
        v
 tool SDK: Tversion; attach relay view; rpc; role Tauth ... Tattach
```

### The issuer

A policy assignment for an application may carry issuer rights: the recipes
it may issue, a lifetime for each and a maximum number of live grants. There
are no defaults, and a recipe may be issued only if it is itself marked
`independent=#true`. When Session launches such an application it creates a
connected `SOCK_SEQPACKET` pair bound to the launch generation `L`, keeps one
end and hands the other through the protected spawn beside `P`.
`SOPHIA_GRANT_ISSUER_FD` names its number, which is not a credential.

This is new work and a dependency of the design. The
[protected handoff](../../factotum-launch-authentication.md#protected-channel-handoff)
retains exactly one descriptor above stdio today. Carrying a second typed
descriptor needs the same Bubblewrap and sentinel-descriptor qualification
that `P` had. No existing channel can serve instead. `P` is one 9P byte
stream with one fid table, and two commands run at once in two tabs of a
terminal would interleave on it and break it for the whole launch. The issuer
channel therefore carries whole datagrams in one direction only, and Session
never replies on it. Concurrent senders cannot corrupt one another, and
nothing readable on it can be taken by a sibling.

Every datagram is little-endian: version `u32` 1, operation `u32`, a 32-byte
ticket, argument `u64`, then for Issue a recipe name of 1 to 64 bytes. The
operations are 1 Issue, 2 Renew, 3 Revoke, 4 RevokeAll and 5 List. The
argument is a grant ID for Renew and Revoke and zero otherwise. Anything
malformed is dropped and counted. The outcome of every operation appears on
the provisioning connection the ticket names, and nowhere else.

The issuer's trust domain is the launch's process tree. Any process in the
terminal inherits the descriptor and may issue within the policy's recipes
and maximum. This is an opt-in that only trusted configuration can make, for
a named application, and it is niltempus's decision whether to make it for
any application at all. A launch without the attribute receives no
descriptor. Holding the descriptor authenticates nothing by itself. A tool
gains a grant only through the explicit act above.

### The provisioning connection and its ticket

The provisioning endpoint is a 9P2000.L export on the shared core with attach
name `sophia-provision-v1`. Each issuer launch has its own listener, published
only in that launch's view directory as the endpoint `provision`. With no
issuer in the profile there is none.

| File | Access | Meaning |
| --- | --- | --- |
| `api` | read | The exact API text from `sophia-protocol` |
| `request` | write | One whole JSON request at offset zero, written once |
| `ticket` | read | 32 bytes, readable after the request is accepted |
| `result` | read | The immutable outcome; `EAGAIN` until it exists |

A connection is anonymous and holds nothing. At accept Session binds it to
the issuer launch `L` whose listener took it and to that launch's current
view generation. Neither can change, and neither comes from the client.

The recipient states what it wants before anything can be settled. The
request is `{"version":1,"operation":O,"recipe":NAME,"grant":ID}` with
operation `issue`, `renew`, `revoke`, `revoke-all` or `list`, and null in the
fields that do not apply. Session then generates the ticket from the kernel's
random source, as Factotum generates a nonce, and refuses the request if the
source is unavailable. A ticket is used once and is never logged.

A datagram settles a connection only when all of the following hold, checked
together before any state changes: the ticket names a live, unsettled
connection; that connection was accepted on the listener of the same launch
`L` whose issuer descriptor carried the datagram; `L` is live and its view
generation is the one bound at accept; and the datagram's operation, recipe
and grant ID equal the connection's request exactly. If any check fails the
datagram is dropped and counted against its sender. The connection is not
settled, not consumed and not changed, and nothing about it is disclosed.
This holds for List as for every other operation. A connection with no valid
datagram expires five seconds after accept.

The ticket designates the recipient. It is not a credential: it is useless
without the issuer descriptor of the same launch, and the issuer descriptor
is useless without a ticket. Because a ticket is unguessable and tied to one
stated request, an issuer process cannot settle a connection it was not
shown. A wrong, stale or invented ticket matches nothing, and a right ticket
with a different operation changes nothing. Settlement of another process's
connection is therefore always deliberate: that process gave its ticket to an
issuer holder, which chose to send the matching datagram. The command and the
SDK call in this design only ever send the ticket of their own connection.
Handing a ticket to another holder is possible at the protocol and is the one
form of delegation at issue time; it stays inside launch `L`.

The result is JSON: `{"version":1,"status":S,"grant":ID,"directory":PATH,
"lifetime":SECONDS,"grants":[...]}`. Status is `granted`, `done`, `denied`,
`unknown` or `unavailable`. Fields that do not apply are null. `directory` is
the sealed view's location for `SOPHIA_NAMESPACE_DIR`. Like the grant ID, it
is a name and authorizes nothing. `grants` answers List with the issuer's own
live grants: ID, recipe and remaining lifetime.

### Binding the grant to its recipient

On a settled Issue, Session checks that policy lets `L` issue the named
recipe and that `L` and the Session are under their maxima. It takes a grant
generation `G` from the allocator that issues launch generations, so a grant
and a launch never share an identity. It compiles and privately materializes
the recipe's view, registers `(principal, namespace, G)` and the audience set
with Factotum, and activates it. The principal and namespace come from the
recipe policy. A failure at any step retires `G` and publishes nothing.
Factotum's owner protocol needs no new command.

The grant is bound to two kernel objects taken from the ticketed connection:
the connection itself, and the pidfd of the process that opened it, read with
`SO_PEERPIDFD` at accept. The feature is published only where that facility
exists, and there is no fallback. The wrapper replaces itself with the tool
by `exec` and does not fork, so the bound process is the tool. No namespace
check is repeated afterwards. The tool may be inside the terminal's
protection domain already, or may enter a further sandbox, and the pidfd
follows it.

### The switch to the relay

After `granted`, the transport accepts an attach of `sophia-launch-relay-v1`
and serves the relay's `rpc` file bound to `G`, with the relay's existing
records, bounds and deadlines. Three rules govern the switch. The relay
attach is refused with `EBUSY` while any provisioning fid is open on the
transport. From the first relay attach the provisioning view is gone for the
life of the transport, and `Tversion` does not bring it back. `Tversion`
resets fids and keeps the grant, its budgets and its deadline.

Both SDKs already meet the first rule. The C client sends `Tversion` on the
relay before its attach (`launch_auth/client.c`, stages `VERSION_RELAY` then
`RELAY_ATTACH`), and the Rust client runs a version handshake on both
connections before its first request (`sophia-launch-client/src/lib.rs`).
That `Tversion` discards the wrapper's fids. Both clients clunk `rpc` and the
relay root after each exchange and attach again for the next endpoint, which
the second rule allows. Both set close-on-exec when they adopt the
descriptor. A tool started by `sophia run` therefore runs the published flow
with no change. The wrapper sets `SOPHIA_LAUNCH_AUTH_FD` to the grant channel
and `SOPHIA_NAMESPACE_DIR` to the grant's view, and closes the issuer
descriptor and the terminal's own `P` before `exec`.

### What a grant is and is not

A grant carries a new provenance, `FactotumGrant { principal,
grant_generation }`, beside `FactotumLaunch`. It is recorded in a Session
grant table with its issuer `L`, and never in the supervisor's launch custody
table.

Two independent rules keep authentication from becoming custody or a desktop
role. The recipe compiler refuses `independent=#true` on a recipe that names
an endpoint outside the independent-eligible set, so a custody role's
audience is never registered for a grant. Separately, every custody role's
owner looks up a live supervisor launch for the verified generation, and a
grant generation has none.

The first eligible set is two audiences. One is the `inspection` interface,
including its `status` alias. The other is the `portal` endpoint with exactly
one participation capability, the request bit of
`NamespacePortalCapability::ScreenCapture`, and no publish bit. That
capability lets the client ask for a capture. Each capture still needs its
own transfer grant under t319 and t046, and the bytes it yields are not
covered by this design. No other portal capability, and no window manager,
lock, output, shell component, developer launch, host administration or
injection driver audience, is eligible. Widening the set is a reviewed change
to the catalog.

### Lifetime, renewal, revocation and reset

A grant ends at the first of these: its lifetime runs out; its issuer revokes
it; the bound process exits; the grant channel closes; the issuer launch `L`
ends or loses its issuer rights; the recipe is replaced with less authority;
Session's connection to Factotum is lost; Session ends. Ending retires the
Factotum registration, cancels pending attempts and makes retained fids
answer `ESTALE` through the owners' existing live checks. Bytes already
delivered cannot be recalled. An ended generation never returns.

Renew sets the remaining lifetime back to the policy's value and changes
nothing else. Revoke ends one grant, and RevokeAll ends every grant of that
issuer, which is the response to a suspected leak. Because nothing is stored,
ending the terminal or restarting Session has the same effect. Each acts only
on grants recorded against the sending issuer. A grant of another issuer, an
ended grant and a number that never existed all answer `unknown`, so the
answer discloses nothing. A request with no issuer datagram behind it cannot
be made at all: the provisioning connection has no file that administers
anything.

### Two co-resident clients

Let A be a tool run with `sophia run` in an issuer terminal, and B another
process of the same user that the operator did not provision, in the host
domain or in another launch.

| B or A attempts | Outcome |
| --- | --- |
| B connects to a role endpoint | It reads a nonce and has no channel to relay it on; no verdict, no attach |
| B reaches a provisioning listener, writes a request and reads a ticket | No issuer descriptor of that launch, so no datagram can match; the connection expires unsettled |
| B learns A's grant ID | It is accepted nowhere without a matching issuer datagram |
| B, in another issuer launch, sends a datagram with a ticket from A's listener | Dropped at the launch check; A's connection is not settled, consumed or listed |
| B, in another issuer launch, asks on its own connection to Revoke, Renew or List A's grant | `unknown`, and a list of B's own grants only; A's grant is untouched |
| B sends Issue for a recipe its own policy does not list | `denied` |
| A, after exec, tries to administer or issue | It holds no issuer descriptor and its transport has no provisioning view |
| A replays its channel after its grant ended | The relay answers `ESTALE`; a new claim needs an issuer again |

Two limits are recorded and not hidden. A process in the issuer's own tree
can issue, because that tree is the trust domain policy chose. And a holder
can pass a descriptor on, or another process can interfere with a holder
through the kernel's debugging interfaces where its ptrace policy allows.
Sophia's interfaces offer neither. Keeping untrusted software from doing
either is t142's containment.

### Reconnect and delegation

A role transport may be closed and opened again within a live grant. Each
attempt is a fresh nonce through the same channel, and the first attach on
each transport pins the grant's principal, namespace and generation as t317
pins a launch's. The grant channel is not reconnected. A new claim is a new
generation with a new view.

Every holder of a grant channel has the one principal, namespace and audience
set, cannot change them, and loses them when the bound process exits. A
descendant that keeps the descriptor after that holds nothing.

### Capacity

With no issuer in the profile, nothing changes: the 64 delegations and 32
pending attempts of t317 serve supervised launches as they do now.

The claim made here is narrow. Independent grants cannot take from the
supervised share of any of the three limits. It is not claimed that the lock
provider's replacement always finds a slot. Nothing in the existing allocator
sets capacity aside for one supervised launch against the others, and this
design does not add that.

The policy block states one Session-wide number `S` of live independent
grants, at most 16, and each issuer assignment states its own maximum. Every
live grant counts against both, whichever launch issued it, so three
terminals of one issuer application share `S` and cannot multiply it. For
launch slots, Session sets `S` aside at configuration load and limits
supervised reservations to `64 - S`. For the global limit, independent grants
may hold at most eight of the 32 pending attempts, which leaves supervised
launches 24. For the per-principal limit of eight, configuration refuses an
independent recipe whose principal is used by any other assignment, so a
grant's attempts are never charged to a supervised principal. The per-launch
limit of two is charged to the grant's own generation. These are initial admission limits. Capacity for a particular desktop profile
requires validation with the overload and supervised-progress controls below.

Each issuer launch has eight provisioning slots, and a slot is charged for
the whole life of a provisioning connection, settled or not. The slot holds
the connection, its request, its result and its pidfd together, and they are
released together. An unsettled connection is closed five seconds after
accept. A settled one whose outcome is anything but `granted` is closed five
seconds after settlement, whether or not its result was opened or read, and
earlier if the peer closes it or clunks its last fid after reading the
result. A `granted` connection moves out of its provisioning slot and into a
grant slot in one step, in the same transition that activates the grant, so
it is never counted in both and never in neither. If the grant slot cannot be
taken the outcome is `unavailable` and the connection stays in its
provisioning slot under the ordinary deadline. A granted connection that
never attaches the relay holds only its grant slot, which the grant's
lifetime bounds. No deadline is renewed by reading, by `Tversion` or by an
open fid. A ninth connection is refused at accept. Session reads a bounded number of issuer datagrams in each turn, and
a sender that finds the socket full reports `unavailable`. Refusal for
capacity evicts nothing and is never retried automatically.

### SDK and command

The C and Rust SDKs each add one call for a program that wants no wrapper and
runs where an issuer descriptor is present: connect, check `api`, write the
request, read the ticket, send Issue, read the result, and hand the
connection to the existing launch client. The call takes ownership of the
issuer descriptor and closes it once the datagram is sent, whatever the
outcome. After it returns, that process cannot issue or administer. Closing
drops one reference only. The shell that started the program still holds its
own, and so does a program that duplicated the descriptor or forked before
the call, which is a deliberate act the SDK neither performs nor prevents.
Close-on-exec is no substitute, since it guards an exec and nothing else. A
program that means to issue more than once keeps its descriptor and calls a
second entry point that borrows it. The call treats
`denied`, `unknown` and `unavailable` as final and never falls back to
another endpoint or an unauthenticated attach. The CLI gains `sophia run`,
`sophia grants`, `sophia grants renew|revoke ID` and `sophia grants reset`,
each of which opens its own provisioning connection for the outcome.

## Alternatives

A bearer token in a file or the environment is readable by the processes the
grant is meant to exclude and survives the session; t133 rejected it.
`HostDomain` admission as the authority was the first revision of this record
and fails for the reasons given in the context. A key in Factotum's ring with
a ported challenge protocol such as dp9ik would add storage, a way for an
unadmitted client to reach the agent, and a protocol port; it suits remote
authentication and is left to that work. Using the terminal's own `P` for
tools would give every program in the terminal the terminal's audiences with
no explicit act and no separate principal, and cannot be shared safely.
Passing a descriptor from Session to the claimant would need ancillary data
on a core transport that carries none. A trusted prompt for each claim would
make the feature wait on a component Sophia does not have.

## Consequences

Factotum, the afid transcript, the relay records, discovery and the SDK
exchange are unchanged. The new parts are the issuer descriptor and its
handoff, the provisioning export and its Session owner, the grant table and
provenance, the policy attributes and the compiler's eligibility check, the
capacity reservation, one SDK call in each language and the CLI verbs. X
application admission is untouched. An authenticated grant establishes
neither the application frontend nor anything remote.

A tool can be provisioned only from a process tree that Session launched as
an issuer. A login on a virtual terminal or over ssh has no issuer and gets
nothing, which is the intended reading of "no UID-only fallback". A tool that
daemonizes by forking and exiting loses its grant.

## Device-free controls

Each row needs a positive case and the named mutant or refusal. Tests with
supplied verdicts qualify the state machine only; independent C and Rust
peers must run the real exchange.

| Control | Observation |
| --- | --- |
| Two co-resident clients | Every row of the table above, with A's grant working throughout. |
| No issuer, no feature | A profile without issuer rights publishes no provisioning endpoint and hands no second descriptor; supervised capacity is 64 and 32. |
| Issuer handoff | The issuer launch receives exactly `P` and the issuer descriptor; a sentinel is absent; a launch without rights receives none. Qualified at the minimum Bubblewrap version. |
| Explicit grant | A tool the shell started claims the observer recipe and reads status. A recipe not listed for the issuer, not marked independent, or over the maximum is `denied`. |
| Ticket binding | A datagram from another launch's issuer, for an older view generation, or with an operation, recipe or grant ID differing from the request is dropped, and the connection then settles normally on the right datagram. Each of the four checks removed fails its own case. A duplicate, expired or invented ticket matches nothing. List is covered like the rest. |
| Recipient designation | An issuer holder that was not given a ticket cannot settle that connection in any number of attempts the datagram bound allows. A holder that was given it can, which is the recorded delegation. |
| Concurrent issue | Two wrappers sharing one issuer descriptor each receive their own grant. |
| Replay | A spent nonce, a nonce relayed twice and a late verdict after reset are refused at the exact attempt without consuming another. |
| Another transport or audience | A nonce from grant A's afid relayed on grant B's channel, on the terminal's `P`, or for an audience outside the view is refused. Removing each correlation field fails its own case. |
| Expiry | At the deadline a verified but unattached result, an open fid and a blocked read lose authority. Activity does not extend it. Removing the final live check discriminates. |
| Revocation | Revoke, bound-process exit, channel close, issuer launch exit and policy reduction each end retained authority while another issuer's grant and a supervised launch continue. An ended grant cannot be renewed. |
| Foreign and stale administration | Renew and Revoke for another issuer's grant, an ended grant and an invented ID answer `unknown` and change nothing. |
| Role switch | Relay attach before `granted` and with a provisioning fid open is refused. After it, a provisioning attach is refused, also after `Tversion`. The unmodified C and Rust launch clients complete on a channel the wrapper used. |
| Reset | `Tversion` on a role transport destroys afids and keeps the pin. RevokeAll ends that issuer's grants and nothing else. |
| Reconnect | A second role transport in a live grant authenticates afresh to the same identity. A new claim gets a new generation, and the old channel cannot authenticate for it. |
| Role escalation | A recipe naming an ineligible audience with `independent=#true` fails to compile. With that check removed, the custody owner still refuses for want of a launch record. A portal capability other than the capture request bit is absent from the admitted context. |
| Overload | One grant over an issuer's maximum, one over `S` across three live launches of one issuer application, the ninth unsettled connection, the ninth pending independent attempt and a full datagram socket are refused. With all of them saturated a supervised launch still reserves within `64 - S`, starts an attempt within its 24 and is charged to its own principal. An independent recipe sharing a principal is refused at load. Counts return exactly once on every exit path. |
| Slow reader | Eight peers settle List and leave the result unopened, or opened and unread, with a fid retained. A ninth connection is refused; five seconds after settlement all eight are closed, their pidfds released and a new connection is accepted. `Tversion` and partial reads do not extend it. A successful Issue frees its provisioning slot at once and occupies one grant slot; with the grant pool full it stays in its provisioning slot as `unavailable`. Counts return exactly once. |
| Delegation | A forked holder and a passed descriptor authenticate as the same principal and stop when the bound process exits. The issuer descriptor cannot be opened through another process's descriptor table. |
| SDK | Each SDK performs the claim, treats refusals as final and relays only its own afid's nonce. After the consuming call the process holds no issuer descriptor and a further issue from it fails locally; the borrowing call leaves it open. |
| Storage | No file, environment value, log line or journal record contains a nonce. The journal records issue, renew and end with grant ID, issuer launch, recipe and reason. |

## Acceptance, December 9

All production profiles keep issuance disabled. Enabling a named issuer in
a future profile requires an explicit decision to trust its whole process
tree. With no issuer, the existing 64 launch slots and 32 pending attempts
remain available for supervised work.

For implementation, use a Session-wide maximum of 16 live independent grants,
eight pending independent attempts, and eight provisioning connections per
issuer launch. These caps bound distinct resources. The overload controls
must exercise each before any profile enables issuance. A dedicated
lock-provider replacement reservation remains a separate allocator decision.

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
