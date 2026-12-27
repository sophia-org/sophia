//! The connector and Session's socket, over real pipes. No prompt is started.
#![cfg(target_os = "linux")]
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use sophia_runtime::passphrase::{
    HANDOVER_LIMIT, PassphraseAnswer, PassphraseRequest, PassphraseService, ask,
};
use std::io::{IoSlice, PipeReader, PipeWriter, Read, Write, pipe};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const RECORD: &[u8] = b"spassph1";

struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("srp-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
    }

    /// As a program that speaks to the socket itself.
    fn connect(&self) -> UnixStream {
        let directory = std::fs::read_dir(&self.0).unwrap().next().unwrap().unwrap();
        let stream = UnixStream::connect(directory.path().join("ask")).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Whoever wants the passphrase, with the connector it has started.
struct Wants {
    says: PipeWriter,
    hears: PipeReader,
    connector: JoinHandle<Result<(), String>>,
}

fn wants(root: &Root) -> Wants {
    let ((input, says), (hears, output)) = (pipe().unwrap(), pipe().unwrap());
    let runtime = root.0.clone();
    let connector = std::thread::spawn(move || {
        ask(&runtime, input.as_fd(), output.as_fd()).map_err(|error| error.to_string())
    });
    Wants {
        says,
        hears,
        connector,
    }
}

fn soon<T>(what: &str, mut happens: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(value) = happens() {
            return value;
        }
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn request(service: &PassphraseService) -> PassphraseRequest {
    soon("a request comes", || service.try_request())
}

fn hand_over(stream: &UnixStream, record: &[u8], ends: &[BorrowedFd<'_>]) {
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(3))];
    let mut rights = SendAncillaryBuffer::new(&mut space);
    assert!(ends.is_empty() || rights.push(SendAncillaryMessage::ScmRights(ends)));
    sendmsg(
        stream,
        &[IoSlice::new(record)],
        &mut rights,
        SendFlags::NOSIGNAL,
    )
    .unwrap();
}

/// The word, or None if the connection ended without one.
fn word(mut stream: &UnixStream) -> Option<u8> {
    let mut word = [0];
    match stream.read(&mut word) {
        // Session left something unread.
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => None,
        read => (read.unwrap() == 1).then_some(word[0]),
    }
}

#[test]
fn the_two_talk_over_the_pipes_until_the_prompt_is_over() {
    let root = Root::new("talk");
    let service = PassphraseService::bind(&root.0).unwrap();
    let mut wants = wants(&root);
    let PassphraseRequest { pipes, asker } = request(&service);
    for end in &pipes {
        let flags = rustix::io::fcntl_getfd(end).unwrap();
        assert!(flags.contains(rustix::io::FdFlags::CLOEXEC));
    }
    asker.answer(PassphraseAnswer::Started);
    let [input, output] = pipes;
    let (mut reads, mut writes) = (PipeReader::from(input), PipeWriter::from(output));
    for question in [b"GETPIN 1\n", b"GETPIN 2\n"] {
        let mut heard = [0; 9];
        wants.says.write_all(question).unwrap();
        reads.read_exact(&mut heard).unwrap();
        assert_eq!(&heard, question);
        writes.write_all(b"D a word\n").unwrap();
        wants.hears.read_exact(&mut heard).unwrap();
        assert_eq!(&heard, b"D a word\n");
    }
    std::thread::sleep(Duration::from_millis(50));
    assert!(!wants.connector.is_finished() && !asker.gone());
    drop((reads, writes, asker));
    wants.connector.join().unwrap().unwrap();
    let mut rest = Vec::new();
    wants.hears.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty(), "and nothing else came");
}

#[test]
fn a_program_that_starts_at_that_moment_has_no_end_of_the_pipes() {
    let root = Root::new("exec");
    let service = PassphraseService::bind(&root.0).unwrap();
    let _wants = wants(&root);
    let request = request(&service);
    let listed = std::process::Command::new("/bin/sh")
        .args(["-c", "for end in /proc/self/fd/*; do readlink $end; done"])
        .output()
        .unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    assert!(listed.contains("pipe:"), "its own stdout: {listed}");
    for end in &request.pipes {
        let name = std::fs::read_link(format!("/proc/self/fd/{}", end.as_raw_fd())).unwrap();
        assert!(!listed.contains(name.to_str().unwrap()), "{listed}");
    }
}

#[test]
fn whoever_asked_can_leave_and_the_owner_sees_it() {
    let root = Root::new("leave");
    let service = PassphraseService::bind(&root.0).unwrap();
    let wants = wants(&root);
    let request = request(&service);
    request.asker.answer(PassphraseAnswer::Started);
    assert!(!request.asker.gone());
    // As when gpg-agent dies: nothing holds the other end of stdin any more.
    drop(wants.says);
    wants.connector.join().unwrap().unwrap();
    soon("the connector is seen to be gone", || {
        request.asker.gone().then_some(())
    });
}

