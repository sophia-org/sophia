---
id: v4nk8wtr
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, services, protocol, portability]
---
# Let granted bars change the volume through the services role

## Context

The [services role](../../sophia-service-files.md) is read-only. A volume control
must also change the host, and the contract asks for a separate decision on who
may act, how an action names its target, how its outcome is reported and what
happens when a reply is lost. This record sets those rules and makes `volume`
the first service to use them. Nothing here was built when this was accepted.

niltempus asked that portability lead the design, across Linux, macOS and
FreeBSD.

## Portability rule

A fact or action joins the shared service only if all three hosts can supply
it, or if its absence has a defined value that a client can show. No record
names PulseAudio, PipeWire, Core Audio or OSS. A client contains no host code
and never asks which host it is on.

| Need | Linux | macOS | FreeBSD |
| --- | --- | --- | --- |
| Host interface | PulseAudio protocol, also served by PipeWire | Core Audio | OSS mixer |
| Level and mute | Yes | Yes, if the device has them | Yes, if the mixer has them |
| Default output and input | Separate | Separate | One default card for both |
| Learns of changes | Host notifies | Host notifies | Provider compares the mixer's change counter and the default unit |
| Access the provider needs | The PulseAudio socket | Lookup of `com.apple.audio.audiohald` | `/dev/mixerN` and `hw.snd.default_unit` |
| Can that access also record sound? | Yes | Possibly. macOS has its own microphone consent | No |

What supports this table, all on 2026-12-30:

- **Linux.** On the x13, a Bubblewrap process with no network and only the
  PulseAudio socket reached PipeWire 1.6.12 and read the default output.
- **macOS.** On macOS 27.3.1, a C probe under `sandbox-exec` listed no devices
  until it was allowed that one lookup, and then listed all three. It reported
  level, mute and both defaults as changeable. One output had neither level nor
  mute. The probe changed nothing and did not run under Procage.
- **FreeBSD.** In the 15.0 source, mixer devices are created with mode 0666 and
  any user may set the default unit. The setting has no capability-mode flag, so
  Capsicum would need a helper for it.

## Decision

Add service `volume`, value 3, in **revision 3**. Clients of revisions 1 and 2
keep working and do not see it.

### Facts

The service has two directions, `output` and `input`. Each has:

| Fact | Definition |
| --- | --- |
| Level | Position of the host's own volume control, in thousandths. Not decibels. Above the host's normal maximum it reads 1000 |
| Muted | Whether the host reports the device as muted. It is no proof that a microphone is off |
| Devices | Up to 8, each with an identifier and a name of at most 48 bytes of UTF-8 |
| Default | Which listed device is the default, if any |
| Can change | One bit each for level, mute and default |

- **Presence bits as in `system`.** A device without a volume control has an
  absent level, never zero.
- **`linked`** says that both directions share one default, as on FreeBSD.
  Choosing either then changes both, and a client shows one choice.
- **Identifiers** belong to one provider connection and are never reused in it.
  They are not serial numbers or host paths.
- Monitor sources, which record what the speakers play, are left out.
- If a host has more than 8 devices, the default is always listed.

Eight devices in each direction take 896 bytes with 8-byte identifiers, so one
object fits the 1,024-byte record limit.

Device names can contain a person's name, as headphones often do. The
configuration guide must say so beside the grant.

### Actions

| Action | Carries |
| --- | --- |
| `SetLevel` | Direction, device, level from 0 to 1000 |
| `SetMute` | Direction, device, on or off |
| `SetDefault` | Direction, device |

Each states a final value. There is no toggle, step or general command. A
client works out "5% louder" from the level it shows. `SetLevel` never exceeds
the host's normal maximum, and keeps the balance between channels.

### The five rules

1. **A separate grant.** Reading does not allow acting, and both are denied by
   default. An action grant without the read grant is a configuration error.

   ```kdl
   shell-component "panel" "bar" {
       executable "/absolute/path/to/bar"
       services "system" "battery" "volume"
       service-actions "volume"
   }
   ```

   Only shell components may hold it at first, not programs started by a recipe.
   The grant is the authority: Sophia does not check that a click caused the
   action.
2. **An exact target.** Each object carries a target generation, which changes
   when the devices, default or provider change, but not with the level. An
   action names the generation and device that the client showed. Session
   refuses a mismatch, and the provider checks the device again.
