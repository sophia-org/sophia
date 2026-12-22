# CPU images and shared buffers

CPU images use **Immutable Shared Buffers (ISB)**, currently backed by sealed
memfds. The buffer builders are `create_isb` / `finish_isb` in Rust and
`sophia_ip_isb_create` / `sophia_ip_isb_finish` in C. Names changed together;
source-kind numbers, discovery strings and seal enforcement are unchanged.
Image adapters require ISB and never select byte fallback. Shell clients may
enable the adapter after negotiated Limits, including dock and launcher roles.
Shell and lock byte-upload APIs have been removed. CPU images require the ISB adapters; passive legacy record codecs remain available for conformance checks.

Mapped ISB builders fill pixels in place, with no staging copy: Rust's
`create_mapped_isb` (the `sophia-isb` crate's `MappedIsb`) and C's
`sophia_ip_isb_create_bounded`. Both check dimensions and the caller's resource
bound before allocating, seal the size at creation, exclude the mapping from
`fork` and verify every seal on finish; see
[the mapped builder contract](../parity/api.md#mapped-isb-builder-2026-10-18).

Native launchers can adopt a settled ISB into their resource lifecycle with
Rust's `adopt_native_image` or C's `sophia_ns_adopt_image`; see
[the adoption contract and coverage](../parity/api.md#native-isb-resource-adoption-2026-10-18).

Rendering into owned-ring pixels on a CPU worker uses the existing pixels/offer
pair with [caller-managed custody](owned-ring-worker.md). Keep the mapping alive
until the worker stops; disconnect is not permission to unmap it.
