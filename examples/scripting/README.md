# Scripting Sophia

`sophia_script.py` and `go/` are the same small client in two languages. They
watch Sophia and run one permitted command. The Python script needs only the
standard library. [Scripting Sophia](../../docs/scripting.md#scripts-in-other-languages)
explains the order of operations and its limits.

## Permission

Add what you need to the desktop profile, then log in again:

```kdl
session {
    inspection "host-admin" // look
    control "host-admin"    // act
}
```

Both are off by default. Each trusts **every** process running as you on the
host, not only these scripts. With `control`, any of them can run the listed
commands, including `logout` when the session offers it. Grant `inspection`
alone if you only want to look.

Applications started by that session receive `SOPHIA_WM_INSPECT_SOCKET` and
`SOPHIA_CONTROL_SOCKET`. Run the scripts from a terminal inside it.

## Use

```sh
./sophia_script.py watch             # a snapshot, then events until Ctrl-C
./sophia_script.py watch --events 0  # one snapshot
./sophia_script.py list              # the commands this connection may run
./sophia_script.py run 'NAME'        # run one of them, once
```

For Go, build once and use the same words with `-events` and `-owner`. Put the
options before the command name:

```sh
cd go && go build -o /tmp/sophia-script . && /tmp/sophia-script list
```

Each line of output is one JSON record:

| Type | Meaning |
| --- | --- |
| `snapshot`, `event` | The [inspection records](../../docs/sophia-wm-inspection.md#files-and-records) |
| `gap` | Events were lost. A new snapshot follows. |
| `command` | One permitted command |
| `outcome` | The owner's answer to the request |
| `observation` | What differs in a later snapshot. It does not prove cause. |
| `observation_unavailable` | The outcome stands, but the later look failed. |
| `refused` | Sophia does not offer the command or did not accept it. |
| `uncertain` | The request may have run. It is never sent again. |
| `failed` | A local, transport or protocol failure before any request |

The exit status is 0 when the request settled, 1 when Sophia refused it, and 2
for anything local or uncertain. A `watch` that loses its connection ends with
2. It does not reconnect, because the session may have withdrawn access.

These examples do not type, click, capture the screen or send commands with
values.
