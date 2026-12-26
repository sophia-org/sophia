# WM protocol extraction

Source: signed local Sophia `d287b278c41deafe55940b515cf0ae86bdadf06f`, not on master yet. WM codec modules and passive policy models are copied;
IDs, geometry and support values are selected from their owning modules.
The codec error owner omits conversions for unrelated shell/Engine validation.
The cursor omits unused single-byte helpers; all WM codecs remain unchanged.
No Engine, X11 or IPC module is imported.

Source hashes for whole-file imports:

- `crates/sophia-protocol/src/wm_files.rs`: `04760f6a666026bc510bed154d91c3d78c9bc14e0564b665f4344841d856b531`
- `crates/sophia-protocol/src/wm_records.rs`: `abbdfff04fae87126def863be4f94dd375c5f8a83f2318563abe225df7ad0c51`
- `crates/sophia-protocol/src/wm_rows.rs`: `f6ac55ceeecdf6653a86961e6e9383b23a3ff13293f9244f13bf3944f48fb7f3`
- `crates/sophia-protocol/src/policy_scalars.rs`: `46d29ce6dd3857101a8d3a291989c8bc0389d4434a08cfe437e985f2d5a6ac31`
- `crates/sophia-protocol/src/policy_profile.rs`: `9a30bfc0935496b422ba4eced6ca688b00b67deca1ed4665068a449a452dbe3c`
- `crates/sophia-protocol/src/byte_cursor.rs`: `f3c8df09e2316ec6891529480111b96fa47f38a461324b93c1958633ff3c0b53`
- `crates/sophia-protocol/src/wm_files/admission.rs`: `50104cc1a24d9616ae2c28a980bdf9cae777a6801587c4c8663c2aba95f5b2e8`
- `crates/sophia-protocol/src/wm_files/arrays.rs`: `286354a0be88e2f1352fbbbe6b5a38447efd119310d444b643bc2808741a01f6`
- `crates/sophia-protocol/src/wm_files/codec.rs`: `499d7010bc7eb05e26710a8d55f5547b703d389550d49c46a15c859170bbf813`
- `crates/sophia-protocol/src/wm_files/controls.rs`: `daa7712f19084e8c786b40f358ceec132e8f5e5c42514594ffdf2c3038dc3e6b`
- `crates/sophia-protocol/src/wm_files/cycle.rs`: `c4ee31fc9df24b51b6e8dfa0380ff80894158780137bb2affa51bf8d73c1f6dd`
- `crates/sophia-protocol/src/wm_files/payload.rs`: `418bc88683dd3e80d29a0b65045b8b611c3904ccb7b7c82152147d95d4590023`
- `crates/sophia-protocol/src/wm_files/records.rs`: `4c63599ecc1d8360ab967766b3560d429354f8b38ff993cd7595cb3dbcb1067a`
- `crates/sophia-protocol/src/wm_records/configuration.rs`: `fda2c2f6d1a3af921084c84bc43cf21ac6c0154c58709ff01257511830e8797e`
- `crates/sophia-protocol/src/wm_records/indicator_steps.rs`: `68f0d3d96dd5bac8a7b94aa61c33723dd97652fa59bf3e750898eb4ad71d4f6e`
- `crates/sophia-protocol/src/wm_records/launch_origins.rs`: `d6d1de0dee9fa1823828ab4c82ab26ff4c61d1bd4f0aae1313faeca6932a14a6`
- `crates/sophia-protocol/src/wm_records/output_launch_contexts.rs`: `37e61faceb4f284e93ae1fa7b6be8930b0091820f3d882378279eef57e3da83e`
- `crates/sophia-protocol/src/wm_records/output_policy_keys.rs`: `0dd5c53dcac0f08e228c18eb5c41bf2d8c26967b2dc83e166b4329eee9a710f2`
- `crates/sophia-protocol/src/wm_records/presentation.rs`: `b2e9de1e42fbace70676b54e7daf02134fe6084883483a84a6000068edc4f1e9`
- `crates/sophia-protocol/src/wm_records/projection.rs`: `85a0eaca13a678f54871a4eb4cf16573cf5330e9be7b857a05675f5b48e4d333`
- `crates/sophia-protocol/src/wm_records/sections.rs`: `794985886079e12c96f28d70c496976f7431bf70684f37e38fcb7bbdcb730c7e`
- `crates/sophia-protocol/src/wm_records/snapshot.rs`: `73579ddd7641dcd25bbfe32f0175899613f97bc46406451f3ad9e9533654bac6`
- `crates/sophia-protocol/src/wm_records/tab_groups.rs`: `501101efac126576c2616a9d8a51c893a44885c2136e4d7ea332f713fcd86031`
- `crates/sophia-protocol/src/wm_records/translation.rs`: `698c78a13e07b07de5f77c0cf4ad6b1cd25e157ed9a891461d8e586ca11eab5d`
- `crates/sophia-protocol/src/wm_records/values.rs`: `844bacc4b1ccee66ecfbd94fe34cfeb1acd661f3f0dc260e56f8526fc1bb3cb6`
- `crates/sophia-protocol/src/packets/policy.rs`: `b1236e214535b69accbe055eae6af16d9806a9a57051800d97c0efd2638de705`
- `crates/sophia-protocol/src/packets/presentation.rs`: `29ee0974c8f12e9e8ca6c5f08850e6e11edc46fb6b1ece42a19bc613de9bcfd6`
- `crates/sophia-protocol/src/packets/tab_groups.rs`: `15d1fd7f7223655a66b6be09e7b5aa7e1653d2cf3c185b4261e56cb91869b93f`
- `protocol/sophia-wm-files-v1.kdl`: `0cf9cccc9f8faf67db78e216a4a2f59a6db55358ddfbe2bd1877fbba6525243b`
- `docs/sophia-wm-api.md`: `d862758ffa1ff6fd40d738c676dfaef4f836f2fbd4128086fd40df666e6090cd`
- `docs/sophia-wm-files.md`: `fcbd482c7a4dfcfdfbea3d043b046f847b3484936b55c85dd41526c170ed3b7e`
- `protocol/golden/sophia-wm-v1.records`: `8d7d5341addeb4fc21ef943d4621f8236d16d70f18987aa388896dff5795e298`
- `crates/sophia-protocol/src/presentation.rs`: `2c7bc5e1824630781b5b20eab7cdd2d4083762f6d5997f97e0ea3d1fd36f11bf`

