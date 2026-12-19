use super::*;
use sophia_9p::{AttachContext, Connection, Export, OpenFlags, ReadOutcome, WalkName};
use sophia_text_protocol::REPLACE;

const EDITOR: ConnectionId = ConnectionId(12);
const METHOD_ID: ConnectionId = ConnectionId(13);

fn files() -> Files {
    let mut f = Files::new(41, TEXT | METHOD, 100);
    f.editor.connection = Some(EDITOR);
    f.method.connection = Some(METHOD_ID);
    f
}

fn bind(f: &mut Files, role: Role) -> files::Node {
    let connection = match role {
        Role::Editor => EDITOR,
        Role::Method => METHOD_ID,
    };
    let mut claims = AttachContext {
        connection,
        peer: None,
        uname: b"other",
        aname: b"other",
        n_uname: 0,
    };
    claims.connection = ConnectionId(7);
    assert_eq!(f.attach(&claims).err(), Some(Errno::EACCES));
    claims.connection = connection;
    let root = f.attach(&claims).unwrap().root;
    let other = if role == Role::Editor {
        Role::Method
    } else {
        Role::Editor
    };
    assert_eq!(
        f.lookup(&root, WalkName::Child(other.file())).err(),
        Some(Errno::ENOENT)
    );
    let node = f.lookup(&root, WalkName::Child(role.file())).unwrap();
    assert_eq!(f.open(&node, OpenFlags(0)), Err(Errno::EACCES));
    f.open(&node, OpenFlags(2)).unwrap();
    assert_eq!(f.open(&node, OpenFlags(2)), Err(Errno(16)));
    assert_eq!(f.read(&node, &mut (), 0, 828), Err(Errno::EACCES));
    let mut request = Record::new(Kind::Bind, Identity::default());
    request.flags = 3;
    assert_eq!(write(f, &node, &request), Err(Errno::EACCES));
    request.flags = 5;
    write(f, &node, &request).unwrap();
    assert_eq!(write(f, &node, &request), Err(Errno(16)));
    node
}

fn write(f: &mut Files, node: &files::Node, rec: &Record) -> Result<u32, Errno> {
    f.write(node, &mut (), 0, &rec.encode().unwrap())
}

fn read(f: &mut Files, node: &files::Node) -> Record {
    let ReadOutcome::Ready(bytes) = f.read(node, &mut (), 0, 828).unwrap() else {
        panic!("expected a record")
    };
    Record::decode(&bytes).unwrap()
}

fn press() -> Stroke {
    Stroke {
        transition: Transition::Press,
        device: 2,
        keycode: 18,
        keysym: 101,
        modifiers: 0,
        edit: Some(Edit::Insert("e".into())),
    }
}

#[test]
fn method_edits_only_the_snapshot_of_its_current_question() {
    let mut f = files();
    let editor = bind(&mut f, Role::Editor);
    let method = bind(&mut f, Role::Method);
    assert_eq!(f.read(&editor, &mut (), 1, 828), Err(Errno::EINVAL));
    assert_eq!(f.read(&editor, &mut (), 0, 827), Err(Errno::EINVAL));
    f.enqueue(Stroke {
        transition: Transition::Repeat,
        ..press()
    })
    .unwrap();
    assert_eq!(f.read(&method, &mut (), 0, 828), Ok(ReadOutcome::Pending));
    let focus = read(&mut f, &editor);
    let mut ack = Record::new(Kind::Ack, focus.id);
    ack.context = "å".into();
    ack.selection.cursor = 2;
    assert_eq!(write(&mut f, &method, &ack), Err(Errno::EACCES));
    let mut stale = ack.clone();
    stale.id.lease += 1;
    assert_eq!(write(&mut f, &editor, &stale), Err(Errno::ESTALE));
    assert_eq!(read(&mut f, &editor), focus);
    write(&mut f, &editor, &ack).unwrap();
    let question = read(&mut f, &method);
    assert_eq!(question.flags, REPEAT);
    assert_eq!(question.context, ack.context);
    let mut edit = Record::new(Kind::Commit, question.id);
    edit.text = "æ".into();
    edit.flags = REPLACE;
    edit.selection.cursor = 1;
    assert_eq!(write(&mut f, &method, &edit), Err(Errno::EINVAL));
    edit.selection.cursor = 2;
    edit.flags |= REPEAT;
    assert_eq!(write(&mut f, &method, &edit), Err(Errno::EINVAL));
    edit.flags = REPLACE;
    edit.id.revision -= 1;
    assert_eq!(write(&mut f, &method, &edit), Err(Errno::ESTALE));
    edit.id = question.id;
    assert_eq!(read(&mut f, &method), question);
    write(&mut f, &method, &edit).unwrap();
    assert_eq!(write(&mut f, &method, &edit), Err(Errno::EACCES));
    let shown = read(&mut f, &editor);
    assert_eq!(shown.flags, REPLACE | REPEAT);
    assert_eq!(shown.id, question.id);
    assert_eq!(write(&mut f, &editor, &ack), Err(Errno::ESTALE));
    write(&mut f, &editor, &Record::new(Kind::Ack, shown.id)).unwrap();
    f.enqueue(press()).unwrap();
    let empty = read(&mut f, &method);
    assert!(empty.context.is_empty());
    assert_eq!(empty.selection, Selection::default());
    write(&mut f, &method, &Record::new(Kind::Cancel, empty.id)).unwrap();
    assert_eq!(read(&mut f, &editor).kind, Kind::Cancel);
}

