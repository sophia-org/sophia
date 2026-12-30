//! An ordinary X11 application against the real X server, with no display.
//!
//! `tools/probes/x11_first_window.c` runs as its own process. The test plays
//! the Engine: it reads the pixels the server publishes and sends one key, one
//! resize and one close. Broken builds of the same application must be caught.
#![cfg(unix)]

use sophia_protocol::authority::*;
use sophia_protocol::{
    AuthorityCpuBufferUpdate as Update, DeviceId, InputEventKind, NamespaceId, Point, Rect,
    RoutedInputRequest, SeatId, Size, SurfaceId, TransactionId,
};
use sophia_x_authority::*;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const FIRST: u32 = 0x0025_7ab3;
const SECOND: u32 = 0x00bf_348e;
const OPENED: Size = Size {
    width: 200,
    height: 120,
};
const RESIZED: Size = Size {
    width: 260,
    height: 180,
};
/// Longer than any step takes; only a broken application waits it out.
const STEP: Duration = Duration::from_secs(5);

/// The stage at which an application was caught.
#[derive(Debug, PartialEq, Eq)]
enum Failed {
    Opening,
    Key,
    Resize,
    Close,
}

struct Desktop {
    directory: PathBuf,
    input: XAuthorityRoutedInputSender,
    controls: mpsc::SyncSender<AuthorityClientControlCommand>,
    acks: mpsc::Receiver<AuthorityClientControlAck>,
    observed: mpsc::Receiver<AuthorityObservedTransactionBatch>,
    stop: mpsc::SyncSender<XServerFrontendServiceCommand>,
    server: Option<std::thread::JoinHandle<()>>,
    application: Option<Child>,
    owner: Option<(AuthorityClientId, SurfaceId)>,
    size: Size,
    pixels: Vec<u8>,
}

