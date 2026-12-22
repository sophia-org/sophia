//! Native-application witness for the disposable operator check. No X and no
//! input injection: it creates two fills and checks what the owner delivers.
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;

#[path = "semantic_peer/producer.rs"]
mod offers;

const OWNER: &str = "/run/fixture/owner";
const RECORD: usize = 24;
const EVENT_WAIT: Duration = Duration::from_secs(2);
const EXCHANGE: Duration = Duration::from_secs(10);
const CREATE: u8 = 1;
const FOCUSED: u8 = 2;
const ACK: u8 = 3;
const INPUT: u8 = 4;
const END: u8 = 5;
const A: u8 = 1;
const B: u8 = 2;
const COLOR_A: u32 = 0xFF2E_7D32;
const COLOR_B: u32 = 0xFF15_65C0;

/// Fixed US layout, no modifier held. Only the rows this trial can name.
fn us_unmodified(code: u32) -> Option<char> {
    match code {
        2..=11 => Some(b"1234567890"[(code - 2) as usize] as char),
        16..=25 => Some(b"qwertyuiop"[(code - 16) as usize] as char),
        30..=38 => Some(b"asdfghjkl"[(code - 30) as usize] as char),
        44..=50 => Some(b"zxcvbnm"[(code - 44) as usize] as char),
        57 => Some(' '),
        _ => None,
    }
}

struct Witness {
    wire: Pipeline,
    file: Fid,
    end: Instant,
    serial: u32,
}

fn transport(error: PipelineError) -> &'static str {
    // Keep typed content and positions out of the log: static reasons only.
    match error {
        PipelineError::Timeout => "timeout",
        _ => "transport",
    }
}

impl Witness {
    fn limit(&self) -> Instant {
        (Instant::now() + EVENT_WAIT).min(self.end)
    }

    fn send(&mut self, kind: u8, slot: u8, serial: u32, value: u32) -> Result<(), &'static str> {
        let mut record = [0u8; RECORD];
        record[0] = kind;
        record[1] = slot;
        record[4..8].copy_from_slice(&serial.to_le_bytes());
        record[8..12].copy_from_slice(&value.to_le_bytes());
        let tag = self.wire.write(self.file, 0, &record).map_err(transport)?;
        match self.wire.wait(tag, self.limit()).map_err(transport)? {
            Reply::Write(24) => Ok(()),
            _ => Err("write"),
        }
    }

    /// One owner record. The caller checks the payload, then acknowledges.
    fn event(&mut self, kind: u8, slot: u8) -> Result<[u8; 16], &'static str> {
        let tag = self
            .wire
            .read(self.file, 0, RECORD as u32)
            .map_err(transport)?;
        let Reply::Read(data) = self.wire.wait(tag, self.limit()).map_err(transport)? else {
            return Err("read");
        };
        let record: [u8; RECORD] = data.try_into().map_err(|_| "length")?;
        self.serial += 1;
        if record[0] != kind {
            return Err("kind");
        }
        if record[1] != slot {
            return Err("slot");
        }
        if record[2..4] != [0, 0] {
            return Err("reserved");
        }
        if record[4..8] != self.serial.to_le_bytes() {
            return Err("serial");
        }
        let mut payload = [0u8; 16];
        payload.copy_from_slice(&record[8..]);
        Ok(payload)
    }

    fn ack(&mut self, slot: u8) -> Result<(), &'static str> {
        self.send(ACK, slot, self.serial, 0)
    }

    fn window(&mut self, slot: u8, color: u32, name: &str) -> Result<(), &'static str> {
        self.send(CREATE, slot, 0, color)?;
        let p = self.event(FOCUSED, slot)?;
        if p[..4] == [0; 4] || p[4..8] == [0; 4] || p[8..] != [0; 8] {
            return Err("focused");
        }
        marker(&format!("operator_window {name}"))?;
        self.ack(slot)
    }
}

/// One input record as kind, press, code and position. None for a wrong length.
type Input = (u8, u8, u32, (i32, i32));
fn fields(p: &[u8; 16]) -> Option<Input> {
    let signed = |at: usize| i32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]]);
    let code = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
    (u16::from_le_bytes([p[0], p[1]]) == 16).then_some((p[2], p[3], code, (signed(8), signed(12))))
}

struct Held {
    press: (i32, i32),
    last: (i32, i32),
    moved: bool,
}

/// TRIAL_EDIT fixture: a small editor whose state comes only from delivered
/// records. Keys append on press, a release where the button went down
/// toggles, and a drag moves the marker by what was delivered.
#[derive(Default)]
struct Editor {
    text: String,
    key: Option<u32>,
    button: Option<Held>,
    toggled: bool,
    clicks: u32,
    drags: u32,
    marker: (i32, i32),
}

