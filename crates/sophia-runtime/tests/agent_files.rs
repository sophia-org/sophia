//! What the administrative tree tells about an agent, and the agent's socket.
#[path = "support/admin_files.rs"]
mod support;
use sophia_runtime::{AgentArrival, utc};
use std::os::unix::fs::PermissionsExt;
use std::time::SystemTime;
use support::*;

struct Tree(ControlService, std::path::PathBuf);

impl Tree {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("saa-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        let service = ControlService::bind_files_for_agent(&root).unwrap();
        until(|| service.publish(Arc::new(catalog(7)), &[]));
        Self(service, root)
    }

    fn arrival(&self) -> AgentArrival {
        let mut arrival = None;
        until(|| {
            arrival = self.0.try_agent();
            arrival.is_some()
        });
        arrival.unwrap()
    }

    fn call(&self) -> UnixStream {
        UnixStream::connect(self.0.agent_socket().unwrap()).unwrap()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn text(client: &mut Client, fid: u32, name: &[u8]) -> String {
    opened(&mut client.stream, fid, name);
    let bytes = body(&call(&mut client.stream, &read(8, fid, 0, 60_000))).to_vec();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn the_two_files_tell_what_the_owner_wrote_and_the_log_is_bounded() {
    let tree = Tree::new("files");
    let record = tree.0.agent_record().unwrap();
    record.set_status("state off\n".into());
    let mut client = Client::new(tree.0.socket_path());
    assert_eq!(text(&mut client, 20, b"agent"), "state off\n");
    assert_eq!(text(&mut client, 21, b"agent-log"), "older 0\n");
    for line in 0..300 {
        record.log(format!("line {line}"));
    }
    record.set_status("state on\n".into());
    assert_eq!(text(&mut client, 22, b"agent"), "state on\n");
    let log = text(&mut client, 23, b"agent-log");
    let lines: Vec<_> = log.lines().collect();
    assert_eq!((lines[0], lines[1]), ("older 44", "line 44"));
    assert_eq!((lines.len(), lines[256]), (257, "line 299"));
}

#[test]
fn without_an_agent_there_is_no_file_and_no_socket() {
    let fixture = Fixture::new();
    assert!(fixture.service.agent_record().is_none());
    assert!(fixture.service.agent_socket().is_none());
    assert!(
        !fixture
            .service
            .socket_path()
            .with_file_name("agent.9p")
            .exists()
    );
}

#[test]
fn one_program_comes_through_for_each_time_that_the_owner_asks() {
    let tree = Tree::new("door");
    let record = tree.0.agent_record().unwrap();
    let me = std::process::id();
    let refused = |arrival| match arrival {
        AgentArrival::Refused { pid, reason } => (pid, reason),
        AgentArrival::Admitted { .. } => panic!("admitted"),
    };
    let _early = tree.call();
    assert_eq!(refused(tree.arrival()), (Some(me), "off-or-taken"));
    record.set_open(true);
    let _agent = tree.call();
    let AgentArrival::Admitted {
        pid,
        process,
        program,
        ..
    } = tree.arrival()
    else {
        panic!("refused")
    };
    assert_eq!(pid, me);
    assert!(process.lives());
    let own = std::env::current_exe().unwrap();
    assert_eq!(program, own.to_str().unwrap());
    let _second = tree.call();
    assert_eq!(refused(tree.arrival()), (Some(me), "off-or-taken"));
    // A program of Session's own, such as the policy, is none.
    until(|| tree.0.publish(Arc::new(catalog(8)), &[me]));
    record.set_open(true);
    std::thread::sleep(Duration::from_millis(50));
    let _own = tree.call();
    assert_eq!(refused(tree.arrival()), (Some(me), "not-allowed"));
}

/// Any other process finds nothing there, and leaves it for the right one.
#[test]
fn only_the_named_process_comes_for_a_picture_and_only_once() {
    let tree = Tree::new("picture");
    let record = tree.0.agent_record().unwrap();
    let me = std::process::id();
    let socket = tree.0.agent_socket().unwrap();
    let socket = socket.with_file_name("agent-picture");
    let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let refused = || {
        let _taker = UnixStream::connect(&socket).unwrap();
        let AgentArrival::Refused { pid, reason } = tree.arrival() else {
            panic!("admitted")
        };
        assert_eq!((pid, reason), (Some(me), "no-picture"));
        assert!(tree.0.try_picture_taker().is_none());
    };
    refused();
    record.set_picture_for(Some(1));
    refused();
    record.set_picture_for(Some(me));
    let _taker = UnixStream::connect(&socket).unwrap();
    until(|| tree.0.try_picture_taker().is_some());
    refused();
}

#[test]
fn a_time_is_told_as_utc() {
    for (seconds, told) in [
        (0, "1970-01-01T00:00:00Z"),
        (951_782_399, "2000-02-28T23:59:59Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (1_735_689_599, "2024-12-31T23:59:59Z"),
        (4_107_542_400, "2100-03-01T00:00:00Z"),
    ] {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        assert_eq!(utc(at), told);
    }
}

#[test]
fn what_the_profile_says_is_there_once_the_owner_has_said_it() {
    let fixture = Fixture::new();
    let mut client = fixture.peer();
    let missing = call(&mut client.stream, &walk(9, 20, b"profile"));
    assert_eq!(missing[4], 7, "Rlerror");
    fixture.service.set_profile("complete\n".into());
    assert_eq!(text(&mut client, 21, b"profile"), "complete\n");
    let long = format!("{}\n", "x".repeat(200));
    fixture.service.set_profile(long.clone());
    assert_eq!(text(&mut client, 22, b"profile"), long);
}
