//! Run only in the Linux native application launch fixture.
#[cfg(target_os = "linux")]
fn main() {
    use sophia_9p_client::pipeline::IoBudget;
    use sophia_application_client::{
        Client, File, ResultData as Done,
        protocol::{Body, NO_PIXEL_PATH},
    };
    use std::{
        os::{fd::AsFd, unix::net::UnixStream},
        time::{Duration, Instant},
    };
    let start = Instant::now();
    let limit = Duration::from_secs(10);
    let step = Duration::from_millis(10);
    let names = sophia_namespace_client::Namespace::from_env().unwrap();
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let relay = UnixStream::from(stdin.as_fd().try_clone_to_owned().unwrap());
    let role = sophia_application_client::connect(&names).unwrap();
    let mut login = sophia_application_client::login(role, relay, 0).unwrap();
    while !login.ready() {
        assert!(start.elapsed() < limit);
        login
            .dispatch(start.elapsed().as_millis() as u64, 65536)
            .unwrap();
        login.wait_for_io(step).unwrap();
    }
    let (mut client, _relay) = Client::from_login(login.into_authenticated().unwrap()).unwrap();
    let wait = |c: &mut Client| loop {
        assert!(start.elapsed() < limit);
        c.poll(&mut IoBudget::new(65536)).unwrap();
        if let Some((f, result)) = c.take().unwrap() {
            assert_eq!(f, File::Main);
            break result;
        }
        c.wait_for_io(step).unwrap();
    };
    client.open(File::Main).unwrap();
    assert_eq!(wait(&mut client), Done::Opened);
    for request in 1..=2 {
        client.create(request, 540, 352).unwrap();
        assert_eq!(wait(&mut client), Done::Written);
        client.read(File::Main).unwrap();
        let Done::Record(r) = wait(&mut client) else {
            panic!("missing Create answer")
        };
        assert_eq!(
            r.body,
            Body::Refused {
                request,
                cause: NO_PIXEL_PATH
            }
        );
    }
    client.cancel();
    println!("application: two Create requests refused with NoPixelPath");
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("application launch fixture requires Linux");
    std::process::exit(2)
}
