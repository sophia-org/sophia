/// Runs a real client against the multi-connection X server for a fixed time
/// and counts every protocol error it is sent, without stopping at the first.
///
/// This is the refusal pass: the list of requests a client sends that this
/// server refuses. The one-shot smokes cannot hold a client that opens a second
/// connection before it maps a window, as Chromium does, and the admission
/// smokes end a client at its first error, which GTK sends on purpose.
///
/// `args` are the words after the command name. Everything after `--` is the
/// client's argv and is never read as an option.
pub(crate) fn run_x_authority_refusal_pass(
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    const USAGE: &str =
        "usage: sophia x-authority-refusal-pass [--seconds N] [--render-node] [--display :N] -- CLIENT [ARG...]";
    let split = args.iter().position(|arg| arg == "--").ok_or(USAGE)?;
    let mut seconds = 25u64;
    let mut render_node = false;
    let mut display_number = None;
    let mut options = args[..split].iter();
    while let Some(option) = options.next() {
        match option.as_str() {
            "--seconds" => seconds = options.next().ok_or(USAGE)?.parse()?,
            // A GPU is opt-in: the client is unauthenticated and the default
            // pass, software rendering, still sends every X request.
            "--render-node" => render_node = true,
            "--display" => {
                let display = options.next().ok_or(USAGE)?;
                let number = display.strip_prefix(':').ok_or(USAGE)?;
                display_number = Some(number.parse::<u32>()?);
            }
            other => return Err(format!("unknown option {other}; {USAGE}").into()),
        }
    }
    let [client, client_args @ ..] = &args[split + 1..] else {
        return Err(USAGE.into());
    };
    if seconds == 0 {
        return Err(USAGE.into());
    }
    // One deadline from here on; server startup counts against it.
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(seconds))
        .ok_or("--seconds is out of range")?;

    let (display, socket_path) = match display_number {
        Some(number) => {
            std::fs::create_dir_all("/tmp/.X11-unix")?;
            (
                format!(":{number}"),
                std::path::PathBuf::from(format!("/tmp/.X11-unix/X{number}")),
            )
        }
        None => temp_xauthority_display(6730)?,
    };
    let (transaction_sender, transaction_receiver) = sync_channel(4_096);
    let broker = XServerFrontendRouteBroker::new(
        NonZeroUsize::new(64).expect("refusal pass route capacity is nonzero"),
    );
    let mut config = XServerFrontendConfig::new(&socket_path, NamespaceId::from_raw(66))?;
    if render_node {
        config = config.with_render_device_provider(Arc::new(
            ExternalProbeRenderDeviceProvider::measured(first_openable_render_node()?)?,
        ));
    }
    let (service_sender, service_receiver) = sync_channel(2);
    // Bind exclusively and hear the outcome before any client starts: a path
    // that already exists, a live listener's or anything else, is refused and
    // left as it was. The primary socket is the caller's to remove, so the
    // socket's identity is taken at bind and only that socket is removed.
    let (bound_sender, bound_receiver) = sync_channel(1);
    let bound_path = socket_path.clone();
    let server = std::thread::spawn(move || {
        let frontend = match XServerFrontend::bind_exclusive(config) {
            Ok(frontend) => {
                let _ = bound_sender.send(OwnedSocketPath::capture(bound_path));
                frontend
            }
            Err(error) => {
                let _ = bound_sender.send(Err(error.to_string()));
                return Err(error);
            }
        };
        run_bound_x_server_frontend_routed_until_stopped(
            frontend,
            transaction_sender,
            broker,
            service_receiver,
        )
    });
    let _owned_socket = bound_receiver
        .recv()
        .map_err(|_| "refusal pass server ended before binding")?
        .map_err(|error| format!("refusal pass cannot own {}: {error}", socket_path.display()))?;

    let spawned = std::process::Command::new(client)
        .args(client_args)
        .env("DISPLAY", &display)
        .env_remove("WAYLAND_DISPLAY")
        .process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            stop_refusal_pass_server(&service_sender, server, &transaction_receiver, &mut |_| {})?;
            return Err(format!("cannot start {client}: {error}").into());
        }
    };
    let group = rustix::process::Pid::from_raw(child.id() as i32)
        .expect("a spawned child has a nonzero pid");

    let mut refused = BTreeMap::<(u8, u16, u8), usize>::new();
    let mut expected = 0usize;
    let mut tally = |batch: sophia_protocol::AuthorityObservedTransactionBatch| {
        for error in batch.protocol_errors {
            *refused
                .entry((error.major_code, error.minor_code, error.code))
                .or_default() += 1;
        }
        expected += batch.expected_protocol_errors.len();
    };
    // Exit is observed with WNOWAIT, so the unreaped leader pins the group
    // number through both signals; helpers it left running die with it.
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        if let Ok(batch) =
            transaction_receiver.recv_timeout((deadline - now).min(Duration::from_millis(100)))
        {
            tally(batch);
        }
        let exited = rustix::process::waitid(
            rustix::process::WaitId::Pid(group),
            rustix::process::WaitIdOptions::EXITED
                | rustix::process::WaitIdOptions::NOHANG
                | rustix::process::WaitIdOptions::NOWAIT,
        )?
        .is_some();
        if exited {
            break;
        }
    }
    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
    std::thread::sleep(Duration::from_millis(25));
    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    let status = child.wait()?;
    stop_refusal_pass_server(&service_sender, server, &transaction_receiver, &mut tally)?;

    for ((major, minor, code), count) in &refused {
        println!("x-authority-refusal-pass error major={major} minor={minor} code={code} count={count}");
    }
    // BadRequest and BadImplementation are this server declining a request;
    // any other code is an answer Xorg can give too.
    let declined = refused
        .iter()
        .filter(|((_, _, code), _)| matches!(code, 1 | 17))
        .map(|(_, count)| count)
        .sum::<usize>();
    println!(
        "x-authority-refusal-pass display={display} render_node={render_node} client_status={status} unexpected_errors={} declined={declined} expected_errors={expected}",
        refused.values().sum::<usize>(),
    );
    Ok(())
}

