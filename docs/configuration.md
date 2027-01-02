# Sophia Configuration

**Role:** normative ownership, discovery, validation, and reload contract.

Start with the [file specification](config-files.md) and
[desktop settings reference](config-settings.md). Sophia reads KDL 2.
Only the full desktop profile supports explicit top-level includes.
The core and legacy WM files each stand alone.

## Files and ownership

Most users need only `${XDG_CONFIG_HOME:-$HOME/.config}/sophia/desktop.kdl`.
The same directory may contain the advanced `config.kdl` and the legacy
`wm.kdl`. Neither is a prerequisite for editing a desktop profile.

`desktop.kdl` selects and configures the desktop through seven separate
authority sections. The [user guide](desktop-composition.md) covers component
selection, private settings, startup, and migration.

`config.kdl` belongs to the session and Engine/compositor mechanism. It owns
advanced application registrations, startup defaults, physical input source, XKB
RMLVO, repeat timing, output policy, namespace profile, external-WM launch
specification, diagnostic policy, and fallback compositor chrome plus hard
chrome limits. Cursor theme, nominal size, and semantic shape are compositor
mechanism too; they are not WM or shell rendering policy.

The compositor section accepts one bounded cursor selection:

```kdl
compositor {
    cursor theme="x11-core" size=16 shape="left_ptr"
}
```

`theme` is a 1–64 byte identifier, `size` is 1–128, and `shape` is one of the
public semantic roles (`left_ptr`, `text`, `pointer`, `move`, `wait`,
`crosshair`, or a supported resize role). The trusted session resolves the
selection once to immutable premultiplied pixels, dimensions, hotspot,
generation, and SHA-256 identity. CPU composition and the KMS cursor backend
consume that same asset; neither chooses a theme. A missing, malformed,
oversized, or over-deep Xcursor theme falls back visibly in diagnostics to the
built-in public-domain X11 core-font `left_ptr`. That built-in is the compiled
default and matches `XCreateFontCursor(XC_left_ptr)` rather than a
Sophia-specific drawing.

An X application may ask for a cursor of its own over its windows. One it
supplies as an image is shown as supplied. One it names from the standard
cursor font is a role, and the configured theme draws it: `hand2` is the
theme's `pointer`, `xterm` its `text`, and likewise `fleur`, `watch`,
`crosshair` and the two double arrows. A role the theme cannot draw leaves
the configured cursor showing. The hand is the exception, because a link has
to be told from the page around it: where the theme has no `pointer`, the
built-in `x11-core` theme included, the cursor font's own `hand2` is drawn.
The exact glyph and colours an application asked for are not reproduced, and
a cursor named by a pointer grab is not shown; the configured cursor shows
for the length of such a grab.

A desktop profile may select several registered startup identities in order:

```kdl
session {
    startup "terminal" "panel"
}
```

The list accepts 0–32 distinct names and resolves them against the effective
Session registry. That registry includes profile commands, explicit advanced
core references, retained legacy registrations, and launcher defaults. Unknown
or aliased duplicate identities are rejected. An explicit empty `startup`
suppresses both core startup and launcher fallback. Session owns executable
paths and arguments; the WM never receives or launches them. Explicit
`--session-start=ID` selections
still override configuration. `--session-start-default=ID` is a launcher fallback
used only when neither the desktop profile nor the core registry selects a
startup list. A desktop launcher can use this fallback for its terminal;
proof invocations can select startup identities explicitly.

With several startup applications, Session normally waits for the first
client's X frame before starting the others. If the first application
uses an observer recipe, it has no X endpoint and Session proceeds
immediately. An explicit startup proof still requires the frame.

### Application commands beside bindings

The selected desktop profile supports literal executable/argument vectors:

```kdl
session {
    application "terminal" { exec "kitty"; }
    application "browser" { exec "brave-origin"; }
    application "work-browser" { use-core "brave-work"; }
    terminal "terminal"
    browser "browser"
}
shortcut {
    profile "desktop"
    bind "Super+Return" "session:spawn-terminal"
    bind "Super+b" { launch "browser"; }
    bind "Super+e" { exec "thunar"; }
    bind "Super+Shift+b" { launch "work-browser"; }
}
```

`exec` accepts a PATH basename or absolute executable and up to 32 literal
arguments, each at most 4096 bytes. It performs no shell expansion; use an
explicit `sh -c` command when shell evaluation is intended. Relative executable
paths and control characters are refused. At most 32 named and inline commands
may be declared together. Application names are bounded ASCII identities;
`__shortcut_` is reserved for trusted lowering.

A named application has exactly one `exec` or `use-core` body. `launch` resolves
only a declaration in this profile. `use-core` imports the complete named core
registration, including placement metadata; it does not merge fields from an
equal-name profile registration. Legacy terminal/browser/startup references
remain supported. Explicit CLI registrations replace complete specifications
and retain precedence. The launcher's `--session-app-default=ID=EXECUTABLE`
and `--session-action-default=terminal|browser=ID` supply absent defaults without
arguments specific to an application. Proof launchers keep explicit overrides.

Trusted preparation lowers inline commands into the Session fragment and
leaves only references in the Shortcut fragment. Policy contains neither.
The shortcut router uses a reserved, generation-scoped action range; policy
registrations cannot claim that range. A queued launch retains its complete
immutable command across reloads. Successful commands without placement metadata
release launch admission after spawning; they need not create a window.

Session publishes application commands, terminal and browser selections,
bindings and wallpaper settings together when the input ledger is idle.
Command-only edits reuse the accepted policy configuration without
restarting the WM or rebuilding the output topology. A policy edit stages
immutable files and waits for a replacement WM to accept them. Failure
restores the previous launch configuration and policy paths.

Core and desktop reloads run in sequence. Session never replays startup
commands. Desktop input settings, shell grants and startup choices wait for
a new login. Eligible display changes use the output transaction.

Launch reload validates shell-dependent shortcuts against the provider capability
resolved at startup, including independent components. It does not infer shell
availability from a single process field or from newly requested providers that
will only start at the next login. Changing the terminal executable in the
desktop profile therefore needs no shell restart.

A registered session application may set `placement-class=N`, where `N` is a
nonzero opaque `u64`. For an action-launched application, the session attaches
that class only to the first newly observed surface. It never derives or sends a
title, app ID, PID, executable path, namespace, or match expression. The public
policy client may interpret the class for one admission; clients that do not
negotiate launch placement receive the exact pre-extension snapshot stream.

`wm.kdl` belongs only to a Sophia-native WM. It owns opaque action behavior,
bindings, workspace policy, native layout selection, timeout policy, and
active compositor-chrome preference. It cannot change input admission,
outputs, namespaces, executable registry entries, renderer or scanout policy,
or Engine hard limits.

No in-tree WM reads it. The obsolete IPC demo client is retired. A production
WM is selected explicitly and speaks the [WM file contract](sophia-wm-files.md)
over 9P2000.L.
The `native` and `standalone` tool profiles run no window manager at all, and
a session without one registers no shortcuts, because shortcuts are resolved
against a policy client's configuration. Those sessions end when their
application does.

Native layout selection currently accepts:

- `layout "columns"` to divide the active work area among visible nodes and
  request matching client sizes;
- `layout "natural"` to preserve each node's current opaque allocation,
  constrain it to the work area, center it, and issue no policy resize.

`natural` is useful for single-purpose and diagnostic sessions but is not tied
to an application identity. Both layouts consume the same metadata-blind node
snapshot and remain subject to Engine constraint reconciliation and atomic
admission.

An external WM does not consume `wm.kdl`; it owns its native configuration and
speaks the blind, versioned `sophia_wm_v1` protocol directly. A WM never
overrides or mutates `config.kdl`. Sophia provides no legacy-WM compatibility
profile or synthetic X11 policy environment.

Sessions use the unified desktop profile at
`${XDG_CONFIG_HOME:-$HOME/.config}/sophia/desktop.kdl`. An explicit
`--desktop-profile=/absolute/path` wins, followed by the user's Sophia file,
`/etc/sophia/desktop.kdl`, and the compiled profile. Sophia does not discover
configuration in a particular WM's private directory. An external desktop
launcher may explicitly select its own profile or provide a migration from
an older location. Discovery selects one source;
an invalid preferred source fails validation rather than selecting another.
Unlike Sophia's two
authority-local files, this source permits bounded top-level includes: depth
10, 64 files, and one MiB in aggregate, with owner/mode checks, cycle
detection, deterministic expansion, and per-value provenance.

The `policy` section transports ordered WM-owned KDL records. Sophia validates
the envelope, structural limits, and reserved Engine controls; the selected WM
owns setting names, layout names, value ranges, and duplicate-setting identities.
Repeated node names are preserved, so `view-name 1 "code"` and
`view-name 2 "web"` both reach the WM. Sophia's `policy.<node-name>` labels are
descriptive, not unique WM setting keys. Encoded record order and contents survive
staging; staged-file provenance replaces the source-file provenance on reload.

