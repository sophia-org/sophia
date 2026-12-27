//! Bounded dispatch from published names to their selected role owners.
use super::*;
use sophia_9p::{ConnectionId, Errno};
use sophia_9p_authority::windows::{ImagePath, WindowConnection, WindowLink};
use sophia_portal::{
    client_files::PortalClientConnection, recipient_object::PortalObjectRecipient,
};
use sophia_protocol::namespace_view::ServiceReference;
use sophia_runtime::{
    authenticated_files::FileAuthentication,
    inspection::{INSPECTION_IDLE_CHECK, InspectionAcceptor, InspectionConnection},
};
use std::sync::atomic::AtomicBool;
use std::thread::JoinHandle;

#[cfg(all(
    feature = "observer-transport",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[path = "observer_transport.rs"]
mod transport;

enum Owner {
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    Provisioned(InspectionAcceptor, transport::Listener),
    Inspection(InspectionAcceptor),
    Portal {
        objects: Arc<PortalObjectRecipient>,
        epoch: u64,
    },
    Application {
        images: ImagePath,
        links: std::sync::mpsc::Sender<WindowLink>,
        wake: sophia_wake::Notifier,
    },
}
enum Connection {
    Inspection(InspectionConnection),
    Portal(PortalClientConnection),
    Application(WindowConnection),
}
impl Owner {
    fn is_live(&self) -> bool {
        match self {
            Self::Inspection(owner) => owner.is_live(),
            #[cfg(all(
                feature = "observer-transport",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::Provisioned(owner, _listener) => {
                #[cfg(feature = "portal-transport")]
                if _listener.portal.is_live() {
                    return true;
                }
                owner.is_live()
            }
            Self::Portal { .. } | Self::Application { .. } => true,
        }
    }
    fn adopt(
        &self,
        _service: &ServiceReference,
        stream: std::os::unix::net::UnixStream,
        factory: Box<dyn FileAuthenticationFactory>,
    ) -> std::io::Result<Connection> {
        match self {
            Self::Inspection(owner) => owner.adopt(stream, factory).map(Connection::Inspection),
            #[cfg(all(
                feature = "portal-transport",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::Provisioned(_, listener) if *_service == listener.portal.endpoint().service => {
                PortalClientConnection::adopt(
                    stream,
                    listener.objects.namespace(),
                    listener.objects.clone(),
                    _service.generation,
                    factory,
                )
                .map(Connection::Portal)
            }
            #[cfg(all(
                feature = "observer-transport",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Self::Provisioned(owner, _) => owner.adopt(stream, factory).map(Connection::Inspection),
            Self::Portal { objects, epoch } => PortalClientConnection::adopt(
                stream,
                objects.namespace(),
                objects.clone(),
                *epoch,
                factory,
            )
            .map(Connection::Portal),
            Self::Application {
                images,
                links,
                wake,
            } => {
                let notify = wake.clone();
                let notify = Box::new(move || notify.notify());
                let (serving, link) = WindowConnection::adopt(stream, *images, factory, notify)?;
                // Without a taker the application gets no input, and ends.
                links
                    .send(link)
                    .map_err(|_| std::io::Error::other("no taker for application input"))?;
                wake.notify();
                Ok(Connection::Application(serving))
            }
        }
    }
}
impl Connection {
    fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        match self {
            Self::Inspection(connection) => connection.poll_fds(),
            Self::Portal(connection) => connection.poll_fds(),
            Self::Application(connection) => connection.poll_fds(),
        }
    }
    fn poll(&mut self) -> std::io::Result<bool> {
        match self {
            Self::Inspection(connection) => connection.poll(),
            Self::Portal(connection) => connection.poll(),
            Self::Application(connection) => connection.poll(),
        }
    }
}

#[derive(Clone)]
struct SharedFactory(Arc<Mutex<Box<dyn FileAuthenticationFactory>>>);
impl FileAuthenticationFactory for SharedFactory {
    fn create(
        &mut self,
        connection: ConnectionId,
        now: Instant,
        wake: sophia_9p::unix::Wake,
    ) -> Result<Box<dyn FileAuthentication>, Errno> {
        self.0
            .try_lock()
            .map_err(|_| Errno::EAGAIN)?
            .create(connection, now, wake)
    }
    fn retire(
        &mut self,
        owner: Box<dyn FileAuthentication>,
    ) -> Result<(), Box<dyn FileAuthentication>> {
        match self.0.try_lock() {
            Ok(mut factory) => factory.retire(owner),
            Err(_) => Err(owner),
        }
    }
}
struct Listener {
    endpoint: NamespaceListener,
    _view: NamespaceViewLease,
    grant: sophia_runtime::EndpointGrantLease,
    factory: SharedFactory,
}

