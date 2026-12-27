// The crossing events of one pointer move, written to a client: the core
// EnterNotify and LeaveNotify the protocol owes along the path, each where
// the client selected it, and the XI2 crossings it selected. Included by
// control_writer.rs beside writers/input.rs; one module with it (t211).

/// What a pointer move's crossings are written from.
struct X11PointerCrossingWrite<'a, W: std::io::Write> {
    stream: &'a mut W,
    byte_order: XByteOrder,
    sequence: u16,
    /// The window the pointer was in, None before anything was observed.
    previous: Option<XResourceId>,
    /// `previous` is a window of another client, which this one's table need
    /// not know, and whose leave is not this one's to hear.
    elsewhere: bool,
    /// The window the pointer is in now.
    to: XResourceId,
    out_type: u16,
    in_type: u16,
    mode: u8,
    event: XAuthorityInputEvent,
    input_authority: Option<&'a Arc<Mutex<crate::XInputAuthorityState>>>,
    namespace: NamespaceId,
    core_event_selections: &'a Arc<Mutex<XCoreEventSelectionState>>,
    focused_surface_window: &'a AtomicU64,
    root: XResourceId,
    xi_pointer_crossing_mask: u16,
}

fn write_x11_pointer_crossings<W: std::io::Write>(
    write: X11PointerCrossingWrite<'_, W>,
) -> Result<(), X11SetupSocketError> {
    let X11PointerCrossingWrite {
        stream,
        byte_order,
        sequence,
        previous,
        elsewhere,
        to,
        out_type,
        in_type,
        mode,
        event,
        input_authority,
        namespace,
        core_event_selections,
        focused_surface_window,
        root,
        xi_pointer_crossing_mask,
    } = write;
        if let XAuthorityInputEvent::Pointer(pointer) = event {
            // Read before the selections are held: the focus
            // records take the authority first and then the
            // selections, and this writer must not hold them in
            // the other order.
            let pressed_keys = match input_authority.as_ref() {
                Some(authority) => authority
                    .lock()
                    .map_err(|_| {
                        X11SetupSocketError::new("X11 input authority lock poisoned")
                    })?
                    .pressed_keys(namespace),
                None => [0; 32],
            };
            let selections = core_event_selections.lock().map_err(|_| {
                X11SetupSocketError::new("X11 core event selection lock poisoned")
            })?;
            // The protocol's crossings for the move, from the
            // window the pointer was in (the root before anything
            // was observed) to the one it is in now, each written
            // to the client only where it selected that half, with
            // its detail, its child and coordinates in its own
            // window; a KeymapNotify follows each EnterNotify for a
            // KeymapState selector (XTS Xlib11 EnterNotify,
            // LeaveNotify, KeymapNotify 1).
            // A window this table no longer knows (destroyed since)
            // was left for its parent when it went; the move is
            // from the root, the nearest thing still standing.
            let from = previous
                .filter(|window| elsewhere || selections.knows_window(*window))
                .unwrap_or(root);
            // The focus flag: whether the event window is the focus
            // window or one of its inferiors. The root stands for
            // PointerRoot and an unset focus, so everything is its
            // inferior; a focus of None makes nothing so.
            let focus_raw = focused_surface_window.load(Ordering::Acquire);
            for step in selections.pointer_crossings(from, to) {
                if !selections.crossing_selected(step.window, step.entered) {
                    continue;
                }
                let focus = focus_raw != u64::from(crate::X_FOCUS_NONE)
                    && selections
                        .ancestry_including(step.window)
                        .contains(&XResourceId::new(focus_raw, 1));
                let (event_x, event_y) = selections
                    .root_origin(step.window)
                    .map_or((pointer.root_x, pointer.root_y), |(origin_x, origin_y)| {
                        (
                            clamp_engine_i16(i32::from(pointer.root_x) - origin_x),
                            clamp_engine_i16(i32::from(pointer.root_y) - origin_y),
                        )
                    });
                let mut crossing = encode_x_client_event(
                    byte_order,
                    XClientEvent::PointerCrossing {
                        sequence,
                        entered: step.entered,
                        detail: step.detail,
                        time: pointer.time_msec,
                        root,
                        event: step.window,
                        root_x: pointer.root_x,
                        root_y: pointer.root_y,
                        event_x,
                        event_y,
                        state: pointer.state,
                        mode,
                        focus,
                    },
                );
                write_xi_u32(
                    byte_order,
                    &mut crossing[16..20],
                    u32::try_from(step.child.local.raw()).unwrap_or(0),
                );
                stream.write_all(&crossing).map_err(|error| {
                    x11_peer_write_error(
                        if step.entered {
                            "failed to write X11 EnterNotify event"
                        } else {
                            "failed to write X11 LeaveNotify event"
                        },
                        error,
                    )
                })?;
                if step.entered && selections.keymap_state_selected(step.window) {
                    stream
                        .write_all(&encode_x_client_event(
                            byte_order,
                            keymap_notify_event(pressed_keys),
                        ))
                        .map_err(|error| {
                            x11_peer_write_error("failed to write X11 KeymapNotify event", error)
                        })?;
                }
            }
            drop(selections);
        }
        if let Some(previous) = previous
            && !elsewhere
            && xi_pointer_crossing_mask & (1 << out_type) != 0
        {
            stream
                .write_all(&encode_xi_crossing_event(
                    byte_order, sequence, out_type, event, previous,
                ))
                .map_err(|error| {
                    x11_peer_write_error("failed to write XI2 leave/focus-out event", error)
                })?;
        }
        if xi_pointer_crossing_mask & (1 << in_type) != 0 {
            stream
                .write_all(&encode_xi_crossing_event(
                    byte_order,
                    sequence,
                    in_type,
                    event,
                    to,
                ))
                .map_err(|error| {
                    x11_peer_write_error("failed to write XI2 enter/focus-in event", error)
                })?;
        }
    Ok(())
}

