# Native text trial

The [native text trial](../../spec/native-text-files.md) uses a dedicated
attached connection per focus. Pass its idle pipeline and root to
`sophia_text_client::Client::start` with the assigned role and flags.
Drive `poll` from `io_interest` with your deadline. Apply each editor
event once, then `answer` with an Ack and the new bounded snapshot if
permitted. An empty context replaces any earlier snapshot. A method
can answer only its current Compose. Copy the event identity unchanged.
Local validation errors leave that event outstanding. On End, wire
failure or expiry, drop the client and clear held keys and composition.
Do not replay an uncertain answer. This trial has no default listener.