pub(super) struct DispatchWorker {
    stop: Arc<AtomicBool>,
    normal_exit: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl DispatchWorker {
    pub(super) fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
    pub(super) fn finished(&self) -> bool {
        self.thread.as_ref().is_some_and(JoinHandle::is_finished)
    }
    pub(super) fn failed(&self) -> bool {
        self.finished() && !self.normal_exit.load(Ordering::Acquire)
    }
}
impl Drop for DispatchWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl RunningNamespaceClient {
    /// Session matches an exact service reference, not merely a pathname or
    /// interface label. Other role endpoints remain available for their owner.
    /// Retirement joins this bounded worker off the Session thread.
    pub fn serve_inspection(
        &mut self,
        service: &ServiceReference,
        acceptor: InspectionAcceptor,
        wake: sophia_wake::Notifier,
    ) -> Result<(), String> {
        if service.protocol != EndpointProtocol::NineP2000L
            || service.interface != "inspection"
            || service.version != 1
            || service.generation != acceptor.generation()
            || !acceptor.is_live()
        {
            return Err("inspection dispatch service mismatch".into());
        }
        self.serve_role(service, Owner::Inspection(acceptor), wake)
    }

    /// Recipient access only. The trusted coordinator installs objects; this
    /// client endpoint has no broker, upload or execution authority.
    pub fn serve_portal(
        &mut self,
        service: &ServiceReference,
        objects: Arc<PortalObjectRecipient>,
        wake: sophia_wake::Notifier,
    ) -> Result<(), String> {
        if !service.is_valid()
            || service.protocol != EndpointProtocol::NineP2000L
            || service.interface != "portal-client"
            || service.version != 1
            || self
                .endpoints
                .iter()
                .filter(|e| e.listener.endpoint.endpoint.service == *service)
                .any(|e| e.grant.endpoint().scope.namespace != objects.namespace())
        {
            return Err("portal dispatch service mismatch".into());
        }
        self.serve_role(
            service,
            Owner::Portal {
                objects,
                epoch: service.generation,
            },
            wake,
        )
    }

    /// The application's own windows. Nothing publishes this endpoint yet, and
    /// `images` decides whether a window can open at all. Each connection
    /// brings a link in `links`, through which Session sends its input.
    pub fn serve_application(
        &mut self,
        service: &ServiceReference,
        images: ImagePath,
        links: std::sync::mpsc::Sender<WindowLink>,
        wake: sophia_wake::Notifier,
    ) -> Result<(), String> {
        if !service.is_valid()
            || service.protocol != EndpointProtocol::NineP2000L
            || service.interface != "application"
            || service.version != 1
        {
            return Err("application dispatch service mismatch".into());
        }
        let owner = Owner::Application {
            images,
            links,
            wake: wake.clone(),
        };
        self.serve_role(service, owner, wake)
    }

    fn serve_role(
        &mut self,
        service: &ServiceReference,
        owner: Owner,
        wake: sophia_wake::Notifier,
    ) -> Result<(), String> {
        self.services
            .push(start_role(&mut self.endpoints, service, owner, wake)?);
        Ok(())
    }
}
pub(super) fn serve_grant(
    mut endpoints: Vec<ClientEndpoint>,
    inspection: &ApprovedEndpoint,
    acceptor: &InspectionAcceptor,
    portal: &ApprovedEndpoint,
    objects: &Arc<PortalObjectRecipient>,
    wake: &sophia_wake::Notifier,
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    transport: (
        Arc<crate::launch_authentication::grants::Life>,
        sophia_runtime::local_transport::Pool,
    ),
) -> Result<Vec<DispatchWorker>, String> {
    if !endpoints
        .iter()
        .any(|e| e.listener.endpoint.endpoint.service == portal.service)
    {
        return Err("portal service absent from grant".into());
    }
    let owner = Owner::Inspection(acceptor.clone());
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let owner = match transport::Listener::bind(
        &endpoints,
        inspection,
        #[cfg(feature = "portal-transport")]
        portal,
        #[cfg(feature = "portal-transport")]
        objects,
        transport,
    ) {
        Ok(listener) => Owner::Provisioned(acceptor.clone(), listener),
        Err(_) => owner,
    };
    // One directory has one descriptor listener. Pair against both roles
    // in one bounded dispatch turn under the same grant revocation guard.
    let mut workers = vec![start_role(
        &mut endpoints,
        &inspection.service,
        owner,
        wake.clone(),
    )?];
    if !endpoints.is_empty() {
        workers.push(start_role(
            &mut endpoints,
            &portal.service,
            Owner::Portal {
                objects: objects.clone(),
                epoch: portal.service.generation,
            },
            wake.clone(),
        )?);
    }
    if !endpoints.is_empty() {
        return Err("unclaimed grant endpoint".into());
    }
    Ok(workers)
}
pub(super) fn serve_issuer(
    mut listener: sophia_runtime::provision::IssuerListener,
    revision: u64,
    wake: sophia_wake::Notifier,
) -> Result<DispatchWorker, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let normal_exit = Arc::new(AtomicBool::new(false));
    let completion = normal_exit.clone();
    let view = std::num::NonZeroU64::new(revision).ok_or("missing issuer generation")?;
    let thread = std::thread::Builder::new()
        .name("sophia-issuer".into())
        .spawn(move || {
            let result = (|| -> std::io::Result<()> {
                while !stopping.load(Ordering::Acquire) && listener.service(Some(view))? {
                    listener.wait(std::time::Duration::from_millis(20))?;
                }
                Ok(())
            })();
            drop(listener);
            completion.store(result.is_ok(), Ordering::Release);
            wake.notify();
        })
        .map_err(|e| e.to_string())?;
    Ok(DispatchWorker {
        stop,
        normal_exit,
        thread: Some(thread),
    })
}

