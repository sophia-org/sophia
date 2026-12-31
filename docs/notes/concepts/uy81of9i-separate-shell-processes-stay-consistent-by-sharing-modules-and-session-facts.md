---
id: uy81of9i
date: 2026-12-30
kind: concept
status: draft
tags: [concept, shell, services]
---
# Separate shell processes stay consistent by sharing modules and Session facts

A desktop shell made of several processes can look and behave like one program.
The look comes from code and theme files that every process loads. Agreement
about live state comes from one owner of each fact. Neither needs the processes
to share an address space, and neither needs them to talk to each other.

This note records the reasoning from a review of a large single-process QML
shell on 2026-12-30. It proposes no role or wire change. The gaps it led to
are tasks in a [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md). Sophia stays
[independent of any particular shell](../../style-guide.md#shell-and-wm-independence-required),
so nothing here adds a toolkit type, a named client or a client-specific test to this
repository. A toolkit backend built on these ideas belongs downstream and uses
only the published contracts and SDKs.

## The shape

```text
      shared modules and theme   (the same read-only files)
        /        |        |        \
      bar    launcher    dock     lock        separate processes
        \        |        |        /
        one endpoint and one set of grants each
                     |
                  Session / Engine
```

Each process is an ordinary admitted component, as the
[component proposal](k2d9l42p-native-shell-components-compose-through-explicit-scoped-grants.md)
describes and the [composition contract](../../desktop-composition.md) now
implements for a bar, a launcher, a dock and an edge provider. Session fixes
each role before launch. The processes may come from one project and one
source tree. Sophia neither knows nor cares.

Split by trust and by failure, not by widget. A bar and its own popouts belong
together because they coordinate constantly. A
[lock provider](../../sophia-lock-files.md) runs alone, draws only, and never sees what the user types.

## What a single process gives, and where it comes from here

**A uniform look** comes from shared widget and style modules. Several processes
that load the same files draw the same buttons. The modules must be purely
visual for this to work. Any module that reaches into a compositor, a window
list or a host service carries authority with it, and that part has to move
behind a grant.

**Widgets that agree** is the part that needs Sophia. Inside one process, a
single audio or battery object feeds every widget, so two of them cannot show
different volumes. Across processes that guarantee disappears unless something
outside them holds the value. Without it, each process would open its own
connection to the host's sound or power service. That would put host authority
in every process that draws pixels, repeat the host-specific code in each one,
and let their values drift.

**Coordination**, such as one popout closing when another opens, should come
from Engine's focus and dismissal rules, not from messages between components.
Sophia does not do this yet. Under the current pixel path only a bar holds a
popout, one at a time. An outside press dismisses it and a lock withdraws it,
and nothing found closes it when the launcher opens. t537 and t538 own the
missing rules.

**A theme that changes everywhere at once** has no mechanism today. Each
component presents its own frames, and I found no contract that commits frames
from several components together. Components also cannot watch a common theme
file today, because each may read one `config` path and has an empty home.
t539 owns a shared read-only theme source. Components that follow one may
still change a frame or so apart, which is acceptable for a first version. An
atomic switch would be a new Engine obligation and needs its own driver.

## The shared owner of live state already exists

The [services role](../../sophia-service-files.md), accepted on 2026-12-29 by
its [decision](../decisions/9xu57t8z-serve-host-facts-through-one-services-role-with-provider-and-reader-profiles.md),
is that outside owner. One confined provider for each service translates the
host's interface into bounded facts. Session keeps only the newest value and
serves the same object to every granted reader. A value expires when its
provider goes quiet, so a reader hides it instead of showing a stale figure.

Three of its properties matter to a shell made of several processes:

- A bar, launcher, dock or edge component may each hold one reader connection,
  four in all. That matches the four component places.
- Readers never learn of each other, and a provider never learns who reads.
- Reading is what creates demand. A component with no use for a service should
  not hold the connection open.

The state on 2026-12-30, from the
[plan](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t110):
`system` and `battery` are done, `volume` lacks two macOS trials, and `network`
has its contract revision but no provider. Media, Bluetooth and brightness
follow, and a tray comes last. Notifications, idle observation, a window feed
for a dock and a background role are separate contracts with their own tasks.
A shell that shows them has nothing to read until those land.

## Shared does not mean ungranted

The role denies everything by default, and each component names the services it
reads. It is fair to ask whether read-only state needs that. The accepted
design says it does, for three reasons the contract gives or implies:

- Facts disclose. Battery state shows when the user plugs in, and the contract
  gives that as the reason for its own grant. Network facts disclose more.
- Reading costs. A reader's connection is what makes a provider sample.
- Actions are separate grants already. Reading the volume never brings the
  right to change it, and the right to lock never brings the right to shut down.

The grant does not get in the way of consistency. An operator who wants every
component to see the same state lists the same services on each. The choice
stays in the profile. Making status ambient for every admitted client would
reverse the accepted decision and needs a successor decision, not a quiet
default.

## What a downstream toolkit backend would do

This is a sketch for the downstream project, recorded here only so the Sophia
side is clear. A backend for a QML shell framework would:

- start one small process for each role, each with its own entry file, and let
  Session decide what that process may do;
- map the framework's panel and popup types to the role's allocation, and draw
  offscreen into images it submits;
- expose granted facts as ordinary objects, and leave an ungranted or withdrawn
  service absent so that a widget hides instead of failing.

The [reference-client audit](../../shell-reference-client-audit.md) names
offscreen rendering through Qt's render control as an untested hypothesis and
lists what a prototype must show. An earlier adapter of this kind was set aside
when Lom became the driving content client (t035, closed 2026-12-18). This note
does not reopen that work. The
[investigation of 2026-12-30](../investigations/itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md)
found that such a backend should not start yet: a component receives no
pointer position, no keys outside the launcher and one popout, and those are
Sophia's gaps to close first. Once they are, the smallest useful trial is a bar and a launcher in
two processes that share one theme and one widget module. They should look like
one desktop, and ending the launcher should leave the bar untouched.

## Evidence and its limits

The review read the `quattro` branch of Omarchy at `045aa1b5e`. Its shell is one
long-running process of 189 QML files and about 70,000 lines. Of those files,
142 import neither the framework's Wayland module nor its Hyprland module.
Layer-shell properties account for 92 bindings in 32 files, and about 23 files
use Hyprland's window, workspace and dispatch interfaces. The project's own
documentation says its plugin facades are not a sandbox.

A sandboxed run on Xvfb with Quickshell 0.3.2 started and stayed up. With the
layer-shell bindings present the bar windows collapsed. With them removed the
windows took the expected size and place, but drew nothing, and the cause was
not found. None of this ran on Sophia. The run's files were temporary and are
not retained, so these figures are a record of what was seen, not evidence that
can be reopened.

## Connections

The [capability map](../../native-desktop-capabilities.md) records what a
native component can use today. The [task ledger](../../../todo.md) owns the
state of t110 and of every task named above.
