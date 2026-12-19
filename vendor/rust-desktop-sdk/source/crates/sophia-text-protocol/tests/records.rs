use sophia_text_protocol::*;

const ID: Identity = Identity {
    lease: 1,
    event: 3,
    revision: 2,
};

#[test]
fn header_and_exact_multibyte_fields() {
    let mut offer = Record::new(Kind::Compose, ID);
    offer.flags = REPEAT;
    offer.text = "e".into();
    offer.context = "café".into();
    offer.selection = Selection {
        cursor: 5,
        anchor: 3,
    };
    let mut expected = vec![0; 60];
    expected[..4].copy_from_slice(b"STX1");
    for (index, byte) in [
        (4, 10),
        (6, 8),
        (8, 1),
        (16, 3),
        (24, 2),
        (52, 5),
        (54, 3),
        (56, 1),
        (58, 5),
    ] {
        expected[index] = byte;
    }
    expected.extend_from_slice("ecafé".as_bytes());
    assert_eq!(offer.encode().unwrap(), expected);
    assert_eq!(Record::decode(&expected), Ok(offer.clone()));
    for n in 0..expected.len() {
        assert!(Record::decode(&expected[..n]).is_err());
    }
    for (i, b) in [
        (0, 0),
        (4, 0),
        (4, 11),
        (6, 16),
        (8, 0),
        (16, 0),
        (24, 0),
        (32, 1),
        (40, 1),
        (44, 1),
        (48, 1),
        (50, 2),
        (52, 4),
        (54, 6),
        (56, 255),
        (58, 254),
        (60, 0),
        (65, 0xff),
    ] {
        let mut modified = expected.clone();
        modified[i] = b;
        assert_eq!(Record::decode(&modified), Err(Invalid), "byte {i}");
    }
    expected.push(0);
    assert!(Record::decode(&expected).is_err());
    assert!(!format!("{offer:?}").contains("café"));
    offer.text = "🦀".repeat(64);
    offer.context = "δ".repeat(256);
    offer.selection = Selection {
        cursor: 512,
        anchor: 0,
    };
    let full = offer.encode().unwrap();
    assert_eq!(full.len(), MAX_FRAME);
    assert_eq!(Record::decode(&full).unwrap(), offer);
    offer.context.push('x');
    assert_eq!(offer.encode(), Err(Invalid));
    offer.context.pop();
    offer.text.push('x');
    assert_eq!(offer.encode(), Err(Invalid));
}

#[test]
fn only_a_matching_receipt_or_scoped_response() {
    let mut event = Record::new(Kind::Compose, ID);
    event.text = "x".into();
    event.context = "ä".into();
    let mut reply = Record::new(Kind::Commit, ID);
    reply.text = "ok".into();
    reply.flags = REPLACE;
    reply.selection.cursor = 2;
    assert!(event.accepts(&reply, 5));
    assert!(!event.accepts(&reply, 3));
    reply.selection.cursor = 1;
    assert!(!event.accepts(&reply, 5));
    reply.selection.cursor = 2;
    reply.flags |= REPEAT;
    assert!(!event.accepts(&reply, 5));
    for kind in [Kind::Cancel, Kind::Ack, Kind::End] {
        let answer = Record::new(kind, ID);
        assert_eq!(event.accepts(&answer, 5), kind == Kind::Cancel);
    }
    let mut ack = Record::new(Kind::Ack, ID);
    assert!(reply.accepts(&ack, 1));
    ack.context = "ä".into();
    assert!(!reply.accepts(&ack, 1));
    assert!(reply.accepts(&ack, 5));
    for id in [
        Identity { lease: 2, ..ID },
        Identity { revision: 3, ..ID },
        Identity { event: 4, ..ID },
    ] {
        ack.id = id;
        assert!(!reply.accepts(&ack, 5));
    }
}

#[test]
fn key_fields_cannot_stow_away_in_a_semantic_edit() {
    let mut event = Record::new(Kind::Key, ID);
    event.device = 7;
    event.keycode = 767;
    event.keysym = 0xff53;
    event.modifiers = 31;
    for code in 1..=3 {
        event.code = code;
        assert_eq!(Record::decode(&event.encode().unwrap()), Ok(event.clone()));
    }
    event.code = 4;
    assert!(!event.valid());
    event.code = 1;
    event.keycode = 768;
    assert!(!event.valid());
    event.kind = Kind::Edit;
    event.modifiers = 0;
    assert!(!event.valid());
    let mut edit = Record::new(Kind::Edit, ID);
    edit.modifiers = 1;
    for code in 1..=6 {
        edit.code = code;
        assert_eq!(edit.valid(), code <= 4);
    }
}