impl Editor {
    fn apply(
        &mut self,
        kind: u8,
        press: u8,
        code: u32,
        at: (i32, i32),
    ) -> Result<(), &'static str> {
        match (kind, press) {
            (1, 1) => {
                let mapped = us_unmodified(code).ok_or("key_state")?;
                if self.key.is_some() || self.button.is_some() {
                    return Err("key_state");
                }
                if self.text.len() == 8 {
                    return Err("editor_full");
                }
                self.text.push(mapped);
                self.key = Some(code);
            }
            (1, _) => {
                if self.key.take() != Some(code) {
                    return Err("key_state");
                }
            }
            (2, 1) => {
                if self.key.is_some() || self.button.is_some() {
                    return Err("button_state");
                }
                self.button = Some(Held {
                    press: at,
                    last: at,
                    moved: false,
                });
            }
            _ => {
                let held = self.button.as_mut().ok_or("button_state")?;
                self.marker.0 += at.0 - held.last.0;
                self.marker.1 += at.1 - held.last.1;
                held.last = at;
                if kind == 3 {
                    held.moved = true;
                } else if held.moved {
                    self.drags += 1;
                    self.button = None;
                } else {
                    if at == held.press {
                        self.toggled = !self.toggled;
                        self.clicks += 1;
                    }
                    self.button = None;
                }
            }
        }
        Ok(())
    }
}

// Each mode is a sequence of key pairs, a click and/or a drag.
fn exercise(witness: &mut Witness, stop: &str, editing: bool) -> Result<Editor, &'static str> {
    let mut editor = Editor::default();
    let mut receive = |expected, reason| {
        let actual = fields(&witness.event(INPUT, B)?).ok_or("length")?;
        if actual != expected {
            return Err(reason);
        }
        editor.apply(actual.0, actual.1, actual.2, actual.3)?;
        witness.ack(B)
    };
    let keys: &[u32] = if editing { &[30, 31, 32] } else { &[30] };
    for &code in keys {
        receive((1, 1, code, (0, 0)), "key_press")?;
        receive((1, 0, code, (0, 0)), "key_release")?;
    }
    let down = (2, 1, 272, (12, 34));
    let up = (2, 0, 272, (12, 34));
    if editing {
        receive(down, "button_press")?;
        receive(up, "button_release")?;
    }
    if stop != "key" {
        receive(down, "button_press")?;
        if stop == "drag" {
            receive(up, "button_release")?;
        } else {
            receive((3, 0, 0, (-1, 0)), "drag_motion")?;
            receive((2, 0, 272, (-1, 0)), "button_release")?;
        }
    }
    if editor.key.is_some() || editor.button.is_some() {
        return Err("held_at_end");
    }
    if editor.text != if editing { "asd" } else { "a" } {
        return Err("buffer");
    }
    if editing {
        if !editor.toggled || editor.clicks != 1 {
            return Err("clicks");
        }
        if editor.drags != 1 || editor.marker != (-13, -34) {
            return Err("marker");
        }
    }
    Ok(editor)
}

fn copy_text(peer: &mut offers::Peer) -> Result<(), &'static str> {
    loop {
        let tag = peer.wire.write(peer.file, 0, b"paste").map_err(transport)?;
        match peer.wire.wait(tag, peer.limit()).map_err(transport)? {
            Reply::Write(5) => return Ok(()),
            Reply::Error(e) if e.0 == 11 => peer.pause()?,
            _ => return Err("copy"),
        }
    }
}

fn matches_request(bytes: &[u8]) -> bool {
    use sha2::{Digest, Sha256};
    let expected = std::env::var("BRIDGE_EXPECT").unwrap_or_default();
    !expected.is_empty() && format!("{:x}", Sha256::digest(bytes)) == expected
}

fn requested_input(witness: &mut Witness, count: usize) -> Result<Editor, &'static str> {
    if !(1..=16).contains(&count) {
        return Err("count");
    }
    let mut editor = Editor::default();
    for _ in 0..count {
        let (kind, press, code, at) = fields(&witness.event(INPUT, B)?).ok_or("length")?;
        editor.apply(kind, press, code, at)?;
        witness.ack(B)?;
    }
    // Verify the effect from application state without writing text or positions to the log.
    let mut state = editor.text.as_bytes().to_vec();
    state.extend(editor.clicks.to_le_bytes());
    state.extend(editor.drags.to_le_bytes());
    state.extend(editor.marker.0.to_le_bytes());
    state.extend(editor.marker.1.to_le_bytes());
    if editor.key.is_some() || editor.button.is_some() || !matches_request(&state) {
        return Err("editor_state");
    }
    Ok(editor)
}

fn paste_text(peer: &mut offers::Peer) -> Result<(), &'static str> {
    loop {
        let tag = peer.wire.read(peer.file, 0, 4096).map_err(transport)?;
        match peer.wire.wait(tag, peer.limit()).map_err(transport)? {
            Reply::Read(text) => {
                let expected = if std::env::var("BRIDGE_EXPECT")
                    .unwrap_or_default()
                    .is_empty()
                {
                    text == b"paste"
                } else {
                    matches_request(&text)
                };
                return expected.then_some(()).ok_or("paste");
            }
            Reply::Error(e) if e.0 == 11 => peer.pause()?,
            _ => return Err("paste"),
        }
    }
}

