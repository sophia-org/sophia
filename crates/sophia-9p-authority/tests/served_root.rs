//! The export served by the `sophia-9p` core over a socket pair. No device,
//! listener or Session is involved. Requests are framed here from the
//! 9P2000.L specification, not through the core's codec.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sophia_9p::unix::Server;
use sophia_9p::{ConnectionId, Limits};
use sophia_9p_authority::{AdmissionRefusal, ApplicationExport};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile,
};

const NOFID: u32 = u32::MAX;
const RLERROR: u8 = 7;
const EACCES: u32 = 13;
const EISDIR: u32 = 21;
const ESTALE: u32 = 116;
const O_DIRECTORY: u32 = 0o200000;
const QID_DIRECTORY: u8 = 0x80;

#[path = "support/driver_socket.rs"]
mod driver;
#[path = "support/semantics.rs"]
mod semantics;
#[path = "support/surface.rs"]
mod surface;
#[cfg(feature = "native-pixel-pull")]
#[path = "support/window_pull.rs"]
mod window_pull;

fn admission(client: u64) -> ClientAdmissionContext {
    ClientAdmissionContext::new(
        ClientAdmissionId::from_raw(client),
        NamespaceContext::new(
            NamespaceId::from_raw(3),
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE,
        )
        .unwrap(),
        ClientAuthProvenance::new(ClientAuthenticationMethod::PeerCredentials, 1).unwrap(),
    )
    .unwrap()
}

fn string(body: &mut Vec<u8>, value: &[u8]) {
    body.extend_from_slice(&u16::try_from(value.len()).unwrap().to_le_bytes());
    body.extend_from_slice(value);
}

/// size[4] type[1] tag[2] body.
fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(7 + body.len())
        .unwrap()
        .to_le_bytes()
        .to_vec();
    bytes.push(kind);
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn tversion() -> Vec<u8> {
    let mut body = 8192u32.to_le_bytes().to_vec();
    string(&mut body, b"9P2000.L");
    frame(100, &body)
}

fn tattach(fid: u32, uname: &[u8], aname: &[u8], n_uname: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend_from_slice(&NOFID.to_le_bytes());
    string(&mut body, uname);
    string(&mut body, aname);
    body.extend_from_slice(&n_uname.to_le_bytes());
    frame(104, &body)
}

fn walk(fid: u32, new: u32, names: &[&str]) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend(new.to_le_bytes());
    body.extend((names.len() as u16).to_le_bytes());
    for name in names {
        string(&mut body, name.as_bytes());
    }
    frame(110, &body)
}

fn io_request(kind: u8, fid: u32, count: u32, data: &[u8]) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend(0u64.to_le_bytes());
    body.extend(count.to_le_bytes());
    body.extend(data);
    frame(kind, &body)
}