`sophia config check --desktop-profile=...` reports
`policy_validation=delegated`: success validates the envelope, not WM semantics.
Use `sophia config print-policy --desktop-profile=...` to export a policy-only
profile for the selected WM's validator. External desktop launchers can call
`sophia config check-session-profile --desktop-profile=... --default-wm=/path/to/wm --policy-checker=/path/to/adapter`
before display-manager takeover. This installed-runtime command checks the
envelope and selected executables, including every independent shell component.
It resolves each component's optional private config path without parsing its
contents. These path checks precede both validated and deferred WM policy
outcomes; they neither launch components nor authenticate artifact hashes.
The command requires exactly one of `--policy-checker` or
`--allow-deferred-policy`. The checker is an absolute executable owned by the
external integration. It receives the private policy file as its sole argument;
its exit status is the verdict and its standard streams are discarded. Sophia
gives it ten seconds, then kills its process group. Rejection or timeout refuses
the handoff and removes the staged policy. If `--default-wm` is supplied, a
different selected WM cannot use that default's checker. Choose the selected
WM's checker explicitly without that fallback, or explicitly defer validation
to activation. Packaging that requires offline policy validation must require
`policy=validated`; `policy=deferred` is not that evidence.
Runtime gives the WM only its private
Policy fragment, and the WM constructs a valid policy model before acknowledging
activation. Invalid values, duplicate WM settings, or unknown WM vocabulary keep
Sophia's graphical gate closed through the existing rejection/rollback path.
WM settings never grant renderer, scanout, input-admission, or session authority;
Sophia continues to validate the resulting proposals against Engine constraints.

The supervised WM receives `SOPHIA_WM_POLICY_CANDIDATE`, the read-only staged
policy file, and `SOPHIA_WM_POLICY_CHECKPOINT`, a WM-owned state file in a private
writable directory. When boot requires activation, Sophia also supplies
`SOPHIA_WM_POLICY_PROFILE_ACTIVATION=required`. These names apply to every WM
implementation. The checkpoint basename is `sophia-wm-policy.checkpoint`; the WM
must use the supplied path. Sophia manages the directory's lifetime and does
not interpret checkpoint contents. Desktop integrations must pair Sophia with
a WM that supports these names; compatibility with older Sophia releases is
the client's responsibility.

Policy option names and behavior are documented by each WM. Sophia preserves
these records in policy export; their interpretation belongs to that WM.

Desktop integrations construct application arguments and pass a plain
`-- session run ...` vector to Sophia's safety wrapper. Sophia retains
`prepare-controls`, `prepare-environment`, `check-host` and `check-launch`.
These commands do not start a session or acquire devices. Preparation records
use NUL-delimited fields; the wrapper loads arrays without shell evaluation
and validates the exact assembled vector before graphics takeover. Named
application recipes, proof staging and installed-release management belong to
the desktop integration.

The trusted session coordinator validates and partitions all seven desktop
authorities before constructing the graphical session. It stages owner-only
fragments with one generation and digest in the private policy runtime
directory and gives the selected WM only the policy-fragment path. The WM
cannot read or replace the shell, shortcut, session, input, output, or broker
candidates.
The trusted side now also has a pure seven-authority activation reducer ported
from Hagia's exhaustively checked lifecycle model. One generation/digest must
prepare everywhere before activation effects are emitted, and promotion waits
for every matching activation completion. A prepare or activation failure
emits generation-wide rollback while retaining the active profile. Attempted
generations advance monotonically even after rejection, so delayed completion
cannot alias a retry.
An injected startup executor boundary converts each typed effect into its
matching authority call and returns the exact typed completion message. Its
prepare, activate, and rollback handlers borrow the seven public WM startup
owners. Six authorities settle through their authority-local participant
slots; Policy settles only after the WM acknowledges the exact staged identity
over its private transport. The seam keeps filesystem or process work from
re-entering the reducer implicitly.
A synchronous startup driver now drains that boundary through the complete
prepare and activate barriers. The first failed operation cancels the
remaining phase, dispatches rollback to every authority, and retains the prior
active identity. Even when one rollback fails, every remaining rollback is
attempted and the exact unresolved recovery set is returned as an error.
The prepare barrier is also exposed as a separate typed startup driver. It
settles all seven prepare effects and returns either `Prepared` or `Rejected`
without emitting an activation effect. The existing full driver calls this same
function before requesting activation, so offline proofs and future
pre-graphical production wiring cannot drift into two implementations.
For public WM startup, Sophia invokes that prepare-only driver immediately
after staging and exact fragment admission and before display sockets, seats,
devices, or processes. The dispatcher has seven fixed authority fields that
borrow the separate policy, shell, shortcut, session, input, output, and broker
owners. Success retains the coordinator and every participant at the same
`Prepared` key with no active identity; any local failure rolls all seven slots
back and aborts startup. Before graphical construction, the launch gate then
activates the six local owners, starts the selected WM with the exact owner-only
Policy fragment, and promotes the coordinator only after its matching completion.
Timeout, disconnect, identity rejection, or local failure rolls every owner
back and leaves the graphical gate closed. There is no prepared-only
`sophia_wm_v1` production branch; the former proof switch is a compatibility
no-op.
Each authority now has one shared pure participant model behind that contract.
It admits only a strictly newer generation and a different digest, makes exact
prepare, activate, and rollback retries idempotent, restores the exact previous
identity on rollback, and rejects a same-generation digest mismatch. The last
admitted full key remains bounded participant state after cleanup so an exact
retry cannot be confused with an identity collision. Because the synchronous
driver stops preparation at the first failure but rolls every authority back,
an idle authority consumes an exact unseen rollback key as a no-state
tombstone. That prevents local reuse of a generation it was never asked to
prepare while preserving its active identity.
Shortcut candidates are prepared into bounded typed chords before staging:
at most 256 key or pointer bindings and leaders together, normalized
modifier/key identities, no duplicate chord, and no reserved chord. The
reserved chords are Ctrl-Alt-Backspace (emergency recovery) and Ctrl-Alt-F1
through F12 with any further modifiers (virtual-terminal switching, which
Sophia handles before any shortcut). The error names the reserved chord, so a
profile that bound one fails at load rather than silently switching terminals.
A key name that Sophia does not know is refused as well, and the error shows it.
Every target is explicitly authority-qualified, for example
`policy:switch-layout` or `session:close-window`. Two pointer bindings exist:
`pointer-bind "Super+left" "policy:move"` and
`pointer-bind "Super+right" "policy:resize"`. Any other is refused, and the error
names it. This preparation does not activate the candidate or grant an unavailable
capability.

