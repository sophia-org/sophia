use super::*;
use sophia_9p_authority::desktop::{Frame, Service, View};

const COLORS: [[u8; 4]; 4] = [
    [0xce, 0x12, 0x6f, 255],
    [0xde, 0x60, 0x23, 255],
    [0x54, 0x99, 0x17, 255],
    [0xc3, 0x36, 0x91, 255],
];

fn image(stage: usize) -> Frame {
    Frame {
        view: View {
            topology: 1,
            scene: 1,
            output: 1,
        },
        width: 1280,
        height: 720,
        pixels: Arc::new(COLORS[stage].repeat(1280 * 720)),
    }
}

#[derive(Clone, Copy, Debug)]
enum Paint {
    Quiet,
    Repaint,
    Notice,
    WrongColor,
    Route,
    Withdraw,
}

// Exercise the real locked-login mode on the two private 9P streams. Publish
// after the peer has pinned the fourth color, before serving its final scan.
fn run_login(path: &std::ffi::OsStr, paint: Paint) {
    let (frames, reader) = UnixStream::pair().unwrap();
    let (input, writer) = UnixStream::pair().unwrap();
    let end = Instant::now() + Duration::from_secs(8);
    let mut service = Service::new(1, end, 1, Some(input), Some(frames)).unwrap();
    service.publish(image(0)).unwrap();
    let mut child = Command::new(path)
        .env_clear()
        .arg("locked-login")
        .stdin(Stdio::from(OwnedFd::from(reader)))
        .stdout(Stdio::from(OwnedFd::from(writer)))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let reporter = std::thread::spawn(move || {
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            if let Some(reason) = line.strip_prefix("desktop_peer fail reason=") {
                return Some(match reason {
                    "changed_image" => "changed_image",
                    "changed_route" => "changed_route",
                    "notice" => "notice",
                    "withdrawn" => "withdrawn",
                    _ => "other",
                });
            }
            if tx.send(line).is_err() {
                break;
            }
        }
        None
    });
    let mut next = 0;
    let mut held = false;
    while Instant::now() < end && child.try_wait().unwrap().is_none() {
        if let Ok(line) = rx.try_recv() {
            if line == "remote_test=held" {
                held = true;
                break;
            }
            assert_eq!(line, format!("remote_test=color {next}"));
            next += 1;
            if next == 4 {
                let mut frame = image(3);
                match paint {
                    Paint::Quiet => continue,
                    Paint::Withdraw => {
                        service.resync(2).unwrap();
                        continue;
                    }
                    Paint::Route => frame.view.scene += 1,
                    Paint::WrongColor => frame = image(0),
                    Paint::Repaint | Paint::Notice => {
                        let color = if matches!(paint, Paint::Notice) {
                            [0x25, 0x19, 0x7e, 255]
                        } else {
                            [0xe3, 0xe3, 0xe3, 255]
                        };
                        let stripe = 1280 * 10 * 4;
                        Arc::make_mut(&mut frame.pixels)[stripe..stripe + 128]
                            .copy_from_slice(&color.repeat(32));
                    }
                }
                service.publish(frame).unwrap();
            }
        }
        if service.pump().is_err() {
            break;
        }
        if let Some((serial, Outcome::Applied)) = service.commit(|_, _| Outcome::Applied) {
            assert_eq!(serial as usize, next);
            service.publish(image(next)).unwrap();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(service);
    let status = child.wait().unwrap();
    let failure = reporter.join().unwrap();
    assert_eq!(next, 4);
    let expected = match paint {
        Paint::Quiet | Paint::Repaint => None,
        Paint::Route => Some("changed_route"),
        Paint::WrongColor => Some("changed_image"),
        Paint::Notice => Some("notice"),
        Paint::Withdraw => Some("withdrawn"),
    };
    assert_eq!(failure, expected, "{paint:?}");
    let valid = expected.is_none();
    assert_eq!((held, status.success()), (valid, valid), "{paint:?}");
}

macro_rules! locked_probe {
    ($name:ident, $key:literal) => {
        #[test]
        #[ignore = "requires SOPHIA_DESKTOP_C and SOPHIA_DESKTOP_RUST"]
        fn $name() {
            let path = std::env::var_os($key).unwrap();
            for paint in [
                Paint::Repaint,
                Paint::Quiet,
                Paint::Notice,
                Paint::Route,
                Paint::WrongColor,
                Paint::Withdraw,
            ] {
                run_login(&path, paint);
            }
        }
    };
}
locked_probe!(c_locked_repaint, "SOPHIA_DESKTOP_C");
locked_probe!(rust_locked_repaint, "SOPHIA_DESKTOP_RUST");
