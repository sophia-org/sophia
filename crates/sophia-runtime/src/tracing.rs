use crate::prelude::*;

struct DiscardedConsole;

impl<S: ::tracing::Subscriber> tracing_subscriber::Layer<S> for DiscardedConsole {}

/// Whether this dispatch was installed with a verified discarded console.
pub fn tracing_console_discarded(dispatch: &::tracing::Dispatch) -> bool {
    dispatch.downcast_ref::<DiscardedConsole>().is_some()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceLevel {
    Info,
    Debug,
    Trace,
}

impl TraceLevel {
    const fn filter(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TracingInitError {
    AlreadyInitialized,
}

impl SophiaErrorExt for TracingInitError {
    fn kind(&self) -> SophiaErrorKind {
        SophiaErrorKind::RuntimeAlreadyInitialized
    }
}

impl fmt::Display for TracingInitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInitialized => f.write_str("tracing subscriber is already initialized"),
        }
    }
}

impl std::error::Error for TracingInitError {}

pub fn init_tracing(level: TraceLevel) -> Result<(), TracingInitError> {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level.filter()));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .try_init()
        .map_err(|_| TracingInitError::AlreadyInitialized)
}

/// Install a binary-owned observation layer independently of the console filter.
pub fn init_tracing_with_layer<L>(level: TraceLevel, layer: L) -> Result<(), TracingInitError>
where
    L: tracing_subscriber::Layer<tracing_subscriber::Registry> + Send + Sync + 'static,
{
    use tracing_subscriber::{filter::FilterExt, prelude::*};

    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level.filter()));

    // RUST_LOG may enable debug independently of the CLI's explicit --verbose.
    // Gate positions on the console only, leaving the recorder independent.
    let filter = filter.and(tracing_subscriber::filter::filter_fn(move |metadata| {
        level != TraceLevel::Info || metadata.target() != "verbose_pointer_route"
    }));
    let registry = tracing_subscriber::registry().with(layer);
    #[cfg(target_os = "linux")]
    if std::env::var_os("SOPHIA_SESSION_CONSOLE_DISCARDED").as_deref()
        == Some(std::ffi::OsStr::new("1"))
        && rustix::fs::fstat(std::io::stdout()).is_ok_and(|stat| {
            rustix::fs::FileType::from_raw_mode(stat.st_mode)
                == rustix::fs::FileType::CharacterDevice
                && rustix::fs::major(stat.st_rdev) == 1
                && rustix::fs::minor(stat.st_rdev) == 3
        })
    {
        // The managed launcher fixed stdout to Linux /dev/null. Keep the console
        // filter's callsite interest and the independent observation layer.
        return registry
            .with(DiscardedConsole.with_filter(filter))
            .try_init()
            .map_err(|_| TracingInitError::AlreadyInitialized);
    }

    registry
        .with(tracing_subscriber::fmt::layer().with_filter(filter))
        .try_init()
        .map_err(|_| TracingInitError::AlreadyInitialized)
}