fn start_role(
    endpoints: &mut Vec<ClientEndpoint>,
    service: &ServiceReference,
    owner: Owner,
    wake: sophia_wake::Notifier,
) -> Result<DispatchWorker, String> {
    if !endpoints
        .iter()
        .any(|e| e.listener.endpoint.endpoint.service == *service)
    {
        return Err("service absent from client view".into());
    }
    let mut listeners = Vec::new();
    let mut index = 0;
    while index < endpoints.len() {
        let candidate = &endpoints[index].listener.endpoint.endpoint.service;
        let selected = candidate == service;
        #[cfg(all(
            feature = "portal-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let selected = selected
            || matches!(&owner, Owner::Provisioned(_, l) if candidate == &l.portal.endpoint().service);
        if !selected {
            index += 1;
            continue;
        }
        endpoints[index]
            .listener
            .listener
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        let endpoint = endpoints.remove(index);
        listeners.push(Listener {
            endpoint: endpoint.listener,
            _view: endpoint.view,
            grant: endpoint.grant,
            factory: SharedFactory(Arc::new(Mutex::new(endpoint.factory))),
        });
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let normal_exit = Arc::new(AtomicBool::new(false));
    let completion = normal_exit.clone();
    let thread = std::thread::Builder::new()
        .name("sophia-recipe-role".into())
        .spawn(move || {
            completion.store(run(listeners, owner, stopping).is_ok(), Ordering::Release);
            wake.notify();
        })
        .map_err(|e| e.to_string())?;
    Ok(DispatchWorker {
        stop,
        normal_exit,
        thread: Some(thread),
    })
}

fn run(mut listeners: Vec<Listener>, owner: Owner, stop: Arc<AtomicBool>) -> std::io::Result<()> {
    let mut connections: Vec<Connection> = Vec::new();
    let mut accept_ready = true;
    #[cfg(all(
        feature = "observer-transport",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    let mut channel_ready = false;
    while !stop.load(Ordering::Acquire) && owner.is_live() {
        #[cfg(all(
            feature = "observer-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let delivery = if let Owner::Provisioned(_, listener) = &owner {
            let guard = listener
                .life
                .delivery
                .try_lock()
                .map_err(|_| std::io::Error::other("observer retired"))?;
            if channel_ready {
                listener.accept(&mut connections)?;
            }
            Some(guard)
        } else {
            None
        };
        connections.retain_mut(|connection| connection.poll().unwrap_or(false));
        #[cfg(all(
            feature = "observer-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        drop(delivery);
        listeners.retain(|listener| listener.grant.is_live());
        if listeners.is_empty() {
            break;
        }
        // At most one accept per listener per turn. The production inspection
        // owner and shared authentication budget bound accepted connections.
        if accept_ready {
            for listener in &listeners {
                match listener.endpoint.listener.accept() {
                    Ok((stream, _)) => {
                        if let Ok(connection) = owner.adopt(
                            &listener.grant.endpoint().service,
                            stream,
                            Box::new(listener.factory.clone()),
                        ) {
                            connections.push(connection);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => return Err(error),
                }
            }
        }
        // Wake promptly for bytes and authentication progress. The idle bound
        // remains the deadline for checking quiet admission and revocation.
        let mut fds: Vec<_> = connections.iter().flat_map(Connection::poll_fds).collect();
        let start = fds.len();
        fds.extend(listeners.iter().map(|listener| {
            rustix::event::PollFd::new(&listener.endpoint.listener, rustix::event::PollFlags::IN)
        }));
        #[cfg(all(
            feature = "observer-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Owner::Provisioned(_, listener) = &owner {
            fds.push(rustix::event::PollFd::new(
                &listener.socket,
                rustix::event::PollFlags::IN,
            ));
        }
        let timeout = rustix::event::Timespec::try_from(INSPECTION_IDLE_CHECK)
            .map_err(std::io::Error::other)?;
        match rustix::event::poll(&mut fds, Some(&timeout)) {
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
        }
        // A connection wake alone needs no accept. Queued peers stay level-ready.
        accept_ready = fds[start..start + listeners.len()]
            .iter()
            .any(|fd| !fd.revents().is_empty());
        #[cfg(all(
            feature = "observer-transport",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if matches!(owner, Owner::Provisioned(..)) {
            channel_ready = fds.last().is_some_and(|fd| !fd.revents().is_empty());
        }
    }
    Ok(())
}
