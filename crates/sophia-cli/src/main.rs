#[cfg(feature = "native-session-base")]
mod assistant_session;
mod commands;
mod frame_history;
#[cfg(target_os = "linux")]
mod grants;
mod scanout_diagnostics;
mod session_output;

use sophia_runtime::{TraceLevel, init_tracing_with_layer};

fn session_stdout(line: &str) {
    if !sophia_session::diagnostics::capture_line(line) {
        session_output::write_line(&mut std::io::stdout().lock(), line)
            .expect("failed to write Session stdout");
    }
}

fn session_stderr(line: &str) {
    // Only the offline guest consumes these fixed, numeric owner witnesses.
    // An installed diagnostics sink drops unknown record families.
    #[cfg(feature = "experimental-panel-transfer")]
    if !cfg!(feature = "experimental-panel-default")
        && option_env!("SOPHIA_T533_DISPOSABLE") == Some("1")
        && (line.starts_with("sophia_panel_trial schema=1 ")
            || line.starts_with("sophia_panel_storage schema=1 ")
            || line.starts_with("sophia_panel_disposal schema=1 "))
    {
        let _ = session_output::write_line(&mut std::io::stderr().lock(), line);
        return;
    }
    if !sophia_session::diagnostics::capture_line(line) {
        session_output::write_line(&mut std::io::stderr().lock(), line)
            .expect("failed to write Session stderr");
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    if grants::dispatch()? {
        return Ok(());
    }
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    #[cfg(feature = "remote-login")]
    if args.first().is_some_and(|arg| arg == "_remote-session") {
        use std::{io, os::fd::AsFd};
        rustix::io::fcntl_setfd(io::stdin(), rustix::io::FdFlags::CLOEXEC)?;
        return sophia_session::run_remote_session(
            &args[1..],
            io::stdin().as_fd().try_clone_to_owned()?,
        )
        .map_err(|_| "protected remote Session failed".into());
    }
    #[cfg(feature = "native-session-base")]
    if args.first().is_some_and(|arg| arg == "_assistant-session") {
        return assistant_session::run(&args[1..])
            .map_err(|_| "protected Assistant Session failed".into());
    }
    use sophia_session::diagnostics::FrameHistory;
    #[cfg(feature = "native-session-base")]
    if args == ["_frame-witness"] {
        return Ok(sophia_session::diagnostics::witness_main()?);
    }
    let history = frame_history::select(&mut args)?;
    let verbose = args.iter().any(|arg| arg == "-v" || arg == "--verbose");
    let level = if verbose {
        TraceLevel::Debug
    } else {
        TraceLevel::Info
    };

    init_tracing_with_layer(level, scanout_diagnostics::layer())?;
    sophia_session::install_session_output(
        sophia_session::SessionOutput::new(session_stdout, session_stderr)
            .with_content_frame_capture(),
    )
    .map_err(std::io::Error::other)?;
    let is_run = args.first().map(String::as_str) == Some("session")
        && args.get(1).map(String::as_str) == Some("run")
        && !args.iter().any(|arg| arg == "--validate-session-args");
    let ordinary = is_run
        && args.iter().any(|arg| arg == "--session-mode=normal")
        && !args.iter().any(|arg| {
            let key = arg.split('=').next().unwrap_or(arg);
            key == "--proof" || key.contains("-proof") || key == "--max-runtime-ms"
        });
    let mut owned = None;
    let capture_path = if is_run {
        std::env::var_os("SOPHIA_DIAGNOSTIC_DIR").map(std::path::PathBuf::from)
    } else {
        None
    };
    let capture_path = if capture_path.is_none() && ordinary {
        match sophia_session::diagnostics::Store::from_environment().and_then(|store| {
            let identity = commands::diagnostics::launch_identity()
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let record = store.begin("direct", std::process::id(), &identity)?;
            Ok((store, record))
        }) {
            Ok((store, record)) => {
                let path = record.path.clone();
                owned = Some((store, record.id));
                Some(path)
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                return Err(error.into());
            }
            Err(error) => {
                eprintln!("session diagnostics unavailable: {error}");
                None
            }
        }
    } else {
        capture_path
    };
    #[cfg(feature = "native-session-base")]
    if is_run && history == FrameHistory::Off {
        // Suppress the fallback to console tracing even if the store is unavailable.
        sophia_backend_live::NativePanelEvidence::disable()?;
    }
    let capture = if is_run && !matches!(history, FrameHistory::Full | FrameHistory::Off) {
        if !tracing::dispatcher::get_default(sophia_runtime::tracing_console_discarded) {
            return Err("frame history requires managed discarded console".into());
        }
        let path = capture_path
            .as_deref()
            .ok_or("frame history requires a managed diagnostic directory")?;
        Some(sophia_session::diagnostics::Capture::start_with_history(
            path,
            history,
            std::path::Path::new("/proc/self/exe"),
        )?)
    } else {
        capture_path.as_deref().and_then(|path| {
            match sophia_session::diagnostics::Capture::start_with_history(
                path,
                history,
                std::path::Path::new("/proc/self/exe"),
            ) {
                Ok(capture) => Some(capture),
                Err(error) => {
                    eprintln!("session diagnostics unavailable: {error}");
                    None
                }
            }
        })
    };
    let application_capture = if ordinary && capture.is_some() {
        capture_path.as_deref().and_then(|path| {
            match sophia_session::diagnostics::application::ApplicationCapture::start(path)
                .and_then(|capture| { capture.install()?; Ok(capture) }) {
                Ok(capture) => Some(capture),
                Err(_) => {
                    session_stderr("sophia_application_capture schema=1 status=unavailable reason=setup_failure");
                    None
                }
            }
        })
    } else {
        None
    };
    if capture.is_some() {
        #[cfg(feature = "native-session-base")]
        if history != FrameHistory::Off {
            scanout_diagnostics::install_native_panel_capture()?;
        }
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |information| {
            if let Some(location) = information.location() {
                let source = std::path::Path::new(location.file())
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("unknown");
                sophia_session::diagnostics::capture_line(&format!(
                    "sophia_session_panic schema=1 status=failed source_file={source} source_line={}",
                    location.line()
                ));
            }
            previous_hook(information);
        }));
    }
    let result = commands::run(&args, verbose);
    if is_run && result.is_err() {
        session_stderr("sophia_session_result schema=1 status=failed");
    }
    // The records never carry a failure's text, and an installed session's
    // stderr goes nowhere, so the cause is kept beside them.
    if let (Some(capture), Err(error)) = (capture.as_ref(), result.as_ref()) {
        let _ = capture.record_failure_cause(&error.to_string());
    }
    drop(application_capture);
    drop(capture);
    if let Some((store, id)) = owned {
        let _ = store.finish(&id, Some(if result.is_ok() { 0 } else { 1 }));
    }
    result
}