Only the running window manager knows the names of its policy actions. If a
bind names one that it does not have, the login goes on without that bind. Its
chord then goes to the focused program, like any chord that is not bound. If
the action of a `leader` is unknown, the whole sequence below it is left out.
A reload with an unknown policy action is refused, and the active profile stays.
An unknown `session:` action is an error when the profile is read, at login as
well. With [host scripting access](#host-scripting-access),
`sophia msg session` shows what was left out and why the last reload was
refused. The live output of Session names them too, but a packaged login does
not keep it. The stored log keeps only how many binds were left out.

At logout Sophia asks every open window to close and waits up to five seconds
for the programs to end. A program may ask about unsaved work in that time.
Pressing the logout key again ends the wait. Whatever still runs then is ended.
The emergency exit does not wait, and neither does a shutdown or a stop from
outside the session.

The shortcut section also admits chording shapes. They are installed as
written, beside the ordinary chords:

- `bind "Super" "policy:x"` is a lone modifier tap (Shift, Ctrl, Alt or Super,
  with nothing else).
- `hold-ms=500` (100 to 5000) on a single key chord makes it the hold variant
  of that chord. The same chord without `hold-ms` is its tap variant. A hold
  variant with no tap variant is allowed; its short press is consumed and
  fires nothing, and help shows it as "(hold only)".
- `bind "Super+w k" "policy:y"` is a key sequence of two to four steps
  separated by single spaces. Escape cannot be a continuation, and no sequence
  may extend another binding.
- `leader "Super+w" "policy:hint"` names a policy action fired when a sequence
  reaches that prefix. There is at most one leader on any sequence path, and
  its action is bound to nothing else.
- `shortcut-timing tap-ms=400 sequence-ms=1000` sets the modifier-tap window
  (50 to 2000) and the sequence step timeout (200 to 10000). These values are
  the defaults.

A modifier tap arms only when no other key is down, and fires when the modifier
is released within `tap-ms` with nothing pressed in between. Any other key, a
second modifier included, or a pointer button or scroll disarms it. The
modifier itself is never consumed: clients, including X clients that grab it,
see both of its edges. A key chord with a hold variant is decided at `hold-ms`:
a release before then fires the tap variant, and the hold fires at the
threshold whether or not another event follows. A non-modifier key, pointer
button or scroll before the decision fires neither. While a sequence is
pending, every non-modifier key is consumed with its release. A completed
sequence fires its action; Escape, a key that is not a next step, a pointer
button or scroll aborts it, and `sequence-ms` without a step times it out. A
leader fires only when the WM has declared lifecycle interest in its action,
and its chord then ends with the sequence's outcome. Every decision uses
Sophia's owner clock when the event is processed, not the device's event
timestamp. Batching and owner delay can therefore make a measured interval
shorter or longer than the physical one: events processed in one batch can
measure zero apart, and there is no hard bound on how soon a timer is answered.
Events are still processed in the order they arrived.

Media keys are bound by their XKB names, alone or with modifiers:
`XF86AudioRaiseVolume`, `XF86AudioLowerVolume`, `XF86AudioMute`,
`XF86AudioMicMute`, `XF86AudioPlay`, `XF86AudioStop`, `XF86AudioNext`,
`XF86AudioPrev`, `XF86MonBrightnessUp`, `XF86MonBrightnessDown` and
`XF86ScreenSaver`. The compiled profile binds none of them. To use them, copy
these lines into the `shortcut` section of your profile:

```kdl
bind "XF86AudioRaiseVolume" { exec "wpctl" "set-volume" "-l" "1.0" "@DEFAULT_AUDIO_SINK@" "5%+"; }
bind "XF86AudioLowerVolume" { exec "wpctl" "set-volume" "@DEFAULT_AUDIO_SINK@" "5%-"; }
bind "XF86AudioMute" { exec "wpctl" "set-mute" "@DEFAULT_AUDIO_SINK@" "toggle"; }
bind "XF86AudioMicMute" { exec "wpctl" "set-mute" "@DEFAULT_AUDIO_SOURCE@" "toggle"; }
bind "XF86MonBrightnessUp" { exec "brightnessctl" "set" "5%+"; }
bind "XF86MonBrightnessDown" { exec "brightnessctl" "set" "5%-"; }
bind "XF86AudioPlay" { exec "playerctl" "play-pause"; }
bind "XF86AudioStop" { exec "playerctl" "stop"; }
bind "XF86AudioNext" { exec "playerctl" "next"; }
bind "XF86AudioPrev" { exec "playerctl" "previous"; }
bind "XF86ScreenSaver" "session:lock"
```

If a program is missing, its key does nothing. One press is one step,
unless the profile marks the bind `repeat=#true`:

```kdl
bind "XF86AudioRaiseVolume" repeat=#true { exec "wpctl" "set-volume" "-l" "1.0" "@DEFAULT_AUDIO_SINK@" "5%+"; }
```

The mark is refused on anything but the volume and brightness keys starting a
command. Holding such a key repeats its command with the profile's
`repeat-delay` and `repeat-rate`, but at most 10 steps a second whatever the
rate. A step is dropped, not saved up, while the command of the step before
still runs. The repeat stops when the key is released, a modifier changes,
another marked key is pressed, the session locks or unlocks, the seat changes
or the keyboard is removed.

While the session is locked, a bind works only if the profile marks it
`while-locked=#true`:

```kdl
bind "XF86AudioMute" while-locked=#true { exec "wpctl" "set-mute" "@DEFAULT_AUDIO_SINK@" "toggle"; }
```

The mark is refused on anything but the volume, mute, microphone and
brightness keys starting a command: with a modifier, on another key, or with
another target, the profile is invalid. Such a key is taken before the lock
program and never passed to it, its command is the one registered when the
session was locked, it gets no input, and no window of it is shown until the
person unlocks. Pressing the key again does nothing while its command still
runs. A marked microphone key can also turn the microphone on.

When a key press or modifier release selects the configured Session lock,
it takes precedence over an open application launcher or shortcut reference.
While the lock covers the desktop, Session keeps servicing existing shell
components and defers new component launches until unlock.

After an unlock the keyboard belongs to the window that had it before the lock.
A window that was shown during the lock gets it once you choose that window: by a
click, by a window manager key, or by moving the pointer into it. If the window
from before is gone, no window has the keyboard until you choose one.

The desktop profile recognizes `session:window-switcher` as a session-owned
action; it is not registered by the WM. The compiled profile enables the shell
and binds the action to `Super+P`. Core and admitted XI explicit pointer grabs
now participate in Engine's application lease arbitration, so an application
owner takes precedence over shell capture. The action is valid only in a
normal `sophia_wm_v1` session with the shell enabled.
`session.window-manager` accepts an absolute executable path and up to 31
string arguments. Shells are selected with `session.shell-component`, including
the `descriptor` role for Engine-rendered UI. These are Session-owned settings,
never WM policy. Explicit `--wm-process` selections win over the profile; the profile
wins over core `external-wm` and the launcher's `--wm-process-default`.
The old `--shell-process`, `--shell-process-default`, `--shell-transport` and
`--shell-file-profile` arguments and `session.shell-client`/`session.shell-config`
fields are refused. Update launchers to select components in the
desktop profile. Explicit WM replacement discards arguments from the
replaced selection. Shell executables are never inferred from the WM's name or
directory. An explicitly enabled shell requires a component selection in the
profile; an external desktop integration owns any defaults.

On Linux, Session creates a namespace for each protected launch. Omit the
launcher flags for ordinary profiles. Explicit `--wm-launch=namespace` and
`--service-launch=namespace` select the same defaults. Session refuses the
retired `--bubblewrap` override, including a path to an executable file.

Session launches the native shell with `--serve` in a metadata-shell
domain. It receives sanitized descriptors and opaque actions, never
application identities or raw input. A component's `config` node selects its
private file; ambient `SOPHIA_SHELL_CONFIG` cannot override it. It must name an
existing regular file, directly or through a symlink. A directory is refused;
the session mounts only that file and does not parse its contents. It never
discovers a client's private configuration by executable name. External desktop
packaging selects defaults and records component identities.

`sophia config print-effective --desktop-profile=...` shows the parsed component
and startup choices before launcher overrides. `print-component` with
`--component=window-manager` or `--component=descriptor` prints just the
profile selection (or core `external-wm` fallback), or nothing when it must
come from the launcher. These are offline
inspection commands; neither grants admission nor starts a process. Component
and startup changes apply at the next login. WM reload retains the current
process selections and never replays login applications.

`shell { panel N; }` tells the shell to request an exclusive strip of work area,
`N` pixels deep, along the bottom edge of the output it presents on. The intended
authority contract requires Session to enforce the configured depth. Absent or
zero means no reservation, which is what every profile written before the key
existed requests. A depth beyond the
`sophia_shell_v1` reservation maximum is refused when the profile is read
rather than when the shell first claims, and a panel with no enabled shell is
refused outright rather than ignored. The compiled profile makes no reservation.

Session also passes this value through `SOPHIA_SHELL_BAR_THICKNESS` as a private
hint, but treats the profile as authoritative: allocation admission refuses a
panel deeper than the configured allowance, including every nonzero panel when
the allowance is absent or zero. [The admission investigation](notes/investigations/gl2ooa99-shell-reservation-admission-ignores-the-configured-panel-depth.md)
records the repaired boundary.

On Linux, if `/etc/localtime` resolves to a name under
`/usr/share/zoneinfo`, Session gives the bar that name in
`SOPHIA_SHELL_TIME_ZONE`. For example, the value can be `America/New_York`.
The bar uses its own time zone data. A copied `/etc/localtime` file gives
no name, so the bar uses its own fallback.

The [GPU permission decision](notes/decisions/mn4mzcnf-separate-shell-presentation-from-gpu-execution-permission.md)
separates the shell's permission to show content from a component's
permission to use a GPU. Use `content #true` in `shell` and, when
needed, `gpu "direct"` inside the selected `shell-component`. GPU access
defaults to `"denied"`. A global `shell` grant of `gpu "direct"` passes
the file parser but fails Session startup. The old `gpu-memory-bytes`
form is rejected.

`content-input #true` separately admits the bounded discrete-input workflow for
presented shell targets. It defaults to false and is invalid unless `content
#true` is also set. This permission does not grant pointer coordinates, motion,
keyboard input, application identity, or an ambient toolkit input stream. Engine
selects a target from the exact native-presented content candidate, captures the
press/release sequence, and sends only the target-bound action identity. The
shell acknowledges that action and may echo its already-published opaque
indicator action; Session reports acceptance only after the WM admits the
operation. This keeps drawing, input admission, and WM authority as separate
profile and lifecycle decisions.

Direct mode exposes exactly the selected render node under its kernel
`/dev/dri/renderD<minor>` basename and binds its kernel identity to the shell
connection epoch. It also supplies a generated read-only sysfs view containing
only that render minor's bounded Linux PCI discovery facts; it does not mount
host `/sys` or the whole physical-device directory. The shell client must match
its selected GPU adapter to the granted render `dev_t`. Direct mode requires no
custom kernel or `dmem` controller. It accepts GPU
execution/availability risk without a hard aggregate VRAM guarantee. The
content ledger bounds known immutable resource and compositor-backing credit;
it does not measure every driver allocation. Native GPU acceptance remains a
separately authorized hardware test.
The [launch task](notes/plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t097)
owns that migration, device identity and actual startup evidence.

The claim rides on the shell's candidate rather than a request of its own:
Engine admits it against the realized output topology, and it reduces the work
area only when the candidate's pixels present, so the strip and the windows
that clear it commit together. Withdrawal is a later candidate that reserves
nothing, through the same path. Losing the shell connection retains the
presented claim beside the retained pixels — the work area does not grow while
nothing can present into the strip — and a reconnected shell re-claims at its
fresh epoch. The descriptor claim lives for as long as the switcher is visible.
The content path now owns independent panel allocations, resources, candidates,
work-area bands, composition and native-retirement outcomes within the same
admitted native shell. Production admission is still closed by the GPU-domain
gate, and semantic content input remains pending. The original delivery gap is
recorded in
[indicator delivery does not yet provide native panel presentation](notes/investigations/wjctvtsk-indicator-delivery-does-not-yet-provide-native-panel-presentation.md).
The desktop-profile form of `config check` runs the same typed shortcut,
session, input, and output preparation used by graphical startup; it performs
no device discovery or activation.
That preparation boundary first verifies that all seven authority candidates
match the profile's exact generation and digest, including authorities whose
payload is consumed by another process. The startup loader returns the raw
provenance-bearing profile, exact activation key, and derived bundle together,
so it does not validate and then immediately prepare the same values again.
Live-session assembly partitions that bundle once: session, input, and output
move into typed owner records backed by their authority-local slots, while the
shortcut payload is retained only until transfer to the public shortcut owner.
No consumer reparses the source profile. This is candidate selection only, not
authority activation.
An authority-local fragment loader now admits the staged format through the
same absolute-path, regular-file, one-MiB, owner, and mode checks as other
trusted configuration. It rejects symlinks, malformed or duplicate markers,
multiple/crossed authority sections, duplicate settings, and any generation or
digest that differs from the coordinator's exact activation key. The result is
the existing provenance-bearing raw candidate DTO; loading still performs no
activation.
One generic authority-local candidate slot now couples that DTO (or a prepared
typed candidate) to exactly one participant model. The slot is the sole owner
of active, previous-active, and candidate payloads; its pure prepare, activate,
and rollback functions delegate identity changes to the participant reducer.
Exact retries compare semantic payload while ignoring staging-path provenance,
but changed settings at the same key fail closed. Fragment admission or payload
rejection returns without mutating either identity or payload state.
The trusted session authority now has one deterministic preparation seam for
its effective application configuration. It parses explicit CLI application,
argument, startup, and action selections into a bounded immutable overlay,
then applies that overlay and the canonical typed session candidate to a clone
of the trusted application registry. The ordering preserves CLI superiority,
and any unknown, duplicate, ambiguous, or over-limit reference rejects the
clone without changing accepted state. This preparation is retained admission
data. The launch reload transaction uses the same preparation before publishing
the effective registry and shortcut router together.
Startup now places the canonical typed session payload in the generic
session-owned slot before deriving that effective configuration. The retained
slot is exactly `Prepared`, advertises the profile's activation key, and is
checked against the canonical bundle in tests. It is intentionally not
activated by configuration assembly.
The generic slot exposes one `with_candidate` constructor so authority owners
do not repeat `new` plus `prepare` sequencing. The public shortcut owner now
uses the same constructor, retains its typed shortcut payload in `Prepared`
state, and resolves action registrations from the slot payload instead of
bypassing participant state. Shortcut installation is still outside the global
activation barrier and is not claimed as active profile state.
Input and output now likewise have cohesive typed owner records around their
prepared slots. Keyboard/pointer overlays and output reconciliation read those
owners' candidate payloads. The transient typed bundle is discarded after
partitioning, so startup does not keep a second coordinator-owned copy.
For a public WM session, trusted startup next creates an owner-only policy
launch context before display sockets, seats, input/output setup, or process
launch. It stages the complete profile, re-admits all seven fragments through
the owner-safe loader against the exact activation key, and retains named raw
policy, shell, and broker owners plus the prepared shortcut owner. The
session, input, and output owners remain in their typed configuration records.
The prepare-only coordinator borrows those seven records, settles the complete
barrier, and stores its `Prepared` model before startup can continue. Any
failure rolls every owner back and aborts before graphical startup; dropping an
unused context removes its files and directory. Public policy launch later
consumes that exact context rather than staging again.
When native scanout is requested, startup additionally projects the already
owned DRM capabilities and reconciles the output candidate before launching a
graphical client. A second pure boundary converts the validated reconciliation
into a stable-`OutputId` activation plan carrying exact requested and rollback
states, the shared generation/digest, and optional startup focus. It rejects
capability drift between projection and planning and exposes no connector,
CRTC, property, or file-descriptor handle. This remains admission only: it
performs no atomic test, output apply, or candidate activation.
The next authority-local boundary is also present as a pure coordinator. It
emits typed test, apply, and rollback effects and accepts only completions for
the exact profile generation and digest in the expected phase. Test rejection
discards the candidate without rollback; an apply failure cannot settle until
rollback succeeds or reports a terminal recovery failure. No executor is wired
to these effects yet, so startup behavior remains unchanged.
The production public-policy session invokes this driver and the participant
transitions before graphical construction. Authority-local state may become
active while the synchronous batch is settling, but no graphical consumer is
admitted until every authority has activated the same key; failure rolls all
participants back before launch. This identity promotion does not itself apply
an output modeset or install a watched reload source.
On Linux a file-backed public-policy desktop watches the selected root
and the includes of the last accepted profile. A save requests the same
transaction as `session:reload-profile`. The owner waits for idle input and
finishes a pending core or WM change before taking another request. A
second save during WM replacement cannot take the first request's reply.
A successful publication updates the set of watched paths. If no watcher
is available, the explicit action still works.

A reload does not repeat the seven-way startup barrier. Startup components
keep their grants and initial configuration. Session publishes the approved
commands, bindings and wallpaper settings together. The
[save rules](config-files.md#what-happens-on-save) describe what a user sees.

## Host scripting access

In the desktop profile, `session { control "host-admin"; }` enables the
experimental session control socket. `control "disabled"` is the default;
other strings and non-string values are rejected. This admission setting is
startup-only, so changing it requires a new session. The CLI and inherited
environment cannot enable control.

The session needs a private, owned `XDG_RUNTIME_DIR` and Linux peer-pidfd and
namespace inspection support. If prerequisites fail, it logs control as
disabled and continues desktop startup. It exports `SOPHIA_CONTROL_SOCKET` to
host applications for `sophia msg api`, `sophia msg commands`, `sophia msg policy 'NAME'`, and
`sophia msg session restart-wm|reload-profile|logout`. `sophia msg session`
alone shows what of the desktop profile does not hold.
See [scripting](scripting.md) for the precise host trust boundary.

Session and `sophia msg` use the administrative 9P file transport. The
`current-ipc` control socket is retired: `--control-transport=current-ipc` and
`sophia msg --transport current-ipc` are refused. Naming `9p2000.L` explicitly
is still accepted and never enables a disabled control grant. See the [administrative file contract](sophia-admin-files.md)
for result retention, uncertainty and the remaining rollout gates.

Read-only WM observation is a separate startup permission:
`session { inspection "host-admin"; }`. It defaults to `"disabled"` and does
not follow the control setting. It uses the same verified host-domain audience
with its own socket and sanitized records. Host applications receive
`SOPHIA_WM_INSPECT_SOCKET` for `sophia inspect wm status`, `snapshot` or `watch`;
inherited values cannot enable or redirect Session's service. Changing this
permission requires a new Session. See [WM inspection](sophia-wm-inspection.md)
for disclosure, reader limits and loss/revocation behavior.

## Agent access

One agent can use listed applications, or the whole desktop, while the person has switched access on. Add the
entry to the `session` block of the desktop profile, beside `control "host-admin"`:

```kdl
session {
    control "host-admin"
    agent-access chord="Super+F12" minutes=15 {
        application "colour"
    }
}
```

- `chord` is one key with Super, Ctrl or Alt. It switches access on, and off again.
  Pause also ends it. The chord must not be bound to anything else, and none of its
  modifiers may be bound alone.
- `minutes` is 1 to 60, by default 15. Then access ends by itself.
- `quiet-seconds` is 1 to 60, by default 2. The agent pauses while you use the desktop, and until
  you have done nothing for this long. The chord counts as well, so each access begins with
  such a pause.
- `application` names 1 to 16 registered applications. Each needs a recipe
  with `profile="native"` in the core config, and that recipe must start nothing that
  is not listed here.
- `reach="desktop"` takes the place of the list. See [the whole desktop](#the-whole-desktop).

Access is off without the entry, and off after each login. A wrong entry leaves it off, and the
session log gives the reason in one word after `sophia_agent schema=1 unavailable`. Session reads
the entry at login only. A reload that changes the program or arguments of a listed
application ends access until the next login.

The agent runs [`sophia agent`](scripting.md#an-agents-input). Read
[what it can reach](sophia-operator-security.md#access-by-key-chord) before you list an
application.

### The whole desktop

```kdl
agent-access chord="Super+F12" minutes=15 reach="desktop"
```

With this entry the same chord lets the agent use every native window, start every
application that was registered at login, name the window manager's actions, close a
native window, and take a picture of a screen. That includes terminals. **Who can type into a terminal can do what your
account can do.** An application that Session starts
without a recipe has the rights of your account, also to capture or send input. An agent
cannot start one whose recipe has `capture-output`, since its picture could show a window
that is kept from the agent. An `application` beside
`reach` is refused, because it would look like a limit.

**With a working [`passphrase`](#a-passphrase-prompt) entry in the same config, `reach="desktop"`
also covers X windows**, such as browsers and X terminals. The agent then sees their main windows,
each as `x11`, but no dialogs or menus. It can type into and click in the one that has the focus, and
close each by its name. A click cannot reach an open menu, so an agent works menus with keys. While a dialog has the focus, no window in the list has it, and input
is answered `not focused or not shown`. Without that entry the usual prompt of gpg-agent is an X window like any
other, so the agent sees no X window, and `sophia msg agent` says so. A change of the entry needs a
new login.

**Session checks its own entry, not what gpg-agent starts.** If gpg-agent still starts another
pinentry, that prompt is an ordinary X window, and the agent can type into it. See which one it is:

```sh
grep pinentry-program "$(gpgconf --list-dirs homedir)/gpg-agent.conf"
```

The line must name a program that runs `sophia passphrase`, like the script
[below](#a-passphrase-prompt). Without such a line gpg-agent starts the usual one. After a change,
run `gpg-connect-agent reloadagent /bye`.

Keep a passphrase prompt or a signing tool out with a mark on its recipe in the core config:

```kdl
recipe "prompt" profile="native" agent-access="never"
recipe "x-prompt" profile="confined-x" group=7 agent-access="never"
```

Its windows do not exist for the agent, which can neither start nor close it. While one of them
has the focus, the agent cannot name an action or start anything. While one is on any screen,
there is no picture. The mark is refused on `shared-x` and `observer`. It covers what Session
starts with that recipe, so give the program no second name with another one. A listed
application whose recipe has the mark leaves access off. A change of the mark needs a new login.

For an X program the mark covers its whole group, because programs of one group can read each
other's windows and keys. Every recipe with that group therefore needs the mark. The group
takes no `request`, `publish` or `developer-launch`, and no `--confined-application`,
`--admit-xtest`, clipboard or drag-and-drop rule may name it. So **you cannot paste into such a
window**. Sophia does not start with a config that breaks one of these rules.

A prompt that another program starts has no mark, because Session did not start it. For the
passphrases of gpg-agent, use [a passphrase prompt](#a-passphrase-prompt).

An application that is new or changed after a reload cannot be started by the agent until the
next login. Access goes on. Read [the limits](sophia-operator-security.md#the-whole-desktop)
before you use this.

### A passphrase prompt

gpg-agent starts a program of its own to ask for a passphrase. `sophia passphrase` takes that
place and lets Session start the prompt, so that it has the mark. Name a registered application
in the desktop profile:

```kdl
session {
    application "pinentry" { exec "/usr/local/bin/pinentry-program"; }
    passphrase application="pinentry"
}
```

Its recipe in the core config must be `confined-x` with `agent-access="never"`:

```kdl
session {
    namespace-policy {
        recipe "prompt" profile="confined-x" group=7 agent-access="never"
        application "registered:pinentry" recipe="prompt"
    }
}
```

The program must speak the protocol of pinentry on stdin and stdout, and must open an X window
without a GPU. Install it as root, since any program of your account can replace one in your home
directory. Session reads the entry at login only. A wrong entry leaves the prompt off, and the
session log gives the reason in one word after `sophia_passphrase schema=1 unavailable`.

There is one prompt at a time, and none while the screen is locked: a signature that needs a
passphrase then fails. `sophia passphrase` ignores its arguments and never asks in a terminal. It
fails unless exactly one login of yours offers a prompt.

If the session log says `sophia_passphrase schema=1 failed`, the login has lost its prompt, for
example because the system was briefly out of file descriptors. It has none until you log in again.

This works on Linux only, like the sandbox that the prompt runs in.

To keep the prompt in the terminal for SSH, give gpg-agent a script of your own as
`pinentry-program` in `gpg-agent.conf`:

```sh
#!/bin/sh
case "${PINENTRY_USER_DATA-}" in
    tty) exec /usr/bin/pinentry-curses "$@" ;;
    *) exec /usr/local/bin/sophia passphrase ;;
esac
```

Use the full path of your own `sophia` there. Set `PINENTRY_USER_DATA=tty` in the shells of SSH logins, and `PINENTRY_USER_DATA=desktop` for the
desktop login, before Sophia starts. **A prompt in a terminal is not protected.** Set both values:
a program without the variable gets the value that gpg-agent itself was started with. If that was
an SSH shell, the desktop would get the terminal prompt. Clients of gpg-agent's ssh-agent socket
normally send no value, so they always get the one that gpg-agent was started with.

Read [what this protects](sophia-operator-security.md#a-passphrase-prompt) before you rely on it.

## Discovery

The following rules cover the core and legacy WM domains. For the full
desktop profile see [files and selection](config-files.md#files-and-selection).

Each domain resolves exactly one source at startup:

1. an explicit absolute `--config=PATH` or `--wm-config=PATH`;
2. the corresponding XDG user file;
3. `/etc/sophia/config.kdl` or `/etc/sophia/wm.kdl`;
4. the compiled default.

Sophia does not rediscover a different source during reload. Deleting,
renaming, or making the resolved file unreadable retains the last-known-good
snapshot. Recreating that same path makes it eligible again.

File-backed configuration must be an absolute, regular file no larger than
one MiB. On Unix it must be owned by the effective user or root and must not be
group- or world-writable.

## Validation and transactions

The core and legacy WM files require `schema 2`. Schema 1 chrome syntax is rejected with a
targeted migration diagnostic. Parsers reject unknown nodes and properties,
duplicate singleton nodes and properties, type annotations, invalid IDs,
unbounded strings or vectors, invalid cross-references, unsafe paths, and the
reserved Ctrl-Alt-Backspace emergency chord. A SHA-256 digest identifies the
exact accepted bytes.

Reload watches the resolved parent directory, so atomic editor replacement is
supported. Events are quiet-debounced for 100 ms and forced after one second
of continuous change. Parsing and validation produce an immutable candidate
before any live state changes.

Core reload is whole-file atomic:

- application registry changes affect later launches;
- repeat timing applies only after the shortcut/key ledger is idle;
- fallback chrome and diagnostics apply live;
- `diagnostics application-stderr=#true` defaults on for recorded daily sessions.
  Disabling stops retention on existing application pipes while continuing to
  drain them; re-enabling captures only later launches. See the private storage,
  inspection and export limits in the niltempus operator guide.
- input source, XKB, outputs, namespace, cursor asset, and external-WM launch
  changes mark the entire candidate `pending_restart`;
- a pending-restart candidate does not partially apply its otherwise-live
  fields.

Application reload preparation uses the retained CLI overlay and the active
desktop session selections. A prepared profile is eligible only before a
session profile has activated; a staged replacement never supersedes active
selections. The candidate core snapshot, resolved launch table and local command router
publish together. Core and desktop launch preparations cannot overlap. An invalid resolved reference rejects the reload while preserving the
active snapshot, launch table, and any earlier pending-restart candidate.
Reload never replays startup applications.

The active native WM chrome preference wins while that WM is healthy. Engine
still validates its geometry and renders/damages the chrome. An external WM
does not advertise chrome-policy ownership, so it uses `config.kdl`. A failed
or restarting WM retains the last complete visual chrome and geometry until a
replacement policy can relayout atomically.

### Without a window manager

Session restarts a window manager that ends: at once, then after 0.5 and after
1 second. If it fails again within a minute of its last accepted configuration,
Session stops. Before the first committed layout that ends the login, with the
reason. Afterwards the desktop stays: windows keep their place, typing goes to
the focused one, and the session lock works. Programs still start; their windows
get a place when a window manager runs again.

Until then the `restart-wm` and `logout` keys of the last accepted profile still
work, and so do `sophia msg session restart-wm` and `logout`. All other keys that
the window manager handles do nothing. `sophia msg session` says since when none
runs and why. Someone who has bound neither key and has not enabled the control
socket has no way to bring it back from within the session. Bind both.

### Available outputs at startup

Output profiles default to `availability "strict"`: every named connector must
exist, and enabled connectors must be connected. Proof profiles retain those
requirements. A desktop can instead tolerate absent saved monitors:

```kdl
output {
  availability "adaptive"
  fallback-policy-key 1
  inherit-sophia #false
  named "DP-1" {
    policy-key 1
    mode "2560x1440@120"
    enabled #true
    focus-at-startup #true
  }
  named "HDMI-A-2" { enabled #false; }
}
```

Adaptive reconciliation skips unavailable named outputs and treats an incomplete
mirror group as unavailable as a whole. Unsupported mode, scale, transform and
VRR preferences use safe settings without changing the saved profile. Safe modes
come from the advertised list: preferred first, otherwise nearest 60 Hz, then
largest pixel area with deterministic ties. Scale falls back to a supported
automatic value, transform to normal, and VRR to disabled. Overlapping adaptive
placements are packed into a deterministic row.

If no output remains enabled, reconciliation retains an eligible existing
fallback or selects a usable, unnamed connector in bytewise identity order,
excluding mirror members. The fallback uses the safe mode, automatic scale,
normal transform and disabled VRR at `(0, 0)`, and receives startup focus.
It does not copy another monitor's mode or scale.
Named disabled outputs stay excluded even when absent. With adaptive behavior,
`inherit-sophia #false` disables unnamed outputs ordinarily but permits this
last-output fallback; name a connector with `enabled #false` to exclude it.

The optional `fallback-policy-key` assigns an explicit WM workspace affinity
to that fallback. Only one enabled logical output owns the key: a returning
preferred connector restores its configured claim through the same topology
publication. Reload cannot redefine the configured affinity. Without the setting,
fallback does not invent a key. Changing availability, inheritance, configured
policy keys, the fallback key, explicit exclusions or mirror membership requires
a new session.

To use whatever monitors are present, ask for the ones you do not name:

```kdl
output {
  availability "adaptive"
  inherit-sophia #false
  enable-unnamed #true
}
```

Each connected monitor with an advertised mode gets its safe mode, automatic
scale, normal transform and disabled VRR. An inherited state does not change
this. Unnamed monitors form a row in connector-name order to the right of the
enabled named outputs, so configured positions are kept. Named outputs, including
those with `enabled #false`, and mirror members are never lit this way.
`enable-unnamed` defaults to false, requires adaptive availability and refuses a
`fallback-policy-key`, because no connector remains for a fallback. Changing it
requires a new session. Admission of a GPU or connector stays with the host
inventory; this setting does not add devices to it. With `enable-unnamed`
on, the Linux host checks the admitted card for a matching render node
at startup, reload and each display change. It skips a card without one
and reports `reason=no_render_sibling`. A connected monitor on such a card
can therefore remain dark even when other monitors work.

On Linux, an adaptive desktop follows the lid state reported by
logind. With the lid closed and an external screen available, Session
tries the layout without the laptop panels (eDP, LVDS or DSI). It
keeps the ordinary choice if that would leave no usable screen.
Opening the lid, unplugging the monitor or losing the lid signal
restores the ordinary profile choice. A hardware refusal can still
bring back the panel. Strict profiles keep their configured layout.
The host decides whether closing the lid suspends the laptop and
where to show the login prompt.

With no eligible output, adaptive startup waits before launching the WM and
applications. Host-admin control can still request logout. Probe retries after
a notice are bounded; a new topology or seat event starts another attempt.
Invalid profiles still refuse. Startup resolves admitted connectors before
constructing renderers, so excluded outputs cannot consume the selected heads'
CRTCs or planes.

At login the monitors have 10 seconds together to get their first pictures. A
monitor that takes longer is left out, and the login goes on with the others and
their own settings, for `strict` and `adaptive` alike. A plug event, a seat return
or a changed profile brings it back. If no other monitor is left, an `adaptive` login goes on without a
picture and waits, as it does without a cable. One path still ends it: a monitor that never reports while the login's own monitor change is unfinished. A `strict` one ends then, and its failure
record says `first_picture_timeout`. So does any login if the renderer of the silent
monitor does not end within a few seconds after that. When a running session
rebuilds its monitors, the limit is 2 seconds. A monitor whose last picture is still
unreported at a rebuild or a console switch is left out as well. A session lock covers the monitors that work, and they
decide when the session counts as locked. The record then says `silent_uncovered` with the
number of silent monitors that may still show something other than the cover. Those get
the cover with their first new picture. `sophia msg session` names the monitor.

In a running session, a monitor whose picture is not on the screen after 10 seconds is
left out in the same way; until then input, the lock and the other monitors go on.
If it was the last one, the session goes on without a picture. The late picture itself then
brings the monitor back, as a plug event does.

Before the monitors are set up again, Sophia waits for the pictures it still has on the way.
The owner loop goes on meanwhile, so the lock, programs and `sophia msg` answer. If a
picture is more than half a second late, the other monitors keep drawing until it is there, for
10 seconds at most. For a changed profile and a silent monitor, input goes on until the
drawing stops; a plug event takes it at once. The new monitors then have up to 2 seconds
for their first pictures, and these still hold everything up. The session ends with `page_flip_hard_stall`
if a monitor change is still being applied, or if the silent monitor
cannot be left behind.

Runtime hotplug, seat return and recovery use the same resolution. With no usable
head, Session keeps applications, WM state, retained images and lock cover while
waiting. After the initial 250/1,000/4,000 ms settling series, it probes admitted
devices every five seconds while the seat is active. This lets a GPU that
suspended with no active display detect a return without a hotplug event.
Waiting probes have a separate cadence counter and do not spend the finite
refusal allowance. This also covers strict profiles waiting for required
connectors; their settings and startup/reload refusal rules remain strict.
Probe/seat failures are unknown availability and use the same slow cadence;
they neither spend the activation allowance nor count as a monitor returning.
Waiting or repeated probe-failure records stop
after the short series and the first slow probe; notices restart the series,
and a changed outcome gets a record without resetting cadence.
While no monitor is there, only the keys for the lock, logout and a console switch
work, and the emergency chord. Nobody would see what the others do, so they are dropped.
Keys typed while monitors are set up again are dropped as well. Once input is back, the
login's log says so: `status=inputs_dropped`, with the number of refused shortcuts and
clicks in `count`, and `typing=true` if anything was typed. It never says how many keys that
were, and records nothing of what happens while the session is locked.
The five-second interval favors return latency; with a matching GPU
autosuspend delay it may keep an unplugged GPU awake.
Returning hardware restores saved preferences; an eligible surviving
active output keeps focus. Geometry and realized keys publish only for the
current replacement and after its presentation and policy barriers. Settings
reloads that would leave a viable desktop waiting are declined; reloads during
a rebuild are folded into its next resolution.

Runtime topology notices quarantine input immediately and coalesce for up to
250 ms before rebuilding. Later notices cannot extend that window indefinitely.
Runtime refusals retry after 250, 1,000 and 4,000 ms, then wait for a new topology,
seat or profile event. An adaptive refusal selects conservative settings for
the remaining retries: one complete logical output group, an advertised timing
nearest 60 Hz, unit scale, normal transform and VRR off. Strict retries keep
the requested settings. A transition from unavailable outputs to an activation
attempt starts a fresh refusal allowance; successive constructed replacements
cannot replenish it unless resume succeeds. Validation supplies its own
per-head primary-plane framebuffer in TEST_ONLY with ALLOW_MODESET, releases
resources on the allocating card, and retains the kernel errno (including
EAGAIN/EBUSY as Busy). Startup retains its separate allowance of one conservative
attempt. In-place settings changes retain the working rollback target. Ownership failures,
including renderer retirement exceeding its existing two-second bound, remain
terminal. Device-free checks establish these state transitions; native pixels,
retained-image continuity and attended acceptance remain separate qualification.

### GPU admission and connector identity

Session can exclude a GPU by its exact udev `ID_PATH`:

```kdl
session {
  exclude-gpu "pci-0000:16:00.0"
}
```

Exclusions narrow the existing seat boundary. They apply before opening KMS or
render nodes, including image import, application render-device export and shell
GPU grants. They tolerate absent hardware and survive card-node renumbering;
device paths and wildcards are refused. Changing this set requires a new session.
Disabling an output does not exclude its GPU.

When two admitted GPUs expose the same connector name, qualify the named output:

```kdl
output {
  named "DP-1" {
    gpu "pci-0000:03:00.0"
    enabled #true
  }
}
```

Bare names must resolve uniquely. The equivalent selector
`"pci-0000:03:00.0/DP-1"` also works in named outputs and mirror member lists.
Discovery and opening revalidate the admitted GPU and seat identities; a changed
identity refuses the operation.

### Mirrored outputs

A named desktop output may list physical mirror members and choose how its one
logical scene maps to unequal native modes:

```kdl
output {
  named "DP-1" {
    mode "2560x1440@60"
    mirror "DP-2"
    mirror-fit "fit"
  }
}
```

`mirror-fit` accepts `fit`, `cover`, or `exact`. `fit` is the default and keeps
the complete logical scene visible with explicit bars when aspect ratios differ.
`cover` fills the head and clips overflow. `exact` performs no scaling and
centres the logical scene, clipping it when necessary. Configuration owns this
operator choice; the target architecture has Engine normalize it and derive one
immutable transform per head, while the backend only executes those plans. The
current backend projection is transitional and must not become a second layout
authority.

Chrome has two explicit roles. A focus ring is painted only for the focused
managed surface. A frame may be painted for every managed surface with
focused and unfocused colors. Engine reserves one stable clearance equal to
the maximum enabled width, then derives client content geometry by insetting
the WM's outer allocation. Focus and color changes repaint without resizing.
A clearance change is prepared through the ordinary atomic resize path; the
old complete style and client geometry remain visible until every matching
client buffer is ready.

The prepared desktop profile carries one generation and bounded
focus-ring/frame policy. Shortcut and policy authorities prepare that
generation before activation; Engine swaps the immutable chrome and shortcut
state only with the coordinated profile activation. Public policy snapshots
then carry the active configuration without a private reload frame or
Engine-owned workspace reducer.

## Commands

See [editor integration](config-files.md#checks-and-editor-integration)
for the source-preserving `sophia config edit` filter. Validate the
discovered files without starting a graphical session.

```sh
cargo run --offline -q -p sophia-cli -- config check
cargo run --offline -q -p sophia-cli -- config check --wm
cargo run --offline -q -p sophia-cli -- config check \
    --desktop-profile=/absolute/path/to/sophia/desktop.kdl
```

Inspect the parsed, default-expanded snapshots:

```sh
cargo run --offline -q -p sophia-cli -- config print-effective
cargo run --offline -q -p sophia-cli -- config print-effective --wm
```

Use `--config=/absolute/path` for the core domain and
`--wm-config=/absolute/path --wm` for the native-WM domain. The example files
are [config.kdl](../examples/config.kdl) and [wm.kdl](../examples/wm.kdl).

## Desktop assembly and reload

Named desktop launch, packaging and reload recipes live in niltempus. Sophia
accepts explicit component commands and profiles; a desktop owns its policy
checker, application defaults and operator workflow.

## Application catalogs

### Client launch adapters

`sophia client-launch` adapts a registered client's command line before replacing
itself with that client. The Chromium adapter queries the current local X display
using its MIT cookie, opens the default DRI3 device, and resolves its DRM render
node by kernel identity. It verifies the reopened node before supplying
`--render-node-override`. Discovery has a one-second deadline; missing authority,
DRI3, device evidence, or ambiguous device identity refuses the launch. It does
not select a GPU by enumeration order or vendor name.

```sh
sophia client-launch --adapter=chromium --argv-style=direct -- /path/to/brave
sophia client-launch --adapter=chromium --argv-style=wrapper -- brave-origin --
```

`wrapper` is for Go-style launchers that **consume** their first `--` before
executing the browser. Launcher options precede that separator; browser options
follow it. The adapter inserts its switch before any browser-owned `--`, preserves
explicit `--render-node-override=PATH` and `--hardware-video-device-path=PATH`, and
refuses conflicting physical-device selections. The switches require `=PATH`;
duplicates and empty values are refused. Paths and arguments are passed directly
to `exec`, without a shell. Discovery descriptors close before exec, which
preserves the launch PID and process group.

Add `--check-only` before the command separator to report the selected render
node and adaptation status without launching anything. Diagnostics omit browser
arguments, URLs and authentication data. Device verification applies at launch;
the adapter cannot preserve a device through later hot-unplug or redirect a
browser instance that was already running.

Register the helper as the application's executable to use it from both a
desktop-profile binding and a registered catalog entry. For example, replacing
the existing Brave registration (adjust absolute paths for the installation):

```kdl
application "brave-origin" id=5 executable="/usr/local/bin/sophia" {
    arg "client-launch"
    arg "--adapter=chromium"
    arg "--argv-style=wrapper"
    arg "--"
    arg "/home/you/.local/bin/brave-origin"
    arg "--"
}
```

Add `application "brave-origin"` to the selected `application-catalog` to expose
that registration there. Install a binary supporting the helper **before**
activating this recipe. It preserves the wrapper's normal update behavior.
Unregistered desktop entries and arbitrary terminal commands retain their own
launch recipes. This adapter belongs to the CLI; Engine, the renderer, the blind
WM and the X11 contract contain no Chromium-specific device policy.

### Catalog selection

Core `session` blocks may define named `application-catalog` records with an
explicit `launch-policy="trusted-host"`, approved absolute source directories,
registered application names and an optional terminal adapter. Desktop profiles
select a catalog by name and bind `session:application-launcher`. Catalog policy
and selection take effect at the next login. See
[application launcher](application-launcher.md) for the complete configuration.

For registered applications, Session also accepts `--confined-group=7` and
`--confined-application=APP_ID:7`. The mapping applies to that registration's
catalog, shortcut and secondary startup launches. It requires a normal session
and membership in the selected catalog, and refuses the primary startup app and
catalog terminal. Scanned desktop entries are not mapped by executable. See
[confined application groups](namespaces-and-portals.md#configuring-confined-application-groups)
for limits and the socket and cookie contract.

### Workspace policy

Workspace numbering, layout keys and migration rules belong to the window
manager. The niltempus documentation describes its selected WM policy. Sophia
validates the resulting protocol proposals without selecting that policy.

### Static wallpaper

Use the `session` block of your desktop profile. A login that selects its
own profile can enable `user-wallpaper #true`. In that case Session reads
only direct wallpaper settings in your personal `desktop.kdl`. It ignores
other personal sections and includes. Each output independently tries
your rules before the package's rules. With no personal match, the
package keeps control of that output. See [packaged desktops](config-files.md#packaged-desktops).

Set a default colour and override it for individual connectors.
This example gives the main monitor an image, the second monitor a
solid colour and every other output the default.

```kdl
session {
    wallpaper "*" color="#182230"
    wallpaper "DP-2" color="#142030" image="/home/ada/Pictures/coast.png" mode="fit"
    wallpaper "pci-0000:16:00.0/HDMI-A-2" color="#30241A"
}
```

Each entry requires a `#RRGGBB` colour. The profile can name up to 16
connectors and one `*`. Repeated selectors or properties are errors.
Session tries the GPU-qualified name, the bare connector name, then
`*`. A bare name may match connectors on several GPUs. A mirror group
uses its primary head and shares one image. An unmatched output keeps
the usual desktop background.

For an image, use an absolute path without `..` to a readable regular
file. The file itself cannot be a symbolic link. Parent directories
may be links. The loader identifies the format by content. It accepts PNG,
JPEG, WebP, plain SVG and binary PPM (P6). For P6 use a header of at
most 4096 bytes, a maximum sample value of 255 and one RGB raster with
no trailing bytes. The profile validator checks the setting. The running
desktop opens and decodes the image.

An image defaults to `mode="fill"`. It keeps its aspect ratio and crops
around the centre. `fit` shows the whole picture, centred, with the chosen
colour in any margins. Both can enlarge or shrink it. `stretch` fills both
dimensions independently. `exact` requires the output pixel dimensions
before desktop scaling. A colour alone takes no mode. Transparent areas
show the chosen colour.

The file limit is 36 MiB, or 2 MiB for SVG. Raster dimensions are at
most 16,384 pixels per side and 16,777,216 pixels in total. A decoded
source can use at most 64 MiB of sample storage. The SVG reader accepts
static shapes, paths, gradients and simple clipping. Convert text to
paths. For filters, masks, patterns, embedded pictures or compressed
SVG, export a PNG first. Fonts, network resources and external files
are never fetched. The reader also limits document complexity.

The normal native session draws the colour first and loads one image
at a time in the background. Use a local file. A stalled filesystem
read can delay all later loads until it returns. Input and presentation
continue. An unavailable image leaves the colour in place and Session
logs `sophia_wallpaper` with the output and reason.

Replace a file at the same path and request `session:reload-profile`
to reread it. Session does not watch the file. A refused or deferred
profile leaves the current selection alone. Removing a rule restores
the next matching rule or clears the wallpaper. A reread of the same
setting keeps the previous picture on failure if both copies fit.

Session budgets 44 MiB for installed wallpaper pixels across all outputs
and their retiring frames. Decoder input, temporary layers and scratch
storage are separate. It sets aside 4096 bytes for solid colours.
Each image needs four bytes per pixel. A 2560 × 1440 image and a
1920 × 1080 image fit with both replacements. A 3840 × 2160 image
fits alone. On reload its colour shows until the old frame releases
the pixels. If that read fails the colour remains. A 3840 × 2160
image and a 2560 × 1440 image cannot both fit, and a single
5120 × 2880 image exceeds the limit. An output that cannot fit keeps
its colour and can retry when the profile or output layout changes.

Wallpaper sits below windows, takes no input and reserves no space.
The lock cover hides it. Configuring it requires no extra shell grant.

### Settings below the home directory

A profile shared by several users can name a private settings file with `~/`:

```kdl
shell-component "panel" "bar" {
    executable "/opt/desktop/bar"
    config "~/.config/bar/settings"
}
```

This works for `config` in `shell-component` and `lock-provider`. `~/` is the
absolute `HOME` of the user running Session. `~name` and `..` are refused, and
`executable` still requires an absolute path. The file is optional: when
nothing is there, the component starts without a `config`. A directory, a broken
symbolic link or an unreadable path is still an error. An absolute `config` must
exist.

### Independent shell components

An Engine-rendered descriptor client is selected explicitly:

```kdl
shell { enabled #true; panel 32; }
session {
    shell-component "metadata" "descriptor" {
        executable "/absolute/path/to/descriptor-client"
        config "/absolute/path/to/client.kdl"
    }
    startup
}
```

The descriptor role always uses 9P2000.L; `current-ipc` is refused. Its private
configuration comes only from this component. It uses the descriptor
presentation owner, which retains work-area claims until the matching visual
commit. The `panel` setting bounds the client's reservation; a component
`reservation` node is refused. Content and discrete input remain separate
explicit grants (`content #true` and `content-input #true`); any GPU permission
must be declared on the component. Descriptor authority is exclusive with the
bar, dock, edge and native-launcher component inventory, as it was with the old
single-shell selection. It requires a normal session with a Sophia WM.
Legacy shell command-line selections cannot override this component.

A component reads host facts, such as processor use, only when it names a
service that a configured provider supplies:

```kdl
session {
    service-provider "host-facts" "system" {
        executable "/absolute/path/to/provider"
    }
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar-client"
        services "system"
    }
}
```

The services are `system`, `battery`, `volume` and `network`. Each has its own provider, and
a component may name several. [Service files](sophia-service-files.md#configuration)
lists the errors that refuse a profile. Sophia ships no provider.

Session also supplies `session` itself, with no provider. A bar that names it in
both `services` and `service-actions` can lock the session or ask to log out.
Naming `power` is still a configuration error, because nothing serves it yet.
Only shell components may name `session`.

Session also supplies `theme` and `settings`, which let components follow a file
without a relaunch:

```kdl
session {
    theme "/absolute/path/to/theme"
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar-client"
        config "/absolute/path/to/panel/settings"
        services "theme" "settings"
    }
}
```

Every component that names `theme` gets the same file. `settings` gives a
component its own `config` file and nobody else's. Sophia doesn't read either
format, so check which one your components expect. Each file may hold up to
65,536 bytes.

On Linux a saved change arrives by itself. On other hosts, and after you edit a
file that the path only links to, run `reload-profile`. If a file goes missing or
can't be used, components keep the last good version and the session log says why
in a `sophia_service_content` line. While the screen is locked, a change waits
for the unlock.

Keep both files on a local disk. Session reads them itself, so a slow network disk
can freeze the desktop while it answers.

Session asks before it logs out. The question appears above everything else, and
an answer counts only while every screen shows it. A key or button answers when
it is released, and only if it was pressed after the question opened. **Only a
device that the host reports as hardware can choose or confirm.** A virtual
device, or one of unknown origin, can only cancel. That includes the virtio
keyboard and mouse of a virtual machine, where the log out shortcut still works.

Reading `volume` shows a component the names of your sound devices, and a name
can include a person's, such as "Alex's headphones". Changing the volume needs a
second permission:

```kdl
shell-component "panel" "bar" {
    executable "/absolute/path/to/bar-client"
    services "volume"
    service-actions "volume"
}
```

The component can then set the level, mute, and choose the default speaker or
microphone while the screen is unlocked. Session does not check that a click
caused it.

Reading `network` shows a component whether the computer is connected, by wire or
Wi-Fi, and how fast data moves. That can suggest what someone is doing. It never
shows addresses or the name of a network. Only Linux can start its provider
so far.

A desktop may select a bar and an application launcher independently:

```kdl
shell { enabled #true; content #true; content-input #true; panel 24; gpu "denied"; }
session {
    shell-component "panel" "bar" {
        executable "/absolute/path/to/bar-client"
        config "/absolute/path/to/bar-client.kdl"
        gpu "direct"
    }
    shell-component "menu" "application-launcher" {
        executable "/absolute/path/to/launcher-client"
        gpu "denied"
    }
    application-catalog "installed"
    startup
}
```

The core config must explicitly define the selected application catalog and its
launch policy. Key bindings remain in the WM profile; for example,
`bind "Super+Space" "session:application-launcher"` belongs inside its existing
`shortcut` section. This selection requires normal session mode and a Sophia WM.
A bar requires positive panel allowance; a launcher requires content input and a
known catalog. Launcher-only selection has no panel reservation. GPU permission
is per component; the global `gpu "direct"` mode is refused here. Legacy shell
selection arguments are refused;
ambient `SOPHIA_SHELL_CONFIG` is not inherited by explicitly selected components.

A revision 19 or 20 pull bar serves one logical output. To prefer a monitor,
name its connector in the bar's entry.

```kdl
shell-component "panel" "bar" {
    executable "/absolute/path/to/bar-client"
    output "DP-2"
}
```

Session uses the committed primary when the profile omits `output` or the
named connector is absent. If a name matches two different logical outputs,
the attempt fails. Qualify it with the
[GPU identity](#gpu-admission-and-connector-identity), for example
`output "pci-0000:03:00.0/DP-2"`. Members of a mirror group share one
logical output. Session keeps connector names private.

Only the selected output reserves space. The bar stays there even if focus
moves, the primary changes or a preferred connector returns. Losing the
selected output ends that launch. The next launch selects again.

A bar without a preference can use a sole output immediately. With a
preference, Session waits for the committed layout even if only one output
is available. If placement is still unknown after five seconds, the attempt
ends and the usual restart delay applies. Only a bar accepts the setting.
It affects the pull path alone.

The older wire descriptions of [focused labels](sophia-shell-files.md#focused-window-labels-normative)
and the [workspace wheel](sophia-shell-files.md#workspace-wheel-normative)
do not add settings to this profile. The current parser rejects
`focused-label` and `workspace-wheel`. Use only the
[component settings](config-settings.md#shell-component) supported by
the selected desktop.

A bar at the draft shell revision 20 can be allowed to receive more pointer
events than a click. Each kind has its own setting:

```kdl
shell-component "panel" "bar" {
    executable "/absolute/path/to/bar-client"
    pointer-hover #true
    pointer-press #true
    pointer-drag #true
}
```

| Setting | The bar receives |
| --- | --- |
| `pointer-hover` | which of its targets the pointer is over |
| `pointer-press` | press and release, the secondary button, and wheel steps |
| `pointer-drag` | the position while a press drags a target |

Each default is `#false`, and none allows another. A target can take a drag only
if it also takes presses, so `pointer-drag` needs `pointer-press` to be of use.
`#true` is a configuration error on another role or without shell
`content-input #true`. The settings are read at startup. They have no effect at
revision 19, or if the bar does not ask for the pointer extension. See
[permissions](sophia-shell-r20.md#a-bit-is-not-a-grant).

The optional [edge provider](sophia-shell-files.md#edge-provider-trial-t109)
requires revision 10 and capability mask `0x8182`. It uses discrete input
and sends CPU images through the [owned ring](sophia-owned-ring.md).
It cannot fall back to byte uploads. Enable `content` and `content-input`
and add one component to `session`. For example,

```kdl
shell-component "strip" "edge" {
    executable "/absolute/path/to/edge-client"
    gpu "denied"
    reservation "right" 32
}
```

The second reservation argument limits thickness to 1–512 logical pixels.
When a dock or edge provider is selected, every persistent component needs
an explicit reservation on a distinct edge. An edge provider needs no
application catalog. Selecting all four components reduces the maximum
resource size of the other three to 3 MiB per resource. Check each client's
limits before changing the configuration. Older hosts refuse the new role.

With four single-slot rings, the [content limits](sophia-shell-files.md#content-limits)
allow 53 MiB for the stores and 10 MiB plus headers for the rings.
When frame transactions are enabled, Session budgets two image slots
for the bar before any component connects. With a bar, launcher and edge
provider, the bar can retain 4 MiB of retiring images. Adding a dock
gives the bar 7 MiB for resident images and 3 MiB for retiring images.
These limits keep the rings and stores within 64 MiB regardless of
startup order. A predecessor's retained images still count against its
replacement's grant.

If Session cannot admit a render device at startup, it skips components
that request direct GPU access. If Session skips the bar, it leaves frame
transactions disabled. CPU-only components can still start.

If an admitted device disappears or changes identity, Session revokes each
affected component's connection and requests process shutdown. CPU-only
components keep their connections. A device that disappears during frontend
installation needs a fresh installation even if it returns under the same
identity before the frontend replies. Once the frontend accepts a replacement,
each affected component must launch under a fresh grant.

The executable paths and private configuration belong to the selected clients.
Sophia validates the declared roles, capabilities and authority grants; it does
not assign behavior from an executable's name. Each client must implement the
public contract for its role. Client-specific configuration and UI expectations
belong in that client's documentation or the external desktop integration.

Every component uses `sophia_shell_fs_v1` over 9P2000.L. Omission of `transport`
selects 9P; `transport "9p2000.L"` is also accepted. `transport "current-ipc"`
is refused during configuration validation. The child receives only its
owner's `SOPHIA_SHELL_9P_SOCKET`; supplied endpoint variables, including the
retired `SOPHIA_SHELL_SOCKET`, are removed before protected launch.
The role's grants and resource limits are unchanged. There is no wire fallback.
The selection is read at startup; profile reload does not replace components.
The default remains experimental while t250/t252 qualification is open under
the accepted [source-retirement decision](notes/decisions/twkn9fsp-retire-wm-and-shell-ipc-with-release-rollback-while-latency-qualification-remains-open.md).

The descriptor component always uses 9P and admits its vocabulary before
negotiating the peer. Metadata-only shells need no content grant; combined
descriptor/content shells retain normal content policy and limits. A client's
capability bits cannot choose its role. Independent C interoperability and
protected CPU presentation tests pass; the accepted
[descriptor contract](sophia-shell-descriptors.md) defines the file role.
The remaining compatibility source retirement is tracked under t269.
Selection applies at startup and does not alter a running connection's vocabulary.

The generic `shell-gpu-content-proof` and `shell_content_conformance_host CLIENT`
serve only `sophia_shell_fs_v1` over 9P2000.L, and their records name
`wire=9p2000.L`. Both still accept `--transport=9p2000.L` for existing callers.
They refuse `--transport=current-ipc` and a set `SOPHIA_SHELL_SOCKET`; there is
no socket fallback. The proof requires absolute `--factotum-agent` and
`--factotum-pam-helper` paths for authenticated launch. Its client receives
`SOPHIA_SHELL_9P_SOCKET` and the inherited launch-authentication relay, then
attaches with an afid and transfers sealed images through the advertised image
endpoint. The conformance host supplies authentication verdicts explicitly;
it does not establish real launch-authentication acceptance.
The host exercises allocation, sealed-image admission, candidate refusal and lease-backed
retirement without a display or GPU, and passes the client
`content-proof --socket PATH` naming its 9P export.

This is implemented selection/configuration, not completed native acceptance.
The attended launcher and multi-component desktop smoke tests belong to
`sophia-org/niltempus` (`tools/probes/native_launcher/README.md`).
They retain independent component identities and leave installation and migration
of the user's normal desktop configuration to the operator.
