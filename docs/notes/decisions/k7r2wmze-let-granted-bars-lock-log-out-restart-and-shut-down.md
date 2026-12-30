---
id: k7r2wmze
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, services, protocol, portability, security]
---
# Let granted bars lock, log out, restart and shut down

## Context

A session menu needs four actions. At `2f3a7c962` a bar can request none of them
directly:

- **Lock and log out** exist in Session. A configured shortcut starts either one,
  and host-admin control can log out. A bar can log out only if the window manager
  publishes an indicator for it.
- **Restart and shut down** do not exist in Sophia. They affect the whole
  computer, and each operating system has its own way to ask and its own rules
  about who may.

The [services role](../../sophia-service-files.md) already has action grants,
exact targets, one outcome for each action and a rule against repeats, all from
the [volume decision](v4nk8wtr-let-granted-bars-change-the-volume-through-the-services-role.md).
This record reuses them. Nothing here was built when this was accepted.

## Decision

Add two services in the next free contract revision, which is 5 today.

| Service | Source | Actions | Facts |
| --- | --- | --- | --- |
| `session` | Session itself, with no provider process | `lock`, `log_out` | One bit for each action that can be started now |
| `power` | A host provider, like `volume` | `restart`, `shut_down` | One bit for each action that the host would allow this user now |

They are separate so that the right to lock never brings the right to shut down.
Clients of earlier revisions keep working and do not see either one.

### Grants

Everything stays denied by default.

```kdl
session {
    service-provider "host-power" "power" {
        executable "/absolute/path/to/power/provider"
    }
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar"
        services "session" "power"
        service-actions "session" "power"
    }
}
```

A `service-provider` for `session` is a configuration error. Only shell components
may use either service, not programs started by a recipe. A profile that turns log
out off also clears that bit.

### Session asks the question

`log_out`, `restart` and `shut_down` can lose unsaved work. The bar cannot be
trusted to ask first, because the contract does not check that a click caused an
action. **Session asks**, and no client can answer, cover or skip the question.

- Engine draws it above everything else, with its own rectangles and text. It
  names the action and offers Cancel and the action. Cancel is chosen first.
- It takes the keyboard and pointer while it is open. Keys and buttons that were
  already down do not count, and synthetic input is refused.
- Escape, 30 seconds without an answer, a lock, or the loss of its screen cancels.
- Only one question is open at a time. After a cancel, Session refuses new
  questions from that component for 10 seconds, so a faulty bar cannot keep
  taking the keyboard.

`lock` needs no question. The existing log out shortcut and host-admin control
keep their present behavior.

### Order of an action

1. The bar submits the action with the target generation it showed. The existing
   [order of checks](../../sophia-service-files.md#order-of-checks) applies, with a
   clear action bit refused as `EINVAL`. A cooling-off period returns `EAGAIN`.
2. Session asks, if the action needs it. A cancel gives `refused`: nothing was
   attempted.
3. `lock` and `log_out` start the paths that the shortcuts use today, with the same
   refusals, such as a lock that nobody could open.
4. For `restart` and `shut_down`, Session first asks every window to close and waits
   up to five seconds, as it does at log out. It then sends the provider one
   `Perform`. The 2-second answer limit starts there, not when the question opens.

| Outcome | Meaning here |
| --- | --- |
| `done` | The lock or log out has started, or the host accepted the request |
| `refused` | Cancelled, or not possible now |
| `failed` | The host reported an error. Session stays open, though windows may have closed |
| `unknown` | The provider ended or did not answer in time |

No action is ever repeated. A bar usually loses its connection after `done` and
must treat that as normal. It must not promise that the computer will turn off.

### Host access

| Host | How the provider asks | Checked so far |
| --- | --- | --- |
| Linux | `org.freedesktop.login1`, from systemd-logind or elogind, through a D-Bus filter that passes only `CanPowerOff`, `CanReboot`, `PowerOff` and `Reboot` | On two computers with elogind and no systemd, it answered `challenge` to a remote login. The installed rules on both allow the person at the active screen without a password. No action was requested |
| FreeBSD | `shutdown(8)` | The 15.0 source installs it for root and group `operator` only |
| macOS | Not chosen. `shutdown` is not open to an ordinary user. A request to the login window may need the user's consent | Only the file permissions on one Mac |

- The provider never asks for a password and never uses `sudo`. If the host wants
  one, the action bit is clear.
- It asks without overriding, so a program that blocks shutdown, such as a running
  update, still blocks it.
- A host without such an interface is `unsupported`, and a menu leaves those
  actions out. One that cannot be reached is `waiting`, as for other services.

This meets the volume decision's
[portability rule](v4nk8wtr-let-granted-bars-change-the-volume-through-the-services-role.md#portability-rule):
absence has a defined value, and no record names a host interface.

## Left out

- **Sleep and hibernate.** Sleep must lock first and prove it. It needs its own
  decision.
- **Switch user, scheduled shutdown and restarting into firmware.**
- **Who else is logged in.** The host's own rules decide whether that blocks the
  action.

## Alternatives

- **A new bar permission in the shell contract.** It would serve lock and log out,
  but restart and shut down would still need a provider. It would also add a
  second set of action rules, and a shell capability bit.
- **One service for all four actions.** It has fewer names, but one grant would
  then cover both the session and the computer.
- **The bar asks the question.** It is less work, and is what most bars do. A
  faulty bar could skip it.
- **Run a configured command on click.** It gives no outcome, no limit and no way
  to know what a host allows.

## Stages

| Stage | Work | Exit |
| --- | --- | --- |
| 1 | Contract revision, layouts, golden records and both SDKs, after a prototype shows that every host's answer fits the records | C and Rust decode the same records. Older clients are unchanged |
| 2 | `session` in Session, with the question | In a guest: each refusal, cancel by key, click, timeout and lock, no answer from held keys or synthetic input, and one lock and one log out from a bar |
| 3 | Lom's session menu with lock and log out | A guest run shows both, and hides what is not granted |
| 4 | `power` and its Linux provider | A guest restarts and shuts down once each. A blocked, refused and lost request each show the right outcome, and the provider can call nothing else |
| 5 | The other two hosts | FreeBSD in a guest. macOS only once a permitted way is proved. Until then both report `unsupported` |

Stage 1 waits for t461, which is changing Sophia and both SDKs. Stages 2 and 3 are useful without stages 4 and 5.

## Not proved

- The D-Bus filter with the login service. The host decides by who is asking, and
  a request through the filter may not count as the person at the screen.
- The question. Engine can draw text and rectangles of its own, but no existing
  question of this kind was reused or tested.
- Any macOS method.

## Acceptance

niltempus accepted this on 2026-12-30 and settled two questions:

1. **Session asks before a log out from a bar**, because it ends running programs
   after five seconds.
2. **Restart and shut down ask windows to close first.** A refusal by the host can
   then leave a session with its windows closed. Checking the host's bits first
   makes that rare.
