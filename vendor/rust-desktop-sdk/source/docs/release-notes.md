# Release notes

## 0.3.0

The t317 development branch adds `Pipeline::auth` and `attach_with_afid`,
plus authentication qids and records. `sophia-launch-client` builds Sophia's
local launch conversation on those generic wire primitives. This is not a
claim that deployed roles require authentication.
New public enum variants require downstream exhaustive matches to be updated.
The profile copy describes Sophia's candidate opt-in export seam.

Adds `sophia-lock-protocol`, the lock provider's experimental file contract
codec (no client), and `Pipeline::write_secret` in `sophia-9p-client`, which zeroes
every copy of a secret request it leaves behind. Both are additive.

## 0.2.0

The SDK uses the file wire exclusively. The socket compatibility crate,
feature, connection API and frame corpora are removed. `connect_from_env`
requires `SOPHIA_SHELL_9P_SOCKET` and refuses any `SOPHIA_SHELL_SOCKET` value.
Recovery uses a complete compatible older desktop release.
