//! One private Session connection. No listener, key import or PAM worker.
use super::*;
use crate::session_unlock_supervisor::LaunchService;
use sophia_factotum::{
    client::SessionClient,
    export::FactotumExport,
    launch::queue,
    proto::{ChannelClass, Settings},
};
use sophia_wake::Wake;
use std::{
    net::Shutdown,
    os::fd::AsFd,
    sync::atomic::{AtomicBool, Ordering},
    thread::{self, JoinHandle},
};

pub(super) struct Factotum {
    pub service: LaunchService,
    shutdown: UnixStream,
    closing: Arc<AtomicBool>,
    threads: Vec<JoinHandle<io::Result<()>>>,
}

impl Factotum {
    pub fn start(reply: sophia_9p::unix::Wake) -> io::Result<Self> {
        let (client, service) = UnixStream::pair()?;
        let mut this = Self {
            service: LaunchService::default(),
            shutdown: service.try_clone()?,
            closing: Arc::new(AtomicBool::new(false)),
            threads: vec![],
        };
        this.threads
            .push(
                thread::Builder::new()
                    .name("launch-service".into())
                    .spawn(move || {
                        let files = FactotumExport::new(Settings {
                            owner: String::new(),
                            pam_service: String::new(),
                        });
                        let mut server = Server::new(files, limits())?;
                        let id = server.adopt(service).map_err(|refused| refused.error)?;
                        server.export_mut().admit(id, ChannelClass::Session);
                        while server.connection_count() != 0 {
                            server.turn(None)?;
                        }
                        Ok(())
                    })?,
            );
        let client = SessionClient::over(client, TIMEOUT).map_err(error)?;
        let (ingress, owner) = queue::channel();
        let wake = Wake::new()?;
        let notifier = wake.notifier();
        require(
            ingress.set_owner_wake(move || notifier.notify()),
            "queue wake",
        )?;
        let mut controller = owner.connect(client);
        let running = ingress.clone();
        let ended = reply.clone();
        let closing = this.closing.clone();
        this.threads.push(
            thread::Builder::new()
                .name("launch-queue".into())
                .spawn(move || {
                    let result = (|| {
                        while running.is_open() {
                            wake.clear()?;
                            if let Err(e) = controller.poll(Instant::now()) {
                                if !closing.load(Ordering::Acquire) {
                                    return Err(error(e));
                                }
                                break;
                            }
                            if !controller.wait_for_work(wake.as_fd(), Instant::now() + TIMEOUT)? {
                                break;
                            }
                        }
                        Ok(())
                    })();
                    drop(controller);
                    ended.wake();
                    result
                })?,
        );
        require(
            this.service
                .publish(Some(ingress.with_wake(move || reply.wake()))),
            "publish",
        )?;
        Ok(this)
    }

    pub fn disconnect(&self) -> io::Result<()> {
        self.closing.store(true, Ordering::Release);
        self.shutdown.shutdown(Shutdown::Both)
    }

    pub fn stop(&mut self) -> io::Result<()> {
        self.closing.store(true, Ordering::Release);
        self.service.withdraw();
        self.service.close();
        let _ = self.disconnect();
        let mut result = Ok(());
        while let Some(thread) = self.threads.pop() {
            if let Err(e) = thread
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("Factotum thread panicked")))
            {
                result = Err(e);
            }
        }
        result
    }
}

impl Drop for Factotum {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
