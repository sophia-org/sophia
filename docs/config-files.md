# Sophia configuration file specification

Start with **one** file, `~/.config/sophia/desktop.kdl`. When
`XDG_CONFIG_HOME` is an absolute path, use its `sophia/desktop.kdl` instead.
You can use a text editor or a settings app. Both edit the same KDL 2 source.

**Check which profile your login selects first.** A launcher can supply
`--desktop-profile=/absolute/path`. That profile decides whether to read
your personal [wallpaper settings](#packaged-desktops). If you select
your own full profile, it replaces the built-in profile. A file with
only a wallpaper entry gives you no global shortcuts, even for logout.

This page defines the file structure and editing rules. The
[settings reference](config-settings.md) gives the arguments, properties,
limits and defaults. [Configuration](configuration.md) defines ownership,
admission and how the running session accepts changes.

## A single file

Here is a small complete profile for a login that supplies a window
manager. It disables the shell, chooses a background colour and keeps
three recovery shortcuts. Keep any existing application, provider and
component declarations you need when editing a working desktop.

```kdl
schema 1

session {
    wallpaper "*" color="#142E50"
}

shell {
    enabled #false
}

shortcut {
    profile "desktop"
    bind "Ctrl+Alt+r" "session:reload-profile"
    bind "Ctrl+Alt+Delete" "session:logout"
    bind "Super+Shift+r" "session:restart-wm"
}
```

The number in `schema 1` is Sophia's desktop schema version. The syntax
is KDL 2 throughout. Write booleans as `#true` and `#false`. Use UTF-8,
quote strings and end each setting with a newline. Use `//` for comments.
An argument follows a name. A property is a named value such as
`color="#142E50"`. File paths in settings are literal. Sophia does not
expand shell variables or `~`.

## Files and selection

| File under the configuration root | Schema | Purpose |
| --- | --- | --- |
| `sophia/desktop.kdl` | 1 | Day-to-day desktop choices, global bindings and component selection |
| `sophia/config.kdl` | 2 | Optional core, application registry and machine defaults |
| `sophia/wm.kdl` | 2 | Legacy WM configuration tools. An external WM does not need this file |

An explicit absolute path wins. With no explicit desktop path, Sophia
tries the user file, then `/etc/sophia/desktop.kdl`, then the compiled
profile. An invalid selected file is an error at login. The running
desktop keeps its selected path. Creating a different higher-priority
profile does not take it over.

A file must be regular, owned by the user running Sophia or root, and
writable by neither group nor others. A private file with mode `0600`
works. Desktop roots and included files cannot themselves be symlinks.
Each file is limited to one MiB. The desktop profile also has a one MiB
limit across the whole include tree.

## Optional includes

Keep all settings in one file or move whole sections into files you name.
Only the full desktop profile accepts includes. For example, a root file
can read a separate shortcut list.

```kdl
schema 1
include "keys.kdl"

session {
    wallpaper "*" color="#142E50"
}
```

In this example `keys.kdl` contains the following section.

```kdl
shortcut {
    profile "desktop"
    bind "Ctrl+Alt+r" "session:reload-profile"
    bind "Ctrl+Alt+Delete" "session:logout"
    bind "Super+Shift+r" "session:restart-wm"
}
```

- Place `include "PATH"` at the top level. Paths are absolute or relative
  to the directory of the including file. Expansion happens in place.
- The expanded profile has exactly one `schema 1`. Sections can occur
  more than once. Their settings must still be unique according to
  [the setting rules](config-settings.md#how-to-read-this-page).
  The selected WM interprets the ordered records in `policy`.
- The root is at depth zero. The maximum depth is 10, with at most
  64 files including the root. Missing files, cycles, repeated canonical
  paths and duplicate settings fail validation.
- Save a new fragment first, then add its include to the root. When an
  edit is refused, the last accepted list of watched files stays in
  use. Save an already watched file again after fixing a new include.

## Global shortcuts and components

Put global keys together in [`shortcut`](config-settings.md#shortcut).
Sophia checks the bindings and routes them. A `session:` action belongs
to Session. A `policy:` action is named and implemented by the chosen
window manager. For example, a WM offering `focus-output-next` can
receive that action through a binding on `Super+Right`. Keys local to
an application stay with that application.

A WM can supply its own vocabulary in [`policy`](config-settings.md#policy).
Sophia passes only that fragment to the WM. A shell can read its own
configured settings within the permissions of its role. Sophia does
not require Hagia, Konche or a settings application to parse the file.
The native tool modes that start without a WM do not register global
shortcuts. A previously working WM that stops has a separate
[recovery path](configuration.md#without-a-window-manager).

## Packaged desktops

A selected profile can opt in with `user-wallpaper #true` inside
`session`. In this case your personal `desktop.kdl` can be as short as
the following example.

```kdl
schema 1
session {
    wallpaper "*" color="#142E50" image="/home/ada/Pictures/shore.jpg" mode="fit"
}
```

Only direct `wallpaper` entries in one personal `session` section are
read here. This limited reader does not follow includes, change grants,
run commands or apply other sections. An existing personal profile
without wallpaper entries leaves the packaged wallpaper alone.

Sophia checks each output separately. A personal GPU-qualified rule
wins, then a personal connector name, then a personal `"*"`. If none
matches, Sophia tries the package rules in the same order. Removing
the personal file or its last rule restores the packaged choice.
Invalid edits leave the last accepted personal settings in place.
The [wallpaper reference](configuration.md#static-wallpaper) covers
formats, scaling, colours and memory limits.

## What happens on save

On Linux the public-policy desktop watches its selected file and the
files included in the accepted profile. The personal wallpaper file
is watched separately when enabled. A file-backed core configuration
has its own watcher. In-place saves and file replacement by rename both
work. The watcher waits for 100 ms of quiet and reports a continuous
burst after one second. Validation and input or display handoff can
add time before the result appears.

| Change | When it takes effect |
| --- | --- |
| Wallpaper path, colour or mode | After acceptance, with image loading off the input thread |
| Global bindings and application commands | Together, when held input and pending delivery allow it |
| WM policy | After the replacement WM accepts the staged policy. A rejection restores the preceding configuration |
| Eligible display changes | Through the output transaction, including rollback on failure |
| Component selection, startup programs, permissions and desktop input settings | At the next login. A save never replays startup programs |
| Core settings | According to [core validation and restart rules](configuration.md#validation-and-transactions) |
| A component's private file | According to that component and the service it uses |

A broken full profile, a missing required include or an unreadable
selected file keeps the preceding working profile. Correct and save it
again. Replacing only the contents of an image at the same path requires
`session:reload-profile`. You can also use this action on systems without
a file watcher. If host control is enabled, `sophia msg session` reports
reload status and `sophia msg session reload-profile` requests a reload.

## Checks and editor integration

Check the full root file even when you changed only a fragment.

```sh
profile="${XDG_CONFIG_HOME:-$HOME/.config}/sophia/desktop.kdl"
sophia config check --desktop-profile="$profile"
sophia config print-effective --desktop-profile="$profile"
sophia config print-policy --desktop-profile="$profile"
```

`check` validates Sophia's part. It reports `policy_validation=delegated`
because only the selected WM can validate its own vocabulary. Check
stderr for disabled optional features and missing shortcuts. Use
[`check-session-profile`](configuration.md#commands) for deployment
checks with a policy validator. Printed effective settings expand
includes. Keep the original source files for editing.

An editor can use the Rust functions `sophia_config::replace_kdl_value`
and `sophia_config::set_kdl_property` or the language-independent
`sophia config edit` filter. This example previews a change to the first
wallpaper in the first session section.

```sh
sophia config edit --node=session --node=wallpaper:0 \
    --property=mode --value='"fit"' < "$profile"
```

- Input is one KDL 2 source file on standard input. Success writes
  the revised source to standard output. A refused edit writes no
  document and returns a failing exit status. Never redirect the
  output over the file being read.
- Give one `--node=NAME[:INDEX]` per level, outermost first. Indices
  start at zero among siblings of the same name. An omitted index means
  zero. Disabled nodes do not count. The path has at most 64 levels.
- Choose `--argument=INDEX` to replace an existing positional value or
  `--property=NAME` to replace or insert a property. `--value` is one
  KDL literal including any string quotes. The filter preserves the
  rest of the source, including comments. It does not create nodes,
  follow includes, write files or validate component-specific meaning.
- To save, check that the source is still the version you read. Validate
  the proposed document with its owning parser, write a private temporary
  file in the same directory, and rename it over the original. A settings
  app can present several components together while saving each owner's
  file independently. Saving several files is not one atomic operation.
