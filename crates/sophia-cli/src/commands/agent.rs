//! An agent's client while the person has switched access on. One JSON request
//! in a line on stdin, one JSON answer in a line on stdout.
use serde_json::{Value, json};
use sophia_9p::Errno;
use sophia_9p_client::{
    pipeline::{Pipeline, PipelineLimits, Reply},
    records::{Fid, Tag},
};
use std::{
    io::{BufRead, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Session gives an event up after 2 seconds, and starts an application within
/// one turn.
const LIMIT: Duration = Duration::from_secs(5);
const LEFT_BUTTON: u32 = 272;
const CLOSED: &str = "window closed, perhaps by this input";

pub(super) fn run(args: &[String]) -> Result<()> {
    if matches!(args, [arg] if arg == "--help" || arg == "-h") {
        println!(
            r#"sophia agent [--socket ABSOLUTE_PATH]
Works only while the person has switched access on with their key chord.
Without --socket, uses agent.9p beside $SOPHIA_CONTROL_SOCKET.
One JSON request in each line of stdin, one answer in each line of stdout:
  {{"op":"windows"}}
  {{"op":"launch","application":"NAME"}}
  {{"op":"key","window":"ID","key":"escape"}}       press and release
  {{"op":"click","window":"ID","x":10,"y":20}}      left button, window coordinates
Input reaches a window only while it has the focus. Never repeat a request whose
answer did not come."#
        );
        return Ok(());
    }
    let socket = match args {
        [] => std::env::var_os(sophia_runtime::SOPHIA_CONTROL_SOCKET_ENV)
            .map(|path| PathBuf::from(path).with_file_name("agent.9p"))
            .ok_or("--socket is required outside a Sophia session")?,
        [option, path] if option == "--socket" => path.into(),
        _ => return Err("usage: sophia agent [--socket ABSOLUTE_PATH]".into()),
    };
    if !socket.is_absolute() {
        return Err("agent socket must be absolute".into());
    }
    let mut agent = Agent::connect(&socket)
        .map_err(|error| format!("no access ({error}); is it on, and is no other agent there?"))?;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str(&line) {
            Ok(request) => agent.answer(&request)?,
            Err(_) => refused("not one JSON value"),
        };
        let mut out = std::io::stdout().lock();
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}

fn refused(error: impl Into<String>) -> Value {
    json!({"ok": false, "error": error.into()})
}

struct Agent {
    client: Pipeline,
    root: Fid,
}

impl Agent {
    fn connect(socket: &std::path::Path) -> Result<Self> {
        let mut client = Pipeline::connect(socket, PipelineLimits::default(), LIMIT)?;
        let (tag, root) = client.attach(b"", b"")?;
        match client.wait(tag, Instant::now() + LIMIT)? {
            Reply::Attach(_) => Ok(Self { client, root }),
            reply => Err(format!("attach: {reply:?}").into()),
        }
    }

    /// An error ends this client: the connection is gone or not to be trusted.
    fn answer(&mut self, request: &Value) -> Result<Value> {
        let text = |name: &str| request[name].as_str();
        let place = |name: &str| request[name].as_i64().and_then(|n| i32::try_from(n).ok());
        match text("op") {
            Some("windows") => self.windows(),
            Some("launch") => match text("application") {
                Some(name) => self.launch(name),
                None => Ok(refused("launch needs application")),
            },
            Some("key") => {
                let code = text("key").and_then(sophia_config::desktop_shortcut_evdev_keycode);
                let (Some(window), Some(code)) = (text("window"), code) else {
                    return Ok(refused("key needs window and a known key"));
                };
                self.input(
                    window,
                    &[record(1, true, code, 0, 0), record(1, false, code, 0, 0)],
                )
            }
            Some("click") => {
                let (Some(window), Some(x), Some(y)) = (text("window"), place("x"), place("y"))
                else {
                    return Ok(refused("click needs window, x and y"));
                };
                let button = |pressed| record(2, pressed, LEFT_BUTTON, x, y);
                self.input(
                    window,
                    &[record(3, false, 0, x, y), button(true), button(false)],
                )
            }
            _ => Ok(refused("op is windows, launch, key or click")),
        }
    }

    fn wait(&mut self, tag: Tag) -> Result<Reply> {
        Ok(self.client.wait(tag, Instant::now() + LIMIT)?)
    }

    /// The outer error ends the client, the inner one only this request.
    fn open(&mut self, names: &[&[u8]], flags: u32) -> Result<std::result::Result<Fid, i32>> {
        let (tag, fid) = self.client.walk(self.root, names)?;
        match self.wait(tag)? {
            Reply::Walk(qids) if qids.len() == names.len() => {}
            // Part of the way, which leaves no file.
            Reply::Walk(_) => return Ok(Err(2)),
            Reply::Error(error) => return Ok(Err(error.0 as i32)),
            reply => return Err(format!("walk: {reply:?}").into()),
        }
        let tag = self.client.lopen(fid, flags)?;
        match self.wait(tag)? {
            Reply::Lopen { .. } => Ok(Ok(fid)),
            Reply::Error(error) => {
                self.close(fid)?;
                Ok(Err(error.0 as i32))
            }
            reply => Err(format!("open: {reply:?}").into()),
        }
    }

    fn close(&mut self, fid: Fid) -> Result<()> {
        let tag = self.client.clunk(fid)?;
        self.wait(tag).map(drop)
    }

    fn windows(&mut self) -> Result<Value> {
        let file = match self.open(&[b"windows"], 0)? {
            Ok(file) => file,
            Err(errno) => return Ok(refused(format!("errno {errno}"))),
        };
        // shortcut: one read, enough for hundreds of windows. Page when there can be more.
        let tag = self.client.read(file, 0, 32 * 1024)?;
        let Reply::Read(bytes) = self.wait(tag)? else {
            return Err("access has ended".into());
        };
        self.close(file)?;
        let mut windows = Vec::new();
        for line in String::from_utf8(bytes)?.lines() {
            let fields: Vec<_> = line.split(' ').collect();
            windows.push(match fields[..] {
                [id, application, width, height] => json!({
                    "id": id, "application": application,
                    "width": width.parse::<u32>()?, "height": height.parse::<u32>()?,
                }),
                [id, application] => json!({"id": id, "application": application}),
                _ => return Err("unknown window line".into()),
            });
        }
        Ok(json!({"ok": true, "windows": windows}))
    }

    fn launch(&mut self, name: &str) -> Result<Value> {
        let file = match self.open(&[b"launch"], 2)? {
            Ok(file) => file,
            Err(errno) => return Ok(refused(format!("errno {errno}"))),
        };
        let tag = self.client.write(file, 0, name.as_bytes())?;
        let answer = match self.wait(tag)? {
            Reply::Write(_) => {
                let tag = self.client.read(file, 0, 64)?;
                match self.wait(tag)? {
                    Reply::Read(text) => match std::str::from_utf8(&text)?.trim_end() {
                        "started" => json!({"ok": true}),
                        other => refused(other),
                    },
                    reply => return Err(format!("launch outcome unknown: {reply:?}").into()),
                }
            }
            Reply::Error(error) => refused(format!("errno {}", error.0)),
            reply => return Err(format!("launch: {reply:?}").into()),
        };
        self.close(file)?;
        Ok(answer)
    }

    /// Stops at the first event that is not applied. Session then lets go of
    /// what is held.
    fn input(&mut self, window: &str, records: &[[u8; 16]]) -> Result<Value> {
        let file = match self.open(&[b"inject", window.as_bytes(), b"input"], 2)? {
            Ok(file) => file,
            Err(2) => return Ok(refused("no such window")),
            Err(errno) => return Ok(refused(format!("errno {errno}"))),
        };
        let mut answer = json!({"ok": true});
        for record in records {
            let tag = self.client.write(file, 0, record)?;
            match self.wait(tag)? {
                Reply::Write(16) => {}
                Reply::Error(Errno::ESTALE) => {
                    answer = refused(CLOSED);
                    break;
                }
                Reply::Error(error) => {
                    answer = refused(format!("errno {}", error.0));
                    break;
                }
                reply => return Err(format!("input: {reply:?}").into()),
            }
            let tag = self.client.read(file, 0, 16)?;
            let cause = match self.wait(tag)? {
                Reply::Read(result) if result.len() == 16 => result[12],
                // The result went with the window, such as when Escape closes it.
                Reply::Error(Errno::ESTALE) => 5,
                reply => return Err(format!("input outcome unknown: {reply:?}").into()),
            };
            if cause != 0 {
                answer = refused(match cause {
                    1 => "not focused or not shown",
                    2 => "protected",
                    3 => "seat changed",
                    4 => "access ended",
                    5 => CLOSED,
                    6 => "expired",
                    _ => "unavailable",
                });
                break;
            }
        }
        self.close(file)?;
        Ok(answer)
    }
}

/// The 16 bytes of docs/sophia-driver-files.md.
fn record(kind: u8, pressed: bool, code: u32, x: i32, y: i32) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[0] = 16;
    bytes[2] = kind;
    bytes[3] = pressed.into();
    bytes[4..8].copy_from_slice(&code.to_le_bytes());
    bytes[8..12].copy_from_slice(&x.to_le_bytes());
    bytes[12..].copy_from_slice(&y.to_le_bytes());
    bytes
}
