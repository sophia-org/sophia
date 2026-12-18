//! Protected test fixture. The supervisor passes the issuer on stdin.
#[cfg(target_os = "linux")]
fn main() {
    check(false);
    check(true);
}

#[cfg(target_os = "linux")]
fn check(portal: bool) {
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
    let (path, service) = if portal {
        ("roles/portal", "portal-client")
    } else {
        ("roles/status", "inspection")
    };
    let mut auth = sophia_launch_client::Client::over(
        names.connect(path).unwrap(),
        relay,
        b"namespace-client",
        service.as_bytes(),
    )
    .unwrap();
    while !auth.ready() {
        auth.poll().unwrap();
        auth.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let mut client = auth.into_authenticated().unwrap();
    let p = &mut client.role;
    let fid = if portal {
        names.open_portal_api(p, client.root)
    } else {
        names.open_inspection_snapshot(p, client.root)
    }
    .unwrap();
    #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
    eprintln!(
        "Rust provisioned {service} selected {}",
        if p.uses_control_ring() {
            "ring"
        } else {
            "socket"
        }
    );
    let end = Instant::now() + Duration::from_secs(3);
    let tag = p.read(fid, 0, 65000).unwrap();
    let Reply::Read(bytes) = p.wait(tag, end).unwrap() else {
        panic!("missing initial file")
    };
    assert!(!bytes.is_empty());
    if portal {
        assert!(bytes.starts_with(b"sophia-portal-client version=1 "));
    }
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
