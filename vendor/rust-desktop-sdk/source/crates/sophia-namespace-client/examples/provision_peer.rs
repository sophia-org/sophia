//! Protected test fixture. The supervisor passes the issuer on stdin.
#[cfg(target_os = "linux")]
fn main() {
    use sophia_9p_client::pipeline::Reply;
    use sophia_namespace_client::{
        Namespace,
        provision::{Error, Request, ResultRecord},
    };
    use std::{
        os::fd::AsFd,
        time::{Duration, Instant},
    };
    let ns = Namespace::from_env().unwrap();
    let stdin = std::io::stdin();
    let call = |op| ns.provision_borrowed(stdin.as_fd(), op);
    assert!(matches!(
        call(Request::Issue("forbidden")),
        Err(Error::Denied)
    ));
    let ResultRecord::Granted {
        grant,
        relay,
        directory,
        ..
    } = call(Request::Issue("inspect")).unwrap()
    else {
        panic!("missing grant")
    };
    assert!(
        matches!(call(Request::List),Ok(ResultRecord::List(rows)) if rows.len()==1 && rows[0].grant==grant)
    );
    assert!(matches!(
        call(Request::Issue("inspect")),
        Err(Error::Denied)
    ));
    assert!(matches!(
        call(Request::Renew(grant)),
        Ok(ResultRecord::Done)
    ));
    let names = Namespace::open(&directory).unwrap();
    let mut auth = sophia_launch_client::Client::over(
        names.connect("roles/status").unwrap(),
        relay,
        b"namespace-client",
        b"inspection",
    )
    .unwrap();
    while !auth.ready() {
        auth.poll().unwrap();
        auth.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let mut client = auth.into_authenticated().unwrap();
    let p = &mut client.role;
    #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
    let side = names.inspection_channel(p.as_fd()).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    let (tag, fid) = p.walk(client.root, &[b"snapshot"]).unwrap();
    assert!(matches!(p.wait(tag,end),Ok(Reply::Walk(q)) if q.len()==1));
    let tag = p.lopen(fid, 0).unwrap();
    assert!(matches!(p.wait(tag, end), Ok(Reply::Lopen { .. })));
    #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
    if let Some(side) = side {
        use rustix::event::{PollFd, PollFlags, poll};
        p.discover_local_transport(client.root, side, Instant::now())
            .unwrap();
        while let Some(deadline) = p.control_deadline() {
            let interest = p.io_interest().unwrap();
            let mut events = PollFlags::IN;
            if interest.writable {
                events |= PollFlags::OUT;
            }
            let mut fds = [
                PollFd::new(p, events),
                PollFd::from_borrowed_fd(p.local_transport_source().unwrap(), p.control_interest()),
            ];
            if !interest.immediate {
                let left = deadline
                    .saturating_duration_since(Instant::now())
                    .try_into()
                    .unwrap();
                poll(&mut fds, Some(&left)).unwrap();
            }
            p.poll().unwrap();
        }
        assert!(p.uses_control_ring());
        eprintln!("Rust provisioned observer selected ring");
    } else {
        assert!(!p.uses_control_ring());
        eprintln!("Rust provisioned observer selected socket");
    }
    let tag = p.read(fid, 0, 65000).unwrap();
    assert!(matches!(p.wait(tag,end),Ok(Reply::Read(bytes)) if !bytes.is_empty()));
    assert!(matches!(
        call(Request::Revoke(grant)),
        Ok(ResultRecord::Done)
    ));
    assert!(matches!(call(Request::Renew(grant)), Err(Error::Unknown)));
    if let Ok(tag) = p.read(fid, 0, 65000) {
        assert!(!matches!(p.wait(tag, end), Ok(Reply::Read(_))));
    }
    let issuer = stdin.as_fd().try_clone_to_owned().unwrap();
    let ResultRecord::Granted {
        grant: next,
        relay: second,
        ..
    } = ns.provision(issuer, Request::Issue("inspect")).unwrap()
    else {
        panic!("second issue")
    };
    assert!(next > grant);
    assert!(matches!(call(Request::Reset), Ok(ResultRecord::Done)));
    assert!(matches!(call(Request::Renew(next)), Err(Error::Unknown)));
    drop(second);
}
#[cfg(not(target_os = "linux"))]
fn main() {}
