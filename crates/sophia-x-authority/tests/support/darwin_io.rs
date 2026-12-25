use super::{darwin_io, read_x11_core_request};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

#[test]
fn request_refusal_does_not_consume_header_or_rights() {
    let (mut client, mut server) = UnixStream::pair().unwrap();
    let bytes = [127, 0, 1, 0];
    client.write_all(&bytes).unwrap();
    server.set_nonblocking(true).unwrap();
    assert!(read_x11_core_request(&mut server, crate::XByteOrder::LittleEndian, false).is_err());
    let mut pending = [0; 4];
    server.read_exact(&mut pending).unwrap();
    assert_eq!(pending, bytes);
}

#[test]
fn writer_refuses_rights_and_suppresses_sigpipe_on_its_own_socket() {
    let (sender, receiver) = UnixStream::pair().unwrap();
    assert!(darwin_io::send_flags(&sender, 1).is_err());
    let flags = darwin_io::send_flags(&sender, 0).unwrap();
    assert!(rustix::net::sockopt::socket_nosigpipe(&sender).unwrap());
    assert!(flags.contains(rustix::net::SendFlags::DONTWAIT));
    drop(receiver);
    assert!(rustix::net::send(&sender, b"x", flags).is_err());
}
