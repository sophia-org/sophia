// Cursor requests that live outside the core protocol: RENDER's animated
// cursors and XFIXES cursor names.

fn dispatch_cursor_request(
    context: XDispatchContext,
    request: XWireRequest,
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
) -> XDispatchFamilyResult {
    let error = |code, resource_id, minor_opcode: u8| XDispatchResult {
        response: None,
        outputs: vec![XClientOutput::Error(crate::XClientError {
            code,
            sequence: context.sequence,
            resource_id,
            minor_code: u16::from(minor_opcode),
            major_code: context.major_opcode,
        })],
        metadata_candidates: Vec::new(),
    };
    let done = || XDispatchResult {
        response: None,
        outputs: Vec::new(),
        metadata_candidates: Vec::new(),
    };
    Handled(match request {
        XWireRequest::Render(crate::XRenderRequest::RenderCreateAnimCursor { cursor, frames }) => {
            let minor = crate::X_RENDER_CREATE_ANIM_CURSOR_MINOR_OPCODE;
            let cid = u32::try_from(cursor.local.raw()).unwrap_or(0);
            match runtime.create_anim_cursor(context.namespace, cursor, &frames, u64::from(context.sequence)) {
                Ok(()) => done(),
                Err(crate::XAnimCursorError::IdInUse) => error(XErrorCode::BadIdChoice, cid, minor),
                Err(crate::XAnimCursorError::UnknownCursor(frame)) => error(XErrorCode::BadCursor, frame, minor),
                Err(crate::XAnimCursorError::NoFrames) => error(XErrorCode::BadValue, 0, minor),
                Err(crate::XAnimCursorError::NestedAnimation) => error(XErrorCode::BadMatch, 0, minor),
                Err(crate::XAnimCursorError::OverBudget) => error(XErrorCode::BadAlloc, cid, minor),
            }
        }
        // Recorded by the connection once this answers nothing; here only
        // the refusals.
        XWireRequest::Xfixes(crate::XFixesRequest::XfixesSelectCursorInput { window, event_mask }) => {
            let minor = crate::X_XFIXES_SELECT_CURSOR_INPUT_MINOR_OPCODE;
            if event_mask & !1 != 0 {
                error(XErrorCode::BadValue, event_mask, minor)
            } else if let Err(refusal) = validate_window_or_root_access(runtime, context.namespace, window) {
                XDispatchResult {
                    response: None,
                    outputs: vec![XClientOutput::Error(x_error_from_runtime(
                        refusal,
                        context.sequence,
                        context.major_opcode,
                        u16::from(minor),
                        u32::try_from(window.local.raw()).unwrap_or(0),
                    ))],
                    metadata_candidates: Vec::new(),
                }
            } else {
                done()
            }
        }
        XWireRequest::Xfixes(crate::XFixesRequest::XfixesGetCursorImage) => {
            let (x, y) = runtime.pointer_query_position(context.namespace).unwrap_or((0, 0));
            let cursor = runtime
                .cursor_under_point(context.namespace, i32::from(x), i32::from(y))
                .map(|cursor| {
                    // The serial is the shown cursor's identity, so an
                    // animated cursor keeps one serial across its frames.
                    let image = match cursor.displayed().form() {
                        crate::XCursorForm::Argb(image) => Some(std::sync::Arc::clone(image)),
                        _ => None,
                    };
                    (cursor.identity().raw() as u32, image)
                });
            let (serial, image) = cursor.unwrap_or((0, None));
            XDispatchResult {
                response: None,
                outputs: vec![XClientOutput::Reply(XClientReply::XfixesGetCursorImage {
                    sequence: context.sequence,
                    x,
                    y,
                    serial,
                    image,
                })],
                metadata_candidates: Vec::new(),
            }
        }
        XWireRequest::Xfixes(crate::XFixesRequest::XfixesSetCursorName { cursor, name }) => {
            let minor = crate::X_XFIXES_SET_CURSOR_NAME_MINOR_OPCODE;
            let Some(object) = runtime.cursor_object(context.namespace, cursor).cloned() else {
                return Handled(error(
                    XErrorCode::BadCursor,
                    u32::try_from(cursor.local.raw()).unwrap_or(0),
                    minor,
                ));
            };
            match atoms.intern(&name, false) {
                Ok(Some(atom)) => {
                    object.set_name(atom, name);
                    done()
                }
                Ok(None) | Err(crate::XAtomError::AtomSpaceExhausted) => error(XErrorCode::BadAlloc, 0, minor),
                Err(_) => error(XErrorCode::BadValue, 0, minor),
            }
        }
        XWireRequest::Xfixes(crate::XFixesRequest::XfixesGetCursorName { cursor }) => {
            let Some(object) = runtime.cursor_object(context.namespace, cursor) else {
                return Handled(error(
                    XErrorCode::BadCursor,
                    u32::try_from(cursor.local.raw()).unwrap_or(0),
                    crate::X_XFIXES_GET_CURSOR_NAME_MINOR_OPCODE,
                ));
            };
            let (atom, name) = object.name().unwrap_or_default();
            XDispatchResult {
                response: None,
                outputs: vec![XClientOutput::Reply(XClientReply::XfixesGetCursorName {
                    sequence: context.sequence,
                    atom,
                    name,
                })],
                metadata_candidates: Vec::new(),
            }
        }
        other => return Unhandled(other),
    })
}
