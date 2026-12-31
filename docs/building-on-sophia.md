# Building on Sophia

This is the map for anyone who wants to build a desktop on the Sophia display
server — a lean tiling window manager in the dwm or niri tradition, a shell in
the Noctalia class, or a full desktop environment along the lines of XFCE or
COSMIC. It tells you which component owns what, which protocol each piece
speaks, and how the pieces fit together. Each section links to the document
that owns the details. This one owns the shape.

WM, shell and [output](sophia-output-files.md) roles use admitted 9P2000.L
files. Each role has its own endpoint, permissions and lifetime. Daily-driver
qualification remains in progress. The accepted
[9P2000.L direction](sophia-9p-control-bus.md) also includes a planned application
frontend alongside X11; that application frontend remains design work.

Panel UI is supplied by the user's chosen shell. Sophia does not add a built-in
workspace bar or reserve a fixed strip merely because a WM publishes indicators.
Engine validates and commits descriptors, composites pixels, and enforces input
and reservation ownership; the shell chooses its UI and placement.

Start with the [native desktop capability map](native-desktop-capabilities.md)
for the source-audited implementation status and remaining protocol gaps.
Sophia enables downstream desktop development; its roadmap does not require
shipping a complete desktop UI. Integrated and independent clients use the
same authority boundaries. Current modular admission covers three explicit
roles, not arbitrary additional providers.

Native shell reference sheets use revision 3's read-only shortcut catalog and
bounded presentation candidates. See [reference sheets](shell-reference-sheets.md)
for the generic wire, private shell configuration, and shared JetBrains Mono
presentation default. WM clients do not render this UI or receive its contents.

Descriptor application launchers use revision 4's catalog and presented
activation exchange; revision 7 adds a separately admitted client-rendered
launcher and revision 8 a persistent catalog consumer. Session owns source
policy and execution. The client owns search, ordering and its own raster;
Engine owns presentation and input authority (and descriptor drawing). The WM
receives the operation opening the menu, not catalog contents. See
[application launchers](application-launcher.md) and the capability map.

## The One Rule

Sophia doesn't divide the desktop by feature. It divides it by who may see
pixels.

- **Engine** owns the composed scene, its presentation, and access to foreign
  scene pixels. Clients may create and read their own content; reading another
  domain's pixels requires a portal grant.
- **Policy clients** — the window manager and the shell — decide what happens.
  They draw nothing, or they draw blind.
- **Portals** move data between confinement domains: one transfer at a time,
  brokered, with an identified recipient and the user's consent.

Every design question in this document resolves against that rule. A feature
that needs to read the screen belongs to Engine, or behind a portal decision.
A feature that needs application metadata is either refused or becomes a
portal the application opts into. There are no exceptions for convenience,
because every exception is exactly what the confinement exists to prevent.

Rendering has a corollary, the Compositing Operator Rule from
`docs/compositor-graphics.md`: Engine admits a drawing primitive only when the
client physically cannot perform the operation itself. A future content shell
rasterizes its own widgets. Engine does the blur, because blur reads pixels the
shell must never see. The confined descriptor tier cannot rasterize widgets;
Engine renders its fixed chrome from sanitized descriptors.

## Bring Your Own Language

