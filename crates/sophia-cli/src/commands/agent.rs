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

mod picture;
use picture::Picture;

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
With reach="desktop" in the config also:
  {{"op":"policy","action":"NAME"}}                 one of `sophia msg commands`
  {{"op":"close","window":"ID"}}                    asks the window to close
  {{"op":"capture","screen":"DP-1","file":"PATH"}}  a picture without the pointer. No
      screen: the focused one. No file: PNG in base64 as "png". PATH must be new.
X windows are listed as "x11" only if the config also has a passphrase entry. They
take keys, and neither click nor close.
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
    pictures: PathBuf,
}

impl Agent {
    fn connect(socket: &std::path::Path) -> Result<Self> {
        let mut client = Pipeline::connect(socket, PipelineLimits::default(), LIMIT)?;
        let (tag, root) = client.attach(b"", b"")?;
        match client.wait(tag, Instant::now() + LIMIT)? {
            Reply::Attach(_) => Ok(Self {
                client,
                root,
                pictures: socket.with_file_name("agent-picture"),
            }),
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
                Some(name) => self.request(b"launch", name),
                None => Ok(refused("launch needs application")),
            },
            Some("policy") => match text("action") {
                Some(name) => self.request(b"act", &format!("policy {name}")),
                None => Ok(refused("policy needs action")),
            },
            Some("close") => match text("window") {
                Some(window) => self.request(b"act", &format!("close {window}")),
                None => Ok(refused("close needs window")),
            },
            Some("capture") => self.capture(text("screen"), text("file")),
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
            _ => Ok(refused(
                "op is windows, launch, key, click, policy, close or capture",
            )),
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
            let mut fields: Vec<_> = line.split(' ').collect();
            // Two or four fields come before it.
            let focused = matches!(fields.len(), 3 | 5) && fields.pop() == Some("focused");
            let mut window = match fields[..] {
                [id, application, width, height] => json!({
                    "id": id, "application": application,
                    "width": width.parse::<u32>()?, "height": height.parse::<u32>()?,
                }),
                [id, application] => json!({"id": id, "application": application}),
                _ => return Err("unknown window line".into()),
            };
            if focused {
                window["focused"] = true.into();
            }
            windows.push(window);
        }
        Ok(json!({"ok": true, "windows": windows}))
    }

    fn capture(&mut self, screen: Option<&str>, file: Option<&str>) -> Result<Value> {
        let answer = match self.ask(b"capture", screen.unwrap_or("focused"))? {
            Ok(answer) => answer,
            Err(refusal) => return Ok(refusal),
        };
        let Some(serial) = answer.strip_prefix("ready ") else {
            return Ok(refused(answer));
        };
        let Some(picture) = Picture::take(&self.pictures, serial.parse()?)? else {
            return Ok(refused("the picture was not handed over"));
        };
        let png = picture.png();
        let mut answer = json!({"ok": true, "width": picture.width, "height": picture.height});
        match file {
            None => answer["png"] = picture::base64(&png).into(),
            Some(path) => match picture::save(path.as_ref(), &png) {
                Ok(()) => answer["file"] = path.into(),
                Err(error) => answer = refused(format!("file: {error}")),
            },
        }
        Ok(answer)
    }

    fn request(&mut self, name: &[u8], request: &str) -> Result<Value> {
        Ok(match self.ask(name, request)? {
            Ok(answer) if matches!(&*answer, "started" | "done") => json!({"ok": true}),
            // A program that only repeats would wait until its access ends.
            Ok(answer) if answer == "busy" => {
                let mut busy = refused(answer);
                busy["reason"] = "paused: ask for windows, then try again".into();
                busy
            }
            Ok(answer) => refused(answer),
            Err(refusal) => refusal,
        })
    }

    /// One line to `launch`, `act` or `capture`, and its answer.
    fn ask(&mut self, name: &[u8], request: &str) -> Result<std::result::Result<String, Value>> {
        let file = match self.open(&[name], 2)? {
            Ok(file) => file,
            Err(2) => return Ok(Err(refused("needs reach=\"desktop\" in the config"))),
            Err(errno) => return Ok(Err(refused(format!("errno {errno}")))),
        };
        let tag = self.client.write(file, 0, request.as_bytes())?;
        let answer = match self.wait(tag)? {
            Reply::Write(_) => {
                let tag = self.client.read(file, 0, 64)?;
                match self.wait(tag)? {
                    Reply::Read(text) => Ok(std::str::from_utf8(&text)?.trim_end().to_owned()),
                    reply => return Err(format!("outcome unknown: {reply:?}").into()),
                }
            }
            Reply::Error(error) => Err(refused(format!("errno {}", error.0))),
            reply => return Err(format!("request: {reply:?}").into()),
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
                Reply::Error(Errno(16)) => {
                    answer = refused("paused");
                    break;
                }
                Reply::Error(Errno::EAGAIN) => {
                    answer = refused("look at windows first");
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
                    3 => "paused",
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
