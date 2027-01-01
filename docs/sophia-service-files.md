# Service files — revision 6

**Status: design accepted on 2026-12-29.** The implementation is not accepted
until the [required evidence](#required-evidence) exists on both Linux and
macOS. The
[plan](notes/plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t113)
records what is built and what has been tested. The
[decision](notes/decisions/9xu57t8z-serve-host-facts-through-one-services-role-with-provider-and-reader-profiles.md)
records the reasons, and the
[layout](../protocol/sophia-service-files-v1.kdl) gives
the bytes, with
[golden records](../protocol/golden/sophia-service-files-v1.records). The services are `system`, which
reports processor, memory and swap use, and `battery`, which revision 2
[adds](notes/decisions/b7qx2mva-add-battery-as-the-second-read-only-host-service.md).
Revision 3 adds `volume` and the first [actions](#actions), for the reasons in
its [decision](notes/decisions/v4nk8wtr-let-granted-bars-change-the-volume-through-the-services-role.md).
Revision 4 [adds](notes/decisions/n6wq3zke-add-network-as-a-read-only-host-service.md)
`network`, which has no actions. Revision 5
[adds](notes/decisions/k7r2wmze-let-granted-bars-lock-log-out-restart-and-shut-down.md)
`session` and `power`. Revision 6
[adds](notes/decisions/x755bnfr-serve-a-shared-theme-and-component-settings-through-the-services-role.md)
`theme` and `settings`. **Session does not serve `power` yet**, and a profile that
names it is a configuration error.

No revision changes a record of an earlier one. A client that negotiates an
older revision keeps every rule it had. Text that names no revision applies to
all.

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
In revisions 1 and 2 the role has **no actions**. From revision 3 a reader may
change host state only through an [action](#actions) of a service for which it
holds a second, separate grant.

### Authentication

Admission follows [launch authentication](factotum-launch-authentication.md)
with `uname="service"` and `aname="provider"` or `"reader"`. Plain attach is
refused. Session supplies the endpoint in one of two ways and sets exactly one
variable:

| Variable | Endpoint | Use |
| --- | --- | --- |
| `SOPHIA_SERVICE_9P_SOCKET` | A named socket whose connecting process Session checks | Linux |
| `SOPHIA_SERVICE_9P_FD` | One end of a private stream, inherited at launch | Hosts where a named socket cannot identify its peer, including macOS |

The files and records are the same over both. No descriptor travels on the 9P
stream.

A program that a [namespace recipe](#programs-started-by-a-recipe) started gets
neither variable. It finds its endpoint by discovery and signs in with
`uname="namespace-client"` and the interface name as `aname`.

A component that is both a bar and a reader opens two connections from one
launch. Session registers that launch with both approved audiences and binds
each endpoint to one of them, with separate grants and transport budgets. The
client completes the afid exchange for one connection before it starts the
other, because both use its one launch channel. Neither connection can use the
other's audience. Retiring the launch ends both. Losing only the reader
connection does not end the bar.

## Configuration

Everything is denied by default.

```kdl
session {
    service-provider "host-facts" "system" {
        executable "/absolute/path/to/provider"
    }
    service-provider "battery-status" "battery" {
        executable "/absolute/path/to/battery/provider"
    }
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar"
        services "system" "battery"
    }
}
```

`service-provider` takes an identity and one service. `services` takes one or
more distinct names. A bar, launcher, dock or edge component may use it. The
descriptor component may not. These are configuration errors:

- an unknown or repeated service name
- two providers for one service
- a grant for a service with no configured provider, except `session`, `theme`
  and `settings`
- a provider for `session`, `theme` or `settings`, which Session supplies itself
- a grant for `theme` without a `theme` file, or for `settings` without the
  component's own `config`

The current desktop profile accepts `volume` and `session` in
`service-actions`. Each must also appear in the same component's
`services`. A namespace recipe cannot grant service actions.
The first argument of `service-provider` names the provider. Only the
second names the service.

```kdl
shell-component "panel" "bar" {
    executable "/absolute/path/to/bar"
    services "system" "battery" "volume"
    service-actions "volume"
}
```

Revision 5 describes separate grants for locking and shutting down. The
following example illustrates the wire contract only. The current desktop
parser rejects the `power` service, so leave it out of a working profile.

```kdl
service-provider "host-power" "power" {
    executable "/absolute/path/to/power/provider"
}
shell-component "panel" "bar" {
    executable "/absolute/path/to/bar"
    services "session" "power"
    service-actions "session" "power"
}
```

From revision 6, `theme` names one file for the whole session. `settings` serves
the file that the component's own `config` names:

```kdl
session {
    theme "/absolute/path/to/theme"
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar"
        config "/absolute/path/to/panel/settings"
        services "theme" "settings"
    }
}
```

A profile without `services` launches exactly as it does today, with no
service endpoint.

### Programs started by a recipe

A namespace recipe in the core configuration grants the same reader profile to
the ordinary programs it starts:

```kdl
session {
    namespace-policy {
        recipe "facts" profile="observer" developer-launch=#true {
            services "system"
        }
    }
}
```

Any recipe profile may use `services`, with the same names and errors as above,
except that `session`, `power`, `theme` and `settings` are for shell
components only.
Session refuses to start when a recipe reads a service that the desktop profile
gives no provider. An independent grant cannot include services.

[Discovery](namespace-discovery.md) lists one 9P endpoint with interface
`service-reader`, version 1. It serves every service that the recipe grants. The
shipped names put it at `roles/services`. A custom naming file must mount
`services` itself. A client should look for the interface, not the path. An
endpoint may accept another connection after one ends.

The grant ends with the launch. The [client guide](namespace-client-guide.md#read-host-services)
gives the steps.

## Bounds

| Resource | Bound |
| --- | --- |
| Services | 16. Before revision 6, 8 |
| Providers for each service | 1 |
| Reader connections from shell components | 4, one for each component |
| Reader connections from programs started by a recipe | 4 in the session |
| Any whole record, except `theme` and `settings` | 1,024 bytes |
| Contents of `theme` or `settings` | 65,536 bytes, in a record of at most 65,600 |
| Journal for each connection | 64 records and 4,096 bytes |
| Retained versions of each object | The current one and at most one older pinned one |
| Interval between accepted snapshots | At least 1 second. `volume` 100 milliseconds |
| Actions outstanding for each service | 1 |
| Time for a provider to answer an action | 2 seconds from its `Perform` |
| Time for a person to answer a [question](#session-asks-first) | 30 seconds |
| Time for windows to close before `restart` or `shut_down` | 5 seconds |
| Silence before a value is withdrawn | `system` and `network` 3 seconds, `battery`, `volume` and `power` 30 seconds. `session`, `theme` and `settings` none |
| Silence before a provider has failed | `system` and `network` 30 seconds, `battery`, `volume` and `power` 90 seconds |
| Time from launch to negotiation | 10 seconds |

The two kinds of reader have separate places, so ordinary programs cannot keep a
bar from reading. A program over the limit is disconnected without a login.

These values are fixed. `limits` reports those that a client needs. It is the
same object in every revision because a client may read it before it negotiates,
so its revision field is 1, its record limit is 1,024 bytes and its interval and
silence limit are those of `system`. The limits of other services are those in
this table.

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
| `system` | reader, if granted | read | The state and current facts of `system` |
| `battery` | reader, if granted | read | The state and current facts of `battery`. Needs revision 2 |
| `volume` | reader, if granted | read | The state and current facts of `volume`. Needs revision 3 |
| `network` | reader, if granted | read | The state and current facts of `network`. Needs revision 4 |
| `session` | reader, if granted | read | The state of `session` and the actions that could start now. Needs revision 5 |
| `power` | reader, if granted | read | The same for `power`. Needs revision 5 |
| `theme` | reader, if granted | read | The session's theme file. Needs revision 6 |
| `settings` | reader, if granted | read | This component's own settings file. Needs revision 6 |

A walk to an ungranted service fails with `ENOENT`, as does a walk to a name
this contract does not define. The root lists granted services only.

The header, assembly, submission, replay, journal and acknowledgement rules
are those of [output files](sophia-output-files.md#file-lifecycle), with the
bounds above. In brief: `submit` transfers custody of one exact record,
`Submitted` reports custody and nothing more, and `EAGAIN` transfers nothing.

`status` follows the same rules as the output role's status line:

```text
sophia-service-status version=1 epoch=7 selected=none journal_records=0 journal_bytes=0
```

`selected` is `none` until negotiation succeeds, then the selected revision.

## Negotiation

The client submits one `Negotiate` with its revision range. Session answers
with `Submitted` and then `Negotiated` or `Refused`, committed together. It
selects the highest revision that both sides have. The
client does not request a profile or service: Session reports the profile and
a provider's service. A reader finds its services in the root. A refusal stays
readable until its acknowledgement or the acknowledgement deadline, and then
the connection ends.

A battery provider needs revision 2, and Session refuses one that offers only
revision 1. A reader that negotiates revision 1 and is granted `battery` is not
refused, but that service does not exist for it: the root lists the name, opening
it fails with `EACCES`, nothing announces it and the connection creates no demand
for it. The rest of the connection works as before.

The same rules hold for `volume` and any revision before 3, for `network` and
any revision before 4, and for `power` and any revision before 5. For `session`
before 5, and `theme` and `settings` before 6, only the rule for readers applies,
because they have no provider.

A provider then receives its first `Demand`. A reader receives an announcement
for each granted service. Negotiation works during a lock, but those
announcements wait for the unlock. Opening a service file before negotiation
fails with `EACCES`.

## Demand

`Demand` tells a provider whether to sample. It is active while the session is
unlocked, at least one reader granted this service has negotiated and this
provider connection has not reported `unsupported`. Each
change takes a new demand generation, starting at 1 on each provider connection.
The event does not say who is reading.

A client that has no use for a service should not hold a reader connection
open. Being connected is what creates demand.

A provider must stop sampling when it reads an inactive demand. It must discard
earlier readings when it reads any new generation, even if it missed one in
between. A provider may still sample until it reads the change. Session cannot
prevent that, but it refuses the result: a candidate names the demand generation
it answers, and `submit` fails with `ESTALE` unless that generation is current
and active.

**Accepting a candidate replaces the service object in the same step.** Session
never queues an accepted candidate to apply later. Only announcements can wait.

A candidate sooner than the interval fails with `EAGAIN`. This applies to every
state a provider can report. An exact repeat of the last accepted submission is
recognized before the demand and interval checks, and has no new effect.

At most one `Demand` is unacknowledged. Session holds later changes as one
newest value. It accepts a candidate only when the journal has room for its
receipt and one `Demand`, and otherwise returns `EAGAIN`.

## Service state and publication

Each service has one object that holds both its state and its facts.

| State | Meaning | Facts |
| --- | --- | --- |
| `available` | The facts are current | At least one is present, except in `session`, `power`, `theme` and `settings` |
| `waiting` | There are no current facts. Some may arrive later | None |
| `unsupported` | The provider says this host cannot supply the service | None |

A service starts in `waiting`. A provider's candidate has the same layout and
sets the state directly. Session sets `waiting` itself when:

- demand becomes inactive while the service is `available`
- no candidate has been accepted for the silence limit while demand is active,
  counted from the later of the last accepted candidate and the current demand
- the provider's connection or launch ends, whatever the state

`unsupported` lasts until the provider's connection ends. It makes demand
inactive for that connection, so later candidates are refused and neither
silence limit applies.

Every change replaces the whole object and increases its generation, which
starts at 1 on each reader connection. A state and its facts therefore cannot
disagree, and **an old value is never presented as current.** Session keeps no
history.

- At most one announcement for each service is unacknowledged. When it is
  acknowledged, Session announces the newest generation if that has not been
  announced. Generations in between are skipped.
- Opening a service file pins the newest object, announced or not. It may be
  newer than the announcement that prompted the open, never older. A client
  keeps the object with the highest generation.
- A second open of the same file on one connection fails with `EBUSY` while the
  first is held.
- A pinned object stays readable through its fid after replacement. No new open
  can reach it.
- Acknowledging an announcement does not require reading its object.

A reader with all 16 services announced holds at most 18 records: two from
negotiation and 16 announcements, or 984 bytes. A full journal therefore cannot
hide a withdrawal. A reader that stops acknowledging may miss one until the
acknowledgement deadline ends its connection.

A reader must hide or mark a service as soon as it learns that the service is
no longer `available`. Session cannot tell when a client has stopped showing a
value.

## Lock

When a lock starts, Session makes demand inactive, sets every `available`
service to `waiting`, except `theme` and `settings`, and stops announcing service
objects. During the lock:

- opening a service file fails with `EAGAIN`
- announcements already in the journal and objects already pinned stay readable
- negotiation, receipts, acknowledgements and `Demand` continue

After the unlock has taken effect, Session announces the newest object for each
service that has one unannounced. Demand becomes active, under a new generation,
only if a reader has negotiated. No facts sampled before or during the lock are
published after it.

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
after demand becomes active. If a host can supply no other fact, the provider
waits for the second reading, and its first snapshot includes processor use. Hosts estimate available memory differently.
Figures are for display and are not comparable between systems.

The service leaves out temperature, storage, network rates, frequency, load
average, processes and figures for individual processors. Some need wider
sandbox access, and some say more about the user's activity.

## The `battery` service

All batteries that power the host count as one. A provider leaves out batteries
of mice, keyboards, headsets and other devices.

| Fact | Definition |
| --- | --- |
| Charge | Energy left, out of the current full capacity, in thousandths. With several batteries, their total energy out of their total capacity |
| Flow | `discharging`, `charging`, `full`, or `holding`: on external power, but neither charging nor full |
| External power | Whether the host has power from outside |
| Time left | The host's estimate in seconds, until empty while discharging or until full while charging. Present only with one of those two flows |

Presence bits follow the rules of `system`. A provider leaves out a time that
the host has not worked out yet. It does not report zero for it.

A host with no battery is `unsupported`. **A provider that cannot read the
host's power sources does not know that**, so it submits `waiting` or exits. It
must not report `unsupported`, which would last until its connection ends.

While demand is active, a provider submits at least every 10 seconds, and sooner
when a fact changes, within the interval. A withdrawn value can therefore be up
to 30 seconds old if a provider hangs. A provider that exits loses its value at
once.

The service does not say which batteries a host has. It leaves out makers,
models, serial numbers, cycle counts, wear and the charge of each battery. Its
facts do show when the user plugs in, which is why it needs its own grant.

## The `volume` service

The service has two directions, `output` and `input`. Each reports its default
device and the devices that could replace it.

| Fact | Definition |
| --- | --- |
| Devices | Up to 8 that the host can make its default, each with an identifier and a name |
| Default | The device that new sound uses in this direction |
| Level | Position of the host's own control for the default device, in thousandths. Not decibels. Above the host's normal maximum it reads 1000 |
| Muted | Whether the host reports the default device as muted. **It does not prove that a microphone is off** |
| Can change | Whether the host accepts a new level, mute or default. One bit each |
| Linked | The host has one default for both directions, so a choice changes both |

Presence bits follow the rules of `system`. A default device without a volume
control has no level, and a client must not show it as zero.

- An identifier belongs to one direction of one provider connection. It is never
  zero and never reused there. With `linked`, a device has the same identifier
  in both directions.
- A name has 1 to 48 bytes of UTF-8 without control characters. A provider
  shortens a longer one at a character boundary, and must keep names in one
  direction distinct.
- A provider with more than 8 devices always lists the default.
- A provider leaves out sources that record what an output plays.

A host with no device now is `waiting`, because one may be plugged in. A host
with no sound interface is `unsupported`. A provider that cannot reach the sound
interface does not know that, so it submits `waiting` or exits.

A provider submits at least every 10 seconds, and sooner when a fact changes,
within the interval. If the host announces no changes, the provider compares its
state at least four times a second while demand is active.

**Names can identify a person**, as those of headphones often do. The service
says nothing about which programs play or record.

## The `network` service

The service describes the host's **main connection**: the running interface that
carries its preferred default route, for IPv4 if there is one and otherwise for
IPv6. If that interface is a tunnel, the provider uses the preferred default
route over a wired or Wi-Fi interface when there is one. Traffic through a VPN is
then counted once.

| Fact | Definition |
| --- | --- |
| Connection | `none`, `wired`, `wifi` or `other`. Always present while the service is `available` |
| Received, sent | Bytes per second over the main connection since the previous reading |

The two speeds have presence bits, which follow the rules of `system`.

- `none` means that no running interface has a default route. The service is still
  `available`, and it has no speeds.
- `other` is a connection whose kind the provider cannot establish, such as a
  bridge or a tunnel alone. A provider never guesses `wired`.
- A speed needs two readings of one connection. It is absent from the first
  snapshot after demand becomes active, after the main connection changes and
  after a counter goes down.
- A host may round its counters, so a slow transfer can read zero.

**A default route does not prove that the internet is reachable.** A provider
sends no traffic to find out, and a client must not claim it.

A provider that cannot read the host's interfaces submits `waiting` or exits. It
must not report `none`. `unsupported` is for a host with no such interface to
read.

**Speeds suggest what someone is doing**, such as watching a video, and the kind
of connection can suggest where they are. The service leaves out network names,
signal strength, addresses, interface names, VPN status and totals.

## The `session` and `power` services

Each reports two bits, one for each of its actions. A bit is set when that action
**could be started now**.

| Service | Source | Bits |
| --- | --- | --- |
| `session` | Session itself | `lock`, `log_out` |
| `power` | A host provider | `restart`, `shut_down` |

- `available` with no bits set is a valid state. It means that nothing may be
  started now. A menu leaves out or disables an action whose bit is clear.
- A bit is not a promise. The host can still refuse, for example because a running
  update blocks shutdown.
- `session` is never `unsupported`, and no demand or silence limit applies to it.
  `lock` is clear when no lock could be opened again. `log_out` is clear when the
  profile turns log out off.
- A `power` provider sets a bit only if the host would allow this user to do it now
  without a password. If the host would ask for one, the bit is clear. The
  provider never asks for a password and never gains more rights to avoid one.
- A host with no way for an ordinary program to ask is `unsupported`. One that
  cannot be reached is `waiting`. A provider that got no answer must not report
  clear bits.
- While demand is active, a `power` provider submits at least every 10 seconds,
  and sooner when a bit changes, within the interval.

No fact says who else is logged in, what is blocking an action or which host
interface was asked.

## The `theme` and `settings` services

Session reads a file that the operator names and serves its bytes. Neither
service has a provider, demand or an action, and neither is ever `unsupported`.

| Service | Contents | Read by |
| --- | --- | --- |
| `theme` | The file named by `theme` in the profile | Every component with the grant, which all get the same bytes |
| `settings` | The file named by the component's own `config` | That component only |

**Session does not interpret the bytes.** The clients agree on the format. Session
checks only that the source is a regular file of at most 65,536 bytes. An empty
file is valid.

The object holds a content version, a length and the bytes. A reader opens the
file and reads at increasing offsets until the end. The open pins one whole
version, so a later one never mixes with it. The version starts at 1 in each
session and increases when the contents change. For `theme` it is the same for
every reader, unlike the generation, which belongs to one connection.

Session reads the files when it starts and at each profile reload. On a host with
a file watcher it also reads them after a change. It publishes nothing when the
contents are the same, and it may merge quick changes. A reader always reaches the
newest version.

- **Components switch one after another.** Session waits for none of them, so two
  can show different versions for a while.
- A client that cannot use a version keeps the last one that it could use.
- If a file becomes missing, too large or unreadable, Session keeps the last good
  version and tells the operator. If there never was one, the service is
  `waiting`, and the client uses its own default.
- A lock does not withdraw either service, and a client keeps the look that it
  has. The bytes are the operator's own, not facts about the host or the user's
  activity. A new version waits for the unlock.

A change of grant, of the `theme` path or of `config` needs a new login.

## Actions

Actions need revision 3 or later. Those of `volume` follow. Those of `session` and
`power` [differ](#session-and-power-actions) where stated. An action on `volume` states a final value. There is no toggle,
step or general command, because a client may be showing an older state than the
host has.

| Action | Value | Effect |
| --- | --- | --- |
| `set_level` | 0 to 1000 | Sets the level of the named device and keeps the balance between its channels. Never exceeds the host's normal maximum |
| `set_mute` | 0 or 1 | Mutes or unmutes the named device |
| `set_default` | 0 | Makes the named device the default for its direction, or for both when linked. Sound already playing may stay where it was |

### Target

Every `Volume` object has a **target generation**. Session gives it a new value
when the listed devices, a default, `linked` or the provider connection changes.
A new level, mute or name does not change it. An action names the target
generation of the object that the client showed.

### Order of checks

A reader submits `VolumeAction`. `submit` transfers nothing and fails with:

- `EACCES` without the action grant, or before revision 3 is negotiated
- `EAGAIN` while another action of this service is outstanding
- `ESTALE` if the service is not `available`, which includes a lock, or the target
  generation is not current. The client drops the action
- `EINVAL` if the device is not listed in that direction, or the matching change
  bit is clear. A level or mute must name the default device

Otherwise the reader gets `Submitted`, which reports custody only, and Session
sends the provider one `Perform` in the same step. The provider checks that the
device still exists, acts on that device and never on whichever is now the
default, and submits one `ActionOutcome`. An outcome is not a snapshot, so the
interval does not apply to it. One that names no outstanding action fails with
`ESTALE`.

### Outcome

The reader gets exactly one `ActionResult` for each `Submitted` action.

| Outcome | Meaning |
| --- | --- |
| `done` | The host accepted the request |
| `refused` | Nothing was attempted |
| `failed` | The host reported an error |
| `unknown` | No answer came. The change may have happened |

Session reports `unknown` when the provider ends or 2 seconds pass. It ignores a
later answer. A provider never reports `unknown`.

**An action is never repeated.** Session does not send one twice, and neither
Session nor a client submits it again because of a lost reply. A user may act
again on what the client then shows.

**`done` does not say what the state is.** A host can accept a new default and
still report the old one for a moment, and may round a level. A client shows
only what the next object says, and must not resend a level because it differs.
While a slider moves, a client keeps the newest level only and submits it after
the last result.

### Session and power actions

These need revision 5. A reader submits `SessionAction` or `PowerAction` with the
target generation of the object that it showed. That generation changes when a
bit, the state or the provider connection changes.

| Action | Effect |
| --- | --- |
| `lock` | Starts the same lock as the shortcut |
| `log_out` | Asks, then ends the session as the shortcut does |
| `restart`, `shut_down` | Asks. If confirmed, tells every window to close and waits up to 5 seconds, then sends the provider one `PerformPower` |

The [order of checks](#order-of-checks) is that of `volume`, with two changes:
`EINVAL` means that the action's bit is clear, and `EAGAIN` also covers the wait
after a cancelled question.

#### Session asks first

`log_out`, `restart` and `shut_down` can lose unsaved work, and Session does not
check that a click caused an action. **Session therefore asks, and no client can
answer, cover or skip the question.** A client must not ask as well.

- The question is drawn above everything else, names the action and offers Cancel
  and the action. Cancel is chosen first.
- It takes the keyboard and pointer while it is open. Keys and buttons that were
  already down do not count, and synthetic input is refused. A key or button
  answers when it is released.
- Only a device that the host reports as hardware can choose or confirm. A virtual
  one, or one of unknown origin, can only cancel, with Escape.
- An answer counts only while every screen shows the question. If it
  cannot be opened, the action is `refused` and the 10-second limit below does not
  apply.
- Escape, 30 seconds without an answer, a lock or the loss of its screen cancels.
- One question is open at a time, for either service. After a cancel, Session
  refuses new questions from that component for 10 seconds with `EAGAIN`.

A result can therefore take more than half a minute. A client shows the action as
waiting, sets no shorter limit of its own and does not submit it again.

| Outcome | Meaning here |
| --- | --- |
| `done` | The lock or log out has started, or the host accepted the request |
| `refused` | Cancelled, or not possible now |
| `failed` | The host reported an error. The session stays open, though windows may have closed |
| `unknown` | The provider ended or did not answer in time. The host may still act |

After `done` a reader usually loses its connection, sometimes before it reads the
result, and must treat that as normal. `done` does not prove that the computer will
turn off.

### Lock and loss

When a lock starts, Session reports `refused` for an action whose `Perform` the
provider has not read. One that it has read may still finish, and its result
stays readable. If the reader leaves, its action is not withdrawn and its result
is discarded.

The grant is the authority. Session does not check that a person's click caused
an action.

## Providers

A provider is a supervised, protected process. It gets its endpoint, launch
channel and only the host access that its service needs. That access belongs to
the provider. It is never passed to a reader.

On Linux, `system` should need nothing beyond the private `/proc` that every
protected process already has. On macOS it needs the runtime base of the
Procage policy. That base refuses `vm.swapusage`, so a macOS provider marks swap
absent unless its policy grants that one name.

On Linux, a `battery` provider gets a fixed list of files beneath
`/sys/class/power_supply`, read-only at their usual paths. Session looks for the
host's supplies before each launch. For each battery it binds those of `type`,
`scope`, `present`, `status`, `capacity`, `energy_now`, `energy_full`,
`charge_now`, `charge_full`, `voltage_now`, `time_to_empty_now`,
`time_to_empty_avg`, `time_to_full_now` and `time_to_full_avg` that exist, and for each charger `type`, `scope` and `online`. It leaves out supplies
whose scope is `Device`, and binds nothing else beneath `/sys`. A battery added
while the provider runs is seen at its next launch.

If the host has no battery, `/sys/class/power_supply` is an empty directory, and
the provider reports `unsupported`. If the directory is missing, the provider was
given no access and must not report that.

On macOS, a `battery` provider needs one more Procage rule, a lookup of
`com.apple.PowerManagement.control`. That name reaches more of the power service
than one reading, so no other provider gets it. macOS returns the same empty list
when the lookup is refused as when there is no battery. The provider checks the
lookup first, and reports `unsupported` only if it succeeds.

A `volume` provider gets one interface: on Linux the user's PulseAudio socket,
which PipeWire also serves, and on macOS a lookup of `com.apple.audio.audiohald`.
FreeBSD needs `/dev/mixer` devices and `hw.snd.default_unit`, but cannot start a
protected provider yet. **The Linux and macOS interfaces reach further than
volume**, as far as recording. Such a provider has no network and no user files,
and Session starts it only when a profile names it.

A `network` provider on Linux gets one rtnetlink socket, which Session opens in the
host's network and names in `SOPHIA_SERVICE_HOST_FD`. The provider itself has no
network. A socket it opens sees only an empty one, so it must exit without the
one it was given. On macOS the provider may read sysctls that begin with
`net.routetable.0.0.6`, `net.routetable.0.2.1` or `net.routetable.0.30.1`. No other
provider gets either. **Both reach further than the service**: they also give the
host's addresses and routes, which the provider must not publish or log. Neither
lets it send data to another computer.

A `power` provider on Linux uses `org.freedesktop.login1`. **A provider that uses
D-Bus** needs a filtered connection limited to named services. The session bus itself
is never bound into a provider.

A provider launch fails when any of these happens first. Each launch counts as
one failure at most:

- it exits or loses its connection
- it has not negotiated within 10 seconds
- it is silent for the failure limit of its service while demand is active

Session retires a failed launch and reaps its process before it starts another.
It waits 1 second, then 5, then 30. After a fourth failure it logs that the
service has stopped and does not try again until the next session. Ten minutes
of continuous running after negotiation resets the count. Retirement at logout
is not a failure.

A provider must handle a restart of its host service itself. It submits
`waiting` at the usual interval and reconnects. It does not exit.

Each replacement gets a new launch and epoch and starts by negotiating. While
there is none, the service is `waiting`. A provider failure does not affect the
desktop, its readers' other connections or another provider.

Sophia ships no host provider. Providers live in a separate repository and use the
public SDK. Sophia's tests use a small generic provider with fixed
values.

## Adding a service

A new service needs a revision of this contract, with a service value, object
and candidate layouts, disclosure notes and definitions as exact as those
above. It must describe hosts that cannot supply it.

A service with actions follows the rules [above](#actions). One whose action
states no final value, such as the next song, needs its own decision on lost
replies. `power` has one: after `unknown`, nothing is asked of the host again.

## Required evidence

Acceptance requires all of the following from the implementation:

- refusal of an ungranted service, wrong profile, plain attach, malformed or
  oversized record, stale epoch and stale demand
- one launch authenticating a bar and a reader connection, with each refused
  the other's audience, loss of the reader leaving the bar running, and
  retirement ending both
- provider exit, silence and replacement, each clearing the old value, including
  while a reader holds an unacknowledged announcement or an old pin
- each kind of failure counted once, the retry delays, the final stop and the
  reset, using a supplied clock
- a program started by a recipe that finds the endpoint and reads the same facts
  as a bar, and refusal without the grant, without a provider and over the limit
- a stalled reader that delays neither another reader nor the provider
- demand that is inactive before the first reader, after the last one leaves and
  during a lock, and a provider that stops when it reads the change
- a candidate accepted just before a lock, demand change or silence limit, whose
  facts no reader can open afterward
- an `unsupported` report that stops demand until the provider is replaced
- no announcement during a lock, and no older facts after it
- independent C and Rust clients that decode the same golden records
- a `system` provider checked inside its real sandbox on both Linux and macOS.
  Neither is accepted without the other
- the same for `battery`, on real hardware, with external power removed and
  restored
- two providers at once, where the end of one changes nothing for the other
- a revision 1 client that behaves as it did before revision 2
- for `volume`, each refusal in the [order of checks](#order-of-checks), an action
  delivered once and never again, `unknown` after silence and after provider
  loss, and no `Perform` read after a lock started
- a `volume` provider on real devices on Linux and macOS, and in a guest on
  FreeBSD, including a device without a volume control
- for `network`, access that only its provider gets, and a provider in its real
  sandbox on Linux and macOS whose speeds agree with the host's counters. Losing
  the connection shows `none`, and its return causes no false peak
- for `session`, each refusal, a question cancelled by key, click, timeout and
  lock, no answer from held keys or synthetic input, and one lock and one log out
  from a bar
- for `theme` and `settings`, two components that get the same theme version after
  an atomic replacement without a relaunch, one that stalls while the other
  changes, and none that gets another's settings
- for both, a pinned old version that stays whole, a missing file, a file at the
  limit and one byte past it, quick replacements that end on the newest, and a
  replacement during a lock that is seen only after it
- for `power`, one restart and one shutdown in a guest, the right outcome for a
  blocked, refused and lost request, and a provider that can call nothing else

A synthetic run does not establish behavior on a physical desktop.
