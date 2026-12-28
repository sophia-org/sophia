# Window driver files

**Private trial, version 1.** This specifies the file boundary of the
[t364 window driver](sophia-9p-authority.md#injected-input-target).
The [disposable X11 or native trial](sophia-operator-security.md#single-window-input)
grants this role. An ordinary login grants it only through
[access by key chord](sophia-operator-security.md#access-by-key-chord), to one
[host program](#a-host-programs-grant). That is the one exception to what
follows here: the person's chord admits it for listed native applications, or with
`reach="desktop"` for [every native window](sophia-operator-security.md#the-whole-desktop)
that is not kept from agents, and X windows if the config has a passphrase prompt, until the chord, Pause, a lock or the time limit ends it. Keep the driver separate from
inspection, commands, XTEST, clipboard and capture. The grant excludes
trusted surfaces and other namespaces. Driving a terminal or another
application with account authority can confer that authority. Use only
disposable, confined applications for this trial.

## Connection and discovery

The owner supplies one authenticated, connected [9P2000.L stream](sophia-9p-profile.md)
for one driver, one target namespace, one seat and one grant generation.
Use one attach with empty names and no afid. Attach arguments cannot select
the grant. A second attach is busy. A wire reset after attach ends the grant.
There is no listener lookup, delegation, reconnect or automatic retry.

Walk `inject` from the root. List its directories with `Treaddir`. There
are at most 1,024. Each window name is exactly 16 lowercase hexadecimal ASCII
digits, excluding all zeroes. Treat these names as opaque. They carry no
XID, coordinates, process ID or title. A name never refers to a replacement
window. An unknown or out-of-scope name gives `ENOENT`. Each directory has
one file, `input`. Open it read/write (flags 2). Directory opens use flags 0.
Window retirement makes its old fids stale. Revocation makes every fid stale
and cancels outstanding work. An ended stream cannot be used to recover an
outcome.

## Request

One write holds one complete 16-byte record. Use offset zero. The server
ignores offsets. Integers are little-endian. Reserved fields must be zero.
Reject unknown kinds, invalid field combinations, short writes and tails.

| Offset | Bytes | Meaning |
| ---: | ---: | --- |
| 0 | 2 | Total length, 16 |
| 2 | 1 | Kind, 1 key, 2 button, 3 motion |
| 3 | 1 | 1 press, 0 release. Zero for motion |
| 4 | 4 | Unsigned evdev code. Key 1–767, pointer button 272–276, zero for motion |
| 8 | 4 | Signed local x in logical pixels. Zero for key |
| 12 | 4 | Signed local y in logical pixels. Zero for key |

Positions use the window's top left as the origin. Increasing y points down.
A drag may leave the window. The driver supplies no global position, clock,
identity, repeat, text or event origin. The server checks eligibility at
commit. A valid encoding alone never authorizes a transition.

## Result

A full `Rwrite` means accepted. The driver has one result cell across
all its opens. Until it is free, another write returns `EAGAIN`. Read from
the same open with count 16. A read waits for a pending decision, consumes
a terminal result once and returns zero bytes when that open owns no
request. A count below 16 gives `EINVAL` and consumes nothing.

| Offset | Bytes | Meaning |
| ---: | ---: | --- |
| 0 | 8 | Nonzero unsigned sequence, increasing within this grant |
| 8 | 4 | Outcome, 1 applied, 2 cancelled |
| 12 | 4 | Cause, zero for applied, 1–7 for cancelled |

Cancellation causes are 1 not targetable, 2 protected action, 3 the seat
changed or the person took it, 4 grant ended, 5 target retired, 6 expired, 7 delivery unavailable.
Reject unknown values and mismatched outcomes and causes. Applied means
the delivery owner committed the transition. Observe the application's
response separately. Revocation can prevent even a terminal reply from
reaching the client.

A refused write has no result. A short or lost reply can leave the outcome
unknown. Never repeat an uncertain write. Flush cancels a waiting read,
and clunk discards its claim on the cell. Neither cancels an accepted
transition. Follow the [delivery rules](sophia-9p-authority.md#the-terminal-outcome)
for ordering, transport loss and guarded replies. Never log keycodes or
positions in the journal.

## A host program's grant

The owner can also admit one program of the host, which is confined to no
namespace. Everything above applies, with these differences:

- `inject` lists only the windows that the owner has shared with this grant.
  Any other window gives `ENOENT`, whether it is unknown, unshared or a
  successor of a shared one. The owner shares a new window anew.
- `windows` in the root is read-only. It has one line for each shared window:
  its name, a space, and what the owner tells about it. One read at offset zero
  gives all of it, and later offsets give nothing. A count that is too small gives
  `EINVAL`.
- `launch` in the root asks the owner to start an application. Open it
  read/write, write one name of 1–256 UTF-8 bytes without control characters,
  and read the answer with the same open. The read waits. The answer is one line:
  `started`, `not-listed`, `busy` or `failed`. A second request before that gives
  `EAGAIN`. `started` does not say that a window is open. A request that the owner
  has not taken when it stops the seat is dropped, and answers `failed`.
- `act` in the root is there only if the owner gives it, as Session does with
  `reach="desktop"`. It works as `launch` does. A request is `policy NAME`, for an action
  of the window manager, or `close WINDOW`, for a window in `inject`. The answer is `done`,
  `not-listed`, `busy` or `failed`. `done` after `close` says that the window was asked.
  `failed` does not say that nothing happened. `not-listed` is the answer for every window
  outside `inject`, whether it exists or not.
- An X window is there only as that page says. What is told about it begins with `x11`, never with
  what the program says of itself. A click there waits while a program has the person's pointer, such as for a menu; keys go on. `applied`
  says that the event was handed to the X server, not that the program has it. While the X server's
  queue is full, a press waits and a release does not.
- With `act`, a line in `windows` ends in ` focused` for the window that has the focus.
- `capture` comes with `act` and works as `launch` does. A request is the connector name of
  a screen, or `focused`. The answer is `ready SERIAL`, `not-listed`, `busy` or `failed`.
  The pixels never pass through these files. See [one picture](#one-picture).

Session pauses its host program while the person uses the desktop. What waits ends with
cause 3, or with `busy`, and what the program holds is released. Until the pause is over,
a write to `input` gives `EBUSY`. After it, a write gives `EAGAIN` until the program has
read `windows` again, because the focus can have moved. Reading during the pause does not
count. In both cases `launch` and `act` answer `busy`. `windows` and `capture` go on.

At most one host program is admitted at a time. A confined driver sees
none of `windows`, `launch`, `act` and `capture`.

### One picture

After `ready`, connect to the stream socket `agent-picture` beside `agent.9p` within
2 seconds, from the process that opened the grant's connection. Send nothing. One message
comes, with one descriptor, and then the end of the stream. If the picture is gone, the
stream ends without a message. Integers are little-endian:

| Offset | Bytes | Meaning |
| ---: | ---: | --- |
| 0 | 8 | The serial from the answer |
| 8 | 4 | Width in pixels |
| 12 | 4 | Height in pixels |
| 16 | 4 | Bytes in one row, four times the width |
| 20 | 4 | ASCII `RGBA` |
| 24 | 8 | Length of the file, rows times height |

The descriptor is a file in memory with the rows from top to bottom, one byte each for red,
green, blue and a fourth without meaning. On Linux it has the write, grow, shrink and seal
seals. Check them before you map it. No other host has this yet: there the answer is
`failed`.

There is one picture at a time. A connection of another process gets nothing and leaves
the picture where it is. The end of the grant drops a picture that was not taken. One that
was taken cannot be called back.

## Examples

The four lines are a key press, a button press, a motion outside the
window and an applied result for sequence 1.

```text
10 00 01 01 1e 00 00 00 00 00 00 00 00 00 00 00
10 00 02 01 10 01 00 00 0c 00 00 00 22 00 00 00
10 00 03 00 00 00 00 00 ff ff ff ff 00 00 00 00
01 00 00 00 00 00 00 00 01 00 00 00 00 00 00 00
```
