//! One launched application's stream, behind the shared login owner.
use super::port::{self, WindowLink, WindowPort};
use super::{ImagePath, MAX_WINDOWS, WindowExport};
use sophia_9p::{
    ConnectionId, Limits, refusal_error,
    unix::{Server, Wake},
};
use sophia_file_authentication::{AuthenticatedFiles, FileAuthenticationFactory};
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct WindowConnection {
    server: Server<AuthenticatedFiles<WindowExport>>,
    factory: Box<dyn FileAuthenticationFactory>,
    connection: ConnectionId,
    port: WindowPort,
    closed: bool,
}

impl WindowConnection {
    /// Session keeps the link to send its input through. `notify` wakes it
    /// when the link has a notice.
    pub fn adopt(
        stream: UnixStream,
        images: ImagePath,
        keymap: Arc<[u8]>,
        mut factory: Box<dyn FileAuthenticationFactory>,
        notify: Box<dyn Fn() + Send>,
    ) -> io::Result<(Self, WindowLink)> {
        // Each window may hold its directory, `events` and `label`, with one
        // read waiting, and with a pull grant its pull file, with another. The
        // rest is for the root, its files and walks.
        let pulls = matches!(images, ImagePath::Granted(grant) if !grant.uses_ring());
        let each = usize::from(pulls);
        let (reads, fids) = ((1 + each) * MAX_WINDOWS + 8, (3 + each) * MAX_WINDOWS + 16);
        let limits = Limits::new(8192, 1024, reads, fids, 32 * 1024, 1)
            .map_err(|_| io::Error::other("invalid application limits"))?;
        let mut export = WindowExport::new();
        if !export.start_with_keymap(keymap) {
            return Err(io::Error::other("invalid application keymap"));
        }
        let files = AuthenticatedFiles::pending(export);
        let mut server = Server::new(files, limits)?;
        let connection = server.adopt(stream).map_err(|refused| refused.error)?;
        let login = factory
            .create(connection, Instant::now(), server.wake())
            .map_err(refusal_error)?;
        server.export_mut().files_mut().expect(connection, images);
        server.export_mut().install(login).map_err(refusal_error)?;
        let wake = server.wake();
        let (link, port) = port::link(Box::new(move || wake.wake()), notify);
        let serving = Self {
            server,
            factory,
            connection,
            port,
            closed: false,
        };
        Ok((serving, link))
    }

    /// For the image work of this connection, between two calls of `poll`.
    pub fn files(&mut self) -> (&mut AuthenticatedFiles<WindowExport>, ConnectionId) {
        (self.server.export_mut(), self.connection)
    }

    /// Ends the wait on `poll_fds`, and has the next `poll` retry waiting reads.
    pub fn wake(&self) -> Wake {
        self.server.wake()
    }

    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        self.server.poll_fds()
    }

    /// Serves without waiting. Call it after each wait, and when none is due.
    /// False once the connection has ended.
    pub fn poll(&mut self) -> io::Result<bool> {
        if self.closed {
            return Ok(false);
        }
        if self.server.export_mut().poll(Instant::now()).is_err() {
            self.close();
            return Ok(false);
        }
        let files = self.server.export_mut().files_mut();
        files.set_time(monotonic_usec());
        files.expire();
        self.port.before(files, self.connection);
        self.server.wake().wake();
        let result = self.server.turn(Some(Duration::ZERO));
        if !matches!(result, Ok(true)) || self.server.connection_count() == 0 {
            self.close();
            return result.map(|_| false);
        }
        let files = self.server.export_mut().files_mut();
        self.port.after(files, self.connection);
        Ok(true)
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.server.wake().stop();
        let _ = self.server.turn(Some(Duration::ZERO));
        if let Some(login) = self.server.export_mut().retire(Instant::now()) {
            let _ = self.factory.retire(login);
        }
    }
}

impl Drop for WindowConnection {
    fn drop(&mut self) {
        self.close();
    }
}

fn monotonic_usec() -> u64 {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1_000
}