/// Stops the pass's server: a bounded DrainAndDisconnect, then a bounded
/// StopAndDisconnect, counting what it sends meanwhile.
fn stop_refusal_pass_server(
    service_sender: &std::sync::mpsc::SyncSender<XServerFrontendServiceCommand>,
    server: std::thread::JoinHandle<Result<(), sophia_x_authority::X11SetupSocketError>>,
    receiver: &std::sync::mpsc::Receiver<sophia_protocol::AuthorityObservedTransactionBatch>,
    tally: &mut dyn FnMut(sophia_protocol::AuthorityObservedTransactionBatch),
) -> Result<(), Box<dyn std::error::Error>> {
    // How long the server may drain after the client group is gone, and then
    // how long a forced stop may take, before the pass gives up on it.
    const DRAIN: Duration = Duration::from_secs(5);
    for command in [
        XServerFrontendServiceCommand::DrainAndDisconnect,
        XServerFrontendServiceCommand::StopAndDisconnect,
    ] {
        let _ = service_sender.try_send(command);
        let until = Instant::now() + DRAIN;
        while !server.is_finished() && Instant::now() < until {
            // Bounded too: continuous egress must not hold the drain open.
            while Instant::now() < until
                && let Ok(batch) = receiver.try_recv()
            {
                tally(batch);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if server.is_finished() {
            server
                .join()
                .map_err(|_| "refusal pass server thread panicked")?
                .map_err(|error| format!("refusal pass server failed: {error}"))?;
            // The server is gone, so its sender is too and this ends.
            while let Ok(batch) = receiver.try_recv() {
                tally(batch);
            }
            return Ok(());
        }
    }
    Err("refusal pass server did not stop after DrainAndDisconnect and StopAndDisconnect".into())
}

/// The socket the pass bound, removed when the pass ends only if the path
/// still names that socket.
struct OwnedSocketPath {
    path: std::path::PathBuf,
    device: u64,
    inode: u64,
}

impl OwnedSocketPath {
    fn capture(path: std::path::PathBuf) -> Result<Self, String> {
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::symlink_metadata(&path)
            .map_err(|error| format!("bound socket metadata: {error}"))?;
        Ok(Self {
            path,
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
}

impl Drop for OwnedSocketPath {
    fn drop(&mut self) {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        if std::fs::symlink_metadata(&self.path).is_ok_and(|metadata| {
            metadata.file_type().is_socket()
                && metadata.dev() == self.device
                && metadata.ino() == self.inode
        }) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
