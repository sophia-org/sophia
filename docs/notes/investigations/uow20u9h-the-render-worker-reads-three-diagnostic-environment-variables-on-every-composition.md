---
id: uow20u9h
date: 2026-11-27
kind: investigation
status: closed
tags: [investigation, cpu, renderer]
---
# The render worker reads three diagnostic environment variables on every composition

## Question

The read-only pixel audit of 2026-11-26 listed environment lookups on the
render worker's composition path (finding C3). Do they cost anything on the
adopted panel workload, and can they be removed without changing behavior?
This is t346.

## Evidence

Read at Sophia `5a26720ae`. In
`crates/sophia-renderer-native-egl/src/gbm_platform/scanout/render.rs` the
composition path called `std::env::var` for
`SOPHIA_NATIVE_COMPOSITION_PIXEL_TRACE` once per composition.
`trace_dmabuf_lifecycle` and `trace_native_lifecycle` called
`std::env::var_os` for `SOPHIA_WAYLAND_DMABUF_DIAGNOSTIC` and
`SOPHIA_LIVE_SESSION_DIAGNOSTIC` on every call. Each lookup takes the
process environment lock and scans the environment.

The hp-02 profile of the adopted changing-panel baseline
(`~/.local/state/sophia-adopted-profile-result-01/analysis.json`) has
`getenv` on 4 of the 209 samples from other Session threads and on 1 of the
639 Session-owner samples. That is 5 of 1,018 selected samples, about 0.5% of
selected CPU. Those stacks include other environment lookups. They do not isolate the cost of these three calls.

No source in the renderer or backend crates sets or removes these variables
after startup, so a value read once is the value every later read would have
returned.

## Change

The three lookups are read once per process through `OnceLock`, as
`trace_worker_request` in the exporter worker already does. The one-shot
claim on the pixel trace is unchanged.

## Validation and limits

The full device-hidden `cargo xtask check` and the renderer crate's tests
passed on the change. The log and its hash are in
`~/.local/state/sophia/development-evidence/render-env-once-01/`.

The device-hidden tests do not run a GL composition, so the changed lines are
compiled and type-checked but not executed by the gate. No native CPU
comparison was run or requested: the expected effect is smaller than earlier
native comparisons on this workload could resolve. The same lookup pattern in
the X authority (`image/trace.rs`, `runtime/present_pixmap.rs`) is left
alone because it does not appear in this profile.
