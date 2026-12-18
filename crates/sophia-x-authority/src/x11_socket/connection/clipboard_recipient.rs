/// Advances an X recipient's INCR delivery when the requesting client deletes
/// the delivery property, and ends one whose property another write replaced
/// or another client deleted. Change events are read before PropertyNotify
/// routing filters them, so a recipient that never selected PropertyNotify is
/// served the same way. Nothing is scanned while no payload can reach the
/// INCR threshold.
#[cfg(unix)]
fn advance_clipboard_recipient_incr(
    state: &X11CoreSocketServerState,
    routing: &XServerFrontendRouteRegistry,
    namespace: NamespaceId,
    client: AuthorityClientId,
    output: &mut XDispatchResult,
) -> Result<(), X11SetupSocketError> {
    if !state.clipboard_incr_reachable() {
        return Ok(());
    }
    let changes = output
        .outputs
        .iter()
        .enumerate()
        .filter_map(|(index, output)| match output {
            crate::XClientOutput::Event(XClientEvent::PropertyNotify {
                window,
                atom,
                sequence,
                new_value,
                ..
            }) => Some((index, *window, *atom, *sequence, *new_value)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let executor = XServerFrontendClipboardExecutor {
        state: state.clone(),
        routing: routing.clone(),
    };
    let mut inserted = 0;
    for (index, window, atom, sequence, new_value) in changes {
        let key = (namespace, window, atom);
        if new_value {
            // Any write replaces a delivery's property; its delete is stale.
            state
                .runtime
                .lock()
                .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?
                .drop_clipboard_recipient_incr(key);
            continue;
        }
        if let Some(XClientEvent::PropertyNotify {
            window,
            atom,
            time,
            new_value,
            ..
        }) = executor.advance_recipient_incr(key, client.raw())?
        {
            output.outputs.insert(
                index + 1 + inserted,
                crate::XClientOutput::Event(XClientEvent::PropertyNotify {
                    sequence,
                    window,
                    atom,
                    time,
                    new_value,
                }),
            );
            inserted += 1;
        }
    }
    Ok(())
}
