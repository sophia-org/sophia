// ShapeNotify goes to every client that selected it on the window, and to no
// other: not to the one that set the shape unless it selected it too (t454).

#[cfg(unix)]
fn route_shape_events(
    routing: Option<&XServerFrontendRouteRegistry>,
    runtime: &crate::XAuthorityRuntime,
    client: AuthorityClientId,
    output: &mut XDispatchResult,
) -> Result<(), X11SetupSocketError> {
    let mut retained = Vec::with_capacity(output.outputs.len());
    for item in core::mem::take(&mut output.outputs) {
        let crate::XClientOutput::Event(event @ XClientEvent::ShapeNotify { window, .. }) = item
        else {
            retained.push(item);
            continue;
        };
        for watcher in runtime.shape_watchers(window) {
            let watcher = AuthorityClientId::from_raw(watcher);
            if watcher == client {
                retained.push(item.clone());
            } else if let Some(routing) = routing {
                route_x11_peer_event(routing, watcher, event, "shape change")?;
            }
        }
    }
    output.outputs = retained;
    Ok(())
}
