use super::*;
use std::os::fd::OwnedFd;

fn compile() -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/c-desktop-sdk/source/src");
    let path = std::env::temp_dir().join(format!("text-peer-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let peer = path.join("text-peer");
    let mut cc = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()));
    cc.args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-pedantic", "-I"])
        .arg(&src);
    let mut files = std::fs::read_dir(src.join("nine_p"))
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "c"))
        .collect::<Vec<_>>();
    files.sort();
    assert!(
        cc.args(files)
            .arg(src.join("text_files/text.c"))
            .arg(src.join("tests/text_peer.c"))
            .arg("-o")
            .arg(&peer)
            .status()
            .unwrap()
            .success()
    );
    peer
}

#[test]
fn native_text_c_and_rust_exchange_roles_across_real_files() {
    let peer = compile();
    for role in [Role::Method, Role::Editor] {
        let mut seat = seat("");
        let presenter = Scene::new();
        let mut scene = presenter.view();
        let (editor, es) = endpoint(1);
        let (method, ms) = endpoint(2);
        seat.present(&scene, editor, false, Some(method), 0)
            .unwrap();
        let (mode, c, rust) = match role {
            Role::Method => ("editor", es, ms),
            Role::Editor => ("method", ms, es),
        };
        let mut child = Command::new(&peer)
            .arg(mode)
            .stdin(Stdio::from(OwnedFd::from(c)))
            .spawn()
            .unwrap();
        let mut client = start(&mut seat, &scene, rust, role, TEXT | METHOD, 0);
        for (key, down) in [(18, true), (18, false), (20, true)] {
            stroke(&mut seat, &scene, 1, key, down, Physical, false);
        }
        let before = Selection {
            cursor: 5,
            anchor: 3,
        };
        match role {
            Role::Editor => {
                let mut buf = "café".to_owned();
                let mut range = before;
                for kind in [Kind::Focus, Kind::Preedit, Kind::Commit] {
                    let e = next(&mut seat, &scene, &mut client, 1);
                    assert_eq!(e.kind, kind);
                    if kind == Kind::Preedit {
                        assert_eq!(e.text, "é");
                        assert_eq!(
                            e.selection,
                            Selection {
                                cursor: 2,
                                anchor: 2
                            }
                        );
                    } else if kind == Kind::Commit {
                        assert_eq!((e.flags, e.selection), (REPLACE, before));
                        buf.replace_range(
                            usize::from(e.selection.anchor)..usize::from(e.selection.cursor),
                            &e.text,
                        );
                        assert_eq!(buf, "cafété");
                        range = Selection {
                            cursor: 8,
                            anchor: 8,
                        };
                    }
                    let mut ack = Record::new(Kind::Ack, e.id);
                    ack.context = buf.clone();
                    ack.selection = range;
                    client.answer(&ack).unwrap();
                }
            }
            Role::Method => {
                for (input, kind, text) in [("e", Kind::Preedit, "é"), ("t", Kind::Commit, "été")]
                {
                    let q = next(&mut seat, &scene, &mut client, 1);
                    assert_eq!(q.kind, Kind::Compose);
                    assert_eq!(q.text, input);
                    assert_eq!(q.context, "café");
                    assert_eq!(q.selection, before);
                    let mut answer = Record::new(kind, q.id);
                    answer.text = text.into();
                    if kind == Kind::Commit {
                        answer.flags = REPLACE;
                        answer.selection = before;
                    } else {
                        answer.selection = Selection {
                            cursor: 2,
                            anchor: 2,
                        };
                    }
                    client.answer(&answer).unwrap();
                }
            }
        }
        settle(&mut seat, &scene, &mut client, 1);
        scene.presented = None;
        let end = next(&mut seat, &scene, &mut client, 2);
        assert_eq!((end.kind, end.code), (Kind::End, End::OutputLost as u16));
        let status = drive(|| {
            seat.turn(&scene, 2).unwrap();
            child.try_wait().unwrap()
        });
        assert!(status.success());
        check_fresh_editor(&mut seat, &presenter.view(), end.id.lease, 20);
    }
    std::fs::remove_file(&peer).unwrap();
    std::fs::remove_dir(peer.parent().unwrap()).unwrap();
}
