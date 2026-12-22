# Broker session

The broker client starts from an exclusively owned, quiescent 9P pipeline and
admitted root: drive `startup::Opening`, transfer its `Opened` result, then drive
`session::Session`. It retains one request independently of journal consumption.
Respond once, acknowledge events explicitly and retry only when requested by the
application; disconnect never reconnects or replays. The supplied-root constructor
does not authenticate the caller. The `broker_peer` example demonstrates the
lifecycle against Sophia's generic export and protected-launch gates. Sophia's
live broker now uses this SDK. Performance acceptance and the full desktop SDK
release audit remain open; [broker parity](../parity/broker.md) records their limits.
