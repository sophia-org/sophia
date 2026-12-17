// Read-only display requests that older clients still send (t354): RANDR
// 1.0 GetScreenInfo and VidMode GetGamma. Both answer from the same Engine
// topology the RANDR 1.2+ requests use; neither changes anything.

fn dispatch_display_read_request(
    context: XDispatchContext,
    request: XWireRequest,
    runtime: &mut XAuthorityRuntime,
) -> XDispatchFamilyResult {
    let reply = |reply| XDispatchResult {
        response: None,
        outputs: vec![reply],
        metadata_candidates: Vec::new(),
    };
    Handled(match request {
        XWireRequest::Randr(crate::XRandrRequest::RandrGetScreenInfo { window }) => {
            if window.local.raw() != u64::from(X_SETUP_DEFAULT_ROOT)
                && let Err(error) = runtime.validate_window_access(context.namespace, window)
            {
                return Handled(reply(XClientOutput::Error(x_error_from_runtime(
                    error,
                    context.sequence,
                    context.major_opcode,
                    u16::from(crate::X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE),
                    u32::try_from(window.local.raw()).unwrap_or(0),
                ))));
            }
            let topology = runtime.output_topology();
            let root = topology.root_size().expect("validated output topology");
            let refresh_millihz = topology
                .outputs
                .iter()
                .find(|entry| entry.output == topology.primary)
                .map_or(0, |entry| entry.refresh_millihz);
            // One size, the root, at the primary output's rate, unrotated:
            // the only configuration there is, since clients cannot set one.
            reply(XClientOutput::Reply(XClientReply::RandrGetScreenInfo {
                sequence: context.sequence,
                timestamp: randr_resources(topology).timestamp,
                width: u16::try_from(root.width).expect("validated output width"),
                height: u16::try_from(root.height).expect("validated output height"),
                width_mm: u16::try_from(logical_pixels_to_millimeters(root.width)).unwrap_or(u16::MAX),
                height_mm: u16::try_from(logical_pixels_to_millimeters(root.height)).unwrap_or(u16::MAX),
                rate: u16::try_from(refresh_millihz.saturating_add(500) / 1_000).unwrap_or(u16::MAX),
            }))
        }
        XWireRequest::Extension(crate::XExtensionRequest::XF86VidModeGetGamma { screen }) => {
            // One X screen; Sophia applies no gamma, so every channel is 1.0.
            if screen == 0 {
                reply(XClientOutput::Reply(XClientReply::XF86VidModeGetGamma {
                    sequence: context.sequence,
                }))
            } else {
                reply(XClientOutput::Error(crate::XClientError {
                    code: XErrorCode::BadValue,
                    sequence: context.sequence,
                    resource_id: u32::from(screen),
                    minor_code: u16::from(crate::X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE),
                    major_code: context.major_opcode,
                }))
            }
        }
        other => return Unhandled(other),
    })
}
