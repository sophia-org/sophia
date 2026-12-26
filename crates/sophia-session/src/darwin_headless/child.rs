//! The fixed peer has no copies of the parent's registration or policy.
use super::*;
use crate::storage;
use sophia_9p_client::pipeline::{PipelineError, Reply};
use sophia_launch_client::{Authenticated, Client};
use sophia_runtime::inherited_launch_channel;

fn authenticate(mut client: Client) -> io::Result<Authenticated> {
    while !client.ready() {
        client.poll().map_err(error)?;
        if !client.ready() {
            client.wait_for_io(TIMEOUT).map_err(error)?;
        }
    }
    client.into_authenticated().map_err(error)
}

pub(super) fn run(path: &str, mode: &str) -> io::Result<()> {
    require(
        std::env::var(sophia_runtime::LAUNCH_AUTH_FD_ENV).as_deref() == Ok("3"),
        "launch fd",
    )?;
    if mode == "controls" {
        require(
            sophia_linux_peer::DarwinProcess::open_descriptors()? == [0, 1, 2, 3],
            "inherited descriptor set",
        )?;
    }
    let plan = stream::Plan::parse(mode)?;
    let relay = inherited_launch_channel()?;
    let role = UnixStream::connect(path)?;
    if mode == "wrong-channel" {
        use sophia_9p_client::pipeline::{Pipeline, PipelineLimits};
        // First ask the actual endpoint for a root without any proof.
        let mut pipe =
            Pipeline::over(role.try_clone()?, PipelineLimits::default(), TIMEOUT).map_err(error)?;
        let (tag, _) = pipe.attach(USER, TREE).map_err(error)?;
        require(
            matches!(
                pipe.wait(tag, Instant::now() + TIMEOUT),
                Ok(Reply::Error(_))
            ),
            "unauthenticated attach",
        )?;
        drop(pipe);
        let (wrong, other) = UnixStream::pair()?;
        drop(other);
        return require(
            matches!(
                Client::over(role, wrong, USER, TREE),
                Err(sophia_launch_client::Error::Wire(PipelineError::Io(_)))
            ),
            "wrong relay",
        );
    }
    let mut client = Client::over(role, relay, USER, TREE).map_err(error)?;
    for index in 0..2 {
        let mut auth = authenticate(client)?;
        let pipe = &mut auth.role;
        let end = Instant::now() + TIMEOUT;
        let (tag, fid) = pipe.walk(auth.root, &[b"status"]).map_err(error)?;
        require(
            matches!(pipe.wait(tag, end), Ok(Reply::Walk(ref qids)) if qids.len() == 1),
            "walk",
        )?;
        let tag = pipe.lopen(fid, 0).map_err(error)?;
        require(
            matches!(pipe.wait(tag, end), Ok(Reply::Lopen { .. })),
            "open",
        )?;
        let mut writer = (mode == "frames" || plan.is_some())
            .then(|| storage::Writer::new(index))
            .transpose()?;
        let count = if writer.is_some() {
            stream::count(plan, index)
        } else {
            1
        };
        let mut source = frames::Source::new(plan.filter(|_| index == 1));
        let mut timer = None;
        for step in 0..count {
            if let Some(plan) = plan
                && index == 1
                && step == stream::WARM
            {
                timer = Some(stream::Producer::start(plan)?);
            }
            let render = timer.as_mut().map(stream::Producer::pace).transpose()?;
            let offset = if let Some(writer) = &mut writer {
                source.publish(writer, index, step, count, timer.as_mut())?;
                storage::offset(index, step)
            } else {
                0
            };
            let published = render.map(|_| Instant::now());
            let end = Instant::now() + TIMEOUT;
            if index == 1 && step == 0 && writer.is_some() && offset != storage::offset(0, 0) {
                // Repeat a genuine first-attachment offer. It must fail on
                // the wire without consuming the newly registered ring.
                let old = pipe.read(fid, storage::offset(0, 0), 64).map_err(error)?;
                require(
                    matches!(pipe.wait(old, end), Ok(Reply::Error(errno)) if sophia_9p::Errno(errno.0) == sophia_9p::Errno::EINVAL),
                    "status accepted previous ring epoch",
                )?;
            }
            let tag = pipe.read(fid, offset, 64).map_err(error)?;
            require(
                matches!(pipe.wait(tag, end), Ok(Reply::Read(ref data)) if data == files::CONTENT),
                "status",
            )?;
            if let Some(writer) = &mut writer {
                writer.release(step)?;
            }
            if let (Some(timer), Some(render), Some(published)) = (&mut timer, render, published) {
                timer.released(render, published);
            }
        }
        let end = Instant::now() + TIMEOUT;
        if let (Some(timer), Some(plan)) = (timer, plan) {
            let report = timer.finish(plan)?;
            let (tag, results) = pipe.walk(auth.root, &[b"report"]).map_err(error)?;
            require(
                matches!(pipe.wait(tag, end), Ok(Reply::Walk(ref qids)) if qids.len() == 1),
                "report walk",
            )?;
            let tag = pipe.lopen(results, 1).map_err(error)?;
            require(
                matches!(pipe.wait(tag, end), Ok(Reply::Lopen { .. })),
                "report open",
            )?;
            let tag = pipe.write(results, 0, &report).map_err(error)?;
            require(
                matches!(pipe.wait(tag, end), Ok(Reply::Write(n)) if n as usize == report.len()),
                "report write",
            )?;
        }
        // Queue an extra offer before wire reset or launch withdrawal.
        if let Some(writer) = writer {
            frames::queue(writer, index, count)?;
        }
        if index == 1 {
            let tag = pipe.read(fid, 0, 64).map_err(error)?;
            let reply = pipe.wait(tag, end).map_err(error)?;
            if mode == "exit" {
                return require(
                    matches!(reply, Reply::Read(data) if data.is_empty()),
                    "exit handshake",
                );
            }
            return require(
                matches!(reply, Reply::Error(errno) if matches!(sophia_9p::Errno(errno.0), sophia_9p::Errno::ESTALE | sophia_9p::Errno::EACCES)),
                "read after withdrawal",
            );
        }
        let tag = pipe.clunk(fid).map_err(error)?;
        require(matches!(pipe.wait(tag, end), Ok(Reply::Clunk)), "clunk")?;
        client = auth.reauthenticate().map_err(error)?;
    }
    Err(io::Error::other("missing revocation"))
}
