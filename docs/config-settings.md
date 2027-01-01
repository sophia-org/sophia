# Settings in desktop.kdl

This page lists every setting that `desktop.kdl` accepts, with its form, default
and limits. [Sophia configuration](configuration.md) explains where the file
lives, how it is loaded and how to check it.

| Section | What it controls |
| --- | --- |
| [`schema`](#schema) | The version of the file format |
| [`policy`](#policy) | Options that belong to your window manager |
| [`shell`](#shell) | What bars, launchers and other shell programs may do |
| [`shortcut`](#shortcut) | Keys, key sequences and pointer gestures |
| [`session`](#session) | Applications, desktop programs, wallpaper and access |
| [`input`](#input) | Keyboard, pointer and cursor |
| [`output`](#output) | Monitors |
| [`broker`](#broker) | Reserved |

## How to read this page

Words in capitals, such as `NAME`, stand for your own value. Text goes in
quotes. Booleans are `#true` and `#false`. Most settings take plain arguments.
A few take properties, which are written `name=value`.

- **Default** means the value you get when your file leaves the setting out.
  Sophia uses its built-in profile only when it finds no file at all. Your file
  replaces that profile completely, so a file without binds has no shortcuts.
- Each setting may appear once in the whole profile. Settings that start with a
  name, such as `application` or `named`, may appear once for each name. `policy`
  has no such rule.
- Unknown settings are errors outside `policy`. KDL type annotations on a setting
  are errors everywhere.
- Length limits count bytes. An accented letter takes more than one.
- An application name has 1 to 64 letters, digits, hyphens, underscores or dots.
- Paths in settings must be absolute. Sophia does not expand `~` or variables.

Some combinations can only be checked when the desktop starts, because they
depend on your hardware, your login or `config.kdl`. This page says so where it
matters.

## schema

```kdl
schema 1
```

Required, exactly once. The desktop schema is 1. The file syntax is KDL 2.
[Top-level includes](config-files.md#optional-includes) are optional.

## policy

```kdl
policy {
    SETTING "value"
}
```

Everything here belongs to the window manager you selected. Sophia passes the
records on in order, including repeated ones, and does not know what they mean.
Look up their names, values and defaults in your window manager's documentation.
No setting in the other sections depends on a particular window manager.

Sophia enforces two rules of its own. A record may have at most 32 arguments and
properties, and it may not use a [reserved name](#names-you-cannot-use).

[Sophia configuration](configuration.md#files-and-ownership) explains how to have
your window manager check this section.

## shell

These settings apply to the shell programs you choose with
[`shell-component`](#shell-component).

| Setting | Default | Meaning |
| --- | --- | --- |
| `enabled BOOLEAN` | `#false` | Allow shell programs to run |
| `content BOOLEAN` | `#false` | Allow them to draw their own pictures |
| `content-input BOOLEAN` | `#false` | Allow clicks on those pictures to reach them |
| `panel PIXELS` | `0` | Space they may reserve at the bottom edge, 0 to 512 |
| `gpu "denied"` | `"denied"` | Leave this at its default |

- `enabled #true` needs at least one `shell-component`. The reverse is also true.
- `content #true` needs `enabled #true`. `content-input #true` needs
  `content #true`.
- `content #true` needs a `panel` above 0 if you chose a bar or a descriptor.
- The file format also allows `gpu "direct"`, but the desktop refuses to start
  with it. Grant GPU access to one component with that component's own `gpu`.

## shortcut

| Setting | Default | Meaning |
| --- | --- | --- |
| `profile "NAME"` | none | A name for this set. Required with any bind or leader |
| [`bind`](#bind) | none | A key, a key sequence or a modifier tap |
| [`pointer-bind`](#pointer-bind) | none | Move or resize a window with the pointer |
| [`leader`](#leader) | none | An action while a key sequence is waiting |
| [`shortcut-timing`](#shortcut-timing) | see below | How long taps and sequences may take |

The profile name has 1 to 64 letters, digits, hyphens or underscores. Binds,
pointer binds and leaders together may number 256.
[Application commands](configuration.md#application-commands-beside-bindings)
covers chord behavior in detail and has ready-made media key binds.

### bind

A bind takes a trigger and one action. Write the action in one of these ways.

```kdl
bind "Super+q" "session:close-window"
bind "Super+n" "policy:ACTION"
bind "Super+Return" "application:NAME"
bind "Super+b" {
    launch "NAME"
}
bind "Super+e" {
    exec "PROGRAM" "ARGUMENT"
}
```

| Action | What it does |
| --- | --- |
| `"session:ACTION"` | One of the [session actions](#session-actions) |
| `"policy:ACTION"` | An action of your window manager, which defines the names |
| `"application:NAME"` | Starts an [`application`](#application) from this profile |
| `launch "NAME"` | The same as `"application:NAME"` |
| `exec "PROGRAM" "ARGUMENT"` | Starts a program directly, by the rules of [`application`](#application) |

An action string may have 128 bytes. A policy action may contain letters, digits,
hyphens, underscores, dots and spaces.

A bind also accepts these properties.

| Property | Default | Meaning |
| --- | --- | --- |
| `label="TEXT"` | none | Name shown in shortcut help, up to 128 bytes |
| `group="TEXT"` | none | Heading in shortcut help, up to 64 bytes |
| `hold-ms=NUMBER` | none | Fire only after the key is held this long, 100 to 5000 |
| `repeat=BOOLEAN` | `#false` | Repeat while held. Volume and brightness keys only |
| `while-locked=BOOLEAN` | `#false` | Also work on the lock screen. Volume, mute, microphone and brightness keys only, without modifiers |

`hold-ms` works on a single chord, not on a sequence or a modifier tap. You may
bind the same chord twice, once with `hold-ms` and once without. `repeat` and
`while-locked` need an action that starts a program, and neither combines with
`hold-ms`.

### Triggers

A trigger has up to 64 bytes and takes one of three forms.

| Form | Example |
| --- | --- |
| A key, with or without modifiers | `"Super+Shift+f"` |
| A modifier tapped alone | `"Super"` |
| A sequence of 2 to 4 chords with one space between them | `"Super+w k"` |

Modifiers are `Super`, `Ctrl`, `Alt` and `Shift`. `Control` also works. Upper and
lower case do not matter in modifiers or keys.

| Keys | Names |
| --- | --- |
| Letters and digits | `a` to `z`, `0` to `9` |
| Punctuation | `-` `=` `[` `]` `,` `.` `/` `?` `grave` |
| Editing | `return` or `enter`, `space`, `tab`, `backspace`, `insert`, `delete`, `escape`, `print` |
| Movement | `up`, `down`, `left`, `right`, `home`, `end`, `page_up`, `page_down` |
| Function | `f1` to `f12` |
| Sound | `XF86AudioRaiseVolume`, `XF86AudioLowerVolume`, `XF86AudioMute`, `XF86AudioMicMute` |
| Playback | `XF86AudioPlay`, `XF86AudioStop`, `XF86AudioNext`, `XF86AudioPrev` |
| Screen | `XF86MonBrightnessUp`, `XF86MonBrightnessDown`, `XF86ScreenSaver` |

`slash` and `question` also work. `?` means `/` with Shift.

- `Ctrl+Alt+Backspace` and `Ctrl+Alt+F1` to `Ctrl+Alt+F12` are reserved, even
  with more modifiers.
- A sequence cannot start with another complete bind. `Super+w` and `Super+w k`
  cannot both be binds.
- `escape` cancels a sequence, so it cannot be a later step.

### Session actions

| Action | Needs |
| --- | --- |
| `session:close-window` | |
| `session:logout` | `logout` not set to `#false` |
| `session:spawn-terminal` | A [`terminal`](#everyday-applications) |
| `session:spawn-browser` | A [`browser`](#everyday-applications) |
| `session:window-switcher` | `shell` enabled |
| `session:shortcut-help` | `shell` enabled |
| `session:application-launcher` | `shell` enabled and an `application-catalog` |
| `session:reload-profile` | |
| `session:restart-wm` | |
| `session:lock` | A login that can check your password |

A binding needs the corresponding service to perform its action. In
particular, a shortcut cannot start a launcher that the profile omitted.
[Binding validation](configuration.md#application-commands-beside-bindings)
distinguishes login checks from live reload.

### pointer-bind

Only these two are supported. They accept `label` and `group`.

```kdl
pointer-bind "Super+left" "policy:move"
pointer-bind "Super+right" "policy:resize"
```

### leader

```kdl
leader "Super+w" "policy:ACTION"
```

Runs a window manager action when a sequence reaches this point, for example to
show which keys may follow. The trigger has 1 to 3 chords and must begin at least
one sequence that you bind. Nothing else may use the action, and a sequence can
have only one leader. `label` and `group` are accepted.

### shortcut-timing

```kdl
shortcut-timing tap-ms=400 sequence-ms=1000
```

| Property | Default | Range | Meaning |
| --- | --- | --- | --- |
| `tap-ms` | `400` | 50 to 2000 | Longest press that counts as a modifier tap |
| `sequence-ms` | `1000` | 200 to 10000 | Longest wait for the next step |

Give one or both.

## session

- [Everyday applications](#everyday-applications)
- [`application`](#application)
- [`window-manager`](#window-manager)
- [`shell-component`](#shell-component)
- [`service-provider`](#service-provider)
- [`theme`](#theme)
- [`lock-provider`](#lock-provider)
- [`wallpaper` and `user-wallpaper`](#wallpaper)
- [`exclude-gpu`](#exclude-gpu)
- [`control` and `inspection`](#control-and-inspection)
- [`agent-access`](#agent-access)
- [`passphrase`](#passphrase)

### Everyday applications

| Setting | Default | Meaning |
| --- | --- | --- |
| `terminal "NAME"` | from your login or `config.kdl` | Used by `session:spawn-terminal` |
| `browser "NAME"` | from your login or `config.kdl` | Used by `session:spawn-browser` |
| `startup "NAME" "NAME"` | from your login or `config.kdl` | Started at login in this order, 0 to 32 different names |
| `application-catalog "NAME"` | none | The launcher's catalog, which must exist in `config.kdl` |
| `logout BOOLEAN` | `#true` | Allow logging out from inside the desktop |

Names refer to an `application` in this profile or one registered in
`config.kdl`. Write `startup` with no names to start nothing.
[Application launcher](application-launcher.md) explains catalogs.

### application

```kdl
application "editor" {
    exec "PROGRAM" "ARGUMENT"
}
application "work-browser" {
    use-core "NAME"
}
```

Each application has exactly one of these commands.

| Command | Meaning |
| --- | --- |
| `exec "PROGRAM" "ARGUMENT"` | A program name or an absolute path, then up to 32 arguments of up to 4096 bytes |
| `use-core "NAME"` | An application registered in `config.kdl` |

Nothing passes through a shell. A profile may have 32 applications, and each
`exec` in a `bind` counts as one. Names that begin with `__shortcut_` are
reserved.

### window-manager

```kdl
window-manager "/path/to/program" "ARGUMENT"
```

Takes an absolute path and up to 31 arguments of up to 4096 bytes. The default
comes from `config.kdl` or your login. Options for the window manager itself go
in [`policy`](#policy) or its own files.

### shell-component

```kdl
shell-component "NAME" "ROLE" {
    executable "/path/to/program"
}
```

The name is yours to choose. It has 1 to 64 letters, digits, hyphens or
underscores. A profile may have one component of each role, and four in total. Any
program that implements a role can fill it.

| Role | What it is | Needs in [`shell`](#shell) | Also needs |
| --- | --- | --- | --- |
| `bar` | A panel | `content`, `panel` above 0 | |
| `application-launcher` | A menu of applications | `content`, `content-input` | `application-catalog` |
| `dock` | A dock | `content`, `content-input` | `application-catalog`, `reservation` |
| `edge` | A strip along one screen edge | `content`, `content-input` | `reservation`, no GPU |
| `descriptor` | A shell whose interface Sophia draws | | No other component |

Every role needs `shell { enabled #true }` and a window manager.

| Setting | Default | Meaning |
| --- | --- | --- |
| `executable "/PATH"` | required | The program |
| `config "PATH"` | none | Its private settings file, which Sophia does not interpret. An absolute path, or [one below the home directory](configuration.md#settings-below-the-home-directory) |
| `gpu "denied"` or `gpu "direct"` | `"denied"` | Direct access to the GPU |
| `reservation "EDGE" PIXELS` | none | Space at `top`, `bottom`, `left` or `right`, 1 to 512 |
| `services "NAME" "NAME"` | none | [Services](#service-provider) it may read |
| `service-actions "NAME"` | none | Services it may also control, from `volume` and `session` |
| `output "CONNECTOR"` | the primary monitor | Preferred monitor. Bar only |
| `pointer-hover BOOLEAN` | `#false` | Tell it what the pointer is over. Bar only |
| `pointer-press BOOLEAN` | `#false` | Send presses, releases and wheel steps. Bar only |
| `pointer-drag BOOLEAN` | `#false` | Send the position during a drag. Bar only |
| `transport "9p2000.L"` | `"9p2000.L"` | The only accepted value |

- Two components cannot reserve the same edge. With a dock or an edge component,
  the bar needs a reservation too.
- A launcher and a descriptor cannot have a `reservation`.
- A descriptor cannot have `services`.
- Each name in `service-actions` must also be in `services`.
- The pointer settings need `content-input #true`.

[Independent shell components](configuration.md#independent-shell-components)
explains roles, services and placement.

### service-provider

```kdl
service-provider "NAME" "SERVICE" {
    executable "/path/to/program"
}
```

The name follows the rules for a component name. Each service has one provider.

| Service | Provider | Who may read it |
| --- | --- | --- |
| `system`, `battery`, `volume`, `network` | You choose one | Components that list it |
| `session` | Built in | Components that list it |
| `theme` | Built in, needs [`theme`](#theme) | Components that list it |
| `settings` | Built in, needs the component's `config` | That component, if it lists it |

The first argument to `service-provider` names the provider. Only the
second names the service. In the current desktop profile, `service-actions`
accepts `volume` and `session` if the component also lists them in `services`.
The `power` grant in the [revision 5 contract](sophia-service-files.md#configuration)
is unavailable in desktop profiles.

### theme

```kdl
theme "/path/to/theme"
```

One file for every component that lists the `theme` service. There is no default.
Sophia does not interpret the file.

### lock-provider

```kdl
lock-provider {
    executable "/path/to/program"
}
```

The program that draws the lock screen. Without one, Sophia shows a plain cover
and unlocks in the same way. The provider never sees your password.

| Setting | Default | Meaning |
| --- | --- | --- |
| `executable "/PATH"` | required | The program |
| `config "PATH"` | none | Its private settings file. An absolute path, or [one below the home directory](configuration.md#settings-below-the-home-directory) |
| `gpu "denied"` or `gpu "direct"` | `"denied"` | Direct access to the GPU |

### wallpaper

```kdl
wallpaper "*" color="#182230"
wallpaper "DP-2" color="#142030" image="/path/to/picture" mode="fill"
```

The first argument is a [connector](#connector-names), or `"*"` for every monitor
without an entry of its own. A profile may have 16 connectors and one `"*"`.

| Property | Default | Meaning |
| --- | --- | --- |
| `color="#RRGGBB"` | required | Shown behind the image, and when the image cannot be used |
| `image="/PATH"` | none | A file path without `..`, up to 4096 bytes |
| `mode="MODE"` | `"fill"` | How the image is sized. Needs `image` |

| Mode | Result |
| --- | --- |
| `exact` | No scaling. The image must match the monitor's size in pixels |
| `fit` | The whole image is visible, with the color around it |
| `fill` | The image covers the monitor and may be cropped |
| `stretch` | The image covers the monitor and may be distorted |

`user-wallpaper BOOLEAN` is a separate setting for a profile that is not your
personal file. `#true` lets the `wallpaper` entries of your personal
`desktop.kdl` apply as well. The default is `#false`.

[Static wallpaper](configuration.md#static-wallpaper) covers image files and
memory limits.

### exclude-gpu

```kdl
exclude-gpu "pci-0000:16:00.0"
```

Keeps Sophia from using a GPU. Repeat it for up to 16 GPUs. The value is the udev
`ID_PATH`, never a device path such as `/dev/dri/card0`.
[GPU admission](configuration.md#gpu-admission-and-connector-identity) has the
details.

### control and inspection

| Setting | Default | Meaning |
| --- | --- | --- |
| `control "disabled"` or `control "host-admin"` | `"disabled"` | Let your own programs control the desktop |
| `inspection "disabled"` or `inspection "host-admin"` | `"disabled"` | Let your own programs read window manager state |

Neither includes the other. Read [host scripting
access](configuration.md#host-scripting-access) before you enable one.

### agent-access

```kdl
agent-access chord="Super+F12" {
    application "NAME"
}
```

| Property or entry | Default | Meaning |
| --- | --- | --- |
| `chord="KEYS"` | required | One key with `Super`, `Ctrl` or `Alt` that switches access on and off |
| `minutes=NUMBER` | `15` | How long access lasts, 1 to 60 |
| `quiet-seconds=NUMBER` | `2` | How long you must be idle before the agent continues, 1 to 60 |
| `reach="desktop"` | none | The whole desktop, in place of a list |
| `application "NAME"` | none | An application the agent may use, 1 to 16 of them |

Give either a list or `reach`, not both. A mistake in the values of this entry
leaves access off and does not stop the login. **Read
[agent access](configuration.md#agent-access) first. It explains what an agent
can reach.**

### passphrase

```kdl
passphrase application="NAME"
```

The application that asks for passphrases. There is no default. A mistake here
leaves the prompt off and does not stop the login. The application also needs an
entry in `config.kdl`, which
[a passphrase prompt](configuration.md#a-passphrase-prompt) describes.

## input

| Setting | Default | Meaning |
| --- | --- | --- |
| `inherit-sophia BOOLEAN` | `#true` | Take unset keyboard layout and repeat values from `config.kdl` |
| [`keyboard`](#keyboard) | none | Layout, repeat and lock keys |
| [`pointer`](#pointer) | none | Mouse and touchpad behavior |
| [`cursor`](#cursor) | none | The look of the pointer |

With `inherit-sophia #false`, unset keyboard values are the built-in ones in the
next table.

### keyboard

```kdl
keyboard {
    repeat-rate 40
    repeat-delay 660
    numlock #true
    xkb {
        layout "us"
    }
}
```

| Setting | Built-in value | Range |
| --- | --- | --- |
| `repeat-rate NUMBER` | `40` | 1 to 1000 repeats a second |
| `repeat-delay NUMBER` | `660` | 1 to 10000 milliseconds |
| `numlock BOOLEAN` | `#false` | On or off at login |
| `capslock BOOLEAN` | `#false` | On or off at login |

These settings go inside `xkb`.

| Setting | Built-in value | Length |
| --- | --- | --- |
| `rules "TEXT"` | `"evdev"` | Up to 64 bytes |
| `model "TEXT"` | `"pc105"` | Up to 64 bytes |
| `layout "TEXT"` | `"us"` | 1 to 64 bytes |
| `variant "TEXT"` | empty | Up to 64 bytes |
| `options "TEXT"` | empty | Up to 256 bytes |

### pointer

```kdl
pointer {
    natural-scroll #true
    accel-profile "flat"
}
```

| Setting | Default | Range |
| --- | --- | --- |
| `natural-scroll BOOLEAN` | the device's | |
| `touchpad-natural-scroll BOOLEAN` | follows `natural-scroll` | Overrides only pointers with tap support |
| `accel-profile "TEXT"` | the device's | `"flat"` or `"adaptive"` |
| `accel-speed NUMBER` | the device's | -1 to 1 |
| `left-handed BOOLEAN` | the device's | |
| `middle-emulation BOOLEAN` | the device's | |
| `scroll-factor NUMBER` | `1` | 0.01 to 10 |

For natural scrolling on a touchpad only, set `touchpad-natural-scroll #true`
and leave `natural-scroll` unset. This keeps other pointers at their device
defaults. The Linux backend checks libinput's tap finger count when each
pointer appears, including after login. A device reporting zero follows
the general setting even if it is a touchpad.

### cursor

```kdl
cursor {
    theme "x11-core"
    size 24
}
```

| Setting | Default | Range |
| --- | --- | --- |
| `theme "NAME"` | from `config.kdl`, built in as `"x11-core"` | 1 to 64 letters, digits, hyphens, underscores or dots |
| `size NUMBER` | from `config.kdl`, built in as `16` | 1 to 128 |
| `shake-to-find BOOLEAN` | `#false` | Enlarges the cursor when you shake the pointer |

`inherit-sophia` does not affect the cursor.

## output

| Setting | Default | Meaning |
| --- | --- | --- |
| `inherit-sophia BOOLEAN` | `#true` | Keep the current setup for whatever you leave out |
| `availability "TEXT"` | `"strict"` | `"strict"` requires every named monitor. `"adaptive"` adjusts to the ones present |
| `fallback-policy-key NUMBER` | none | The `policy-key` of a fallback monitor. Needs `"adaptive"` |
| `enable-unnamed BOOLEAN` | `#false` | Turn on every usable monitor you do not name. Needs `"adaptive"` and no `fallback-policy-key` |
| [`named`](#named) | none | One monitor, up to 16 of them |

With `inherit-sophia #false`, monitors you do not name are off and at least one
`named` entry is required. `enable-unnamed #true` lifts both rules.
[Available outputs](configuration.md#available-outputs-at-startup) explains how
adaptive setups choose a monitor.

### Connector names

A connector is the name of a monitor socket, such as `DP-1`. If two GPUs have the
same connector name, put the GPU's `ID_PATH` and a slash in front, as in
`pci-0000:03:00.0/DP-1`.

### named

```kdl
named "DP-1" {
    mode "2560x1440@120"
    scale 1.25
    position 0 0
}
```

Each entry needs at least one setting.

| Setting | Values | Meaning |
| --- | --- | --- |
| `enabled BOOLEAN` | | Use this monitor |
| `mode "TEXT"` | `"preferred"` or `"WIDTHxHEIGHT@REFRESH"` | Sizes from 1 to 16384. Refresh is required, from 1 to 1000 Hz with up to three decimals |
| `scale NUMBER` or `scale "auto"` | 0.25 to 8, up to three decimals | Size of the interface |
| `position X Y` | whole numbers from -1000000 to 1000000 | Place in the layout |
| `transform "TEXT"` | `"normal"`, `"90"`, `"180"`, `"270"`, `"flipped"`, `"flipped-90"`, `"flipped-180"`, `"flipped-270"` | Rotation and mirroring |
| `vrr NUMBER` | `0` off, `1` automatic, `2` always | Variable refresh rate |
| `focus-at-startup BOOLEAN` | `#true` on one monitor only | Start with the focus here |
| `policy-key NUMBER` | 1 to 9223372036854775807, different for each monitor | Identifies the monitor to the window manager |
| `gpu "ID_PATH"` | a udev `ID_PATH` | The GPU, as an alternative to a prefix on the connector |
| `mirror "CONNECTOR"` | 1 to 15 connectors | Show the same picture on these monitors |
| `mirror-fit "TEXT"` | `"fit"`, `"cover"` or `"exact"` | How a mirrored picture is sized. The default is `"fit"` |

A setting you leave out keeps the monitor's current value. With
`inherit-sophia #false` the values are on, the preferred mode, automatic scale,
position `0 0`, normal and VRR off.

- Monitors cannot overlap in a strict setup. Give `position` to each one when you
  use more than one without inheriting.
- A connector listed in `mirror` cannot have its own `named` entry.
- The first `mirror-fit` on an entry with `mirror` applies to all mirrors.
  [Mirrored outputs](configuration.md#mirrored-outputs) compares the choices.

## broker

```kdl
broker {
    enabled #false
}
```

Reserved for later. Only `enabled #false` is accepted. Both `enabled #true`
and `capability` are errors. You can omit the whole section.

## Names you cannot use

- `emergency-chord`, `policy-timeout`, `max-surfaces`, `max-outputs`, `renderer`,
  `scanout` and `namespace-profile` are reserved in every section, `policy`
  included.
- `shell-client` and `shell-config` were replaced by
  [`shell-component`](#shell-component).
- `gpu-memory-bytes` in `shell` was replaced by a component's `gpu`.
