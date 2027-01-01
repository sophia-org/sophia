// Controls for xdnd_copy.rs: concurrent drops, byte order, bounds, proxy
// changes and selections a drop must not reach.
const BE: XByteOrder = XByteOrder::BigEndian;

impl Client {
    /// ChangeProperty in format 8, and whether the server took it.
    fn change(&mut self, window: u32, property: u32, bytes: &[u8]) -> bool {
        self.send(&change_property_request(
            self.order,
            XPropertyMode::Replace,
            window,
            property,
            X_ATOM_ATOM,
            8,
            bytes,
        ));
        let mut request = vec![43, 0];
        push_u16(&mut request, self.order, 1);
        self.send(&request);
        let reply = self.reply();
        if reply[0] == 0 {
            assert_eq!(self.reply()[0], 1);
            return false;
        }
        true
    }
}

/// A second source namespace (S2) with its own window, offer and Pt.
fn second_source(s: &mut Scene) -> (Client, u32, SurfaceId, u32) {
    let a = s.a;
    let _r = s.f.connect();
    let mut src = s.f.connect();
    let (w, sw) = s.f.window(&mut src, 0);
    src.set_words(
        w,
        a.type_list,
        X_ATOM_ATOM,
        &[a.uri, a.plain, a.png, a.html, a.json],
    );
    src.send(&set_selection_owner_request(LE, w, a.selection, 1));
    let pt = src.words(ROOT, a.proxy).unwrap()[0];
    assert_ne!(pt, s.pt, "each namespace has its own Pt");
    (src, w, sw, pt)
}

#[test]
fn xdnd_two_live_drops_on_one_client_are_told_apart_by_their_time() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, t1) = (s.a, s.t1);
    let (mut src3, w3, sw3, pt3) = second_source(&mut s);
    s.press();
    let ps1 = accepted(&mut s, 70);
    s.drop_at(71);
    assert_eq!(s.dst.xdnd().message_type, a.drop);

    s.f.button(sw3, true, AuthorityRoutedInputOrigin::Physical);
    src3.message(pt3, ROOT, a.enter, [w3, (5 << 24) | 1, a.uri, a.plain, a.png]);
    src3.message(pt3, ROOT, a.position, [w3, 0, pack(310, 10), 80, a.copy]);
    src3.barrier();
    let ps3 = Scene::entered(&mut s.dst, a, t1, 310, 80);
    assert_ne!(ps3, ps1);
    s.dst.message(ps3, ps3, a.status, [t1, 1, 0, 0, a.copy]);
    assert_eq!(
        src3.xdnd(),
        Message {
            window: w3,
            message_type: a.status,
            data: [ROOT, 3, 0, 0, a.copy]
        }
    );
    src3.message(pt3, ROOT, a.drop, [w3, 0, 81, 0, 0]);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.drop,
            data: [ps3, 0, 81, 0, 0]
        }
    );

    // Two live permits for one client: a time naming neither picks none.
    assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
    s.src.barrier();
    src3.barrier();
    assert!(s.src.take_event(30).is_none() && src3.take_event(30).is_none());

    // Each drop's own time reaches that drop's source only, once.
    for (time, payload) in [(81, &b"from-s2"[..]), (71, &b"from-s"[..])] {
        s.dst.send(&convert_selection_request(
            LE,
            t1,
            a.selection,
            a.png,
            a.prop,
            time,
        ));
        if time == 81 {
            let request = src3.event(30);
            answer(&mut src3, a, &request, payload, a.png);
            s.src.barrier();
            assert!(s.src.take_event(30).is_none(), "the other source is asked");
        } else {
            s.serve(payload, a.png);
            src3.barrier();
            assert!(src3.take_event(30).is_none(), "the other source is asked");
        }
        let notify = s.dst.event(31);
        assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
        assert_eq!(s.dst.bytes(t1, a.prop), payload);
    }
    s.dst.message(ps3, ps3, a.finished, [t1, 1, a.copy, 0, 0]);
    assert_eq!(src3.xdnd().data, [ROOT, 1, a.copy, 0, 0]);
    s.dst.message(ps1, ps1, a.finished, [t1, 1, a.copy, 0, 0]);
    s.finished_to_source(true);
}

