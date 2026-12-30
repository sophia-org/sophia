//! How many programs that a namespace recipe started may read at once.
use sophia_9p::{
    ConnectionId, Errno, Fid, ReadOutcome, authentication::Attempt, export::AttachContext,
    unix::Wake,
};
use sophia_protocol::service_files::ServiceId;
use sophia_runtime::authenticated_files::{FileAuthentication, FileAuthenticationFactory};
use sophia_runtime::service_files::{HostServices, ServiceGrant, ServiceReader};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// A login that never completes.
struct Login;
impl FileAuthentication for Login {
    fn claims(&self, _: &AttachContext<'_>) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn begin(&mut self, _: Fid, _: Instant) -> Result<Attempt, Errno> {
        Err(Errno::EACCES)
    }
    fn read(&mut self, _: Attempt, _: u64, _: u32, _: Instant) -> Result<ReadOutcome, Errno> {
        Err(Errno::EACCES)
    }
    fn commit(&mut self, _: Attempt, _: Instant) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn check(&mut self, _: ConnectionId, _: Instant) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn release(&mut self, _: Attempt, _: Instant) {}
    fn reset(&mut self, _: Instant) -> Result<(), Errno> {
        Ok(())
    }
    fn close(&mut self, _: Instant) {}
    fn poll(&mut self, _: Instant) -> Result<(), Errno> {
        Ok(())
    }
    fn drained(&self) -> bool {
        true
    }
    fn admitted(&self) -> bool {
        false
    }
    fn admission_context(&self) -> Option<sophia_protocol::ClientAdmissionContext> {
        None
    }
    fn wait(&self, _: Instant) -> Duration {
        Duration::MAX
    }
}

struct Launch {
    live: bool,
}
impl FileAuthenticationFactory for Launch {
    fn create(
        &mut self,
        _: ConnectionId,
        _: Instant,
        _: Wake,
    ) -> Result<Box<dyn FileAuthentication>, Errno> {
        self.live.then(|| Box::new(Login) as _).ok_or(Errno::ESTALE)
    }
    fn retire(
        &mut self,
        _: Box<dyn FileAuthentication>,
    ) -> Result<(), Box<dyn FileAuthentication>> {
        Ok(())
    }
}

/// The peer's end comes back too, so that its connection stays open.
fn adopt(service: &HostServices, live: bool) -> std::io::Result<(ServiceReader, UnixStream)> {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let reader = ServiceGrant {
        host: service.clone(),
        services: vec![ServiceId::System],
        actions: vec![],
    }
    .adopt_reader(ours, Box::new(Launch { live }))?;
    Ok((reader, theirs))
}

#[test]
fn four_programs_read_and_each_place_comes_back() {
    let service = HostServices::new(false);
    for _ in 0..8 {
        assert!(adopt(&service, false).is_err(), "a launch that has ended");
    }
    let mut readers: Vec<_> = (0..4).map(|_| adopt(&service, true).unwrap()).collect();
    assert!(adopt(&service, true).is_err(), "a fifth");
    // One that goes away gives its place back at once, and only once.
    let (mut reader, peer) = readers.pop().unwrap();
    assert!(reader.poll().unwrap() && !reader.reading());
    drop(peer);
    while reader.poll().unwrap_or(false) {}
    readers.push(adopt(&service, true).unwrap());
    drop(reader);
    assert!(adopt(&service, true).is_err());
    // Nobody signed in, so none of them was demand.
    assert_eq!(service.state().system.readers(), 0);
}
