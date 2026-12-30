# Service files — revision 1 proposal

**Status: proposed on 2026-12-29. Nothing here is implemented.** No endpoint,
configuration node, codec or SDK module exists. The
[decision](notes/decisions/9xu57t8z-serve-host-facts-through-one-services-role-with-provider-and-reader-profiles.md)
records the reasons, and the
[layout proposal](notes/decisions/9xu57t8z-services-layout-proposal.kdl) gives
the bytes. The first service is `system`: processor, memory and swap use.

A bar that shows processor load or battery charge needs facts from the host.
Each system supplies them differently. This role gives clients one portable way
to read them, and keeps D-Bus, PipeWire, `/proc` and their equivalents out of
the client.

```text
host interface --> provider process --> Session --> granted readers
                   one per service      grants, limits, current value
```

A provider **translates** an existing host service into bounded facts. It does
not replace that service, and this contract is not a general bus.

## Profiles and authority

Session fixes the profile before it launches a process. No record, path or
attach name can change it.

| Profile | May | May not |
| --- | --- | --- |
| `provider` | Publish facts for its one assigned service | Read any service, name a reader or learn how many there are |
| `reader` | Read the current facts of each granted service | Publish, or learn that an ungranted service exists |

Each process has its own endpoint, connection epoch and attach. There is no
shared tree. Loss of the launch or grant revokes every open fid.

A grant to read a service confers nothing else. In particular, shell content,
GPU and input permissions do not imply it, and it does not imply them.
Revision 1 has **no actions**. A client cannot change host state through it.

### Authentication

`SOPHIA_SERVICE_9P_SOCKET` names the endpoint in both profiles. Admission
follows [launch authentication](factotum-launch-authentication.md) with
`uname="service"` and `aname="provider"` or `"reader"`. Plain attach is refused.

A component that is both a bar and a reader opens two connections from one
launch. Session registers that launch with both approved audiences and binds
each endpoint to one of them. The client runs the ordinary afid exchange once
for each connection over its one launch channel. Neither connection can use the
other's audience. Retiring the launch ends both. Losing only the reader
connection does not end the bar.

## Configuration

Everything is denied by default.

```kdl
session {
    service-provider "host-facts" "system" {
        executable "/absolute/path/to/provider"
    }
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar"
        services "system"
    }
}
```

`service-provider` takes an identity and one service. `services` takes one or
more distinct names. A bar, launcher, dock or edge component may use it. The
descriptor component may not. These are configuration errors:

- an unknown or repeated service name
- two providers for one service
- a grant for a service with no configured provider

A profile without `services` launches exactly as it does today, with no
service endpoint. Shell components are the first readers. Admitting other
programs through a [namespace recipe](namespace-client-guide.md) uses this same
profile but needs its own policy change. That is a later stage.

## Bounds

| Resource | Bound |
| --- | --- |
| Services | 8 |
| Providers for each service | 1 |
| Reader connections | 4 |
| Any whole record | 1,024 bytes |
| Journal for each connection | 64 records and 4,096 bytes |
| Retained versions of each object | The current one and at most one older pinned one |
| Publication rate for each service | One each second |
| Provider silence | 3 seconds |

`limits` reports the values for the connection. The silence limit is at least
three times the minimum interval. Decoders refuse values outside the layout's
ranges.

## Files

| File | Profile | Access | Meaning |
| --- | --- | --- | --- |
| `api` | both | read | One line with the contract version, profile and epoch |
| `limits` | both | read | The immutable Limits object, readable before negotiation |
| `events` | both | read | The ordered journal |
| `transaction` | both | read/write | One candidate assembly |
| `submit` | both | write | One 24-byte control at offset zero |
| `ack` | both | write | One 16-byte cumulative acknowledgement at offset zero |
| `status` | both | read | One pinned line about this connection |
| `services` | reader | read | The state of every granted service |
| `system` | reader, if granted | read | The current `system` facts |

A walk to an ungranted service fails with `ENOENT`, as does a walk to a name
this contract does not define. `services` lists granted services only.