impl Desktop {
    fn run(name: &str, defines: &[&str]) -> Self {
        let directory =
            std::env::temp_dir().join(format!("sophia-first-{}-{name}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let program = directory.join("application");
        compile(&program, defines);

        let socket = directory.join("x");
        let (ack, acks) = mpsc::sync_channel(8);
        let broker = XServerFrontendRouteBroker::with_control_ack_sender(
            NonZeroUsize::new(16).unwrap(),
            ack,
        );
        let (input, controls) = (broker.routed_input_sender(), broker.control_sender());
        let (transactions, observed) = mpsc::sync_channel(128);
        let (stop, stopped) = mpsc::sync_channel(1);
        let config = XServerFrontendConfig::new(&socket, NamespaceId::from_raw(460)).unwrap();
        // Bound here, so that it listens before the application starts, which
        // does not try twice.
        let frontend = XServerFrontend::bind(config).unwrap();
        let server = std::thread::spawn(move || {
            run_bound_x_server_frontend_routed_until_stopped(
                frontend,
                transactions,
                broker,
                stopped,
            )
            .unwrap()
        });
        let application = Command::new(&program)
            .env_clear()
            .env("DISPLAY", &socket)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        Self {
            directory,
            input,
            controls,
            acks,
            observed,
            stop,
            server: Some(server),
            application: Some(application),
            owner: None,
            size: Size {
                width: 0,
                height: 0,
            },
            pixels: Vec::new(),
        }
    }

    /// Wait until the published image has this size and is all this colour.
    fn shows(&mut self, size: Size, colour: u32) -> bool {
        let deadline = Instant::now() + STEP;
        loop {
            if self.size == size
                && self
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| u32::from_le_bytes(*pixel) & 0x00ff_ffff == colour)
            {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(batch) = self.observed.recv_timeout(left) else {
                return false;
            };
            if let (Some(client), Some(transaction)) = (batch.client, batch.transactions.first()) {
                self.owner = Some((client, transaction.surface));
            }
            for update in batch.cpu_buffer_updates {
                self.apply(update);
            }
        }
    }

    fn apply(&mut self, update: Update) {
        match update {
            Update::Replace(image) => {
                assert_eq!(image.stride, image.size.width as u32 * 4);
                self.size = image.size;
                self.pixels = image.bytes.to_vec();
            }
            Update::Patch(patch) => self.patch(patch.rect, &patch.bytes),
            Update::PatchBatch(batch) => {
                for region in batch.patches {
                    self.patch(region.rect, &region.bytes);
                }
            }
        }
    }

    fn patch(&mut self, rect: Rect, bytes: &[u8]) {
        let row = rect.width as usize * 4;
        for (index, line) in bytes.chunks_exact(row).enumerate() {
            let y = rect.y as usize + index;
            let at = (y * self.size.width as usize + rect.x as usize) * 4;
            self.pixels[at..at + row].copy_from_slice(line);
        }
    }

    fn control(
        &mut self,
        command: impl FnOnce(TransactionId, SurfaceId) -> AuthorityControlCommand,
    ) {
        assert_eq!(self.answer(command), AuthorityControlOutcome::Delivered);
    }

    fn answer(
        &mut self,
        command: impl FnOnce(TransactionId, SurfaceId) -> AuthorityControlCommand,
    ) -> AuthorityControlOutcome {
        let (client, surface) = self.owner.unwrap();
        let command = command(TransactionId::from_raw(1), surface);
        self.controls
            .send(AuthorityClientControlCommand { client, command })
            .unwrap();
        let ack = self.acks.recv_timeout(STEP).unwrap();
        ack.acknowledgement.outcome
    }

    fn ask_to_close(&mut self) -> AuthorityControlOutcome {
        self.answer(|transaction, surface| AuthorityControlCommand::AskToClose {
            transaction,
            surface,
        })
    }

    fn press_a_key(&mut self) {
        let (_, surface) = self.owner.unwrap();
        self.control(
            |transaction, surface| AuthorityControlCommand::FocusSurface {
                transaction,
                surface,
            },
        );
        self.input
            .send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    serial: 1,
                    seat: SeatId::from_raw(1),
                    device: DeviceId::from_raw(1),
                    time_msec: 1,
                    target_surface: surface,
                    global_position: Point::default(),
                    local_position: Point::default(),
                    kind: InputEventKind::Key {
                        keycode: 30,
                        pressed: true,
                    },
                },
                route_lease: None,
                delivery: None,
                mode: AuthorityRoutedInputMode::Deliver,
                origin: AuthorityRoutedInputOrigin::Physical,
                seat_layout: None,
            })
            .unwrap();
    }

    fn exits_cleanly(&mut self) -> bool {
        let application = self.application.as_mut().unwrap();
        let deadline = Instant::now() + STEP;
        while Instant::now() < deadline {
            if let Some(status) = application.try_wait().unwrap() {
                return status.success();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn exercise(&mut self) -> Result<(), Failed> {
        if !self.shows(OPENED, FIRST) {
            return Err(Failed::Opening);
        }
        self.press_a_key();
        if !self.shows(OPENED, SECOND) {
            return Err(Failed::Key);
        }
        self.control(
            |transaction, surface| AuthorityControlCommand::ConfigureSurface {
                transaction,
                surface,
                geometry: Rect {
                    x: 0,
                    y: 0,
                    width: RESIZED.width,
                    height: RESIZED.height,
                },
            },
        );
        if !self.shows(RESIZED, SECOND) {
            return Err(Failed::Resize);
        }
        self.control(
            |transaction, surface| AuthorityControlCommand::CloseSurface {
                transaction,
                surface,
            },
        );
        if !self.exits_cleanly() {
            return Err(Failed::Close);
        }
        Ok(())
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(mut application) = self.application.take() {
            let _ = application.kill();
            let _ = application.wait();
        }
        let _ = self
            .stop
            .send(XServerFrontendServiceCommand::StopAndDisconnect);
        // The server may still be publishing; a full queue would hold it.
        while self
            .server
            .as_ref()
            .is_some_and(|server| !server.is_finished())
        {
            let _ = self.observed.recv_timeout(Duration::from_millis(5));
        }
        let _ = self.server.take().map(std::thread::JoinHandle::join);
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn compile(program: &Path, defines: &[&str]) {
    let flags = Command::new("pkg-config")
        .args(["--cflags", "--libs", "xcb"])
        .output()
        .expect("pkg-config");
    assert!(
        flags.status.success(),
        "libxcb and its headers are required"
    );
    let output = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .args(defines)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/probes/x11_first_window.c"
        ))
        .args(String::from_utf8(flags.stdout).unwrap().split_whitespace())
        .arg("-o")
        .arg(program)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn an_ordinary_application_opens_takes_a_key_resizes_and_closes() {
    assert_eq!(Desktop::run("whole", &[]).exercise(), Ok(()));
}

#[test]
fn an_application_that_ignores_its_key_is_caught() {
    let mut desktop = Desktop::run("no-key", &["-DIGNORE_INPUT"]);
    assert_eq!(desktop.exercise(), Err(Failed::Key));
}

#[test]
fn an_application_that_ignores_its_resize_is_caught() {
    let mut desktop = Desktop::run("no-resize", &["-DIGNORE_RESIZE"]);
    assert_eq!(desktop.exercise(), Err(Failed::Resize));
}

#[test]
fn an_application_that_is_only_asked_to_close_closes() {
    let mut desktop = Desktop::run("asked", &[]);
    assert!(desktop.shows(OPENED, FIRST));
    assert_eq!(desktop.ask_to_close(), AuthorityControlOutcome::Delivered);
    assert!(desktop.exits_cleanly());
}

#[test]
fn an_application_that_cannot_be_asked_to_close_is_left_alone() {
    let mut desktop = Desktop::run("not-asked", &["-DNO_CLOSE"]);
    assert!(desktop.shows(OPENED, FIRST));
    assert_eq!(
        desktop.ask_to_close(),
        AuthorityControlOutcome::UnsupportedProtocol
    );
    desktop.press_a_key();
    assert!(desktop.shows(OPENED, SECOND), "it still runs");
}
