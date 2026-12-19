#[cfg(unix)]
#[derive(Clone, Copy, PartialEq)]
enum ClipboardProxyReply {
    Notify,
    Chunk,
    Oversized,
}

/// Takes a source's replies on an authority proxy requestor: its
/// SelectionNotify, each INCR chunk it writes, and a write refused for its
/// size. Deleting the property after a header or chunk is announced to the
/// source as an X requestor's delete would be, which asks for the next chunk.
#[cfg(unix)]
fn capture_clipboard_proxy_payload(
    state: &X11CoreSocketServerState,
    routing: &XServerFrontendRouteRegistry,
    namespace: NamespaceId,
    client: AuthorityClientId,
    byte_order: XByteOrder,
    output: &mut XDispatchResult,
) -> Result<(), X11SetupSocketError> {
    use crate::runtime::ClipboardSourceStep as Step;
    use ClipboardProxyReply as Reply;
    let Some((index, requestor, property, sequence, reply)) =
        output.outputs.iter().enumerate().find_map(|(index, output)| match output {
            crate::XClientOutput::Event(XClientEvent::SelectionNotify {
                requestor,
                property,
                sequence,
                ..
            }) => Some((index, *requestor, *property, *sequence, Reply::Notify)),
            crate::XClientOutput::Event(XClientEvent::PropertyNotify {
                window,
                atom,
                sequence,
                new_value: true,
                ..
            }) => Some((index, *window, *atom, *sequence, Reply::Chunk)),
            crate::XClientOutput::Error(error)
                if error.major_code == 18 && error.code == crate::XErrorCode::BadAlloc =>
            {
                let window = XResourceId::new(u64::from(error.resource_id), 1);
                Some((index, window, crate::X_ATOM_NONE, error.sequence, Reply::Oversized))
            }
            _ => None,
        })
    else {
        return Ok(());
    };
    // Every guard is released before the routing registry is touched.
    let step = {
        let mut runtime = state
            .runtime
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
        if !runtime.is_clipboard_proxy(namespace, requestor) {
            return Ok(());
        }
        let atoms = state
            .atoms
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 atom table lock poisoned"))?;
        let mut properties = state
            .properties
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
        // A refused or malformed source reply fails this conversion, not the
        // frontend: its error goes to the collector, which fails the requestor.
        let step = match reply {
            Reply::Notify => {
                output.outputs.remove(index);
                runtime
                    .receive_clipboard_source_reply(
                        requestor,
                        property,
                        &atoms,
                        byte_order,
                        &mut properties,
                    )
                    .ok()
            }
            Reply::Chunk => {
                let Some(step) =
                    runtime.receive_clipboard_incr_chunk(requestor, property, &mut properties)
                else {
                    return Ok(());
                };
                Some(step)
            }
            Reply::Oversized => {
                let Some(step) = runtime.refuse_clipboard_source_write(
                    requestor,
                    client.raw(),
                    &mut properties,
                ) else {
                    return Ok(());
                };
                Some(step)
            }
        };
        let continued = matches!(step, Some(Step::Continue));
        if !continued {
            properties.remove_window(namespace, requestor);
        }
        // Send while the runtime lock still covers the ended proxy, so a
        // collector's discard either precedes this send or sees it queued.
        let sent = match step {
            Some(Step::Done(payload)) => {
                let captured = payload.bytes.is_ok();
                Some(routing.source_payload_sender.try_send(payload).map(|()| captured))
            }
            _ => None,
        };
        (continued, sent)
    };
    let (continued, sent) = step;
    if continued {
        output.outputs.insert(
            if reply == Reply::Notify { index } else { index + 1 },
            crate::XClientOutput::Event(XClientEvent::PropertyNotify {
                sequence,
                window: requestor,
                atom: property,
                time: x11_server_time_msec(),
                new_value: false,
            }),
        );
        return Ok(());
    }
    routing.remove_clipboard_event_window(requestor).map_err(|error| {
        X11SetupSocketError::new(format!("clipboard subscription cleanup: {error}"))
    })?;
    let Some(sent) = sent else {
        trace_selection_transfer("portal_source_captured", false);
        return Ok(());
    };
    let captured = sent.map_err(|error| match error {
            TrySendError::Full(_) => {
                X11SetupSocketError::new("clipboard source payload queue is full")
            }
            TrySendError::Disconnected(_) => {
                X11SetupSocketError::new("clipboard source payload queue is disconnected")
            }
        })?;
    trace_selection_transfer("portal_source_captured", captured);
    Ok(())
}