The published 9P files are Sophia's interface. WM and shell roles expose
9P2000.L files containing bounded binary records: explicit lengths, epochs,
identities, field widths and reserved bytes. A client can implement the
published file contract in any language, with or without an SDK. The independent
[C](https://github.com/sophia-org/sophia-desktop-sdk-c) and
[Rust](https://github.com/sophia-org/sophia-desktop-sdk-rs) desktop SDKs are
optional helpers. They provide clients and codecs without requiring Sophia's
implementation crates. Both include a 9P client and sessions for the WM, shell,
output and administration roles. [SDK choice](#sdk-choice-and-api-parity) says
when one is worth using.

An optional SDK does not make admission optional. Session admits every client,
and a supervised role must complete
[launch authentication](factotum-launch-authentication.md) whether or not it
uses an SDK.

Hagia and Narthex are separate Nim clients. Sophia's conformance gates also
compile independent C peers and exercise them against its file exports,
admission and recovery owners. The old revision-3 WM socket client archive has
retired with that transport.

Start with the [WM file contract](sophia-wm-files.md) or
[shell file contract](sophia-shell-files.md). The language-neutral schemas in
`protocol/*.kdl` define the layouts and bounds. Shared row corpora and
independent valid/malformed file tests check interoperability. An admitted
WM can read [`status`](sophia-wm-files.md#status) for its negotiated
capabilities and retained event counts. Reopen the file for a fresh snapshot.

## Application Frontends And Shell Toolkits

For a Session-launched tool, follow [Adopt a Session namespace](namespace-client-guide.md)
to select an approved recipe, discover endpoints and authenticate through the
independent SDKs. Normal application assignments are automatic; the explicit
developer launcher is for independently built tools under administrator-approved
policy. Namespace visibility never grants control or approves a portal transfer.

`sophia_shell_v1` is a native Sophia role protocol independent of the protocol
applications use. An X11 application connects to the X Server Frontend; a
native shell connects to its separately admitted shell endpoint. A future
Wayland or native application frontend could translate into Engine's existing
authority boundaries while the shell keeps speaking the same role protocol.
The [9P application frontend](sophia-9p-authority.md) is an accepted target but
remains separate implementation and acceptance work; X11 is today's application
path. Choosing 9P for both desktop roles and applications does not combine their
grants or make application content equivalent to shell content.

Lom is the driving content client, using a downstream Xilem/Masonry/Vello
adapter. Toolkit types, rendering integration and private configuration stay
downstream; they are not Sophia dependencies or public wire types. Other native
toolkits and languages must be able to build the same behavior from the
published protocol. Narthex remains the independent descriptor reference;
Quickshell and Noctalia remain sources of workflow and feasibility evidence.

The historical [reference-client audit](shell-reference-client-audit.md) starts
with one panel and one interactive popout. CPU content, direct GPU launch
admission and discrete input now have production paths; the capability map
distinguishes their tested scope from remaining lifecycle/native acceptance.
An ordinary X11 Quickshell panel
exercises the application frontend and does not acquire the native shell role.

### Rendering Your Own Shell

Implement the shell presentation lifecycle once: negotiate permitted features,
obtain exact allocation dimensions, render your own pixels, submit immutable
resources with matching targets, and handle pacing, outcomes and release.
Engine enables input only from the exact native-presented candidate. Your
toolkit objects, shader programs and widget state do not enter the public wire.
The optional Rust client library can help with this lifecycle; an independent
implementation needs no Sophia libraries.

Execution permission is separate. A CPU-rendered client needs no GPU grant;
Lom's chosen GPU path requests an explicit default-denied render-node permission
and reads its result back into the existing CPU-byte transport. The accepted
[execution decision](notes/decisions/mn4mzcnf-separate-shell-presentation-from-gpu-execution-permission.md)
targets stock Linux without a custom kernel, hard aggregate VRAM guarantee,
mandatory GPU bridge or Vello dependency in Sophia. Direct GPU access accepts
driver/resource-availability risk and grants no foreign pixels, application
display, general input or KMS authority. Its launch path is implemented;
[configuration](configuration.md) describes the explicit operator selections.
That does not establish complete resource/recovery or daily-driver acceptance.

Measure the first image path before introducing another transport or GPU
execution service. A display-dependent toolkit may need a downstream adapter;
the shell contract does not supply a private X11/Wayland server. The
[paired plan](notes/plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md)
names the server and client tasks, so a developer can implement an adapter
without taking ownership of compositor policy or the entire desktop.

## The Components

A complete desktop is three processes beside Engine, each one independently
replaceable:

| Component | Protocol | Reference | May draw? | Sees |
| --- | --- | --- | --- | --- |
| Window manager | `sophia_wm_v1` (r3, frozen) | [Hagia](https://github.com/sophia-org/hagia) | no | geometry, window facts |
| Shell | `sophia_shell_v1` (r6, experimental; older negotiated capabilities supported) | [Narthex](https://github.com/sophia-org/narthex), [Lom](https://github.com/sophia-org/lom) | descriptors: Engine pixels; content: own images, production admission still closed | authorized presentation facts |
| Broker | [broker files](sophia-broker-files.md) | in-tree | no | redacted descriptors |

The window manager never learns titles, application identities, or pixel
content. The current descriptor shell never learns surface identities or
coordinates: conformance evidence records
`surface_ids_disclosed=0 coordinates_disclosed=0`
on every run. The broker issues and revokes the opaque action capabilities
that let a shell activate a window it can't name.

This is the X11 process model — the server owns the display, the window
manager is just a client — plus the one thing X11 never had: the clients are
confined. Under X11, any client can walk the window tree. Under Wayland, any
layer-shell client can draw over your bank window. Here, neither is possible.
The macOS comparison is instructive too: macOS split WindowServer from
Dock.app but left no sanctioned seam for third-party window management, which
is why tiling tools there have to disable system protection to work at all.
`sophia_wm_v1` is that missing seam.

## Scripting And Live Control

[Scripting Sophia](scripting.md) defines the experimental `sophia msg` interface
for any conforming WM or shell. The session admits and authorizes callers,
routes commands to their responsible owner, and reports correlated outcomes.
WM action semantics remain in the WM; shell behavior stays within the shell
role. Neither client serves a scripting socket.

On an authorized connection, `sophia msg api` reports the
[administrative file version and modes](sophia-admin-files.md#discovery-records).
Use `sophia msg commands` to discover which argument-free WM actions and
session operations this caller can invoke, including whether `reload-profile`
and `logout` are available. Policy success follows Engine commit. A WM restart
succeeds after the replacement's first usable commit.

To script Sophia from another language, start with the
[Python and Go examples](../examples/scripting/README.md). They need no SDK.
`sophia_script.py watch` needs inspection to follow events. With control
as well, `sophia_script.py run 'NAME'` invokes one listed command once
and compares snapshots before and after it.
[Scripts in other languages](scripting.md#scripts-in-other-languages) explains
what a reader can ask and why a later snapshot does not prove cause.

For a disposable test without a desktop login, follow the
[agent development workflow](agent-context.md#disposable-development).
It covers WM commands and X11 application input. Use
[`cargo xtask agent-kit`](agent-context.md#comparing-an-installation-with-the-checkout)
to run a probe against the installed version and the checkout.
In a [WM session](sophia-operator-security.md#reusing-the-disposable-desktop)
you can inspect once and use `wait` to observe the next change without
opening host sockets.

`session { control "host-admin"; }` explicitly enables the startup-only listener;
the default is disabled. The [administrative files](sophia-admin-files.md) support
independent clients with one pending invocation per connection (up to eight
pipelined 9P requests) and no automatic mutation replay. Linux peer admission checks the session UID and pinned user,
mount, and PID namespaces. It excludes Sophia's protected roles without
claiming universal sandbox attestation. Desktop control grants no application
data access. Delegated callers and generic shell commands remain
unadvertised future work.

## The Ladder

**A window manager**, in the dwm, niri, or xmonad tradition. One binary
using the [WM file contract](sophia-wm-files.md). Negotiate the capabilities
your policy needs. A minimal tiler is a reducer: snapshot in, projection out.
The session separately selects its shell and portal services. Start with the
C desktop SDK's WM files client; Hagia is the full reference WM.
`docs/sophia-wm-api.md` describes the policy semantics, and
`protocol/sophia-wm-files-v1.kdl` defines their file representation.

For smooth positional transitions, submit final placements with optional
[translation groups](window-transitions.md). Engine owns the GPU timeline,
frame pacing and presented input geometry; the WM retains camera and navigation
policy. Shell clients do not acquire rendering or animation authority.

Don't mistake this rung for a lesser desktop. What makes niri daily-drivable
isn't that the compositor does everything; it's that the environment around
the window manager is complete — clipboard, screenshots, screen capture,
notifications all work. Sophia gives the WM rung the same completeness
through portals and the session, and the window manager reaches them without
gaining an inch of authority: its keybindings map to opaque session-operation
slots. It asks for slot N; the session decides what slot N does; anything
that moves data gets a portal decision behind it. Hagia already spawns a
terminal, launches a browser, closes a window, and logs out this way. Lock,
screenshot, wallpaper, and audio ride the same pattern and are queued. The
target for Hagia plus Narthex is exactly this product: a complete,
daily-drivable, niri-class desktop where the WM owns policy, portals own
data, and nothing owns more than its job requires.

**A shell** — bar, launcher, switcher, notifications; the Noctalia class. One
binary speaking `sophia_shell_v1`, launched by the session into its own
protection domain. Revision 1 carries the descriptor switcher and bounded
work-area reservations: you order sanitized entries, Engine renders and captures
them, and you receive an opaque activation. Revision 2 adds persistent tab-group
descriptors for WM layouts. Narthex remains confined to descriptors; Engine owns
the bars' geometry, GPU rendering, and hit testing. A future content capability,
derived from a real shell's enumerated needs (`docs/sophia-shell-v1-direction.md`),
would let you rasterize your own widgets and hand over bounded content-addressed
textures for Engine to composite. It would still grant no screen reads.
The bar isn't a separate component — "shell-owned" covers a
small status strip and a full panel set alike. How your users configure it is
covered below in Two Configs, Two Owners — the short version is that your app's
settings are yours, and only the operator's envelope goes through Sophia.

**A desktop environment**, in the XFCE, COSMIC, or macOS tradition. This is
not a fourth protocol. A desktop decomposes into the pieces above, plus
portals, plus ordinary applications:

| Desktop feature | Where it lives |
| --- | --- |
| Panels, dock, launcher, OSD, lock, tray | shell |
| Workspace and window switcher | shell (descriptor capability) |
| Work-area reservation for panels | shell candidate, session-capped depth |
| Drag and drop, clipboard | portals |
| File handoff, URI open, notifications | portals |
| Screenshot, screen recording | portals |
| Desktop icons | shell surface launching through opaque actions |
| Settings and control centre | edit KDL; core config hot-reloads live, the desktop profile applies at session start. A GUI is an optional third-party editor |
| File manager | an ordinary application |
| Session save and restore | session authority, not the shell |
| Per-app menu bar | menu-export portal (below) |
| Panel plugin API | the shell's own affair, inside its domain |

One row deserves a word: a third-party plugin ABI isn't a Sophia concern.
Plugins run inside the shell's protection domain and share its authority. A
shell that loads plugins is trusting them with everything it has, and Sophia
neither knows nor cares. What Sophia guarantees is the blast radius — a rogue
plugin gets the shell's capability set, not the desktop.

### A Desktop Is a Composition, Not a Second Platform

On traditional Linux, the distance between a niri-class environment and a
KDE-class one is architectural. The desktop environment brings its own
compositor, its own session manager, its own config daemon, its own portal
backends — a parallel platform, not a window manager with additions. And the
real difference between the two was never the feature list; it's who does the
integrating. In a WM environment, the user assembles the parts and wires them
together. In a desktop environment, the project ships a tested-together whole:
one settings system every component reads, a GUI that writes it, changes that
propagate live, sessions that restore your applications and not just your
windows.

On Sophia, the architecture stops varying. Engine, session, portals, and
broker are fixed, and both a WM environment and a full desktop are
compositions of the same parts over the same wires. The integration glue that
makes a desktop feel whole — traditionally a soup of session bus daemons — is
the platform itself: the profile for configuration, session-operation slots
for actions, portals for data, the broker for metadata. Even the WM rung
inherits it, which is why that rung is complete rather than spartan.

The unified settings system is usually the deepest thing separating the two,
and Sophia already has the parts that matter. The desktop profile carries
seven typed authority sections — policy, shell, shortcut, session, input,
output, broker — with digests, validation, and a full prepare–activate–rollback
activation machine, model-checked in TLA+. Core configuration is live: the
session watches its file and reloads on change, waiting for input to fall idle,
revalidating, and applying atomically or keeping what runs. The desktop
profile's seven sections currently apply once, at session start. Its activation
reducer is built to accept a newer generation, so re-running it is not the
obstacle; the missing pieces are a watcher on the profile path and a live
re-handoff of the Policy authority to the already-running window manager, since
that authority is reached over the wire rather than settled inside the session.
That is a genuine increment, not a toggle — but every hard part, the
seven-authority prepare–activate–rollback machine, is done.

Either way the interface is the KDL file, not an application. Edit it by hand,
with `sed`, or with an editor someone writes. A settings GUI is therefore not
core work — it is an optional third-party application over a file format that
is already the interface, and it belongs outside this repository the same way
a shell backend does.

So the honest distance from the WM rung to a full desktop is a short list, in
rough dependency order: production content admission and input in
`sophia_shell_v1` (the wire and CPU lifecycle already exist), authorized status
feeds beyond the current workspace indicators,
application-session restore in the session authority, and a live
reload path for the full profile, which needs a profile-file watcher plus a
re-handoff of the Policy authority to the running window manager over the wire.
A theming story across applications is the one genuinely unsolved item, since
applications are protocol clients and their toolkits theme themselves, but
that is a hard problem every desktop shares rather than a Sophia gap. A
settings GUI is not on the list at all: the config file is the interface.

Which yields a sentence no other platform gets to write: on Sophia, a desktop
environment is a superset composition, not a second platform. Moving from
niri-class to KDE-class changes what you ship — never how it's wired — and
the climb is also the trust gradient: a complete confined desktop at the
bottom rung, more expressiveness for more granted trust above it.

## Two Configs, Two Owners

For the user's view of component selection, see
[Desktop composition](desktop-composition.md). The session-owned desktop
profile selects the WM, native shell, and login applications. Its preferred
user path is `sophia/desktop.kdl` under the configuration root; the legacy
`hagia/config.kdl` remains a fallback. Those selections belong to Session and
are excluded from the WM's staged Policy fragment. Installed executable paths
are launcher defaults, so a desktop profile can replace a component without
editing the session script.

A developer building on Sophia will want their users to configure the thing they
built. They can — and the config the user edits is the developer's own, not
Sophia's. There are two layers, owned by two parties, and keeping them straight
is the difference between an afternoon and a bad week.

**Your app's config is yours.** A shell's bar colors, widget choices, fonts,
module layout, behavior — none of it crosses into Sophia's authority, so Sophia
neither sees it nor imposes anything on it. Pick your own format, read your own
file, watch it and hot-reload it however you like. This is bring-your-own-config
to match bring-your-own-language: a shell written in Zig can read TOML its own
way. Sophia mandates a format only at the authority boundary.

**The profile is the operator's envelope.** The desktop profile — the seven
authority sections Sophia owns — is not where your users tune your app. It's
where the operator grants what your app is *allowed* to do: shell enabled, may
reserve up to N pixels of work area, these keybindings map to these
session-operation slots, input repeats this fast. Sophia validates it because it
crosses the whole session. Your app configures freely inside the envelope; the
envelope itself is granted, not claimed. Your config file may ask for a 40-pixel
panel, but the shell *requests* 40 through the reservation mechanism and Sophia
caps it at whatever the profile allowed. A user cannot, through your app's
settings, quietly grant your app more of the screen than the operator permitted
— which is the same property that stops your app drawing a phishing prompt.

The existing unified profile also carries a `policy` section as a transport for
WM-owned settings. Sophia preserves those ordered KDL records within the checked
envelope; it does not maintain the WM's setting vocabulary or interpret layouts,
workspace names, gaps, or scratchpad dimensions. The selected WM validates that
fragment before acknowledging activation. Adding a spatial-policy setting in
Hagia therefore needs no Sophia parser update. See [configuration](configuration.md)
for the distinction between envelope checks and WM semantic validation.

**An action is a request, not a thing your app does.** This is the seam every
developer arriving from X11 or Wayland gets wrong. When a user binds a key to
"launch a terminal," your app does not spawn the terminal. It asks Sophia
through an opaque session-operation slot, and the session decides what that slot
does. Your config expresses the intent — this key, that action — but the effect
routes through the authority that owns it. Same for anything that moves data: a
portal decision sits behind it. You express what the user wants; Sophia decides
whether and how it happens.

## The Menu-Export Portal

The per-application menu bar, macOS and Unity style, is the one classic
desktop feature that refuses to decompose into the table above. It needs
application metadata to flow to the shell — the menu tree of the focused
window — and that's precisely what `docs/sophia-policy-ipc.md` forbids the
shell from having.

Sophia's answer is neither to refuse the feature nor to open the boundary.
It's a portal. An application opts in to exporting its menu tree to an
identified shell, through the same brokered, consent-carrying mechanism as a
clipboard paste. An application that doesn't export simply has no global menu
and loses nothing else. The shell renders what was exported and dispatches
selections back as opaque actions.

This inverts the usual design. Every existing global-menu implementation has
the shell read the application: DBusMenu announces, the shell consumes, and
anything on the bus can watch. Here the application publishes to an identified
recipient, or nobody sees anything. It's the difference between a directory
the world can read and a letter with an addressee. And because it's the same
shape as every other portal, it needs no new protocol family.

Status: design direction, not yet specified. It would join the portal set in
`docs/namespaces-and-portals.md` as an eighth transfer kind.

## Why There's No Desktop Protocol

Protocol families here are cut along authority boundaries, never product
categories. "Desktop" is a product category. A `sophia_desktop_v1` would need
surfaces, work-area claims, and activation — everything `sophia_shell_v1`
needs — and the two would drift apart while third parties guessed which one
to implement. The spanning mechanism is capability negotiation inside a
single family, and it's proven: `sophia_wm_v1` carries a trivial tiler and
Hagia's full policy surface on the same frozen wire through optional capabilities.

The [content-shell contract](content-shell.md) makes the session's operator
policy the gate for content capability. Selecting a shell does not grant every
capability it requests. The grant is explicit, established at startup, and
recorded in effective-profile and launch evidence. The current `content` setting
expresses policy, but the production GPU gate still fails closed. Accepting a
new execution design does not enable an installed profile.

## Two Kinds of Shell, Named Honestly

Sophia has two architectural models for native shells. Descriptor mode is
implemented; the CPU content lifecycle is implemented in the same family while
production admission and discrete input remain incomplete.
Narthex remains the maintained descriptor reference, including its native
application launcher. Neither model is a requirement to use a particular toolkit.

| Developer choice | Descriptor shell today | Content shell contract |
| --- | --- | --- |
| Visual design | Supported ordering, selection, visibility, and appearance settings | Own widgets, typography, artwork, and internal layout |
| Drawing | Engine renders fixed feature vocabulary | Shell rasterizes its content; Engine validates and composites it |
| Input | Engine supplies exact presented actions and feature-specific input | Same authority, with separately admitted interaction extensions |
| Effects | Only the feature's admitted vocabulary | Own-content artwork plus negotiated Engine effects and transitions |
| Trust | Less freedom to misrepresent visual meaning | Arbitrary artwork requires trusting the shell's presentation more |

Suppose an Aurora developer wants a custom panel with an illustrated button and
an anchored popout. Aurora renders those widgets and proposes their content and
targets. Engine places and presents them, then sends an action for the exact
button the user activated. Aurora changes its local state and submits new
content. It need not translate its toolkit into an Engine widget tree.

Aurora can generate effects from its own artwork. A backdrop blur instead needs
foreign scene pixels, so it requests a supported Engine effect without receiving
those pixels. A novel scene-sampling effect needs separately trusted renderer
integration under the graphics contract, not a shader uploaded by the shell.
Engine retains transition timing and presentation scheduling.

Arbitrary artwork can imitate another interface or mislabel an action. Validating
a presented target does not prove that its label is honest. Descriptor constraints
reduce that freedom; they do not establish a general phishing-prevention claim.
Content permission still grants no foreign pixels, WM authority, or process
execution. A custom launcher therefore needs explicit identity and activation
semantics beyond the first panel/popout workflow.

One admitted native shell may combine both capabilities, for example a custom
panel with a descriptor launcher. This contract does not add
multiple native shell clients. See [Content Shells](content-shell.md) for the
behavioral contract and [desktop composition](desktop-composition.md) for the
user's component choices.

## Writing a Component over 9P

Use this walkthrough to build a bar, dock, launcher or edge provider.
A window manager follows the same pattern against
[WM files](sophia-wm-files.md). The rules below are summaries. The
[shell files contract](sophia-shell-files.md) and
[`sophia-shell-files-v1.kdl`](../protocol/sophia-shell-files-v1.kdl) own every
number and byte, and they win where this text and they differ.

Use a 9P2000.L client for the role files. The [revision 19 bar](#a-bar-with-an-optional-popout)
uses one source supplied at launch. The [revision 10 example](#a-worked-bar)
uses a negotiated image channel. The server speaks the
[Sophia 9P profile](sophia-9p-profile.md). The server returns `EOPNOTSUPP` for
`Tlcreate`, `Tmkdir` and `Tunlinkat`. Every file you use already exists in your root.

### Admission and your namespace

Session decides what you are before you connect. You do not ask for a role.

- Session launches each component in its own confined namespace and gives it
  one private endpoint. Nothing in that namespace reaches another component's
  endpoint.
- You authenticate through Factotum with `uname="shell"` and the `aname` of
  your role, one of `bar`, `dock`, `launcher` or `edge`. See
  [launch authentication](factotum-launch-authentication.md). On the wire
  that is `Tauth`, then `Tattach` with the afid it gave you. The pixel ring is
  granted only on an attach made through an afid.
- One attach is admitted per connection epoch. A restarted process gets a new
  epoch and starts again from the beginning.
- A path, attach name, UID, fid or qid grants nothing. Authority is the
  admitted peer plus the role profile Session fixed for it.

After attaching, read `api`. It returns a line of this form.

```
sophia-shell-files version=<api> role=<profile> epoch=<connection epoch> fd_transfer=none
```

Keep the epoch. Every record you write carries it in its header.

List the root with `Treaddir` as negotiation and setup progress. The
[root vocabulary](sophia-shell-files.md#root-vocabulary) depends on
the role and negotiated capabilities. A content client uses the
following files.

| Name | You | For |
| --- | --- | --- |
| `api` | read | The line above |
| `transaction` | read/write | Staging one record |
| `transaction-reuse` | read/write | Optional reusable writer for the same buffer |
| `submit` | write | Submitting the staged record |
| `events` | read | Everything Session tells you |
| `ack` | write | Releasing events you have handled |
| `limits`, `outputs` | read | Your grant's limits and output facts |
| `owned-ring-v1` | write | Registering and offering pixels, once the image channel is ready |
| `pixel-pull-v1` | read/write | Discovering allocations and offering pictures on the revision 19 pull path |

### Records, submit and what success means

Ordinary shell records use a 32-byte little-endian
header containing total bytes, API version, record kind, connection epoch, submission ID
and event sequence. The layout is in
[WM files](sophia-wm-files.md#binary-envelope-and-payload-ownership) and applies unchanged here.

To submit an ordinary shell request, follow these steps.

1. Walk to `transaction` and open it. Wait for both the walk and the open to
   succeed before writing. An early successful open does not authorize data.
2. Write one complete record. Its submission ID must be higher than your last.
3. Write to `submit`, naming the epoch, the submission ID and the exact
   length.

A successful `submit` means Session has custody of the record. It does not
mean the request was granted. The outcome arrives later as its own event.
This holds for every request in the interface, and treating a successful
write as a result is the commonest mistake a new client makes.

Submitting the same record again before its acknowledgement succeeds without
doing the work twice. A replay at or below the watermark answers `EALREADY`.
`EAGAIN` means nothing was transferred, so the same submit may be tried again.

Start with `Negotiate`. Supply the minimum and maximum revisions and
required capabilities. Expect `Negotiated` on success. A policy refusal
can yield `Refused` before revocation. An unsupported offer may close
the attach without an event. Negotiate once per epoch.

### Events are reads

Session delivers ordered records, including ring events, through
`events` and you read them.

- A read at the tail blocks until the next record. Keep one read outstanding.
- Sequences rise strictly. Records arrive whole.
- Match replies by tag. A pending `events` read does not hold up your other
  requests, and replies may arrive in a different order from the requests.
- Write the highest sequence you handled to `ack` to release journal storage.
- For a content action, submit a separate answer through `transaction`
  and `submit`. The journal acknowledgement alone cannot answer an action.

Acknowledge as you go. The journal holds 256 records. If it fills and you
make no acknowledgement progress for 2000 ms, Session closes and revokes your
component alone. A reader that keeps acknowledging is never closed by this
rule.

A read below the retention floor returns `ESTALE`. A revoked attach
can return the same error. Check the epoch and stop on revocation.
Journal offsets count bytes. Acknowledgements name event sequences.

To inspect the journal, open [`status`](sophia-shell-files.md#status)
on the same attach. The line reports readable, unacknowledged records
and bytes at open. It includes reserved replies, so the totals alone
cannot tell you how much credit remains. Reopen for fresh counts.
Reading this file leaves the event and acknowledgement cursors alone.

After negotiation, use `sophia_ss_request_status` and
`sophia_ss_take_status` in C or `ShellConnection::request_status` and
`take_status` in Rust. Keep servicing the connection while you wait.
Set a caller deadline and close the connection if it expires. Older
servers can lack the file. Both SDKs report that case separately when
the walk returns `ENOENT`.

### Snapshot objects are pinned

Read `limits` after negotiation. When an event announces a new generation
and qid for `outputs`, open the file to read the snapshot. The same
pattern applies to `catalog` and `indicators` when available.

- Opening pins the object that is current at that moment. It will not change
  under you, however long you read.
- Session keeps the current object and at most one older one that is still
  pinned. You may hold one pin per file. A second open answers `EBUSY`.
- An object not yet published answers `EAGAIN`.
- `getattr` reports the generation and qid you actually opened. If they do
  not match the event you are handling, clunk, reopen and continue from the
  newest event.

A stale pin is never authority. Every request names the exact generation it
acts on and Session checks it against current state.

### A bar with an optional popout

On Linux x86-64, both desktop SDKs support a protected bar with one
optional popout on one output. Use the
[revision 19 profile](sophia-shell-pull-v1.md) with
`0x30040781` in the request and exactly `0x30040783` in the welcome.
Session chooses its bar profile at build time. There is no fallback.

| Session build | Required bar mask | Can show a popout |
| --- | --- | --- |
| `native-pixel-pull` | `0x10040781` | No |
| `native-pixel-popout` | `0x30040781` | Yes |

The [Nix flake](../flake.nix) builds the same package for the default
output and `sophia-pull-popout`. Both examples below need this build.
Neither feature is a Cargo default. Session must give the client a bar grant.

**Before upgrading**, check the mask your bar offers. If it offers only
`0x10040781`, select `sophia-pull` explicitly or update the bar first.
The default package refuses that offer with `MissingCapability` and retries
with backoff. The desktop can then run without a bar or an on-screen
warning. Opening a popout is optional even when the bar offers both surfaces.

- The [C example](../vendor/c-desktop-sdk/source/examples/panel/main.c)
  uses the installed `sophia_shell_panel.h` and the
  [C session API](../vendor/c-desktop-sdk/source/docs/coverage.md#private-bar-and-popout-profile).
- The [Rust example](../vendor/rust-desktop-sdk/source/examples/sophia-panel-rs/src/main.rs)
  uses `ShellClientOptions::panel_pull` and `ShellConnection::from_attached`.
  The [Rust shell client](../vendor/rust-desktop-sdk/source/docs/contracts.md#private-bar-and-popout-profile)
  enables this profile by default on Linux x86-64.

Check that the role and launch sockets belong to the same live Session
before sending on either. Keep the pins until disconnect. After the bar
grant, bind the inherited pixel source once. The two surfaces share it.
Wait for the SDK to return the source before drawing again, even after a
cancelled offer. Keep reading events while waiting to retry.

Acknowledge an outside dismissal and stop drawing the popout. Once its
allocation ends, submit the unchanged bar and retire the last presented
popout picture if there was one. Wait for `ResourceReleased`
before reusing that picture's ID with the next generation.

### Pointer input for a bar and its popout

Revision 19 remains the default for the paired bar. To test
[revision 20](sophia-shell-r20.md) on Linux x86-64, build Sophia with
`native-session` and `experimental-target-pointer`. Start an independent
bar under `--native-scanout --experimental-shell-r20`. Only the bar changes
revision. A launcher in the same session still uses revision 19.

For target input, offer revision 20 with `0x70040781` and require
`0x70040783` in the welcome. If either side lacks the selected profile,
the connection ends. The host also accepts the revision 20 base profile
without pointer records. It refuses the overlay extension.

Enable shell content input and grant the bar only the
[pointer settings](configuration.md) it needs. Read the permissions in
`Limits` before choosing target flags. For example, a horizontal slider
with a vertical wheel needs press and drag permission. Use one target with
`PRESS`, `DRAG_X` and `STEPS_VERTICAL`. Keep its bounds on the track as
the thumb moves. Apply the final drag value before ending the press. Wheel
steps during the drag are discarded. Acknowledge an earlier step even if
the press has already begun.

The C SDK builds the slider with `make TARGET_POINTER=1 build/target-pointer/sophia-slider-c`.
In the Rust SDK use `cargo build -p sophia-panel-rs --features experimental-target-pointer`.
Run these commands in the respective SDK checkouts. The ordinary examples
still offer revision 19.

### Pixels on the revision 10 ring

For this profile follow the [revision 10 amendment](sophia-shell-files.md#revision-10-owned-ring-cpu-images).
The earlier byte-transfer description in the shell files contract is
historical. The [export](../crates/sophia-runtime/src/shell_transport/files/export/objects.rs)
has no `upload` directory. The [submission handler](../crates/sophia-runtime/src/shell_transport/files/export/submission.rs)
rejects `ResourceBegin` and `ResourceEnd` with `EINVAL` before taking custody.

For the CPU image path, negotiate revision 10 with bit 15 (`OWNED_RING`)
and bit 7 (`CONTENT_SURFACE`). Request both explicitly. There is no
fallback to byte uploads. The [owned-ring contract](sophia-owned-ring.md) and
[`sophia-owned-ring-v1.kdl`](../protocol/sophia-owned-ring-v1.kdl) own the
bytes.

The ring is a file you create and keep writing to. It holds one to four slots, each a
4096-byte header whose first eight bytes are a generation, then pixels. Two
channels are involved. Control records go to the `owned-ring-v1` file in your
root. The file descriptor itself goes over the authenticated image channel,
whose socket sits beside your 9P socket. Descriptors never travel on the 9P
stream.

#### Register the ring once per connection

1. Open the image channel and wait for ChannelReady. `owned-ring-v1` appears
   in your root only after that.
2. Write a Register record to `owned-ring-v1` with the slot count and a per-slot
   capacity no larger than your `max_resource_bytes`.
3. Wait for RingAdmitted, then send the ring's descriptor on the image
   channel. Wait for RingReady. RingRefused is final for this connection.

#### Offer an image

1. Write the slot's generation and its pixels, tightly packed premultiplied
   BGRA.
2. Write an Offer to `owned-ring-v1` naming the slot, its generation, the
   resource, the allocation and output it is for, and the width and height.
   `EAGAIN` means temporary pressure. Try again without extending your own
   deadline.
3. Wait for resource admission (1) and acceptance (2). Then
   wait for SlotReleased.

Do not touch the slot between the Offer and its SlotReleased. Session copies
the pixels at acceptance and checks the generation before and after reading.
A slot that changed is rejected. After SlotReleased the slot is yours to
reuse, and the accepted image lives on as Session's own copy.

Two lifetimes are easy to confuse. SlotReleased is about your slot. The
resource you offered stays charged to you until you submit `ResourceRetire`
and `ResourceReleased` arrives, once, when its last consumer has let go. That
can be well after the retire, so keep reading events and do not block on it.

The ring's events share the `events` journal, its sequence numbers and its
acknowledgement. They carry their own magic, so look for it before decoding a
record as an ordinary shell record.

The limits are small on purpose. Read them from `limits` and do not assume
the prototype values in the [content limits](sophia-shell-files.md#content-limits)
table. A slot holds at most 4 MiB, and an image must fit one slot whole.

### Revocation

Session can end your grant at any time, for example on a restart, a failed
launch or a stalled reader. You will see it as `ESTALE` on every held fid and on
any waiting read, and then the socket closes.

- Stop. Do not retry on the same connection, and do not reconnect as another
  role.
- Your fids, pins, slot bindings and submission IDs
  belong to the old epoch.
- A presentation of yours that is still on screen may keep its storage after
  you are gone. Session cleans it up.
- If Session relaunches you, you get a fresh epoch and negotiate again.

Write the revoked path first and test it. It is the one every component takes
eventually.

### A worked bar

A bar that draws its own pixels on one edge of an output, start to finish.
Each step names the file and the contract section that owns the detail.

| Step | File operation | Expected result |
| --- | --- | --- |
| 1. Attach | `Tauth` as `shell` / `bar`, `Tattach` with the afid, read `api` | The epoch |
| 2. Listen | Open `events`, start one read | Records, from now on |
| 3. Negotiate | `Negotiate` for exactly revision 10 with bits 0, 7 and 15 | `Negotiated` |
| 4. Learn the grant | Read `limits` and handle the `outputs` announcement as it arrives | Pinned objects |
| 5. Set up the ring | Image channel, Register, send the descriptor | ChannelReady, RingAdmitted, RingReady |
| 6. Ask for space | Allocation record for one output edge | Grant or rejection |
| 7. Send pixels | Fill a slot, write an Offer | Resource status 1 then 2, then SlotReleased |
| 8. Ask to draw | Frame demand record | A frame permit |
| 9. Present | One candidate record carrying the permit, the resource and its placement | Prepared, then presented |
| 10. React if input was granted | Read each action and submit its `ActionAck` | Continue reading events |
| 11. Retire | `ResourceRetire` for an image you no longer show | `ResourceReleased`, later and once |

The [independent C peer](../crates/sophia-conformance/tests/support/shell_content_file_peer.c)
implements this sequence with the C SDK. The basic profile omits input.
Step 10 applies only to a bar that also requires bit 8.

- **Step 3.** The oracle asks for bit 0 (the bar's descriptor compatibility
  bit), bit 7 (content surface) and bit 15 (owned ring), with minimum and
  maximum revision both 10. A bar that takes input adds bit 8 (content
  discrete input) to what it requires. The per-profile rules are
  in the [admission table](sophia-shell-files.md#admission-and-grants) and
  the [owned-ring contract](sophia-owned-ring.md#negotiation-and-discovery).
  Ask for exactly what your role is given.
- **Step 6.** An allocation can later be released or invalidated by an
  event. Treat the grant as revocable and handle both.
- **Step 7.** The Offer names the allocation, so the allocation comes first.
- **Step 8.** A permit lasts at most 250 ms and permits are paced at 120 Hz.
  A candidate needs a live one.
- **Step 9.** `presented` means that exact candidate was shown on its output.
  `prepared` does not. A candidate may also end `rejected` or `superseded`.
- **Step 10.** Input arrives as actions on targets you declared in a
  presented candidate. No coordinates cross. The acknowledgement is a record
  (kind 265) sent through `transaction` and `submit`. It is separate from the
  `ack` file, which only releases journal records, and you need both.
- **Step 11.** The release can come long after the retire, while the
  renderer still holds the image. Keep handling events. Do not wait on it
  before exiting or drawing again.
- **Throughout.** Acknowledge events as you handle them, and keep exactly one
  `events` read outstanding.

To draw the next frame, raise your candidate generation and repeat from step
8. To change the picture, repeat step 7 with a new resource ID first, and
retire the image it replaces.

For working code, the Rust and C SDKs under `vendor/` carry the record codecs
and client crates, and [Lom](https://github.com/sophia-org/lom) is a shell
built on this interface. Public interface changes land in both SDKs. See
[SDK choice and API parity](#sdk-choice-and-api-parity).

### A launcher with shared pixels

On Linux x86-64, a protected launcher can draw each menu into the inherited
4 MiB source. The launcher requests and receives exactly `0x100009a0` at
[revision 19](sophia-shell-pull-v1.md#reopening-a-launcher). It gets
its own connection and grant, even if the same executable supplies the bar.

| Operation | [C](../vendor/c-desktop-sdk/source/src/sophia_shell_launcher.h) | [Rust](../vendor/rust-desktop-sdk/source/crates/sophia-shell-client/src/native_lifecycle/pull.rs) |
| --- | --- | --- |
| Select the launcher | `sophia_launcher_hello` with `SOPHIA_SF_LAUNCHER` | `ShellClientOptions::launcher_pull` |
| Bind the first allocation | `sophia_ns_pull_bind` | `NativeLauncherSession::pull_bind` |
| Bind a later allocation | `sophia_ns_pull_rebind` | `pull_rebind` |
| Check, draw and offer | `sophia_ns_pull_ready`, `sophia_ns_pull_fill`, `sophia_ns_pull_offer` | `pull_ready`, `pull_fill`, `pull_offer` |
| Abandon a fill before offering it | `sophia_ns_pull_abort` | `pull_abort` |

Keep dispatching events while a loan is open. If rebind reports
`SOPHIA_9P_BUSY` or `PullRebind::LoanOpen`, retry after dispatch. A later
opening may change size. A different output, scale or topology requires
a fresh protected launch. The SDK reports `SOPHIA_LAUNCHER_PLACE_CHANGED`
or `PullRebind::PlaceChanged` before sending a new offer.

Wait for the status, source return and complete write reply before drawing
again. Redraw a cancelled picture. A reusable picture ID advances by one
generation even across cancellation or reopening. Present only a settled
picture for the current allocation. Input also requires the current focus
lease.

### A worked launcher

The following example uses the older revision 10 ring profile.

A launcher that draws its own menu, takes typed input and starts applications.
The working code is the Sophia renderer in the
[Bemenu fork](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia), about 1,900 lines of C on the C SDK, built with
`make bemenu-sophia`. It shares no code with Session. The pixel ring, image
offer, permit and candidate work as in bar steps 5 and 7 to 9 and are not
repeated. The allocation does not: see step 5.

| Step | What the launcher does | Expected result | Bemenu file |
| --- | --- | --- | --- |
| 1. Attach | `Tauth` as `shell` / `launcher`, `Tattach`, read `api` | The epoch | [`files.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files.c) |
| 2. Negotiate | Exactly revision 10 with bits 5, 7, 8, 11 and 15 | `Negotiated`, echoing that mask | [`files.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files.c) |
| 3. Read the catalog | Fetch the pinned `catalog` object when it is announced | Rows for this epoch, generation 1 | [`catalog.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/catalog.c) |
| 4. Wait to be opened | Handle the opening event; start a fresh query | Nothing is shown before this | [`files_events.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files_events.c) |
| 5. Allocate and present | One allocation for the opening's output, then image, permit and candidate | Presented, then focus | [`files_frame.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files_frame.c) |
| 6. Take input | Apply each `NativeInput` and acknowledge it | The next input | [`files_events.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files_events.c) |
| 7. Activate | Send `NativeActivate` for a row, after Enter or a row invocation | One activation outcome | [`files_events.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files_events.c) |
| 8. Be dismissed | Acknowledge the dismissal action | The opening closes | [`files_events.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files_events.c) |
| 9. Release | `ResourceRetire` for images no longer shown | `ResourceReleased`, later and once | [`files_frame.c`](https://github.com/sophia-org/bemenu/blob/master/lib/renderers/sophia/files_frame.c) |

- **Step 2.** Bits 5, 7, 8 and 11 are the application catalog, content
  surface, content discrete input and native launcher; bit 15 is the owned
  ring. The mask must be exact. An offer with a bit missing or added is not
  served, so there is no reduced grant to fall back to. See
  [negotiation outcomes](sophia-shell-files.md#negotiation-and-pacing-outcomes-normative).
- **Step 3.** Session publishes one catalog per grant and does not replace it
  during an opening. Bemenu refuses a catalog from another epoch or an older
  generation.
- **Step 5.** A bar asks for space on an output edge once. A launcher has
  no standing place: it allocates only while an opening is live, on the
  output the opening names, and only once its output facts carry that
  output's ID and generation. Bemenu asks once per opening and facts
  generation. A rejection is not retried until one of the two changes.
- **Step 6.** Every input must be acknowledged before its deadline. A missed
  one closes the opening with reason 6 (Timeout). Text is borrowed for the
  call; copy what you keep.
- **Step 7.** Activate only when Session armed it: a keyboard Accept, or an
  invocation action on a row you presented. The outcome is one of Admitted,
  Stale, Unknown, Unauthorized or Capacity. Admitted means the launch queue
  took it. It does not mean the application started. Typing after the row was
  presented makes an earlier activation Stale, so present again first. The
  [outcome table](sophia-shell-files.md#role-family-outcomes-normative) lists
  each trigger.
- **Step 8.** An action of kind 1 (invocation) or 2 (dismissal) needs an
  `ActionAck` with disposition 1 or 2. Kind 3 is a cancellation and needs
  none. Dismissal can come at any time, including while an activation is
  pending.
- **Reconnect.** Bemenu does not reconnect. When its connection goes stale it
  reports the failure with its epoch and exits, and Session starts a new
  process, which attaches at a fresh epoch and repeats from step 1. Nothing
  from the old epoch is reused. This is the [revocation](#revocation) rule,
  and it is the simplest correct design.

The timing rules are in
[native launcher lifecycle and clocks](sophia-shell-files.md#native-launcher-lifecycle-and-clocks-normative).
[Application launcher](application-launcher.md) covers which applications
appear and how they are run.

## Verification Culture

On an Apple silicon Mac, `tools/darwin/run desktop` opens the portable
Sophia scene in a disposable PureDarwin VM. Use `tools/darwin/run desktop-check`
to compare guest pixels with the native renderer after virtual clicks and
keystrokes. The [VM instructions](puredarwin-vm.md)
cover dependencies, controls and the limits of this experiment.
The [private shell test](notes/plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-private-shell)
checks launch authentication and retirement without a display.

Anything that claims conformance can prove it, and nobody has to trust
anybody:

- The protocol corpus — golden frames, malformed frames, fixed records — is
  shared. Sophia's generated codecs and every independent client parse the
  same bytes. Rust, C, and Nim clients already pass it.
- Reference clients live in separate repositories with no Sophia build
  dependency, so a wire change that breaks them is a compatibility break, not
  a refactor.
- Physical proofs on real hardware bind the exact signed commit and binary
  digest of every component into an archived record. Your desktop can adopt
  that machinery or ignore it; the protocols don't care.

For an X11 application, the [disposable agent bridge](sophia-operator-security.md#disposable-agent-bridge)
can inspect, interact with and capture a private test desktop. Input is
synthetic. The optional `driver_cancelled` field gives the cause of a
cancelled transition. An earlier press may have landed. Check the effect
before issuing another gesture.

The optional [private remote login](sophia-operator-security.md#private-remote-login)
uses the existing desktop streams. It has no public connection endpoint.
It defaults to off. Only the administrator's separate `remote.kdl` can
enable the private login attempt. The protected registration also needs
the root-only `state/receipts/revoked` directory. Use the local
[revocation commands](sophia-operator-security.md#private-remote-login)
to retire a device or agent key. Changing the switch alone leaves an
active grant running.
In a paired registration the supervised agent receives a single 9P
frames stream. Its human sponsor stays connected for the grant.
Use the disposable desktop for development. The isolated relay check
exercises both client languages. The [diskless guest](validation.md#private-remote-login-in-qemu)
exercises the native login, both stream clients, agent reader, takeover
and key retirement without a live seat.

See [Validation](validation.md) for the test catalog.

## SDK choice and API parity

The published 9P files are the interface. The SDKs are optional helpers.

Nothing may be possible only through an SDK. If a client needs a fact that
appears only in SDK or Sophia source, that is a documentation bug. Report it
and fix the document.

An SDK saves you from writing these parts yourself:

- encoding, decoding and checking the binary records;
- the launch authentication conversation;
- reconnect, submission and acknowledgement state;
- the pixel path.

Some work uses a channel beside the role's 9P stream, so a 9P client alone
does not cover it. An implementation without an SDK must provide the ones its
role needs:

| Channel | Needed by | Contract |
| --- | --- | --- |
| Launch channel, inherited as the descriptor named by `SOPHIA_LAUNCH_AUTH_FD` | Every supervised role: WM, lock, output and shell components | [Launch authentication](factotum-launch-authentication.md) |
| Image channel, a separate local socket that carries file descriptors | Shell components and lock providers that supply pixels | [Image channel](sophia-image-channel.md), and the [pixel ring](sophia-owned-ring.md) for shell CPU pixels |
| Portal file channel, the granted directory's `transport` socket | Portal clients that open or save files. This trial is off by default. | [File and URI handoff](portal-handoff-files.md#file-channel) |
| Control ring, set up over the image channel | Nobody. It is an optional faster path for a bar. | [Control ring](sophia-control-ring.md) |

A script that only watches or runs permitted commands needs none of them,
but Session still decides whether to admit it. See
[scripting](scripting.md#scripts-in-other-languages).

Sophia does not plan an SDK for each language. From another language, bind to
the C SDK or write to the files. Rust programs can use the Rust SDK directly.
Both SDKs are required to provide equivalent public desktop capabilities,
including lifecycle, errors and recovery. Their naming and memory management
can follow each language's conventions.

Both SDKs also include broker and portal clients. Their lock clients
target a draft contract. Check the
[SDK parity plan](notes/plans/9cd1ie0x-publish-independent-sophia-client-libraries.md#t333--match-the-c-and-rust-public-apis)
and each release's declared coverage before choosing an interface.

### Signing in a supervised child

The [launch contract](factotum-launch-authentication.md#role-afid-conversation-t317-candidate)
defines what Session checks. This is the sequence used by the C client
on an already provisioned launch. Keep the role stream and the inherited
[relay](factotum-launch-authentication.md#provisioned-relay-and-bounded-verification-ingress)
separate. Each needs its own fids and request tags.

1. Take the relay descriptor from `SOPHIA_LAUNCH_AUTH_FD` and set
   close-on-exec. For the role endpoint, use `lstat` to require a socket
   owned by your effective UID. After connecting, check the peer UID
   against the same UID with `SO_PEERCRED` on Linux or `getpeereid` on
   FreeBSD. Stop on failure.
2. Exchange `Tversion` for 9P2000.L on the role stream, then the relay.
   Attach the relay with empty uname, aname `sophia-launch-relay-v1`
   and numeric `NOUID`. Walk to `rpc` and open it for read/write (mode 2).
3. Send `Tauth` on the role stream with the role's prescribed uname and
   aname and numeric `NOUID`. An earlier attempt can still be draining.
   On `EAGAIN` here the C client waits 10 ms and retries `Tauth` within
   the original five-second budget. Other errors end this attempt.
4. Read exactly 40 bytes at offset 0 on the role afid. Check the first
   two little-endian u32 values (version 1, kind 1). Write the entire
   record unchanged to relay `rpc` at offset 0. Require a full write.
5. Read eight bytes from `rpc` at offset 0, then eight bytes from the
   role afid at offset 40. Require version 1 and errno 0 in each pair of
   little-endian u32 values. Reject short reads.
6. Send `Tattach` on the role stream with that afid and the same claims.
   Once it succeeds, clunk the afid, relay `rpc` and relay root, in order.
   Keep the attached role root. Never fall back to an unauthenticated
   role attach after a failure.

For a second endpoint, finish the first exchange and drain the relay.
It must have no live fids, pending requests or unread replies. Start
again with a fresh role stream and a fresh version exchange on both
streams. Leave the first attached role stream alone. Each endpoint
needs its own verification.

## Where to Start

| You want to build | Read next | Copy from |
| --- | --- | --- |
| A window manager | `docs/sophia-wm-api.md`, `docs/sophia-wm-files.md` | the C or Rust WM client, then Hagia. Without an SDK: [writing a client](sophia-wm-files.md#writing-a-client-from-these-files) and the test-only [`sophia_wm.py`](../examples/window-manager/sophia_wm.py) |
| A shell | `docs/sophia-shell-files.md`, `protocol/sophia-shell-files-v1.kdl`, [paired plan](notes/plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md) | Narthex for descriptors; Lom for the developing content adapter |
| A full desktop | this document, then both of the above | Hagia and Narthex, as the split to imitate |
| Portal-using apps | `docs/namespaces-and-portals.md` | — |
| A script that watches or runs commands | `docs/scripting.md` | [`examples/scripting`](../examples/scripting/README.md), in Python and Go without an SDK |

The shell interface remains experimental. Revision 1 provides a switcher and
bounded reservations; revision 2 adds tabs, 3 reference sheets, 4 the launcher,
5 content vocabulary and 6 indicators. Available vocabulary is not a granted
workflow. The [implementation record](lom-content-implementation.md) names
existing boundaries and the production/acceptance gaps still open for content.

### Tabbed WM layouts

The [tabbed-layout protocol](tabbed-layouts.md) is an example of the descriptor
shell tier. A WM commits opaque group membership and bar geometry alongside its
layout projection. Sophia remaps those facts into sanitized, recipient-local
shell descriptors. The shell confirms its candidate through `sophia_shell_v1`;
Sophia renders and presents the bars through its normal GPU composition path.
Neither a private WM–shell channel nor application metadata in the WM is needed.
Richer raster content still requires a separate, explicitly negotiated capability.