#[test]
fn method_response_does_not_renew_the_input_deadline() {
    let mut f = files();
    let editor = bind(&mut f, Role::Editor);
    let method = bind(&mut f, Role::Method);
    let mut ack = Record::new(Kind::Ack, read(&mut f, &editor).id);
    ack.context = "text".into();
    write(&mut f, &editor, &ack).unwrap();
    f.enqueue(press()).unwrap();
    f.advance(2099);
    let q = read(&mut f, &method);
    let mut preedit = Record::new(Kind::Preedit, q.id);
    preedit.text = "é".into();
    write(&mut f, &method, &preedit).unwrap();
    assert_eq!(read(&mut f, &editor), preedit);
    f.advance(2100);
    assert!(f.context.is_empty() && f.queue.is_empty());
    for file in [editor, method] {
        let end = read(&mut f, &file);
        assert_eq!(end.kind, Kind::End);
        assert_eq!(end.code, End::Expired as u16);
        assert!(end.id.event > q.id.event);
        assert_eq!(f.read(&file, &mut (), 0, 828), Err(Errno::ESTALE));
    }
}

#[test]
fn full_pair_admission_or_no_transition() {
    let mut f = Files::new(1, TEXT | KEYS, 0);
    for _ in 0..7 {
        f.enqueue(press()).unwrap();
    }
    assert_eq!(f.queue.len(), 15);
    assert_eq!(f.enqueue(press()), Err(End::Pressure));
    assert_eq!(f.queue.len(), 15);
    f.enqueue(Stroke {
        transition: Transition::Release,
        edit: None,
        ..press()
    })
    .unwrap();
    assert_eq!(f.queue.len(), 16);
    f.advance(1);
    f.advance(0);
    assert_eq!(f.end, Some(End::Expired));
    assert!(f.queue.is_empty());
}

fn request(c: &mut Connection<Files>, f: &mut Files, kind: u8, body: &[u8]) {
    let mut frame = ((body.len() + 7) as u32).to_le_bytes().to_vec();
    frame.extend([kind, 1, 0]);
    frame.extend(body);
    assert_eq!(c.receive(f, &frame).unwrap(), frame.len());
    assert_eq!(c.output()[4], kind + 1);
}

#[test]
fn unsent_context_is_rechecked_even_after_a_partial_write() {
    let mut f = files();
    let editor = bind(&mut f, Role::Editor);
    let mut ack = Record::new(Kind::Ack, read(&mut f, &editor).id);
    ack.context = "private".into();
    write(&mut f, &editor, &ack).unwrap();
    f.enqueue(press()).unwrap();
    let mut c = Connection::new(METHOD_ID, None, Limits::default());
    for (kind, body) in [
        (100, b"\0\x20\0\0\x08\x009P2000.L".as_slice()),
        (
            104,
            &[1, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        (110, b"\x01\0\0\0\x02\0\0\0\x01\0\x0a\0compose-v1"),
        (12, &[2, 0, 0, 0, 2, 0, 0, 0]),
    ] {
        request(&mut c, &mut f, kind, body);
        c.sent(c.output().len());
    }
    let mut bind = Record::new(Kind::Bind, Identity::default());
    bind.flags = 5;
    let mut body = vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 60, 0, 0, 0];
    body.extend(bind.encode().unwrap());
    request(&mut c, &mut f, 118, &body);
    c.sent(c.output().len());
    request(
        &mut c,
        &mut f,
        116,
        &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 60, 3, 0, 0],
    );
    assert_eq!(
        Record::decode(&c.output()[11..]).unwrap().context,
        "private"
    );
    c.sent(c.write_output(&mut f, |_| 1).unwrap());
    f.retire(End::Revoked);
    assert_eq!(
        c.write_output(&mut f, |_| panic!("obsolete context released")),
        Err::<(), _>(Errno::ESTALE)
    );
}