#[test]
fn xdnd_big_endian_target_gets_its_own_byte_order() {
    let mut s = Scene::new(Duration::from_secs(30));
    let a = s.a;
    let mut be = s.f.connect_in(BE);
    let (tb, sb) = s.f.window(&mut be, 900);
    be.set_words(tb, a.aware, X_ATOM_ATOM, &[5]);
    be.barrier();
    s.f.hit((910, 10), Some(sb));

    s.press();
    s.enter();
    s.position(910, 90, a.copy);
    let ps = Scene::entered(&mut be, a, tb, 910, 90);
    assert_eq!(
        be.words(ps, a.type_list),
        Ok(vec![a.plain, a.png, a.html, a.json])
    );
    be.send(&get_property_request(BE, false, ps, a.type_list, 0, 0, 16));
    let reply = be.reply();
    let raw: Vec<u8> = [a.plain, a.png, a.html, a.json]
        .iter()
        .flat_map(|atom| atom.to_be_bytes())
        .collect();
    assert_eq!(&reply[32..48], &raw[..], "XdndTypeList bytes are big-endian");

    be.message(ps, ps, a.status, [tb, 1, 0, 0, a.copy]);
    s.status_to_source(true);
    s.drop_at(91);
    assert_eq!(
        be.xdnd(),
        Message {
            window: tb,
            message_type: a.drop,
            data: [ps, 0, 91, 0, 0]
        }
    );
    be.send(&convert_selection_request(
        BE,
        tb,
        a.selection,
        a.html,
        a.prop,
        91,
    ));
    s.serve(b"<b>t361</b>", a.html);
    let notify = be.event(31);
    assert_eq!(read_u32(BE, &notify[20..24]), a.prop);
    assert_eq!(be.bytes(tb, a.prop), b"<b>t361</b>");
    be.message(ps, ps, a.finished, [tb, 1, a.copy, 0, 0]);
    s.finished_to_source(true);
}

/// The type bound is a whole-offer refusal, never a shortened offer, and a
/// drag inside the bound proceeds after one beyond it.
#[test]
fn xdnd_offer_beyond_the_type_bound_is_refused_whole() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, w, t1) = (s.a, s.w, s.t1);
    let mut usable = vec![a.plain, a.png, a.html, a.json];
    for n in 0..13 {
        usable.push(s.src.atom(&format!("application/x-t361-{n}")));
    }
    assert_eq!(usable.len(), 17);
    s.press();
    let mut beyond = vec![a.uri];
    beyond.extend(&usable);
    let mut overlong = vec![a.uri; 241];
    overlong.extend(&usable[..16]);
    assert_eq!(overlong.len(), 257);
    for list in [beyond, overlong] {
        s.src.set_words(w, a.type_list, X_ATOM_ATOM, &list);
        s.enter();
        s.position(310, 110, a.copy);
        s.src.quiet();
        s.dst.quiet();
    }

    let mut within = vec![a.uri];
    within.extend(&usable[..16]);
    s.src.set_words(w, a.type_list, X_ATOM_ATOM, &within);
    s.enter();
    s.position(310, 111, a.copy);
    let ps = Scene::entered(&mut s.dst, a, t1, 310, 111);
    assert_eq!(s.dst.words(ps, a.type_list), Ok(usable[..16].to_vec()));
    s.dst.message(ps, ps, a.status, [t1, 1, 0, 0, a.copy]);
    s.status_to_source(true);
    s.drop_at(112);
    assert_eq!(s.dst.xdnd().message_type, a.drop);
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.json,
        a.prop,
        112,
    ));
    s.serve(b"{\"t\":361}", a.json);
    let notify = s.dst.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
    assert_eq!(s.dst.bytes(t1, a.prop), b"{\"t\":361}");
}

