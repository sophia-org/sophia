---
id: r01dsktp
date: 2026-12-27
kind: plan
tags: [plan, milestone, release]
---
# Sophia 0.1: a usable everyday desktop

This plan says what the first release is and in which order its parts come. The state of each task is in
[todo.md](../../../todo.md), under the label `+release-0.1`. The [work-tracking contract](../../work-tracking.md) applies.

## What 0.1 is

Decided by niltempus on 2026-12-27:

- There is no public release for now. The goal is a stable everyday desktop for niltempus first. This plan keeps the
  name 0.1 for that goal, and a public release is a decision of its own afterwards.
- Someone can use Sophia with Hagia, Lom and Bemenu as the desktop they work on every day, on Linux, with X11
  applications.
- It waits for the shared pixel path. Shells and applications use one way to hand over pixels, and the older pixel ring
  is gone.
- Media keys work.
- The screen can be shared in a video call ([t532](#t532)).

The interfaces are not final in 0.1. The release notes must say so.

## Critical path

Each stage needs the one before it, except where the text says otherwise.

| Stage | Tasks | Done when |
| --- | --- | --- |
| 1. Everyday faults | t517, t518, t522, t430 | A slow or missing monitor does not end the login while another one works, programs can close at logout, and media keys work. |
| 2. Shared pixel path, built | t533, t461 | The whole shell runs on the shared contract in an isolated session, with the older ring as the comparison. |
| 3. Shared pixel path, measured | t466 | The paths are compared on a real monitor. niltempus permits the run and gets the result. |
| 4. Shared pixel path, in use | t444, t461, t492 | The contract's guarantees hold on Linux, both SDKs are released, every caller has moved, and the older ring is removed. |
| 5. Release candidate | t101, t045 | One signed release holds all of it, and its packages, grants and rollback are checked. |
| 6. Accepted on real hardware | t081, t297, t387 | The desktop, the lock, recovery, output changes and suspend pass on that exact release. |
| 7. Record | t020, t021 | The evidence is reviewed and the result is recorded. |

Stage 1 does not wait for the pixel path, and stages 2 to 4 do not wait for stage 1. Both must be finished before
stage 5.

Direction for the guarantees on Linux, approved by niltempus on 2026-12-27: pixels move into storage that Session owns
([t533](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t533)). Until the
guarantees hold there, Linux offers no pixel ring under the [contract](../../sophia-shared-pixel-memory.md).

## Proposed for 0.1, not decided

- screenshots by key, with a choice of area and a copy to the clipboard
- a wallpaper
- keys that copy, cut and paste in any application
- rules for single windows, such as opening one floating
- notifications of X11 applications
- the battery in the panel
- locking when idle and before suspend
- a guide with which someone else can install the desktop

## Not in 0.1

macOS and FreeBSD, tray icons, animations (t531), HDR, variable refresh, warmer colors at
night and switching between several shells. Input methods for Chinese, Japanese and Korean are missing, and the release
notes must say so.

## What may join

A new fault joins 0.1 only if it ends a session, loses data or breaks security. Everything else waits.

## t532

Added on 2026-12-27 by niltempus. In an ordinary X11 browser, a person can share a whole screen or one window in a video
call.

Known so far: two capture programs got correct answers to their requests for the pointer (t353). Whether they, or a
browser, also get the picture is not shown.

- A program sees other windows only after the person has allowed it. Sophia itself draws no prompt, so the permission
  comes from the profile, a key or a separate program. Which one is still to be decided.
- Nothing can be captured while the session is locked, and locking ends a running share.
- The person can end a share at any time.

Exit: a browser shares a screen and a single window in a guest, with the right picture and pointer. Without permission it
gets nothing of other windows. The CPU cost at 2560x1440 is measured, and one real call works on the installed desktop.
