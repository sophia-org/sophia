use super::*;
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Absent,
    Narrow,
    Refused(u32),
    RefusedOpen(u32),
    EmptyWalk,
    MissingWalk,
    DeniedWalk,
    Declined,
    Silent,
}

fn check(case: Case) {
    check_file(case, false);
    check_file(case, true);
}

fn check_file(case: Case, portal: bool) {
    let (path, name) = if portal {
        ("roles/portal", b"api".as_slice())
    } else {
        ("roles/status", b"snapshot".as_slice())
    };
    let f = Fixture::new();
    let (dir, listener) = f.view("observer", 1, path);
    let ns = Namespace::open(&dir).unwrap();
    let open = |role: &mut Pipeline, root| {
        if portal {
            ns.open_portal_api(role, root)
        } else {
            ns.open_inspection_snapshot(role, root)
        }
    };
    let side = net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )
    .unwrap();
    if case != Case::Absent {
        net::bind(&side, &SocketAddrUnix::new(dir.join("transport")).unwrap()).unwrap();
        net::listen(&side, 1).unwrap();
    }
    let stream = ns.connect(path).unwrap();
    let (mut host, _) = listener.accept().unwrap();
    let server = std::thread::spawn(move || {
        host.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
        let mut exchange = |kind: u8, reply: u8, data: &[u8]| {
            let mut h = [0u8; 7];
            host.read_exact(&mut h).unwrap();
            assert_eq!(h[4], kind);
            let mut request = vec![0; u32::from_le_bytes(h[..4].try_into().unwrap()) as usize - 7];
            host.read_exact(&mut request).unwrap();
            let data = if kind == 100 { &request[..] } else { data };
            h[..4].copy_from_slice(&(7 + data.len() as u32).to_le_bytes());
            h[4] = reply;
            host.write_all(&h).unwrap();
            host.write_all(data).unwrap();
            request
        };
        exchange(100, 101, &[]);
        exchange(104, 105, &[0; 13]);
        if case == Case::Silent {
            let mut buf = Vec::new();
            host.read_to_end(&mut buf).unwrap();
            assert!(buf.ends_with(name));
            return;
        }
        if let Case::Refused(code) = case {
            assert!(exchange(110, 7, &code.to_le_bytes()).ends_with(name));
            return;
        }
        if case == Case::EmptyWalk {
            assert!(exchange(110, 111, &[0, 0]).ends_with(name));
            return;
        }
        let mut walk = [0; 15];
        walk[0] = 1;
        assert!(exchange(110, 111, &walk).ends_with(name));
        if let Case::RefusedOpen(code) = case {
            exchange(12, 7, &code.to_le_bytes());
            return;
        }
        exchange(12, 13, &[0; 17]);
        if case == Case::DeniedWalk {
            assert!(exchange(110, 7, &13u32.to_le_bytes()).ends_with(b"transport-ring-v1"));
            // Keep the peer alive so EOF cannot mask a mistaken fallback.
            assert_eq!(host.read(&mut [0]).unwrap(), 0);
            return;
        } else if case == Case::MissingWalk {
            assert!(exchange(110, 7, &2u32.to_le_bytes()).ends_with(b"transport-ring-v1"));
        } else if case == Case::Declined {
            assert!(exchange(110, 111, &walk).ends_with(b"transport-ring-v1"));
            exchange(12, 13, &[0; 17]);
            exchange(116, 7, &11u32.to_le_bytes());
            exchange(120, 121, &[]);
        }
        exchange(116, 117, &[1, 0, 0, 0, 42]);
    });
    let limits = PipelineLimits {
        max_fids: if case == Case::Narrow { 2 } else { 8 },
        ..PipelineLimits::default()
    };
    let mut role = Pipeline::over(stream, limits, Duration::from_secs(2)).unwrap();
    let (tag, root) = role.attach(b"", b"").unwrap();
    assert!(matches!(
        open(&mut role, root),
        Err(PipelineError::Limit(_))
    ));
    let until = || Instant::now() + Duration::from_secs(2);
    assert!(matches!(role.wait(tag, until()), Ok(Reply::Attach(_))));
    let opened = open(&mut role, root);
    match case {
        Case::Refused(code) | Case::RefusedOpen(code) => {
            assert!(matches!(opened, Err(PipelineError::Remote(error)) if error.0 == code));
        }
        Case::EmptyWalk => assert!(matches!(opened, Err(PipelineError::Protocol(_)))),
        Case::DeniedWalk => assert!(matches!(opened, Err(PipelineError::Limit(_))), "{opened:?}"),
        Case::Silent => assert_eq!(opened, Err(PipelineError::Timeout)),
        _ => {
            assert!(!role.uses_control_ring());
            assert_eq!(role.fid_count(), 2);
            assert!(matches!(
                open(&mut role, root),
                Err(PipelineError::Limit(_))
            ));
            if case == Case::Narrow {
                assert_eq!(net::accept(&side).unwrap_err(), rustix::io::Errno::AGAIN);
            }
            let read = role.read(opened.unwrap(), 0, 1).unwrap();
            assert!(matches!(role.wait(read, until()), Ok(Reply::Read(bytes)) if bytes == [42]));
        }
    }
    drop(role);
    server.join().unwrap();
}

#[test]
fn automatic_openers_keep_the_same_socket_and_fid_on_clean_refusal() {
    for case in [
        Case::Absent,
        Case::Narrow,
        Case::MissingWalk,
        Case::Declined,
    ] {
        check(case);
    }
}

#[test]
fn automatic_openers_do_not_retry_denial_or_timeout() {
    for code in [0, 2, 11, 13, 35, 71, u32::MAX] {
        check(Case::Refused(code));
        check(Case::RefusedOpen(code));
    }
    check(Case::EmptyWalk);
    check(Case::DeniedWalk);
    check(Case::Silent);
}