/// The leaves owed to a client whose window the pointer left for `write.to`,
/// a toplevel of another client or the root (t487). It hears nothing else of the event.
fn write_x11_pointer_departure<W: std::io::Write>(
    write: X11PointerCrossingWrite<'_, W>,
    client: AuthorityClientId,
) -> Result<(), X11SetupSocketError> {
    let (Some(previous), XAuthorityInputEvent::Pointer(pointer)) = (write.previous, write.event)
    else {
        return Ok(());
    };
    // It was told already, with the releases of a lease that ended (t488).
    if previous == write.to {
        return Ok(());
    }
    let mut records = Vec::new();
    if let Some(authority) = write.input_authority {
        let authority = authority
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 input authority lock poisoned"))?;
        let selections = write.core_event_selections.lock().map_err(|_| {
            X11SetupSocketError::new("X11 core event selection lock poisoned")
        })?;
        let mut ancestry = selections.ancestry_including(previous);
        ancestry.retain(|window| *window != write.root);
        let entered = (write.to == write.root).then_some(write.root);
        // The source device's record comes before the master's.
        for (device, event_type, windows) in [
            (crate::X_INPUT_POINTER_SOURCE_ID, write.out_type, &ancestry[..]),
            (crate::X_INPUT_POINTER_SOURCE_ID, write.in_type, entered.as_slice()),
            (2, write.out_type, &ancestry[..]),
            (2, write.in_type, entered.as_slice()),
        ] {
            let Some(target) = x11_selected_xi_event_window(
                &authority, write.namespace, client.raw(), windows, device, event_type,
            ) else {
                continue;
            };
            let (event_x, event_y) =
                selections.coordinates_relative_to(target, pointer.root_x, pointer.root_y);
            let event = XAuthorityInputEvent::Pointer(XAuthorityPointerEvent { event_x, event_y, ..pointer });
            let mut record =
                encode_xi_crossing_event(write.byte_order, write.sequence, event_type, event, target);
            write_xi_u16(write.byte_order, &mut record[10..12], device);
            records.push(record);
        }
    }
    for record in records {
        write
            .stream
            .write_all(&record)
            .map_err(|error| x11_peer_write_error("failed to write XI2 leave event", error))?;
    }
    let (root, selections) = (write.root, write.core_event_selections);
    let stream = &mut *write.stream;
    write_x11_pointer_crossings(X11PointerCrossingWrite { stream: &mut *stream, ..write })?;
    selections
        .lock()
        .map_err(|_| X11SetupSocketError::new("X11 core event selection lock poisoned"))?
        .observe_pointer(
            root, root, pointer.root_x, pointer.root_y, pointer.root_x, pointer.root_y, pointer.state,
        );
    stream
        .flush()
        .map_err(|error| x11_peer_write_error("failed to flush X11 leave event", error))
}

impl XCoreEventSelectionState {
    /// The point one pixel outside `window`, border included, by the edge that
    /// is nearest to `inside`. Both are relative to the window.
    fn nearest_point_outside(&self, window: XResourceId, inside: (i16, i16)) -> (i16, i16) {
        let (x, y) = (i32::from(inside.0), i32::from(inside.1));
        let border = i32::from(self.border_width(window));
        let left = (x, (-1 - border, y));
        let (_, (x, y)) = self.geometries.get(&window).map_or(left, |geometry| {
            [
                left,
                (geometry.width - 1 - x, (geometry.width + border, y)),
                (y, (x, -1 - border)),
                (geometry.height - 1 - y, (x, geometry.height + border)),
            ]
            .into_iter()
            .min_by_key(|(distance, _)| *distance)
            .unwrap_or(left)
        });
        (clamp_engine_i16(x), clamp_engine_i16(y))
    }
}