/// At the property table's real bound neither Pt nor Ps is published in
/// part, and the same drag proceeds once room returns.
#[test]
fn xdnd_property_table_bound_publishes_nothing_partial_and_recovers() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, t1) = (s.a, s.t1);
    // The second source namespace exists before the table fills, so only
    // its advertisement meets the bound.
    let _r = s.f.connect();
    let mut src3 = s.f.connect();
    let (w3, _) = s.f.window(&mut src3, 0);
    let filler = s.src2.window(1000);
    let slack = s.src2.atom("T361_SLACK");
    let probe = s.src2.atom("T361_PROBE");
    assert!(s.src2.change(filler, slack, &[0; 8]));
    let mut fill = Vec::new();
    let mut chunk = 128 * 1024;
    while chunk > 0 {
        let property = s.src2.atom(&format!("T361_FILL_{}", fill.len()));
        if s.src2.change(filler, property, &vec![0; chunk]) {
            fill.push(property);
        } else {
            chunk /= 2;
        }
    }
    assert!(!s.src2.change(filler, probe, &[0; 1]), "the table is full");
    s.src2.send(&delete_property_request(LE, filler, slack));
    s.src2.barrier();

    // Exactly eight bytes are free: Pt's two words fit, the root's does not.
    src3.send(&set_selection_owner_request(LE, w3, a.selection, 1));
    assert_eq!(src3.words(ROOT, a.proxy), Ok(vec![]), "no root names a part");
    // Proxy XIDs are handed out in order: the rolled-back Pt was the next.
    assert_eq!(
        src3.refused(s.pt + 1, a.enter, [w3, 5 << 24, a.plain, 0, 0]),
        BAD_WINDOW,
        "a rolled-back Pt does not exist"
    );
    assert!(s.src2.change(filler, probe, &[0; 8]), "Pt's words were withdrawn");
    assert!(!s.src2.change(filler, slack, &[0; 1]), "only eight bytes were free");
    s.src2.send(&delete_property_request(LE, filler, probe));
    s.src2.barrier();

    // Ps needs its sixteen-byte list before the target hears of it.
    s.press();
    s.enter();
    s.position(310, 120, a.copy);
    s.status_to_source(false);
    s.dst.quiet();

    s.src2
        .send(&delete_property_request(LE, filler, fill[0]));
    s.src2.barrier();
    src3.send(&set_selection_owner_request(LE, w3, a.selection, 2));
    let pt3 = src3.words(ROOT, a.proxy).unwrap();
    assert_eq!(pt3.len(), 1);
    assert_eq!(src3.words(pt3[0], a.aware), Ok(vec![5]));

    s.position(310, 121, a.copy);
    let ps = Scene::entered(&mut s.dst, a, t1, 310, 121);
    s.dst.message(ps, ps, a.status, [t1, 1, 0, 0, a.copy]);
    s.status_to_source(true);
    s.drop_at(122);
    assert_eq!(s.dst.xdnd().message_type, a.drop);
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.plain,
        a.prop,
        122,
    ));
    s.serve(b"after-pressure", a.plain);
    let notify = s.dst.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
    assert_eq!(s.dst.bytes(t1, a.prop), b"after-pressure");
}

/// The target's own client moving its XdndProxy after the drop ends that
/// drop, at Convert and between the source's request and its answer.
#[test]
fn xdnd_proxy_change_after_the_drop_ends_it() {
    for at_delivery in [false, true] {
        let mut s = Scene::new(Duration::from_secs(30));
        let (a, t1) = (s.a, s.t1);
        s.press();
        let _ = accepted(&mut s, 130);
        s.drop_at(131);
        assert_eq!(s.dst.xdnd().message_type, a.drop);
        let moved = |s: &mut Scene| {
            let p = s.dst.window(1100);
            s.dst.set_words(p, a.proxy, X_ATOM_WINDOW, &[p]);
            s.dst.set_words(p, a.aware, X_ATOM_ATOM, &[5]);
            s.dst.set_words(t1, a.proxy, X_ATOM_WINDOW, &[p]);
            s.dst.barrier();
        };
        if at_delivery {
            s.dst.send(&convert_selection_request(
                LE,
                t1,
                a.selection,
                a.plain,
                a.prop,
                131,
            ));
            let request = s.src.event(30);
            moved(&mut s);
            s.answer(&request, b"moved", a.plain);
            let notify = s.dst.event(31);
            assert_eq!(read_u32(LE, &notify[20..24]), 0);
        } else {
            moved(&mut s);
            assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
            s.src.barrier();
            assert!(s.src.take_event(30).is_none(), "the source is never asked");
        }
        assert_eq!(s.dst.bytes(t1, a.prop), b"", "at delivery: {at_delivery}");
    }
}