#[test]
fn one_prompt_at_a_time() {
    let root = Root::new("one");
    let service = PassphraseService::bind(&root.0).unwrap();
    let first = wants(&root);
    let open = request(&service);
    open.asker.answer(PassphraseAnswer::Started);
    let told = wants(&root).connector.join().unwrap().unwrap_err();
    assert!(told.contains("another prompt"), "{told}");
    assert!(service.try_request().is_none());
    drop(open);
    first.connector.join().unwrap().unwrap();
    // The worker may see the end a moment after the connector does.
    let next = soon("the next one is served", || {
        let _next = wants(&root);
        let until = Instant::now() + Duration::from_millis(200);
        while Instant::now() < until {
            if let Some(request) = service.try_request() {
                return Some(request);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    });
    next.asker.answer(PassphraseAnswer::Refused);
}

#[test]
fn only_a_reading_and_a_writing_end_of_a_pipe_are_taken() {
    let root = Root::new("ends");
    let service = PassphraseService::bind(&root.0).unwrap();
    let ((input, _says), (_hears, output)) = (pipe().unwrap(), pipe().unwrap());
    let file = std::fs::File::open("/dev/null").unwrap();
    let (socket, _other) = UnixStream::pair().unwrap();
    let (input, output) = (input.as_fd(), output.as_fd());
    let wrong: [(&[u8], &[BorrowedFd<'_>]); 9] = [
        (RECORD, &[output, input]),
        (RECORD, &[input, input]),
        (RECORD, &[file.as_fd(), output]),
        (RECORD, &[input, socket.as_fd()]),
        (RECORD, &[input]),
        (RECORD, &[input, output, output]),
        (RECORD, &[]),
        (b"spassph2", &[input, output]),
        (b"spassph1 /bin/sh", &[input, output]),
    ];
    for (index, (record, ends)) in wrong.into_iter().enumerate() {
        let stream = root.connect();
        hand_over(&stream, record, ends);
        assert_eq!(word(&stream), Some(b'r'), "{index}");
        assert_eq!(word(&stream), None, "{index}");
    }
    assert!(service.try_request().is_none());
    let stream = root.connect();
    hand_over(&stream, RECORD, &[input, output]);
    request(&service).asker.answer(PassphraseAnswer::Started);
    assert_eq!(word(&stream), Some(b's'), "the control");
}

#[test]
fn a_silent_connection_is_dropped_and_holds_up_nobody() {
    let root = Root::new("silent");
    let service = PassphraseService::bind(&root.0).unwrap();
    let (began, silent) = (Instant::now(), root.connect());
    let slowest = (0..100).map(|_| {
        let asked = Instant::now();
        assert!(service.try_request().is_none());
        asked.elapsed()
    });
    assert!(
        slowest.max().unwrap() < HANDOVER_LIMIT / 4,
        "the owner waited"
    );
    // Another one is served meanwhile.
    let _other = wants(&root);
    let other = request(&service);
    assert!(
        began.elapsed() < HANDOVER_LIMIT,
        "it waited for the silent one"
    );
    assert!(!other.asker.gone());
    assert_eq!(word(&silent), None);
    assert!(began.elapsed() >= HANDOVER_LIMIT);
}

#[test]
fn exactly_one_login_has_to_answer() {
    let root = Root::new("logins");
    let refusal = |why: &str| {
        let told = wants(&root).connector.join().unwrap().unwrap_err();
        assert!(told.contains(why), "{told}");
    };
    refusal("no login");
    // A login that crashed.
    let dead = root.0.join("sophia-passphrase-dead");
    std::fs::create_dir(&dead).unwrap();
    std::fs::set_permissions(&dead, std::fs::Permissions::from_mode(0o700)).unwrap();
    drop(UnixListener::bind(dead.join("ask")).unwrap());
    refusal("no login");
    // One that others can enter is not a login's, though it answers.
    let open = root.0.join("sophia-passphrase-open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _listener = UnixListener::bind(open.join("ask")).unwrap();
    refusal("no login");
    let first = PassphraseService::bind(&root.0).unwrap();
    let asks = wants(&root);
    drop(request(&first));
    asks.connector.join().unwrap().unwrap_err();
    let second = PassphraseService::bind(&root.0).unwrap();
    refusal("more than one");
    assert!(first.try_request().is_none() && second.try_request().is_none());
    drop((first, second));
    assert_eq!(
        std::fs::read_dir(&root.0).unwrap().count(),
        2,
        "nothing stays"
    );
}
