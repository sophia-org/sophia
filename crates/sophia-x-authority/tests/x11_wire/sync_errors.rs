// SYNC's own errors (t357). Before them the extension advertised error base
// 0 and answered an unknown counter with core BadWindow, which a client
// cannot tell from a window error. ChangeCounter also wrapped on overflow
// where Xorg refuses it.

fn sync_request(order: XByteOrder, minor: u8, words: &[u32]) -> Vec<u8> {
    let mut out = vec![X_SYNC_MAJOR_OPCODE, minor];
    push_u16(&mut out, order, u16::try_from(1 + words.len()).unwrap());
    for word in words {
        push_u32(&mut out, order, *word);
    }
    out
}

#[test]
fn sync_advertises_its_error_base_and_uses_it_for_unknown_counters_and_fences() {
    let mut fixture = RenderFixture::new();
    let query = fixture.send(&query_extension_request(RenderFixture::ORDER, "SYNC"));
    assert!(matches!(
        query.outputs.as_slice(),
        [XClientOutput::Reply(XClientReply::QueryExtension { present: true, first_error, .. })]
            if *first_error == X_SYNC_FIRST_ERROR && *first_error != 0
    ));

    let (counter, unknown) = (0x0020_01a0, 0x0020_01a1);
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut fixture = RenderFixture::new();
        let cases = [
            (X_SYNC_QUERY_COUNTER_MINOR_OPCODE, vec![unknown], X_SYNC_FIRST_ERROR),
            (X_SYNC_SET_COUNTER_MINOR_OPCODE, vec![unknown, 0, 1], X_SYNC_FIRST_ERROR),
            (X_SYNC_CHANGE_COUNTER_MINOR_OPCODE, vec![unknown, 0, 1], X_SYNC_FIRST_ERROR),
            (X_SYNC_DESTROY_COUNTER_MINOR_OPCODE, vec![unknown], X_SYNC_FIRST_ERROR),
            (X_SYNC_DESTROY_FENCE_MINOR_OPCODE, vec![unknown], X_SYNC_FIRST_ERROR + 2),
        ];
        for (minor, words, code) in cases {
            let bytes = sync_request(order, minor, &words);
            let request = decode_x11_core_request(context(RenderFixture::NS, 999, order), &bytes).unwrap();
            let result = dispatch_x11_wire_request(
                dispatch_context(RenderFixture::NS, 6, order, X_SYNC_MAJOR_OPCODE),
                request,
                &mut fixture.runtime,
                &mut fixture.atoms,
                &mut fixture.properties,
            );
            let [XClientOutput::Error(error)] = result.outputs.as_slice() else {
                panic!("{order:?} minor {minor}: {:?}", result.outputs);
            };
            assert_eq!(
                (error.code.wire_code(), error.resource_id, error.minor_code),
                (code, unknown, u16::from(minor)),
                "{order:?} minor {minor}"
            );
        }
        // An overflowing change is BadValue, and the counter is unchanged.
        let create = sync_request(order, X_SYNC_CREATE_COUNTER_MINOR_OPCODE, &[counter, 0x7fff_ffff, 0xffff_ffff]);
        let request = decode_x11_core_request(context(RenderFixture::NS, 999, order), &create).unwrap();
        let made = dispatch_x11_wire_request(
            dispatch_context(RenderFixture::NS, 7, order, X_SYNC_MAJOR_OPCODE),
            request,
            &mut fixture.runtime,
            &mut fixture.atoms,
            &mut fixture.properties,
        );
        assert!(made.outputs.is_empty(), "{order:?}: {:?}", made.outputs);
        let change = sync_request(order, X_SYNC_CHANGE_COUNTER_MINOR_OPCODE, &[counter, 0, 1]);
        let request = decode_x11_core_request(context(RenderFixture::NS, 999, order), &change).unwrap();
        let result = dispatch_x11_wire_request(
            dispatch_context(RenderFixture::NS, 8, order, X_SYNC_MAJOR_OPCODE),
            request,
            &mut fixture.runtime,
            &mut fixture.atoms,
            &mut fixture.properties,
        );
        assert!(
            matches!(result.outputs.as_slice(), [XClientOutput::Error(error)] if error.code == XErrorCode::BadValue),
            "{order:?}: {:?}",
            result.outputs
        );
        assert_eq!(
            fixture.runtime.sync_counter(RenderFixture::NS, XResourceId::new(u64::from(counter), 1)),
            Ok(i64::MAX),
            "{order:?}"
        );
    }
}