fn run(stop: &str, right: &str, edit_mode: &str) -> Result<Option<Editor>, &'static str> {
    type Role = fn(&mut offers::Peer) -> Result<(), &'static str>;
    let role: Option<Role> = match right {
        "copy" => Some(copy_text),
        "paste" => Some(paste_text),
        "" => None,
        "read" => Some(offers::publish),
        "activate" => Some(offers::producer),
        _ => return Err("window_right"),
    };
    // The edit fixture is its own mode. It never combines with another.
    let editing = match edit_mode {
        "" => false,
        "1" if stop.is_empty() && role.is_none() => true,
        _ => return Err("edit_mode"),
    };
    // A stop before key up leaves only the cleanup release. A stop before the
    // drag skips the motion and releases at the press, never at -1,0.
    if !stop.is_empty() && (role.is_some() || !matches!(stop, "key" | "drag")) {
        return Err("stop_mode");
    }
    if std::env::args_os().len() != 1 {
        return Err("arguments");
    }
    let end = Instant::now() + EXCHANGE;
    let limits = PipelineLimits {
        msize: 8192,
        max_outstanding: 2,
        max_fids: 2,
        max_buffered_output: 8192,
        max_buffered_input: 8192,
    };
    let (mut wire, offered) = match role {
        None => (
            Pipeline::connect(Path::new(OWNER), limits, EVENT_WAIT).map_err(transport)?,
            None,
        ),
        Some(role) => {
            // Both streams come from this supervised process before either
            // speaks 9P: the surface first, then the reviewed window file.
            let surface = UnixStream::connect(OWNER).map_err(|_| "connect")?;
            let transfer = UnixStream::connect(OWNER).map_err(|_| "connect")?;
            (
                Pipeline::over(surface, limits, EVENT_WAIT).map_err(transport)?,
                Some((transfer, role)),
            )
        }
    };
    let limit = Instant::now() + EVENT_WAIT;
    let (tag, root) = wire.attach(b"", b"").map_err(transport)?;
    let Reply::Attach(_) = wire.wait(tag, limit).map_err(transport)? else {
        return Err("attach");
    };
    let (tag, file) = wire.walk(root, &[b"surface-v1"]).map_err(transport)?;
    match wire.wait(tag, limit).map_err(transport)? {
        Reply::Walk(qids) if qids.len() == 1 => {}
        _ => return Err("walk"),
    }
    let tag = wire.lopen(file, 2).map_err(transport)?;
    let Reply::Lopen { .. } = wire.wait(tag, limit).map_err(transport)? else {
        return Err("open");
    };
    let mut witness = Witness {
        wire,
        file,
        end,
        serial: 0,
    };
    witness.window(A, COLOR_A, "A")?;
    witness.window(B, COLOR_B, "B")?;
    let editor = if let Some((stream, role)) = offered {
        let name: &[u8] = match right {
            "copy" => b"send-v1",
            "paste" => b"receive-v1",
            _ => b"offers-v1",
        };
        let mut peer = offers::Peer::over(stream, name, end)?;
        role(&mut peer)?;
        if right != "paste" {
            peer.closed()?;
        }
        None
    } else {
        let count = std::env::var("BRIDGE_COUNT").unwrap_or_default();
        let app = if count.is_empty() {
            exercise(&mut witness, stop, editing)?
        } else {
            requested_input(&mut witness, count.parse().map_err(|_| "count")?)?
        };
        editing.then_some(app)
    };
    // Anything but End here is an extra event and fails on its kind.
    if witness.event(END, B)? != [0; 16] {
        return Err("end");
    }
    witness.ack(B)?;
    Ok(editor)
}

// Write each marker in one piece on the shared diagnostic stream.
fn marker(line: &str) -> Result<(), &'static str> {
    std::io::stderr()
        .write_all(format!("\n{line}\n").as_bytes())
        .map_err(|_| "marker")
}

fn main() -> ExitCode {
    let stop = std::env::var("TRIAL_STOP").unwrap_or_default();
    let right = std::env::var("TRIAL_WINDOW_RIGHT").unwrap_or_default();
    let edit_mode = std::env::var("TRIAL_EDIT").unwrap_or_default();
    // run() accepts only known rights before either is printed.
    let (name, detail) = if !edit_mode.is_empty() {
        ("operator_edit_witness", String::new())
    } else if right.is_empty() {
        let suffix = if stop.is_empty() { "" } else { " revoked=" };
        ("operator_window_driver", format!("{suffix}{stop}"))
    } else {
        (
            if matches!(right.as_str(), "copy" | "paste") {
                "operator_clipboard_witness"
            } else {
                "operator_toggle_witness"
            },
            format!(" target=B right={right}"),
        )
    };
    let result = run(&stop, &right, &edit_mode).and_then(|editor| {
        // Counts from the editor's own state, never its contents.
        let detail = editor.map_or(detail, |e| {
            let (length, clicks, drags) = (e.text.len(), e.clicks, e.drags);
            format!(" target=B source=keys length={length} clicks={clicks} drags={drags}")
        });
        marker(&format!("{name} status=pass{detail}"))
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            let _ = marker(&format!("{name} status=fail reason={reason}"));
            ExitCode::FAILURE
        }
    }
}