/// A live drop opens nothing else: the target's CLIPBOARD request still
/// needs a Clipboard grant, and a drag local to its namespace keeps local X.
#[test]
fn xdnd_permit_reaches_no_ordinary_or_local_selection() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, t1, w) = (s.a, s.t1, s.w);
    let clipboard = s.src.atom("CLIPBOARD");
    s.src
        .send(&set_selection_owner_request(LE, w, clipboard, 2));
    s.press();
    let _ = accepted(&mut s, 140);
    s.drop_at(141);
    assert_eq!(s.dst.xdnd().message_type, a.drop);

    assert_eq!(s.dst.convert(t1, clipboard, a.png, a.prop), 0);
    s.src.barrier();
    assert!(s.src.take_event(30).is_none(), "CLIPBOARD crossed on a drop");

    let mut local = s.f.connect();
    let lw = local.window(1200);
    local.send(&set_selection_owner_request(LE, lw, a.selection, 3));
    local.barrier();
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.png,
        a.prop,
        7,
    ));
    let request = local.event(30);
    assert_eq!(read_u32(LE, &request[12..16]), t1, "ordinary local X");
    s.src.barrier();
    assert!(s.src.take_event(30).is_none());

    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.png,
        a.prop,
        141,
    ));
    s.serve(b"\x89PNG-drop", a.png);
    let notify = s.dst.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
    assert_eq!(s.dst.bytes(t1, a.prop), b"\x89PNG-drop");
    local.barrier();
    assert!(local.take_event(30).is_none(), "the local owner is asked twice");
}

/// A source that goes quiet on a drop whose bytes it was asked for frees the
/// one collection at once: a fresh drop is delivered well inside the old
/// conversion's deadline, and the old answer, sent late, is refused.
#[test]
fn xdnd_silent_source_cancellation_frees_the_collection() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, t1, w, pt) = (s.a, s.t1, s.w, s.pt);
    s.press();
    let _ = accepted(&mut s, 150);
    s.drop_at(151);
    assert_eq!(s.dst.xdnd().message_type, a.drop);
    let started = Instant::now();
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.plain,
        a.prop,
        151,
    ));
    let request = s.src.event(30);
    s.src.message(pt, ROOT, a.leave, [w, 0, 0, 0, 0]);
    s.src.barrier();
    let notify = s.dst.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), 0, "the cancelled drop failed");

    // The answer it never gave, given late: its proxy is gone.
    let (proxy, property) = (
        read_u32(LE, &request[12..16]),
        read_u32(LE, &request[24..28]),
    );
    assert!(!s.src.change(proxy, property, b"late"), "a late write landed");
    assert_eq!(s.dst.bytes(t1, a.prop), b"");

    s.enter();
    s.position(310, 152, a.copy);
    let ps = Scene::entered(&mut s.dst, a, t1, 310, 152);
    s.dst.message(ps, ps, a.status, [t1, 1, 0, 0, a.copy]);
    s.status_to_source(true);
    s.drop_at(153);
    assert_eq!(s.dst.xdnd().message_type, a.drop);
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.plain,
        a.prop,
        153,
    ));
    s.serve(b"fresh", a.plain);
    let notify = s.dst.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
    assert_eq!(s.dst.bytes(t1, a.prop), b"fresh");
    // The old collection's own bound is two seconds.
    assert!(started.elapsed() < Duration::from_millis(1500));
}

/// Pt exists only while its root names it: withdrawal removes it and its
/// words at once, a client taking the root over ends it, and re-owning a
/// free root publishes a fresh one that carries a drag.
#[test]
fn xdnd_pt_exists_only_while_its_root_names_it() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, w, t1) = (s.a, s.w, s.t1);
    let old = s.pt;
    s.press();
    // Taken over and addressed in one pipelined batch, ahead of any sweep:
    // a Pt its root no longer names relays nothing, whichever way it races.
    s.src.set_words(ROOT, a.proxy, X_ATOM_WINDOW, &[w]);
    s.src
        .message(old, ROOT, a.enter, [w, (5 << 24) | 1, a.uri, a.plain, a.png]);
    s.src
        .message(old, ROOT, a.position, [w, 0, pack(310, 10), 19, a.copy]);
    let mut sync = vec![43, 0];
    push_u16(&mut sync, LE, 1);
    s.src.send(&sync);
    while s.src.reply()[0] != 1 {}
    s.dst.quiet();
    s.src.send(&delete_property_request(LE, ROOT, a.proxy));
    s.src
        .send(&set_selection_owner_request(LE, 0, a.selection, 20));
    assert_eq!(s.src.words(old, a.aware), Err(BAD_WINDOW));
    assert_eq!(s.src.words(ROOT, a.proxy), Ok(vec![]));
    assert_eq!(
        s.src.refused(old, a.enter, [w, 5 << 24, a.plain, 0, 0]),
        BAD_WINDOW
    );

    s.src
        .send(&set_selection_owner_request(LE, w, a.selection, 21));
    let pt = s.src.words(ROOT, a.proxy).unwrap()[0];
    assert_ne!(pt, old);
    assert_eq!(s.src.words(pt, a.aware), Ok(vec![5]));
    s.pt = pt;
    let ps = accepted(&mut s, 160);

    // Another client of the namespace takes the root: the drag addressed to
    // Pt ends, Pt goes, and the client's word stays.
    let cw = s.src2.window(1300);
    s.src2.set_words(ROOT, a.proxy, X_ATOM_WINDOW, &[cw]);
    s.src2.barrier();
    left(&mut s, ps);
    assert_eq!(s.src.words(pt, a.aware), Err(BAD_WINDOW));
    assert_eq!(s.src.words(ROOT, a.proxy), Ok(vec![cw]));
    s.src
        .send(&set_selection_owner_request(LE, w, a.selection, 22));
    assert_eq!(s.src.words(ROOT, a.proxy), Ok(vec![cw]), "local X keeps it");

    s.src2.send(&delete_property_request(LE, ROOT, a.proxy));
    s.src2.barrier();
    s.src
        .send(&set_selection_owner_request(LE, w, a.selection, 23));
    let fresh = s.src.words(ROOT, a.proxy).unwrap()[0];
    assert!(fresh != pt && fresh != old);
    s.pt = fresh;
    s.enter();
    s.position(310, 161, a.copy);
    let _ = Scene::entered(&mut s.dst, a, t1, 310, 161);
}

