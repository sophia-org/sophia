//! Linux Session test peer. Read EPOCH SOCKET_PATH FRAMES, then go and exit.
//! With experimental-panel-pull use `--pull FD [--frames]` for the inherited source.
//! Keep the launcher-bound read/write descriptor open through exit. The
//! Linux mapping needs access to /proc/self/fd and /proc/self/fdinfo.
//! Paint the source before SP1O. Reuse it only after acceptance and SP1R.
//! With --frames, hold the final image through exit. Otherwise the driver
//! releases the final destination reader after settled.
//!
//! In the Linux x86-64 guest use `--pull FD --protected [--frames]`. The
//! launcher supplies a separate inherited Unix stream through the decimal
//! `SOPHIA_LAUNCH_AUTH_FD`. The peer keeps it open and silent. Before the
//! first 9P request both connected streams must identify the same live
//! Session. A hidden PID requires matching pidfs identities on both handles.
//! Failure ends the attempt. Ordinary mode still requires a visible role PID.
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("private ST1 requires Linux");
    std::process::exit(1);
}

#[cfg(target_os = "linux")]
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    use sophia_shell_client::private_panel::{FRAME_BYTES, Mode, Panel};
    use std::{
        io::{self, BufRead, Write},
        path::Path,
        time::Duration,
    };
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    fn line() -> Result<String> {
        let mut command = String::new();
        std::io::Read::take(io::stdin().lock(), 256).read_line(&mut command)?;
        command
            .pop()
            .filter(|c| *c == '\n')
            .ok_or("incomplete instruction")?;
        Ok(command)
    }
    fn sync(message: &str, command: &str) -> Result<()> {
        println!("{message}");
        io::stdout().flush()?;
        if line()? != command {
            return Err("wrong command".into());
        }
        Ok(())
    }
    fn pixel(n: u32, i: usize) -> [u8; 4] {
        let value = ((u64::from(n) << 32) | i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        (((value ^ (value >> 29)) as u32) | 0xff00_0000).to_le_bytes()
    }
    fn settled(mode: Mode) -> Result<()> {
        if mode == Mode::Transfers {
            println!("settled");
            io::stdout().flush()?;
        }
        Ok(())
    }
    let mut args = std::env::args_os().skip(1).peekable();
    #[cfg(feature = "experimental-panel-pull")]
    let source = if args.next_if(|arg| arg == "--pull").is_some() {
        let raw = args.next().ok_or("missing source fd")?;
        let text = raw.to_str().ok_or("source fd")?;
        if !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err("decimal fd required".into());
        }
        let fd = text.parse::<i32>()?;
        if fd < 3 {
            return Err("source must be above stdio".into());
        }
        Some(fd)
    } else {
        None
    };
    #[cfg(all(feature = "experimental-panel-pull", target_arch = "x86_64"))]
    let relay = if source.is_some() && args.next_if(|arg| arg == "--protected").is_some() {
        let value = std::env::var("SOPHIA_LAUNCH_AUTH_FD")?;
        if !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err("decimal relay fd required".into());
        }
        Some(value.parse::<i32>()?)
    } else {
        None
    };
    let mode = match (args.next(), args.next()) {
        (None, None) => Mode::Transfers,
        (Some(arg), None) if arg == "--frames" => Mode::RetainedPair,
        _ => return Err("unexpected private panel arguments".into()),
    };
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        std::process::exit(124);
    });
    let config = line()?;
    let mut fields = config.split(' ');
    let epoch = fields.next().ok_or("epoch")?.parse()?;
    let path = fields.next().ok_or("path")?;
    let frames = fields.next().ok_or("frames")?.parse::<u32>()?;
    if frames == 0 || (mode == Mode::RetainedPair && frames != 2) || fields.next().is_some() {
        return Err("configuration".into());
    }
    fn finish(mode: Mode) -> Result<()> {
        if mode == Mode::RetainedPair {
            println!("settled");
            io::stdout().flush()?;
        }
        sync("returned", "exit")
    }
    #[cfg(feature = "experimental-panel-pull")]
    if let Some(fd) = source {
        use sophia_shell_client::private_panel::PullPanel;
        #[cfg(target_arch = "x86_64")]
        let mut panel = match relay {
            Some(relay) => PullPanel::connect_protected(Path::new(path), epoch, mode, fd, relay)?,
            None => PullPanel::connect(Path::new(path), epoch, mode, fd)?,
        };
        #[cfg(not(target_arch = "x86_64"))]
        let mut panel = PullPanel::connect(Path::new(path), epoch, mode, fd)?;
        sync("ready", "go")?;
        for n in 1..=frames {
            panel = panel.draw(|i| pixel(n, i))?;
        }
        settled(mode)?;
        let _held = panel.collect()?;
        return finish(mode);
    }
    let mut panel = Panel::connect_with_mode(Path::new(path), epoch, mode)?;
    sync("ready", "go")?;
    let mut pixels = vec![0; FRAME_BYTES];
    for n in 1..=frames {
        for (i, dst) in pixels.chunks_exact_mut(4).enumerate() {
            dst.copy_from_slice(&pixel(n, i));
        }
        panel = panel.draw(&pixels)?;
    }
    settled(mode)?;
    let _held = panel.collect()?;
    finish(mode)
}
