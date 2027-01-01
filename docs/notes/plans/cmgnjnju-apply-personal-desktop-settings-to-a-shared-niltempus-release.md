---
id: cmgnjnju
date: 2027-01-01
kind: plan
tags: [plan, milestone]
---
# Apply personal desktop settings to a shared Niltempus release

## Scope and exit

The same Niltempus release should start on a laptop and a workstation
without a connector, PCI address or home directory from the build machine.
Niltempus owns the package and login policy. Sophia owns the output
resolver, input settings and the limits of a personal override. The
first change is confined to output policy in `sophia-config`.

## Task details

### t551

Give an adaptive profile an explicit way to enable usable unnamed
outputs at preferred modes with automatic scale. Preserve the existing
strict, fallback and inheritance behaviour when the option is absent.
Explicit exclusions win. Keep the last valid layout and report why a
connector could not be used. The host supplies which devices the
session can present on. An unsupported dock must leave the laptop
panel usable. Test connected but disabled connectors, exclusions,
unavailable devices, missing displays and a second display returning.

The remaining Sophia work for Niltempus n003 and n004 includes separate
touchpad and mouse scrolling, optional home-relative component and lock
settings, and the local time zone for the bar. Keep settings paths
under the existing personal file checks. A missing optional file uses
the shipped defaults.

A personal `~/.config/sophia/desktop.kdl` may override output choices,
input preferences, workspace assignment and focus. Terminal, browser
and shortcut choices refer to approved applications or existing actions
by identifier. They cannot introduce commands, arguments, includes,
components, a lock provider, agent access, devices or grants. Reject a
bad override as a unit. Report the error and keep defaults at login or
the last accepted settings on reload.

Verify one package with no personal file, the two-monitor layout and
refresh rates restored by a personal file, and a bad or unauthorized
file that cannot prevent login or expand access. Keep existing defaults
through the migration check. Record the build, test inputs and separate
hardware evidence before switching the generic profile.

### Login account

For the packaged Linux login, Session and the intake helper belong under
`/sophia-pull/u<uid>/owner` in the `session` and `intake` groups respectively.
Sophia derives the decimal UID from its effective identity before spawning
the helper. The login package must supply the matching intake directory.
The existing UID 1000 layout remains valid for that account. Keep placement
checks separate from proof that the installer can create a fresh login and
tear it down for a second account.

## Connections

Niltempus plan `utb3z9do` and decision `zhn4zqxw` describe the package
and the personal file. Follow the [adaptive output policy](cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md)
and track status in [the Sophia ledger](../../../todo.md).
Full DisplayLink output and automatic locking on idle or lid closure
are later laptop work, outside the settings change. Skipping an unusable
connector does not establish that it can drive a screen.
