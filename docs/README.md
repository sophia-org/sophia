# Sophia Documentation Map

Sophia documentation is divided by purpose. A document's role determines what
wins when prose disagrees.

## Proposed Constitution

- [Specification](specification.md) is the **unratified discussion draft** for
  project invariants, hard non-goals, compatibility admission, and amendment
  rules. It does not override the normative architecture documents yet.

## Orientation

- [Agent development](agent-context.md#disposable-development) starts with
  read-only 9P inspection and shows how to test a change on a disposable desktop.

- [GPU panel over 9P](panel-sheet.md) explains the deployed single-output bar, copy ownership, diagnosis and recovery.
- [One 9P pixel file](sophia-pixel-pull-v1.md) binds application windows and [revision 19 components](sophia-shell-pull-v1.md) to the same private intake and release records.
- [Shell revision 20](sophia-shell-r20.md) defines pointer and overlay
  extensions for the bar. Linux has an
  [opt-in pointer implementation](building-on-sophia.md#pointer-input-for-a-bar-and-its-popout).
  Revision 19 is the default. The overlay remains a draft.
- [Shell revision 21](sophia-shell-r21.md) is a draft that adds named
  openings and keys in a popout to revision 20. No host offers it.
- [Shell revision 22](sophia-shell-r22.md) is a draft that lets one bar
  connection hold a bar on every logical output. No host offers it.
- [Admin files, version 2](sophia-admin-files-v2.md) is a draft that lets a
  caller ask a component for a named opening. No host serves it.
- [Retained frames for revision 18](sophia-shell-transfer-frames-v1.md) adds an explicit frame profile for accepted CPU resources.
- [Shell transfers into Session storage](sophia-shell-transfer-v1.md) defines the revision 18 bar profile and the conditions for admission.
- [Shared pixel memory contract](sophia-shared-pixel-memory.md): accepted, version 1, not enabled on any host; storage guarantees a host must prove, the pixel ring's grant, publication, copy, release and limits.
- [Application pixels, version 2](sophia-application-pixels-v2.md) defines the explicit choice for two reviewed applications on one Linux desktop and the guarantees Session reports.
- [Choosing CPU pixels or GPU buffers](native-rendering-choice.md): app/user choice, hybrid renderers, current APIs and measurement.

- [Native desktop capabilities](native-desktop-capabilities.md) maps current
  developer operations, authority boundaries, evidence and protocol gaps;
  reference clients are not a commitment to implement a complete desktop UI.

- [Choose what starts with your desktop](desktop-composition.md) explains where
  users select their WM, shell, and login applications, how component settings
  stay private, and how existing Hagia profiles migrate.

- [Building on Sophia](building-on-sophia.md) is the map for third-party
  developers: which component owns what, which protocol each piece speaks, and
  how a window manager, a shell, or a full desktop environment composes from
  them. Start here; every section links to the document that owns its detail.

- [Strategic Roadmap](strategic-roadmap.md) defines the staged migration from
  monorepo incubation to an autonomous multi-repository ecosystem under
  sophia-org, outlining velocity vs. purity trade-offs and extraction gates.

## Normative Architecture

- [Immutable Shared Buffers (ISB) and the shell/lock image channel](sophia-image-channel.md)
  specifies descriptor custody and layouts. t338 delivered the sealed-memfd
  implementation. ISB is the chosen CPU image architecture; retiring byte
  uploads remains t331 migration work. DMA-BUF waits for proven renderer completion.
- [Architecture](architecture.md) defines process ownership and the boundaries
  between Engine, protocol authorities, runtime, WM, portals, and chrome.
- [Engine Architecture](engine-architecture.md) defines the domains inside
  Sophia Engine, their ordered visual data flow, the current Rust module map,
  and the precise scope of the compositor role.
- [Compositor Graphics](compositor-graphics.md) defines the renderer-neutral
  display list, native primitive lowering, cached text strategy, damage rules,
  and Niri architectural reference for compositor-owned content.
- [Rendering foundation for WMs and shells](rendering-foundation.md) records
  existing mechanisms, the proposed generic WM presentation boundary, its ASCII
  architecture diagram, and the remaining protocol and input work. The proposed
  extension does not yet change the normative wire contracts.
- [Multi-Monitor Per-Head Composition](multi-monitor-composition.md) defines
  how one logical Engine scene becomes distinct native compositions for
  mirrored and extended display heads, including content variants, head-local
  damage, scheduling, and joined retirement.
- [Namespaces and Portals](namespaces-and-portals.md) defines session identity,
  admission, isolation profiles, capabilities, portal lifecycle, and
  cross-namespace failure behavior.
- [Portal authority](portal-authority.md) explains the common owner, protocol
  adapters, transport custody and retained-access lifetimes with ASCII diagrams.
- [Portal policy files](portal-policy-files.md) specify how a separately
  admitted provider can allow one request or deny it.
- [Portal handoff files](portal-handoff-files.md) specify a one-use
  open, save or URI delivery on a dedicated client connection.
- [Notification files](portal-notification-files.md) describe how a sender
  replaces a notice and how the presented edge returns one result.
- [Broker files](sophia-broker-files.md) and [portal files](sophia-portal-files.md)
  specify separate 9P admission, bounded custody and record layouts.
  [Portal client files](portal-client-files.md) describe the recipient view.
- [Data-Oriented Design](dod.md) defines the packet, snapshot, typed-ID, and
  private-state rules used across those boundaries.
- [Style Guide](style-guide.md) defines source-layout and implementation
  discipline.
- [Development Tooling](development-tooling.md) defines production/development
  dependency direction, canonical checks, and presentation ownership.
- [Configuration files](config-files.md) specifies KDL 2 syntax, includes,
  editor integration and live saves. The [settings reference](config-settings.md)
  lists desktop arguments, properties, limits and defaults.
- [Configuration](configuration.md) defines ownership, source precedence,
  validation and activation.
- [Scripting Sophia](scripting.md) defines the implemented experimental contract
  for session-owned scripting, generic WM/shell integration, caller authority,
  namespace boundaries, and the `sophia msg` CLI.

Normative documents describe both current and target contracts. They must label
unimplemented target behavior explicitly.

A developer implementing a native replaceable role starts with the [Sophia
Native Protocol Family](sophia-policy-ipc.md) for the common wire and lifecycle
contract, then reads the role-specific specification for the facts and
candidates that role may exchange.

- [Sophia WM API](sophia-wm-api.md) defines the versioned, metadata-blind native
  policy contract shared by Sophia WMs and legacy compatibility profiles.
- [Sophia Native Protocol Family](sophia-policy-ipc.md) is the developer entry
  point for the shared language-neutral envelope, negotiation, lifecycle,
  source hierarchy, evolution rules, and per-role stability discipline.
- [Sophia Control v1](sophia-control-v1.md) specifies scripting authority,
  host-control opt-in, catalog generations, and owner-settled outcomes; the
  [administrative files](sophia-admin-files.md) carry it.
  The session service and `sophia msg` implement policy actions, confirmed
  restart, `reload-profile` and `logout`; delegated access remains unadvertised.
- [Operator security](sophia-operator-security.md) specifies the private
  enrollment and SSHSIG trial, the Session-only Factotum extensions and
  the remaining remote access requirements. The [operator file contract](sophia-operator-files.md)
  describes the command and inspection streams after admission.
- [Read-only WM inspection](sophia-wm-inspection.md) specifies the independently
  enabled host observer, sanitized records, bounded cursors and `sophia inspect wm`.
- [Sophia Indicator Descriptor](sophia-indicator-descriptor.md) defines the
  policy-authored desktop status carried on the layout commit, the bounds that
  cannot change later, and the rendering tiers that consume it.
- [Descriptor shell files](sophia-shell-descriptors.md) defines the admitted
  9P descriptor, tabs, shortcut/reference and launcher profile, including
  candidate custody and presentation-dependent work-area changes.
- [WM v1 Freeze Surface](wm-v1-freeze-surface.md) enumerates which retained port
  rows can force a `sophia_wm_v1` layout change, what each expansion move costs,
  and the decisions that must be settled before the freeze forecloses them.
- [Triad Port Ledger Pointer](triad-port-ledger-pointer.md) locates the external
  freeze gate that lives in the Hagia repository and summarizes its row states.
- [Target-Resolved Input](target-resolved-input.md) defines presented-state
  target resolution, profile-scoped application arbitration, bounded capture,
  paced continuous values, independently authorized region-local coordinate
  disclosure, and revocation epochs for future shell interaction.

## Architecture Rationale

- [Bounded native frame transactions](native-frame-transactions.md) proposes
  `FrameCommit` over the existing 9P control plane and owned-ring pixel path.
  It records the measured CPU gap, performance target, ASCII design and bounded
  TLA+ evidence; wire implementation and performance acceptance remain open.
- [Architectural Alignment And Evidence Policy](architectural-alignment.md)
  assigns temporal, relational, arithmetic, and executable claims to their
  active validation gates and records what those gates do not prove.
- [Sophia and Wayland](sophia-vs-wayland.md) compares protocol boundaries,
  failure domains, input disclosure, and evolution policy without treating a
  typical implementation as universal or target Sophia behavior as shipped.
- [Protocol Frontend Candidates and Display Models](protocol-frontend-candidates.md)
  distinguishes the accepted 9P application direction from other unpromoted
  frontend candidates and records their proposed boundaries.
- [Public interfaces over 9P2000.L](sophia-9p-control-bus.md) records the accepted
  target for WM, shell, administrative and application interfaces, with ASCII
  ownership diagrams, gradual migration criteria and open design questions.
  Namespace isolation and server authorization remain complementary.
- [Sophia's 9P2000.L profile](sophia-9p-profile.md) states the message subset,
  refusals and bounds the core serves, against the pinned upstream text.
- [Daily-driver 9P migration plan](notes/plans/jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md)
  sequences WM acceptance, Lom/Bemenu/Provlita shell migration, output and
  administrative roles, and per-role compatibility retirement.
- [9P architectural decision](notes/decisions/1uoozfl8-adopt-9p2000-l-as-the-target-public-interface-while-preserving-authority-boundaries.md)
  records acceptance of the direction, separately from implementation, wire
  freeze and physical acceptance.
- [State and Transition Discipline](state-and-transition-discipline.md)
  explains how transition systems, I/O automata, single-writer authority, and
  CALM make Sophia's separated authorities manageable. It also records the
  limited explanatory relationship to State-Action-Model. Rationale explains
  the normative architecture but does not override it; current conformance and
  implementation gaps belong in the dated research log and admitted todo.

## Subsystem Contracts And Current Status

- [Content Shells](content-shell.md) proposes the behavioral contract for
  custom shell content alongside the implemented descriptor model: explicit
  admission, panel/popout presentation, target-resolved input, and bounded
  resource lifetime. It is unimplemented and assigns no wire or configuration
  syntax.
- [Native Shell Reference-Client Audit](shell-reference-client-audit.md) records
  the Quickshell downstream baseline, generic panel/popout requirements, and
  the independent-client acceptance gate for future content support. It is
  preparation evidence, not an implemented content protocol.
- [Sophia X Server Frontend](sophia-x-authority.md) records the native X11
  frontend boundary, implemented surface, and remaining production gaps.
- [Sophia 9P Filesystem Frontend](sophia-9p-authority.md) defines the synthetic
  filesystem application frontend target alongside X authority, separate from
  desktop role services. Content formats and Plan 9 compatibility remain open;
  the checked-in scaffold is not an integrated frontend.
- [Sophia Window Manager API](sophia-wm-api.md) defines the native,
  language-neutral spatial-policy protocol. Legacy X11 WMs are porting
  references, not supported Sophia policy clients.
- [Service files](sophia-service-files.md) specifies how confined clients will read
  host facts such as processor and memory use. A Linux session starts
  the role, and both SDKs have a client for it.
- [Renderer Import Boundary](renderer-import-boundary.md), [Live Backend
  Dependency Policy](live-backend-dependency-policy.md), define backend/runtime seams.
- [Session Lock Coverage Diagnostics](session-lock-diagnostics.md) defines the
  internal retirement observation used to qualify lock coverage after topology
  changes, separately from the provider wire contract.
- Installed desktop operations and release procedures live in niltempus.

Subsystem documents may describe implementation details, but they may not
override the ownership and trust rules in the normative architecture.

## Evidence And Active Work

- [X11 Compatibility Matrix](x11-compatibility-matrix.md) is the admission
  record for native X11 client behavior.
- [Validation](validation.md) lists reproducible validation commands and gates,
  including the bounded temporal models under `validation/tla` and the
  complementary relational/arithmetic models under `validation/architecture`.
- [Active Tasks](../todo.md) uses the todo.txt format for the open queue.
  [Work Tracking](work-tracking.md) defines ordering, completion, and zk integration;
  [Milestone Plans](notes/indexes/plans.md) retain scope and measurable exits.
- [Development Notebook](notes/README.md) contains linked investigations,
  concepts, milestone records, and the `zk` maintenance workflow.
- [Architecture Decision Records](notes/indexes/decisions.md) explain significant
  choices and their consequences; normative documents retain the current contracts.
- WM-specific design and desktop acceptance belong to their client repositories
  and niltempus.
- [Sophia Shell Interface Direction](sophia-shell-v1-direction.md) is the design
  note recording how `sophia_shell_v1` should be specified, the external shell
  evidence that method draws on, and how the experimental shell and WM
  contracts cooperate without sharing authority.

## Historical Material

- [Milestone History](notes/indexes/milestones.md) connects completed milestones,
  changes of direction, and the archived roadmap's original hierarchy.
- Imported sources are indexed by [date](notes/indexes/date.md) and
  [topic](notes/indexes/topic.md). Historical unchecked rows are not current work.
- [Notebook Migration](notes/migration.md) retains verbatim log and roadmap
  snapshots, hashes, date provenance, and old heading mappings. The former log
  and roadmap paths remain compatibility indexes; do not append to them.
- `research/xlibre/` preserves the retired XLibre prototype and its regression
  lessons outside the production workspace.
- `research/wayland/` preserves the retired Wayland frontend, tools, fixtures,
  and final subsystem contract outside the production workspace.

Historical documents are evidence, not current architecture. XLibre bridge
types, XComposite mirror paths, and prototype routed-input extensions must not
be cited as active Sophia interfaces.

- [Application launcher](application-launcher.md) defines native catalog selection,
  trusted-host execution and the revision-4 shell exchange.
