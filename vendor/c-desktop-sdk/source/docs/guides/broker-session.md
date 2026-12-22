# Broker session

Broker sessions now retain their submit handle across responses. The private
fields in public transaction storage have changed; rebuild consumers and
foreign-language bindings with matching headers. Receipt acknowledgement,
assembly cleanup and retry semantics are unchanged; see [API parity](../parity/api.md).

The developing broker API (`sophia_broker_session.h`) retains one request and
submits its one- or two-row response atomically. Startup borrows a quiescent 9P
client and an admitted root; it does not authenticate the caller. The caller
drives progress and acknowledgements, chooses explicit retries and closes the
borrowed descriptor on failure. The session never reconnects or replays work.
Independent C/Rust peers pass Sophia's generic export and protected-launch gates.
Sophia's live broker now uses the Rust counterpart. Performance acceptance and
the full desktop SDK release audit remain open. See [broker parity](../parity/broker.md).
