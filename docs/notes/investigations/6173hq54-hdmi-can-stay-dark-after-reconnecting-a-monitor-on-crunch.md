---
id: 6173hq54
date: 2026-12-20
kind: investigation
status: awaiting-physical-acceptance
tags: [investigation, gpu, topology]
---
# HDMI can stay dark after reconnecting a monitor on crunch

## What happened on December 20

Two attempts on tty4 stopped before Sophia started. Linux saw HDMI-A-2
disconnect on the first attempt but never reported its return in 45 seconds.
The operator confirmed the cable was back in during the second attempt.
An explicit detection request still reported disconnected. AMDGPU logged
two failed reads of the monitor's identification data. Both attempts
restored the usual forced output setting.

At the next login to `niltempus-22323d2dc94f5acfaffd`, the integrated
GPU's Dell P2319H was black. With force-on and the firmware EDID, Linux
reported HDMI-A-2 connected, enabled and powered on. Reseating the cable
once restored the picture in the same session. The reported state was
identical before and after. DP-2 stayed enabled and Sophia logged no new
topology commit. Neither the cause nor a reliable recovery is established.

Retained evidence on crunch under `~/.local/state/t331/seat-review-ZarBtm2T/`
includes `hdmi-return/{RESULT,SECOND-RUN,KERNEL}.md` and
`black-mdvrqzuZ/RESULT.md`. The [scope decision](../milestones/ri9ra3bi-defer-physical-hdmi-recovery-after-shell-software-checks.md)
separates these observations from the software checks.

## t366

Leave this deferred until an attended investigation is requested. First
establish reliable automatic removal and return outside Sophia. Record
what the operator sees separately from connector and kernel events.

For physical acceptance use the [contained GPU checks](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#hotplug-package-december-18)
on one identified candidate. Match the child, selected device, excluded
devices and Lom adapter to the grant. Trace reservations, retained backing
and native retirement across removal and return. Verify fresh grants,
continued progress on the other display and visible updates on both.
A forced connection or a picture restored by reseating alone cannot pass.
