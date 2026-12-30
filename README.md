# Sophia

Sophia is a display server inspired by Plan 9, with atomic display transactions, a namespace for every client and a native X11 server. It runs on Linux today and aims to run on other operating systems. Engine owns the input devices and the display. It commits each window's geometry and pixels together. The window manager and shell run in separate processes.

Window managers and shells talk to Sophia through small file trees served by one shared 9P2000.L core. Each role keeps its own endpoint and its own permissions. You can write one in whatever language you like without touching the compositor.

The default Linux x86-64 Nix package uses [one 9P pixel file](docs/sophia-pixel-pull-v1.md)
for native application windows and shell components. The client draws into
a launch-bound source. Session's intake helper copies the agreed region
into private storage before publication. Pixel bytes stay off 9P.

Deploy this package with matching revision 19 clients and the protected
login's memory-lock allowance and cgroup limits. Missing prerequisites
refuse the launch. The explicit `sophia` package remains available for
older desktop pins using the [earlier image channel](docs/sophia-image-channel.md).
There is no runtime fallback.

X11 is a full frontend, not a compatibility layer. Sophia's X server owns X11 resources and delivery rules, while Engine only ever sees surfaces, buffers and layout transactions.

The project site is [sophia.gg](https://sophia.gg). If you want to write a window manager, a shell or a whole desktop, start with [Building on Sophia](docs/building-on-sophia.md).

## What guides the design

Three goals guide every design choice in Sophia:

1. **Security.** A client should get only the access it needs. It needs permission to read another client's data. It must never be able to change a picture Sophia has accepted or make the desktop wait.
2. **Speed and low resource use.** We measure how much CPU time a frame takes, how often we copy pixels and how often we wake a process. A change has to earn its keep in those tests.
3. **Portability.** A feature should follow the same rules on every system that offers it. We aim to keep the code that depends on the operating system in one small layer.

Security comes first. Each system can use the fastest method that meets the same rules. If a new feature hasn't passed its security tests on a system, we leave it off there.

These are goals, not finished work. Sophia's desktop runs only on Linux today, and the [status section](#status) says what works. [Secure, light and portable](https://sophia.gg/blog/secure-light-portable/) explains the thinking.

## Architecture

Sophia has five main parts:

- **Engine** owns the input devices, the scene graph, frame timing, visual commits, rendering and the display.
- **The X server** (`sophia-x-authority`) accepts X11 connections, manages resources, enforces protocol rules, and turns client requests into Engine transactions.
- **The window manager** proposes layout and focus. It handles workspaces and key bindings using anonymous layout nodes and surface handles, and never sees titles, process IDs or pixels. [Hagia](https://github.com/sophia-org/hagia) is the reference window manager.
- **Shells** supply panels, launchers and switchers, and can reserve space along a screen edge. They receive window metadata only after the broker has filtered it. A shell can describe UI elements for Engine to draw or, with permission, submit its own pixels; either way Engine decides placement, presentation and input. [Narthex](https://github.com/sophia-org/narthex) is the reference shell for the first model.
- **Portals** authorize transfers between namespaces. Each grant covers one operation for a specific recipient. Clipboard transfers and screen capture work today.

All public roles share one 9P implementation but keep separate exports and permissions; the [one-core decision](docs/notes/decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md) explains why. The session builds each client's socket directory and file trees from the identity it proved and the grants it holds, and the server keeps checking those grants on files the client already has open. The window manager, lock, output and shell now authenticate when they connect; the [factotum guide](docs/factotum-launch-authentication.md) spells out what that does and doesn't prove. Per-client namespaces and an authorized developer launcher are described in the [namespace client guide](docs/namespace-client-guide.md). The [delivery plan](docs/notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#first-deliverable-and-dependency-order) gives the order of the remaining work; the native application frontend and input driving come later, as separate pieces.

The drawing below shows the target, including the planned 9P application frontend. The session admits and routes every public role operation before it reaches Engine.

```text
===============================================================================================
                                      HARDWARE AND KERNEL
===============================================================================================
[ Physical input devices ]                                                  [ Display output ]
    |                                                                                     ^
    | libinput                                                                    DRM/KMS |
    |                                                                                     |
    |   +----------------------+   +----------------------+   +----------------------+    |
    |   | EXTERNAL WM          |   | EXTERNAL SHELL       |   | PORTALS              |    |
    |   | Opaque snapshots     |   | Sanitized metadata   |   | Authorized transfers |    |
    |   | Layout / focus       |   | Descriptors, content |   | Between namespaces   |    |
    |   +----------------------+   +----------------------+   +----------------------+    |
    |               ^                          ^                          ^               |
    |               |                          |                          |               |
    |               |   Shared 9P core, separate role exports             |               |
    |               |                          |                          |               |
    |               v                          v                          v               |
    |   +----------------------------------------------------------------------------+    |
    |   | SOPHIA ENGINE: COMPOSITOR AUTHORITY                                        |    |
    +-->| Scene graph | hit-testing | damage tracking | frame scheduling             |    |
        | Atomic geometry + pixel commits | rendering | scanout                      |----+
        +----------------------------------------------------------------------------+
                          ^                                        ^
                          | Admitted surface / buffer transactions |
                          | Routed input / configure / lifecycle   |
                          v                                        v
        +-----------------------------------+    +-----------------------------------+
        | X11 APPLICATION AUTHORITY         |    | 9P APP AUTHORITY (planned)        |
        | X resources / protocol state      |    | Fids / app files / buffer intake  |
        | Native X11 frontend               |    | Translate client state            |
        +-----------------------------------+    +-----------------------------------+
                          ^                                        ^
                          | X11                          9P2000.L  |
                          v                                        v
               Namespace admission routes each app to its protocol authority.

        +-----------------------------------+    +-----------------------------------+
        | PRIVATE NAMESPACE A               |    | PRIVATE NAMESPACE B               |
        | X11 and/or 9P applications        |    | X11 and/or 9P applications        |
        | Only admitted endpoints mounted   |    | Only admitted endpoints mounted   |
        +-----------------------------------+    +-----------------------------------+

        Namespaces separate trust domains; either may contain both client types.
        Portals authorize specific transfers without joining the namespaces.
        The X11 authority asks the portal service over the shared 9P core.
```

Administration, the metadata broker and portals now have separate exports on the shared 9P core. Sophia retired their old socket protocols in November. The 9P application frontend and the common interface between the two frontends and Engine are still planned.

On 64-bit Linux, the SDKs automatically select [queues modeled on Redox's rings](docs/notes/decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md) when opening a snapshot on an [eligible inspection connection](docs/namespace-client-guide.md#automatic-inspection-transport). Each connection that switches gets its own pair of queues and keeps its socket for setup and liveness. Clients can still use the socket alone. Access to the queues grants no access to images. The Linux panel keeps its [existing control ring](docs/sophia-control-ring.md).

## Design

### Files and namespaces

The session builds each identity's socket directory and discovery file from trusted policy, and each endpoint serves its own role tree. When a launched client attaches, it proves its identity, and that identity is fixed for the connection. The server checks permissions on every new operation and on files that are already open. X11 keeps its own admission checks. Mounting a path doesn't grant permission to use it.

The roles share file operations, not a record format. Small commands and discovery use lines of text; window-manager and shell traffic keeps compact binary records. Sophia borrows Plan 9's namespaces and file interface but not its draw protocol, because Engine already does the drawing.

### How a paste crosses namespaces

Suppose you copy text in a confined browser and paste it into a terminal in another namespace. Both applications speak X11. The X authority translates the selection request into a private 9P request. [Sophia's portal service](docs/portal-authority.md) checks the source, recipient and direction. If it grants the transfer, the X authority delivers the text as an ordinary X selection. Pasting in the other direction needs a separate grant.

#### Target portal architecture

```text
X11 applications                   Native applications
        │                                  │
   X authority                       C or Rust SDK
        │                                  │
        └───────────────┬──────────────────┘
                        │
              9P2000.L role files
        over local rings or a socket
                        │
                  sophia-portal
            admission · policy · grants
           custody · revocation · audit
                        │
        ┌───────────────┼──────────────────┐
        │               │                  │
   X authority     9P recipient     Trusted providers
```

The two branches use separate roles on the shared 9P core. A native recipient can read a granted object in its own file tree. Revocation stops further reads, even through an open file. File descriptors travel on a separate channel. The window manager never sees the payload.

**Today** the X clipboard and screen capture use 9P over sockets. In a software guest, two independent X clients also [copied a drop across namespaces](docs/namespaces-and-portals.md#cross-namespace-xdnd-copy). The source explicitly addressed a proxy. Ordinary toolkits still need a way to continue the drag when the pointer leaves the source's input scope.

Independent C and Rust clients have tested [permission prompts](docs/portal-policy-files.md), [file and URI handoff](docs/portal-handoff-files.md) and [notifications](docs/portal-notification-files.md) with Session. These trials still need checks on an installed desktop. The [portal plan](docs/notes/plans/queue-16-portals-and-confined-applications.md#t046) tracks that work and the local ring trials. The general native application frontend is still planned.

### Geometry and pixels together

A resize is a transaction: the new size and the matching pixels commit together. If a client stalls, Engine keeps showing the last complete frame until the new one is ready.

### A window manager without client data

The window manager gets anonymous layout nodes and returns proposals. It can't see XIDs, window titles, process IDs, namespace identities or clipboard contents. It runs outside the rendering loop, so you can change layout policy without touching presentation or input.

### Namespace isolation

Trusted applications can share a namespace and use the familiar X11 object model. Applications that need isolation run in separate namespaces, where lookups across the boundary fail. A portal grants one transfer without opening either namespace to the other.

## Documentation

[Building on Sophia](docs/building-on-sophia.md) describes the component interfaces and how to use them. The [strategic roadmap](docs/strategic-roadmap.md) describes how parts of this repository will move into their own repositories under `sophia-org`. The [documentation index](docs/README.md) links to the architecture, protocol, configuration and security specifications.

Investigations and design decisions live in the [development notebook](docs/notes/README.md). Open work is tracked in [todo.md](todo.md); contributors should follow the [work-tracking guide](docs/work-tracking.md).

Agents can load the context for a task with `zk context task t319` (or `cargo-slot sophia cargo xtask context task t319`). The [context guide](docs/agent-context.md) covers section reads and handoffs.

## Status

Sophia is a research prototype, though it runs my desktop every day. X11 is the only application protocol so far, and the Rust X server implements part of it. Application compatibility and end-to-end testing are still in progress.

The window manager, shell, output service, screen lock, Factotum and inspection tools also use the shared core. Sophia supports authenticated connections and per-client namespaces. The [portal decision files](docs/sophia-portal-files.md) drive the session's X clipboard. In an [installed desktop test](docs/notes/milestones/5ux6kxmj-t142-confined-group-portal-acceptance-on-the-installed-v4-session.md), pasting from a confined browser into a shared terminal worked through both X selections. The portal refused the reverse clipboard transfer.

Screen capture works on both physical displays. Locking the screen or changing a display revokes old grants on time. In an [installed session with mirrored displays](docs/notes/investigations/hok3zvgt-deliver-the-admitted-observer-output-status-and-capture-path.md#current-resumption), all 32 captures succeeded. The session ran for more than five minutes, too briefly to judge long-term stability.

Only a protected output process named in the profile can take the output role. Without one, the session applies the profile itself. [Read-only window-manager inspection](docs/sophia-wm-inspection.md) has its own permission and endpoint. The [delivery plan](docs/notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md) lists what each role must prove.

Wayland is possible but off the roadmap. Someone could write a compatibility layer as a client of the planned 9P application frontend, carrying its clients as separate identities, once that frontend exists.

Agent and remote control over 9P is in development. Agents and remote operators use the same interfaces as every other client, each with its own identity. Observer, operator and driver are independent sets of grants, not special agent privileges, and each grant can be revoked. Private trials work in disposable desktops, including one over SSH. An ordinary login issues no operator grants yet. The [operator security guide](docs/sophia-operator-security.md) covers the design and its limits.

## License

Sophia uses the [BSD 3-Clause License](LICENSE).
