//! Native-application witness for the disposable operator check. No X and no
//! input injection: it creates two fills and checks what the owner delivers.
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;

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

#[derive(Clone, Copy)]
enum Step {
    KeyDown,
    KeyUp,
    ButtonDown,
    Drag,
    ButtonUp(i32, i32),
}

/// Fixed US layout, no modifier held. Only the rows this trial can name.
fn us_unmodified(code: u32) -> Option<char> {
    match code {
        30 => Some('a'),
        31 => Some('s'),
        32 => Some('d'),
        16 => Some('q'),
        44 => Some('z'),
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

fn accepts(step: Step, p: &[u8; 16], key: &mut Option<u32>, button: &mut bool) -> bool {
    let signed = |at: usize| i32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]]);
    let (kind, press, at) = (p[2], p[3], (signed(8), signed(12)));
    let code = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
    if u16::from_le_bytes([p[0], p[1]]) != 16 {
        return false;
    }
    match step {
        // No earlier key exists, so no modifier can be held.
        Step::KeyDown => {
            let fresh = key.replace(code).is_none() && !*button;
            fresh && kind == 1 && press == 1 && at == (0, 0) && us_unmodified(code) == Some('a')
        }
        Step::KeyUp => {
            let held = key.take();
            held == Some(code) && kind == 1 && press == 0 && at == (0, 0)
        }
        Step::ButtonDown => {
            let was_down = std::mem::replace(button, true);
            !was_down && key.is_none() && kind == 2 && press == 1 && code == 272 && at == (12, 34)
        }
        // The drag must stay with the press even outside the window.
        Step::Drag => *button && kind == 3 && press == 0 && code == 0 && at == (-1, 0),
        Step::ButtonUp(x, y) => {
            let was_down = std::mem::replace(button, false);
            was_down && kind == 2 && press == 0 && code == 272 && at == (x, y)
        }
    }
}

fn reason(step: Step) -> &'static str {
    match step {
        Step::KeyDown => "key_press",
        Step::KeyUp => "key_release",
        Step::ButtonDown => "button_press",
        Step::Drag => "drag_motion",
        Step::ButtonUp(..) => "button_release",
    }
}

fn run(stop: &str) -> Result<(), &'static str> {
    use Step::{ButtonDown, ButtonUp, Drag, KeyDown, KeyUp};
    // A stop before key up leaves only the cleanup release. A stop before the
    // drag skips the motion and releases at the press, never at -1,0.
    let steps: &[Step] = match stop {
        "" => &[KeyDown, KeyUp, ButtonDown, Drag, ButtonUp(-1, 0)],
        "key" => &[KeyDown, KeyUp],
        "drag" => &[KeyDown, KeyUp, ButtonDown, ButtonUp(12, 34)],
        _ => return Err("stop_mode"),
    };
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
    let mut wire = Pipeline::connect(Path::new(OWNER), limits, EVENT_WAIT).map_err(transport)?;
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
    let (mut key, mut button) = (None, false);
    for &step in steps {
        let payload = witness.event(INPUT, B)?;
        if !accepts(step, &payload, &mut key, &mut button) {
            return Err(reason(step));
        }
        witness.ack(B)?;
    }
    // Anything but End here is an extra event and fails on its kind.
    if witness.event(END, B)? != [0; 16] {
        return Err("end");
    }
    if key.is_some() || button {
        return Err("held_at_end");
    }
    witness.ack(B)
}

// Write each marker in one piece on the shared diagnostic stream.
fn marker(line: &str) -> Result<(), &'static str> {
    std::io::stderr()
        .write_all(format!("\n{line}\n").as_bytes())
        .map_err(|_| "marker")
}

fn main() -> ExitCode {
    let stop = std::env::var("TRIAL_STOP").unwrap_or_default();
    let result = run(&stop).and_then(|()| {
        let suffix = if stop.is_empty() { "" } else { " revoked=" };
        marker(&format!("operator_window_driver status=pass{suffix}{stop}"))
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            let _ = marker(&format!(
                "operator_window_driver status=fail reason={reason}"
            ));
            ExitCode::FAILURE
        }
    }
}