/// A path names nothing in the other namespace, so a drag rule that allows
/// the pair still carries no file list: not when the offer holds nothing
/// else, and not when the target asks for one after an accepted drop. The
/// same pair then copies text, so the type is what was refused.
#[test]
fn xdnd_files_never_cross_though_the_rule_allows_the_pair() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, w, pt, t1) = (s.a, s.w, s.pt, s.t1);
    let copied = s.src.atom("x-special/gnome-copied-files");
    let kde = s.src.atom("application/x-kde4-urilist");
    let files = [a.uri, copied, kde];
    s.press();

    // Files alone, named in Enter itself and then through XdndTypeList.
    s.src.set_words(w, a.type_list, X_ATOM_ATOM, &files);
    for listed in [0, 1] {
        s.src.message(
            pt,
            ROOT,
            a.enter,
            [w, (5 << 24) | listed, a.uri, copied, kde],
        );
        s.position(310, 170, a.copy);
        s.drop_at(171);
        s.src.quiet();
        s.dst.quiet();
        for file in files {
            assert_eq!(s.dst.convert(t1, a.selection, file, a.prop), 0);
        }
        s.src.barrier();
        assert!(s.src.take_event(30).is_none(), "the source is never asked");
    }

    // Files beside usable types: the target is told of the others only, and
    // asking for a file list anyway spends the drop.
    let mut mixed = files.to_vec();
    mixed.extend([a.plain, a.png, a.html, a.json]);
    s.src.set_words(w, a.type_list, X_ATOM_ATOM, &mixed);
    for (file, time) in files.into_iter().zip([172, 174, 176]) {
        let ps = accepted(&mut s, time);
        assert_eq!(
            s.dst.words(ps, a.type_list),
            Ok(vec![a.plain, a.png, a.html, a.json])
        );
        s.drop_at(time + 1);
        assert_eq!(s.dst.xdnd().message_type, a.drop);
        for target in [file, a.plain] {
            assert_eq!(s.dst.convert(t1, a.selection, target, a.prop), 0);
            s.src.barrier();
            assert!(s.src.take_event(30).is_none(), "the source is never asked");
            assert_eq!(s.dst.bytes(t1, a.prop), b"");
        }
        s.dst.message(ps, ps, a.finished, [t1, 1, a.copy, 0, 0]);
        s.finished_to_source(false);
    }

    // The control: the same pair, press and offer, asked for text.
    let ps = accepted(&mut s, 178);
    s.drop_at(179);
    assert_eq!(s.dst.xdnd().message_type, a.drop);
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.plain,
        a.prop,
        179,
    ));
    s.serve(b"allowed text", a.plain);
    let notify = s.dst.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
    assert_eq!(s.dst.bytes(t1, a.prop), b"allowed text");
    s.dst.message(ps, ps, a.finished, [t1, 1, a.copy, 0, 0]);
    s.finished_to_source(true);
}