3. **One outcome.** `Submitted` reports custody only. One `ActionResult` follows:
   `done`, `refused`, `failed` or `unknown`. `done` means that the host accepted
   the request. The level a client shows comes only from the next object.
4. **Never repeated.** If the provider ends or does not answer in 2 seconds, the
   result is `unknown`. Neither Session nor a client sends the action again. The
   client shows the current state.
5. **Refused while locked.** Session drops an action that has not reached the
   provider when the lock starts. One already delivered may finish. Media keys
   on the lock screen need their own decision.

One action per service is outstanding at a time. Another `submit` returns
`EAGAIN` and transfers nothing. While a slider moves, a client keeps only the
newest level and sends it after the last result.

### Timing

The one-second interval between candidates would make a slider lag. Revision 3
gives each service its own interval: `volume` gets 100 milliseconds and the
others keep one second. Its silence limits are those of `battery`. On FreeBSD
the provider reads the change counter four times a second, only while demand is
active.

### Host access

Each provider gets the access in the table and nothing more. On Linux and macOS
that access is **wider than volume**: the PulseAudio socket can also record and
can affect other programs' sound. The provider therefore has no network and no
user files, and Session starts it only when a profile names it. The bar never
gets this access.

## Left out

- **Volume for each program.** It discloses which programs play or record. Linux
  has it and FreeBSD has a form of it. macOS offers no equivalent control that
  this work has found. It needs its own grant and decision.
- **Music.** It will reuse the five rules, but `next` states no final value, so
  rule 4 matters more there.
- **Balance, ports, profiles and levels above the normal maximum.**

## Alternatives

- **Let the bar talk to the sound server.** This is what ironbar does. It ties
  the bar to PulseAudio and gives the process that draws the bar the right to
  record.
- **Use PulseAudio on every host.** It would be one adapter, but macOS does not
  ship it and FreeBSD does not require it.
- **Run a configured command on click.** It works on any host, but has no
  portable target, outcome or limit.

## Stages

| Stage | Work | Exit |
| --- | --- | --- |
| 1 | Contract revision 3, layout, golden records, both SDKs | C and Rust decode the same records. Older clients are unchanged |
| 2 | Session: grant, target check, outcomes, lock | A test provider shows each refusal, a lost reply reported once as `unknown`, and no action delivered twice |
| 3 | Providers for Linux, macOS and FreeBSD | Each reads and changes real devices, including one without a volume control |
| 4 | Lom: level, mute, device choice and a popup with sliders | The same Lom source works against all three providers' records |

Stage 1 fixes the bytes only after all three providers have a prototype that
fills every field, so that no host's model is assumed.

**FreeBSD cannot run a Sophia provider launch yet.** That needs a sandbox and
Session work under t256. Until then its provider is tested in a FreeBSD guest
against a test Session endpoint, without a claim of confinement.

## Prototype results

On 2026-12-30 one small C prototype for each host filled every field above and
carried out all three actions.

| Host | Setting | Result |
| --- | --- | --- |
| Linux | Bubblewrap without network and with only the PulseAudio socket, against a private PipeWire server with simulated devices | Level, mute and default changed as asked |
| macOS 27.3.1 | `sandbox-exec` with only the `audiohald` lookup, on real devices | Each current value was written back and accepted. No different value was tried |
| FreeBSD 15.2 | An ordinary user in a QEMU guest with two simulated cards, unconfined | Level, mute and default changed as asked, without privileges |

They settled these details:

- **Only a device that can be the default is listed.** macOS had one that cannot.
- **`done` can precede the change.** PipeWire accepted a new default and still
  reported the old one in the next reading. This is why a client shows only what
  the next object says.
- **The host may round a level.** FreeBSD turned 333 into 330. A client must not
  resend a level because the result differs.
- **With `linked`, a choice can remove a direction.** Cards on FreeBSD may only
  play or only record, and the other direction is then absent.

Change notices, a real sound card on Linux or FreeBSD, and Procage remain
untested. Stage 3 owns them.

## Acceptance

niltempus accepted this on 2026-12-30 and settled two questions:

1. **Platforms.** Linux and macOS are accepted together. FreeBSD's provider is
   built and tested in a guest alongside them. Its confined launch is accepted
   later under t256.
2. **Device names.** A bar with the read grant sees them.

The [contract](../../sophia-service-files.md) now holds revision 3 and is
normative where the two differ.
