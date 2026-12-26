fn dispatch_xc_misc_request(
    context: XDispatchContext,
    request: XWireRequest,
    _runtime: &mut XAuthorityRuntime,
) -> XDispatchFamilyResult {
    if !matches!(
        &request,
        XWireRequest::Extension(crate::XExtensionRequest::XCMiscGetVersion { .. })
            | XWireRequest::Extension(crate::XExtensionRequest::XCMiscGetXIDRange)
            | XWireRequest::Extension(crate::XExtensionRequest::XCMiscGetXIDList { .. })
    ) {
        return Unhandled(request);
    }
    Handled(match request {
        XWireRequest::Extension(crate::XExtensionRequest::XCMiscGetVersion { .. }) => XDispatchResult {
            response: None,
            outputs: vec![XClientOutput::Reply(XClientReply::XCMiscGetVersion {
                sequence: context.sequence,
                major_version: crate::X_XC_MISC_MAJOR_VERSION,
                minor_version: crate::X_XC_MISC_MINOR_VERSION,
            })],
            metadata_candidates: Vec::new(),
        },
        // A client's range belongs to its connection, so the socket layer fills
        // these in. Without one there are no ids to offer.
        XWireRequest::Extension(crate::XExtensionRequest::XCMiscGetXIDRange) => XDispatchResult {
            response: None,
            outputs: vec![XClientOutput::Reply(XClientReply::XCMiscGetXIDRange {
                sequence: context.sequence,
                start_id: 0,
                count: 0,
            })],
            metadata_candidates: Vec::new(),
        },
        XWireRequest::Extension(crate::XExtensionRequest::XCMiscGetXIDList { .. }) => XDispatchResult {
            response: None,
            outputs: vec![XClientOutput::Reply(XClientReply::XCMiscGetXIDList {
                sequence: context.sequence,
                ids: Vec::new(),
            })],
            metadata_candidates: Vec::new(),
        },
        other => return Unhandled(other),
    })
}
