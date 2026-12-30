---
id: n6wq3zke
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, services, protocol, portability]
---
# Add network as a read-only host service

## Context

A bar commonly shows whether the computer is connected, how, and how fast data
moves. The [services role](../../sophia-service-files.md) has no such facts yet.
This record makes `network` its fourth service. Nothing here was built when this
was accepted.

Media was considered first. On macOS an ordinary program is given nothing about
what other programs play, so media would not be portable. The
[portability rule](v4nk8wtr-let-granted-bars-change-the-volume-through-the-services-role.md#portability-rule)
of `volume` therefore puts `network` ahead of it.

| Need | Linux | macOS | FreeBSD |
| --- | --- | --- | --- |
| Default route and byte counters | rtnetlink | Routing sysctls | Routing sysctls and `getifaddrs` |
| Wired or Wi-Fi | Wireless query on the same socket | Media query | Media query |
| Access the provider needs | One rtnetlink socket that Session opens | Two sysctl name prefixes, and one more for IPv6 | None as an ordinary user |

## Decision

Add service `network`, value 4, in **revision 4**. It has no actions. Clients of
earlier revisions keep working and do not see it.

### Facts

The service describes one **main connection**.

| Fact | Definition |
| --- | --- |
| Connection | `none`, `wired`, `wifi` or `other`. Always present while the service is `available` |
| Received, sent | Bytes per second over the main connection since the previous reading. Each has a presence bit |

- **Main connection.** The running interface that carries the host's preferred
  default route, for IPv4 if there is one and otherwise for IPv6. If that
  interface is a tunnel, the provider uses the preferred default route over a
  wired or Wi-Fi interface when there is one. Traffic through a VPN is then
  counted once.
- **`none`** means that no running interface has a default route. Speeds are then
  absent, not zero.
- **`other`** is a connection whose kind the provider cannot establish, such as a
  bridge or a tunnel alone. A provider never guesses `wired`.
- **Speeds need two readings.** They are absent from the first snapshot after
  demand starts, after the main connection changes and after a counter goes
  down. This prevents a false peak.
- **Connected does not mean online.** A default route says nothing about the
  internet beyond it. A provider sends no traffic to find out, and a client must
  not claim it.

A host may round its counters. macOS returned only multiples of 1,024 bytes.

### Service state

A computer with no connection is `available` with `none`. A provider that cannot
read the host's interfaces does not know that, so it submits `waiting` or exits.
On Linux, a sandboxed process that opens its own socket sees only an empty
network. The provider therefore uses only the socket Session gave it, and exits
without one. `unsupported` is for a host with no such interface at all.

The interval and both silence limits are those of `system`: 1, 3 and 30 seconds.
The provider polls once a second while demand is active, on every host. A change
can take a second to show, and no provider needs a separate notification path.

### Host access

- **Linux.** Session opens one rtnetlink socket in the host's network and passes
  it to the provider at launch, named by `SOPHIA_SERVICE_HOST_FD`. The provider
  keeps `--unshare-net` and all other limits. No other provider gets the socket.
- **macOS.** The Procage policy of this provider alone allows sysctl reads that
  begin with `net.routetable.0.0.6`, `net.routetable.0.2.1` and
  `net.routetable.0.30.1`.
- **FreeBSD.** Capsicum, not a jail. In a jail without a network, the routes and
  the media query were missing.

**This access is wider than the service.** The Linux socket and the macOS names
also give the computer's addresses and routes. They do not let the provider send
data to another computer or, on Linux, change a setting. The provider must not
publish or log what it does not need, and a reader never gets this access.

### What a reader learns

Speeds can suggest what someone is doing, such as watching a video or making a
call. The kind of connection can suggest whether they are at home. `network`
therefore needs its own name in `services`, denied by default like the others.

## Left out

- **Wi-Fi name and signal.** macOS ties the name to location permission.
- **Addresses, interface names and VPN status.** Each says more about the user or
  their network than a bar needs to show a connection.
- **Totals since start.** They would tell a reader about activity before its grant.
- **Joining a network or turning Wi-Fi off.** These need the action rules and a
  separate decision.

## Alternatives

- **Use NetworkManager.** It exists on Linux only, not on every Linux host, and
  needs a filtered D-Bus connection.
- **Bind files beneath `/sys/class/net`.** They give the counters and the kind,
  but no default route. A Wi-Fi adapter added later would be missed until the
  next launch.
- **Give the provider the host's network.** This would be simple, but the
  provider could then contact other computers.
- **Send counters and let clients work out speeds.** Every client would repeat
  the handling of resets, and would learn the totals.

## Trials

On 2026-12-30 small read-only C programs ran on each host. None used Sophia's
launcher.

| Host | Setting | Result |
| --- | --- | --- |
| crunch, Linux | Bubblewrap without network, own socket | Only an empty loopback interface |
| crunch, Linux | The same, with a socket opened outside | Default route, counters, and the Wi-Fi adapter told apart from the wired one. The kernel refused a change request |
| Mac mini, macOS 27.3.1 | `sandbox-exec` with the first two names | Default route, Wi-Fi and counters |
| QEMU guest, FreeBSD 15.2 | Ordinary user | Default route, wired and counters |
| QEMU guest, FreeBSD 15.2 | Capability mode | The size queries for both lists were accepted. Their contents were not read |

Still untested:

- Wi-Fi as the main connection on Linux or FreeBSD
- a main connection over IPv6
- a VPN that takes the default route
- a Linux kernel without the older wireless query, where Wi-Fi must read `other`
- the provider inside Sophia's launcher

## Stages

| Stage | Work | Exit |
| --- | --- | --- |
| 1 | Contract revision 4, layout, golden records, both SDKs | C and Rust decode the same records. Older clients are unchanged |
| 2 | Session: the grant and the Linux socket. The macOS rule follows | Only a `network` provider gets the access. A `system` provider is refused it on both hosts |
| 3 | Providers for Linux, macOS and FreeBSD | Real figures in the real sandbox on Linux and macOS, compared with the host's own counters, and in a guest on FreeBSD. Disconnecting shows `none` and causes no false peak |
| 4 | Lom: a network module | A disposable session shows live figures and hides them when the provider stops |

Linux is finished first. macOS follows once Sophia has its own sandbox there:
the released Procage cannot express the sysctl rule above, and
[Sophia is replacing it](avnxhod5-give-components-a-9p-namespace-and-enforce-isolation-on-the-host.md).
Until then a macOS session cannot start this provider. FreeBSD's confined launch
is separate work. The service, its records and Lom's module stay the same on all
three.

A launcher that replaces Bubblewrap must keep these limits for this provider,
each with a test:

- It has no network of its own.
- It gets one host socket, opened by Session and named by
  `SOPHIA_SERVICE_HOST_FD`.
- On that socket it can send, receive, poll, read socket options, and make the
  `SIOCGIWNAME` and `SIOCETHTOOL` queries that tell Wi-Fi from wired.

Disconnection is tested in a guest or on a spare interface, never by cutting a
person's connection without asking. The files that start providers are shared
with t256 work, so stage 2 agrees their ownership first.

## Acceptance

niltempus accepted this on 2026-12-30, and on the same day chose to finish Linux
before macOS. The two were to be accepted together before.