fn twalk_clone(fid: u32, newfid: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend_from_slice(&newfid.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    frame(110, &body)
}

fn tlopen(fid: u32, flags: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend_from_slice(&flags.to_le_bytes());
    frame(12, &body)
}

fn treaddir(fid: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend_from_slice(&0u64.to_le_bytes());
    body.extend_from_slice(&4096u32.to_le_bytes());
    frame(40, &body)
}

fn tgetattr(fid: u32) -> Vec<u8> {
    let mut body = fid.to_le_bytes().to_vec();
    body.extend_from_slice(&0x3fffu64.to_le_bytes());
    frame(24, &body)
}

struct Served {
    server: Server<ApplicationExport>,
    client: UnixStream,
    connection: ConnectionId,
}

impl Served {
    fn new() -> Self {
        let (client, stream) = UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        let mut server = Server::new(ApplicationExport::new(), Limits::default()).unwrap();
        let connection = server.adopt(stream).unwrap_or_else(|_| panic!("adopt"));
        let mut served = Self {
            server,
            client,
            connection,
        };
        let (kind, _) = served.ask(&tversion());
        assert_eq!(kind, 101, "Rversion");
        served
    }

    /// Sends one request and turns the server until its reply has arrived:
    /// the reply's type and body.
    fn ask(&mut self, request: &[u8]) -> (u8, Vec<u8>) {
        self.client.write_all(request).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut reply = Vec::new();
        loop {
            assert!(Instant::now() < deadline, "no reply");
            self.server.turn(Some(Duration::from_millis(5))).unwrap();
            let mut chunk = [0u8; 4096];
            match self.client.read(&mut chunk) {
                Ok(0) => panic!("server closed the connection"),
                Ok(count) => reply.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => panic!("{error}"),
            }
            if reply.len() >= 4 {
                let size = u32::from_le_bytes(reply[..4].try_into().unwrap()) as usize;
                if reply.len() >= size {
                    assert_eq!(reply.len(), size, "one reply per request");
                    return (reply[4], reply[7..].to_vec());
                }
            }
        }
    }

    fn error(&mut self, request: &[u8]) -> u32 {
        let (kind, body) = self.ask(request);
        assert_eq!(kind, RLERROR, "expected Rlerror");
        u32::from_le_bytes(body[..4].try_into().unwrap())
    }
}

#[test]
fn a_connection_without_an_admission_attaches_to_nothing() {
    let mut served = Served::new();
    assert_eq!(served.error(&tattach(0, b"user", b"", NOFID)), EACCES);
}

#[test]
fn an_admitted_root_is_an_empty_read_only_directory() {
    let mut served = Served::new();
    let connection = served.connection;
    served
        .server
        .export_mut()
        .admit(connection, admission(41))
        .unwrap();
    assert_eq!(
        served.server.export_mut().admit(connection, admission(42)),
        Err(AdmissionRefusal::AlreadyAdmitted)
    );

    let (kind, qid) = served.ask(&tattach(0, b"user", b"", NOFID));
    assert_eq!(kind, 105, "Rattach");
    assert_eq!(qid[0], QID_DIRECTORY);
    assert_eq!(u64::from_le_bytes(qid[5..13].try_into().unwrap()), 41);

    // The claims in Tattach select nothing: another name, tree and numeric
    // user reach the same root.
    let (kind, other) = served.ask(&tattach(1, b"root", b"42", 0));
    assert_eq!(kind, 105);
    assert_eq!(other, qid);

    let (kind, attr) = served.ask(&tgetattr(0));
    assert_eq!(kind, 25, "Rgetattr");
    // valid[8] qid[13] mode[4]: a directory nobody may write.
    let mode = u32::from_le_bytes(attr[21..25].try_into().unwrap());
    assert_eq!(mode & 0o777, 0o500);
    assert_eq!(mode & 0o170000, 0o040000);

    assert_eq!(served.ask(&twalk_clone(0, 2)).0, 111, "Rwalk");
    // The core refuses a writable open of a directory before the owner is asked.
    assert_eq!(served.error(&tlopen(2, O_DIRECTORY | 2)), EISDIR, "O_RDWR");
    assert_eq!(served.ask(&tlopen(2, O_DIRECTORY)).0, 13, "Rlopen");
    let (kind, listing) = served.ask(&treaddir(2));
    assert_eq!(kind, 41, "Rreaddir");
    assert_eq!(listing, 0u32.to_le_bytes(), "no entries");
}

#[test]
fn revocation_refuses_a_fid_that_is_already_attached() {
    let mut served = Served::new();
    let connection = served.connection;
    served
        .server
        .export_mut()
        .admit(connection, admission(41))
        .unwrap();
    assert_eq!(served.ask(&tattach(0, b"user", b"", NOFID)).0, 105);
    assert_eq!(served.ask(&tgetattr(0)).0, 25);

    assert!(served.server.export_mut().revoke(connection));
    assert_eq!(served.error(&tgetattr(0)), ESTALE);
    assert_eq!(served.error(&tattach(3, b"user", b"", NOFID)), EACCES);

    let mut other_namespace = admission(41);
    other_namespace.namespace.id = NamespaceId::from_raw(99);
    for changed in [admission(42), other_namespace] {
        assert_eq!(
            served.server.export_mut().admit(connection, changed),
            Err(AdmissionRefusal::DifferentAdmission)
        );
        assert_eq!(served.error(&tattach(3, b"user", b"", NOFID)), EACCES);
    }

    // A later admission of the same client is a new epoch: the old fid stays
    // refused while a new attach succeeds.
    served
        .server
        .export_mut()
        .admit(connection, admission(41))
        .unwrap();
    assert_eq!(served.error(&tgetattr(0)), ESTALE);
    assert_eq!(served.ask(&tattach(4, b"user", b"", NOFID)).0, 105);
    assert_eq!(served.ask(&tgetattr(4)).0, 25);
}

#[path = "support/desktop.rs"]
mod desktop;
