# Scripting Sophia

The Python and Go examples watch Sophia and run one permitted command.
Python uses only the standard library. Go uses the same pinned 9P client as
Sophia's protocol tests. [Scripting Sophia](../../docs/scripting.md#scripts-in-other-languages)
explains the order of operations and its limits.

For a disposable WM test, [`sophia-agent --session`](../../docs/sophia-operator-security.md#reusing-the-disposable-desktop)
can list allowed commands, inspect focus, invoke once and wait for a new
snapshot. After `inspect`, send `{"op":"wait"}` for a bounded update.
The agent keeps its 9P streams private and returns JSON.
For a continuous event watch, the examples below use host sockets.

## Permission

Both services are off by default. Select the permissions you need in the
desktop profile before starting the session.

| Command | Required setting |
| --- | --- |
| `watch` | `inspection` |
| `list` | `control` |
| `run` | Both, because the examples compare snapshots before and after the action |

```kdl
session {
    inspection "host-admin" // look
    control "host-admin"    // act
}
```

Each setting applies to the whole
[trusted host domain](../../docs/sophia-wm-inspection.md#permission-and-ownership).
With `control`, any admitted host process can run the listed commands,
including `logout` when the session offers it. For observation alone, omit
the `control` line.

Session passes `SOPHIA_WM_INSPECT_SOCKET` and `SOPHIA_CONTROL_SOCKET` to host
applications for the services it enabled. Run the examples from a terminal
launched by that session. A socket path alone grants no access.

## Use

```sh
./sophia_script.py watch             # a snapshot, then events until Ctrl-C
./sophia_script.py watch --events 0  # one snapshot
./sophia_script.py list              # the commands this connection may run
./sophia_script.py run 'NAME'        # run one of them, once
```

Go accepts the same commands. Put `-events` after `watch` and `-owner`
between `run` and the command name.

```sh
cd go
go build -o ./sophia-script .
./sophia-script watch -events 0
./sophia-script list
```

Each line of output is one JSON record.

| Type | Meaning |
| --- | --- |
| `snapshot`, `event` | The [inspection records](../../docs/sophia-wm-inspection.md#files-and-records) |
| `gap` | History was lost. The client tries to open a fresh snapshot on the same connection. |
| `command` | One permitted command |
| `outcome` | The owner's answer to the request |
| `observation` | What differs in a later snapshot. It does not prove cause. |
| `observation_unavailable` | The outcome stands, but the later look failed. |
| `refused` | Sophia does not offer the command or did not accept it. |
| `uncertain` | The request may have run. It is never sent again. |
| `failed` | Discovery, an inspection read or setup for an action failed. |

Exit status 0 means success, 1 means refusal and 2 means failure or uncertainty.
An `observation_unavailable` record leaves a confirmed action successful.
Do not replay an action after an `uncertain` record or an `indeterminate`
outcome. A watch that loses its connection exits 2 because the session may
have withdrawn access.

These examples do not type, click, capture the screen or send commands with
values.
