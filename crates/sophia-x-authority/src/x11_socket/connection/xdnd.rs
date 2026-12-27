/// Takes the Xdnd messages dispatch accepted for Pt or Ps out of the
/// sender's outputs and relays them (t361). The Session hit test, the
/// portal policy and the execution fence are asked with no X lock held; the
/// runtime is retaken to apply, and drops what the drag outran meanwhile.
#[cfg(unix)]
fn relay_xdnd_messages(
    state: &X11CoreSocketServerState,
    routing: &XServerFrontendRouteRegistry,
    namespace: NamespaceId,
    client: AuthorityClientId,
    byte_order: XByteOrder,
    output: &mut XDispatchResult,
) -> Result<(), X11SetupSocketError> {
    let mut sent = Vec::new();
    output.outputs.retain(|item| match item {
        crate::XClientOutput::Event(XClientEvent::ClientMessage { bytes, destination, .. })
            if crate::xdnd::is_proxy_xid(*destination) =>
        {
            sent.push((*destination, *bytes));
            false
        }
        _ => true,
    });
    let Some(xdnd) = state.xdnd() else {
        return Ok(());
    };
    for (proxy, bytes) in sent {
        let (window, message_type, data) = crate::xdnd::XdndInbound::parse(byte_order, &bytes);
        let inbound = crate::xdnd::XdndInbound {
            namespace, client: client.raw(), byte_order, proxy, window, message_type, data,
        };
        let owns_source = state.client_for_resource(namespace, XResourceId::new(u64::from(data[0]), 1))?
            == Some(client);
        let relays = xdnd_step(state, xdnd, inbound, owns_source)?;
        route_xdnd_relays(routing, relays);
    }
    Ok(())
}

#[cfg(unix)]
fn xdnd_step(
    state: &X11CoreSocketServerState,
    xdnd: &crate::xdnd::XdndPortal,
    inbound: crate::xdnd::XdndInbound,
    owns_source: bool,
) -> Result<Vec<crate::xdnd::XdndRelay>, X11SetupSocketError> {
    let locked = |work: &mut dyn FnMut(&mut XAuthorityRuntime, &mut XAtomTable, &mut crate::XPropertyTable)
        -> Vec<crate::xdnd::XdndRelay>| -> Result<_, X11SetupSocketError> {
        let mut runtime = state.runtime.lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
        let mut atoms = state.atoms.lock()
            .map_err(|_| X11SetupSocketError::new("X11 atom table lock poisoned"))?;
        let mut properties = state.properties.lock()
            .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
        Ok(work(&mut runtime, &mut atoms, &mut properties))
    };
    let revision = xdnd.portal.fence.revision();
    let mut gate = None;
    let relays = locked(&mut |runtime, atoms, properties| {
        let mut owed = runtime.xdnd_flush(properties);
        owed.extend(match runtime.xdnd_receive(inbound, owns_source, revision, atoms, properties,
            std::time::Instant::now(), xdnd.idle) {
            crate::xdnd::XdndStep::Done(relays) => relays,
            crate::xdnd::XdndStep::Gate(next) => {
                gate = Some(next);
                Vec::new()
            }
        });
        owed
    })?;
    let Some(gate) = gate else {
        return Ok(relays);
    };
    let surface = xdnd.targets.presented_surface_at(gate.point.0, gate.point.1);
    let mut candidate = None;
    if let Some(surface) = surface {
        locked(&mut |runtime, _, properties| {
            candidate = runtime.xdnd_resolve(gate.namespace, surface, properties);
            Vec::new()
        })?;
    }
    let mut admitted = None;
    if let Some(candidate) = candidate
        && let Some(recipient) = state.client_for_resource(candidate.namespace, candidate.recipient)?
        && xdnd.admits(gate.namespace, candidate.namespace, gate.generation)
    {
        admitted = Some((candidate, recipient.raw()));
    }
    let revision = xdnd.portal.fence.revision();
    let mut applied = locked(&mut |runtime, atoms, properties| runtime.xdnd_apply(gate, admitted, revision, atoms, properties))?;
    applied.splice(0..0, relays);
    Ok(applied)
}

#[cfg(unix)]
fn route_xdnd_relays(routing: &XServerFrontendRouteRegistry, relays: Vec<crate::xdnd::XdndRelay>) {
    for relay in relays {
        // A departed peer ends its side of the drag through the sweep.
        if let Err(error) = routing.route_protocol_contained(AuthorityClientId::from_raw(relay.client), relay.event) {
            tracing::debug!("sophia_xdnd status=unrouted reason={error} content=redacted");
        }
    }
}

/// Ends orphaned drags without waiting for either side to speak again.
#[cfg(unix)]
fn sweep_xdnd(state: &X11CoreSocketServerState, routing: &XServerFrontendRouteRegistry)
    -> Result<(), X11SetupSocketError> {
    let Some(xdnd) = state.xdnd() else {
        return Ok(());
    };
    let revision = xdnd.portal.fence.revision();
    let relays = {
        let mut runtime = state.runtime.lock()
            .map_err(|_| X11SetupSocketError::new("X11 authority runtime lock poisoned"))?;
        if !runtime.xdnd_active() {
            return Ok(());
        }
        let mut properties = state.properties.lock()
            .map_err(|_| X11SetupSocketError::new("X11 property table lock poisoned"))?;
        runtime.xdnd_sweep(revision, &mut properties)
    };
    route_xdnd_relays(routing, relays);
    Ok(())
}

/// Wakes a few times a second while the routed service runs, so a drag
/// both sides went quiet on still ends. It holds no lock while it waits.
#[cfg(unix)]
pub(crate) struct XdndSweeper {
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(unix)]
impl XdndSweeper {
    pub(crate) fn start(executor: XServerFrontendClipboardExecutor) -> std::io::Result<Self> {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::Builder::new().name("sophia-xdnd-sweep".into()).spawn(move || {
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(std::time::Duration::from_millis(100))
            {
                if let Err(error) = executor.sweep_xdnd() {
                    tracing::warn!("sophia_xdnd status=sweep_failed reason={error}");
                    return;
                }
            }
        })?;
        Ok(Self { stop: Some(stop), thread: Some(thread) })
    }
}

#[cfg(unix)]
impl Drop for XdndSweeper {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