Selected support values come from these source files at the same revision:

- `crates/sophia-protocol/src/ids.rs`: `2d49429dbf155d30b6d4ac12a5d41c0618e57d554cc688f5592ae67ea14c93f1`
- `crates/sophia-protocol/src/geometry.rs`: `27d0e7443da4baf8421de38ac22c54cecee92ca23e41cc0e477abbbe6fa77d99`
- `crates/sophia-protocol/src/codec_error.rs`: `7696a32183331bff7fda29e3038f5e2e7ed016c151dcdb8203f5f62b43990adf`
- `crates/sophia-protocol/src/packets/wm.rs`: `9f6b772bd62612bbdb6a5ea010dcdb6a5e48b3d472f22411ffae693f9083a495`
- `crates/sophia-protocol/src/packets/surface/layout.rs`: `432963d16cb3011e3e72067dc9506103cd2e562de432e14b7460657268716f5f`
- `crates/sophia-protocol/src/packets/surface/authority_surface.rs`: `99b5d25ec3a430749ab224e71a69a3d37d983125e6f564678051873bc4b9d96e`
- `crates/sophia-protocol/src/packets/translation.rs`: `8c7c11c86a36b58a79513ae820e4d8d785c6d2ffaba80082c665506ce0ff92d5`

The twelve integration test files and two shared fixtures come from
`crates/sophia-protocol/tests` at that revision. Imports name this crate and
the golden corpus path points to the SDK spec copy. The 75 checks cover
envelopes, capability gates, controls, complete arrays, reserved fields,
truncation, presentation, lifecycle, profiles and shared golden rows.

The KDL, API documentation, file documentation and golden corpus were compared
byte for byte with the C SDK's copies for Sophia t040. They match.
Generated `wm_rows.rs` is preserved byte for byte; its generator remains the
Sophia source owner. This crate adds no session state machine or authority.