The header, assembly, submission, replay, journal and acknowledgement rules
are those of [output files](sophia-output-files.md#file-lifecycle), with the
bounds above. In brief: `submit` transfers custody of one exact record,
`Submitted` reports custody and nothing more, and `EAGAIN` transfers nothing.

`status` follows the same rules as the output role's status line:

```text
sophia-service-status version=1 epoch=7 selected=none journal_records=0 journal_bytes=0
```

`selected` is `none` until negotiation succeeds, then `1`.

## Negotiation

The client submits one `Negotiate` with its revision range. Session answers
with `Submitted` and then `Negotiated` or `Refused`, committed together. The
client does not request a profile or service: Session reports the ones it
fixed. A refusal stays readable until its acknowledgement or the
acknowledgement deadline, and then the connection ends.

A successful reader negotiation commits one more record in the same batch, the
announcement of the first `Services` object, unless the session is locked. A
provider negotiation commits the first `Demand`.

## Demand

`Demand` tells a provider whether to sample. It is active while all of these
hold:

- the session is unlocked
- at least one reader granted this service has negotiated

Each change takes a new demand generation, starting at 1 on each provider
connection. A provider must stop sampling when it reads an inactive demand. An
active demand gives the interval to use. The event does not say who is reading.

A client that has no use for a service should not hold a reader connection
open. Being connected is what creates demand.

Every provider candidate names the demand generation it answers. A candidate
for an older generation, or for an inactive one, fails at `submit` with
`ESTALE`. A snapshot sooner than the interval fails with `EAGAIN`. Neither
transfers custody.

If Session cannot journal a demand change because the provider is not
acknowledging, it keeps only the newest one. The acknowledgement deadline still
applies. Session enforces the current demand whether or not the provider has
read it.

## Service state and publication

| State | Meaning |
| --- | --- |
| `available` | A current snapshot exists |
| `waiting` | No current snapshot. One may arrive later |
| `unsupported` | The provider says this host cannot supply the service |

A service starts in `waiting`. An accepted snapshot makes it `available`. A
`ServiceUnavailable` candidate makes it `unsupported` or, for a temporary
fault, `waiting`. An `available` service returns to `waiting` when the provider
is silent for the silence limit or demand becomes inactive. Any service returns
to `waiting` when its provider's connection or launch ends. Until then,
`unsupported` is final for that connection.

Leaving `available` discards the current snapshot. **An old value is never
presented as current.**

Session gives each reader the newest state and does not keep a history.

- Generations start at 1 on each connection and increase with each publication
  of that object.
- At most one announcement for each object is unacknowledged. Session holds
  later changes as a single newest value.
- When a service becomes `available`, its snapshot and the new `Services`
  object are announced in one batch, snapshot first.
- A change that leaves every row of `Services` equal is not published. A new
  snapshot is published even if its figures are the same.
- Acknowledging an announcement does not require reading its object. This
  differs from the output role, because a newer value may already exist.

These limits keep a reader's journal below the smallest size that `limits`
allows. A reader that stops acknowledging may miss a change until the
acknowledgement deadline ends its connection.

Opening an object pins its current bytes. A second open of the same object on
one connection fails with `EBUSY` while the first is held. A pin stays readable
after replacement. Opening `system` when the service is not `available` fails
with `EAGAIN`. Opening `services` gives the newest announced object. A client
whose pinned Qid differs from the announcement closes it and opens the newest
object.

A reader must hide or mark a service as soon as it learns that the service is
no longer `available`. Session cannot tell when a client has stopped showing a
value.

## Lock

When a lock starts, demand becomes inactive and Session publishes nothing to
readers until the unlock has taken effect. A reader may negotiate during a
lock, but its first `Services` announcement waits, and opening `services` before
then fails with `EAGAIN`. After the unlock Session announces the resulting
state, normally `waiting`, and demand becomes active under a new generation. No
snapshot taken before or during the lock is published after it.

## The `system` service

| Fact | Definition |
| --- | --- |
| Processor use | Share of processor time that was not idle since the previous sample, over all online logical processors, in thousandths. Time spent waiting for storage counts as idle |
| Logical processors | Online logical processors |
| Memory total | Physical memory the host manages, in bytes |
| Memory used | Total less the host's estimate of memory available without swapping |
| Swap total and used | Configured and occupied swap, in bytes. A present total of zero means that the host has no swap |

Each fact has a presence bit. A provider clears the bit when it cannot measure
the fact and writes zero in its fields. A reader must not show a cleared fact
as zero. Memory and swap each share one bit for total and used.

Processor use needs two readings, so it is absent from the first snapshot
after demand becomes active. Hosts estimate available memory differently.
Figures are for display and are not comparable between systems.

Revision 1 leaves out temperature, storage, network rates, frequency, load
average, processes and figures for individual processors. Some need wider
sandbox access, and some say more about the user's activity.

## Providers

A provider is a supervised, protected process. It gets its endpoint, launch
channel and only the host access that its service needs. That access belongs to
the provider. It is never passed to a reader.

On Linux, `system` should need nothing beyond the private `/proc` that every
protected process already has. On macOS it needs the runtime base of the
Procage policy. That base refuses `vm.swapusage`, so a macOS provider marks swap
absent unless its policy grants that one name. A later provider that uses D-Bus needs a
filtered connection limited to named services. The session bus itself is never
bound into a provider.

When a provider exits or loses its connection, Session starts a replacement
after 1 second, then 5, then 30. After a fourth failure it logs that the
service has stopped and does not try again until the next session. Ten minutes
of continuous running resets the count. Retirement at logout is not a failure.

A provider must handle a restart of its host service itself. It reports
`temporary` and reconnects. It does not exit.

Each replacement gets a new launch and epoch and starts by negotiating. While
there is none, the service is `waiting`. A provider failure
does not affect the desktop, its readers' other connections or another
provider.

Sophia ships no host provider. The planned ones live in a separate repository
and use the public SDK. Sophia's tests use a small generic provider with fixed
values.

## Adding a service

A new service needs a revision of this contract, with a service value, object
and candidate layouts, disclosure notes and definitions as exact as those
above. It must describe hosts that cannot supply it.

Services that change host state, such as volume or media playback, need a
separate decision first. It must settle who may act, how an action names its
exact target and generation, how an outcome is reported and what a client does
when the reply is lost. A lost reply never justifies repeating an action.

## Required evidence

Acceptance requires all of the following from the implementation:

- refusal of an ungranted service, wrong profile, plain attach, malformed or
  oversized record, stale epoch and stale demand
- one launch authenticating a bar and a reader connection, with each refused
  the other's audience, and both ended by retirement
- provider exit, silence and replacement, each clearing the old value
- the retry delays, the final stop and the reset, using a supplied clock
- a stalled reader that delays neither another reader nor the provider
- no sampling before the first reader, after the last one leaves or during a
  lock
- no publication during a lock, and no older value after it
- independent C and Rust readers that decode the same golden records
- a `system` provider checked inside its real sandbox on both Linux and macOS.
  Neither is accepted without the other

A synthetic run does not establish behavior on a physical desktop.
