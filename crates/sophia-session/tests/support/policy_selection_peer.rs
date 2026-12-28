#![cfg(test)]

use super::*;

pub(in crate::live_session) fn startup(stream: UnixStream) -> (WmFileLimits, u64, u64, UnixStream) {
    super::startup::tests::selected_transport_startup(stream)
}

pub(in crate::live_session) fn authenticated_startup(
    stream: UnixStream,
) -> (WmFileLimits, u64, u64, UnixStream) {
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let relay = UnixStream::from(rustix::io::fcntl_dupfd_cloexec(&stdin, 3).unwrap());
    let mut client = or_end(sophia_launch_client::Client::over(
        stream.try_clone().unwrap(),
        relay,
        b"wm",
        b"spatial-policy",
    ));
    while !client.ready() {
        or_end(client.poll());
        client.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let admitted = client.into_authenticated().unwrap();
    let root = admitted.root.0;
    drop(admitted);
    stream.set_nonblocking(false).unwrap();
    let mut peer = super::startup::tests::Peer::from_stream(stream);
    if root != 1 {
        assert_eq!(
            peer.rpc(
                110,
                &[
                    root.to_le_bytes().as_slice(),
                    &1u32.to_le_bytes(),
                    &0u16.to_le_bytes()
                ]
                .concat()
            )
            .unwrap()
            .0,
            111
        );
        assert_eq!(peer.rpc(120, &root.to_le_bytes()).unwrap().0, 121);
    }
    peer.open(2, b"events", 0);
    peer.open(3, b"submit", 1);
    peer.open(4, b"ack", 1);
    super::startup::tests::selected_transport_admitted(peer)
}

/// The parent refuses its last replacement while this peer authenticates, so a
/// lost connection ends the peer without a panic. One lost at any other time
/// still fails the parent, which waits for what this peer writes.
fn or_end<T>(result: Result<T, sophia_launch_client::Error>) -> T {
    match result {
        Ok(value) => value,
        Err(sophia_launch_client::Error::Wire(
            error @ sophia_9p_client::pipeline::PipelineError::Io(_),
        )) => {
            eprintln!("the parent ended the connection: {error}");
            std::process::exit(0)
        }
        Err(error) => panic!("normal WM owner must authenticate its protected peer: {error}"),
    }
}
