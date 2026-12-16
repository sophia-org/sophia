//! Choose the process-wide panel reporting policy before installing any sinks.
use sophia_session::diagnostics::FrameHistory;

pub(crate) fn select(args: &mut Vec<String>) -> Result<FrameHistory, &'static str> {
    if !matches!(args.as_slice(), [session, run, ..] if session == "session" && run == "run") {
        return Ok(FrameHistory::Full);
    }
    let native =
        cfg!(feature = "native-session-base") && args.iter().any(|s| s == "--native-scanout");
    let proof = args.iter().any(|arg| {
        let key = arg.split('=').next().unwrap_or(arg);
        key == "--proof" || key.contains("-proof")
    });
    let timed = args.iter().any(|s| s.starts_with("--max-runtime-ms="));
    let bounded = timed || args.iter().any(|s| s.starts_with("--max-ticks="));
    let normal = args.iter().any(|s| s == "--session-mode=normal");
    let Some(index) = args.iter().position(|s| s.starts_with("--frame-history=")) else {
        // Existing timed captures and proof tools consume the full native join.
        return Ok(if native && normal && !bounded && !proof {
            FrameHistory::Off
        } else {
            FrameHistory::Full
        });
    };
    let flag = args.remove(index);
    if !native || !normal || proof || args.iter().any(|s| s.starts_with("--frame-history=")) {
        return Err("frame history requires a single mode and a normal native run");
    }
    match flag.as_str() {
        "--frame-history=off" => Ok(FrameHistory::Off),
        "--frame-history=full" => Ok(FrameHistory::Full),
        #[cfg(feature = "native-session-base")]
        "--frame-history=flight" => Ok(FrameHistory::Flight),
        #[cfg(feature = "native-session-base")]
        "--frame-history=minimal" if timed => Ok(FrameHistory::Minimal),
        _ => Err("unsupported frame history mode for this run"),
    }
}
