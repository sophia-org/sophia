//! Joined test only. Stdin is an admitted socket. Stdout carries software
//! readback for the owner, or a second socket in --reconnect.
use sophia_9p_client::pipeline::{IoBudget, Pipeline, PipelineLimits, Reply};
use sophia_application_client::{
    Client, File, ResultData as Done,
    protocol::{Body, Event, Input, NO_PIXEL_PATH},
};
use std::{
    io::{self, Write},
    os::{fd::AsFd, unix::net::UnixStream},
    time::{Duration, Instant},
};

fn draw(size: (u32, u32), colour: [u8; 4]) {
    let (width, height) = size;
    assert!((1..=40).contains(&width) && (1..=30).contains(&height));
    let image = vec![colour; (width * height) as usize];
    io::stdout().lock().write_all(image.as_flattened()).unwrap()
}

fn admitted(stream: UnixStream, deadline: Instant) -> Client {
    let limit = deadline.saturating_duration_since(Instant::now());
    let mut pipe = Pipeline::over(stream, PipelineLimits::default(), limit).unwrap();
    let (tag, root) = pipe.attach(b"", b"").unwrap();
    assert!(matches!(pipe.wait(tag, deadline), Ok(Reply::Attach(_))));
    Client::admitted(pipe, root).unwrap()
}

fn main() {
    let reconnect = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--reconnect") => true,
        _ => panic!("unknown test"),
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    let first = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().unwrap());
    let mut c = admitted(first.try_clone().unwrap(), deadline);
    let wait = |c: &mut Client| loop {
        assert!(Instant::now() < deadline);
        c.poll(&mut IoBudget::new(65536)).unwrap();
        if let Some((_, result)) = c.take().unwrap() {
            break result;
        }
        c.wait_for_io(Duration::from_millis(30)).unwrap()
    };
    let read = |c: &mut Client, file| {
        c.read(file).unwrap();
        let Done::Record(record) = wait(c) else {
            panic!("missing record")
        };
        record
    };
    c.open(File::Main).unwrap();
    assert_eq!(wait(&mut c), Done::Opened);
    c.create(1, 32, 24).unwrap();
    assert_eq!(wait(&mut c), Done::Written);
    let Body::Created {
        request: 1, window, ..
    } = read(&mut c, File::Main).body
    else {
        panic!("missing window")
    };
    let events = File::Events(window);
    c.open(events).unwrap();
    assert_eq!(wait(&mut c), Done::Opened);
    if reconnect {
        // Disconnect with the events file open. No Retire and no replay.
        c.cancel();
        first.shutdown(std::net::Shutdown::Both).unwrap();
        let second = UnixStream::from(io::stdout().as_fd().try_clone_to_owned().unwrap());
        let mut c = admitted(second, deadline);
        c.open(File::Main).unwrap();
        assert_eq!(wait(&mut c), Done::Opened);
        c.open(events).unwrap();
        assert_eq!(wait(&mut c), Done::PartialWalk { walked: 1 });
        for request in 1..=2 {
            c.create(request, 32, 24).unwrap();
            assert_eq!(wait(&mut c), Done::Written);
            let reply = read(&mut c, File::Main);
            assert_eq!(reply.serial, request);
            assert_eq!(
                reply.body,
                Body::Refused {
                    request,
                    cause: NO_PIXEL_PATH
                }
            );
        }
        c.cancel();
        return;
    }
    c.open(File::Label(window + 1)).unwrap();
    assert_eq!(wait(&mut c), Done::PartialWalk { walked: 1 });
    c.open(File::Label(window)).unwrap();
    assert_eq!(wait(&mut c), Done::Opened);
    c.label(window, "colour", "DEMO").unwrap();
    assert_eq!(wait(&mut c), Done::Written);
    let mut colour = [0x21, 0x48, 0xa5, 255];
    let mut size = (0, 0);
    let (mut keyboard, mut pointer) = (0, 0);
    loop {
        let record = read(&mut c, events);
        let Body::Event { event, lease, .. } = record.body else {
            panic!("unexpected record")
        };
        match event {
            Event::Configure {
                width,
                height,
                scale: 120,
            } => {
                size = (width, height);
                draw(size, colour);
            }
            Event::Focus { keymap, .. } => {
                keyboard = lease;
                c.open(File::Keymap).unwrap();
                assert_eq!(wait(&mut c), Done::Opened);
                c.pin().unwrap();
                assert_eq!(
                    wait(&mut c),
                    Done::Pinned {
                        generation: keymap,
                        length: 3
                    }
                );
                c.chunk(keymap, 0).unwrap();
                assert_eq!(
                    wait(&mut c),
                    Done::Chunk {
                        generation: keymap,
                        data: b"map".to_vec()
                    }
                );
            }
            Event::Input(Input::Key {
                code: 57,
                down: true,
                repeat: false,
                ..
            }) if lease == keyboard => {
                colour = [0xce, 0x85, 0x17, 255];
                draw(size, colour);
            }
            Event::Input(Input::Enter { .. }) => pointer = lease,
            Event::Input(Input::Button {
                code: 272,
                down: true,
                ..
            }) if lease == pointer => {
                colour = [0x91, 0xbf, 0x38, 255];
                draw(size, colour);
            }
            Event::Input(_) | Event::CloseRequested => {}
            _ => panic!("unexpected colour test event"),
        }
        if event.needs_ack() {
            c.ack(window, record.serial).unwrap();
            assert_eq!(wait(&mut c), Done::Written);
        }
        if event == Event::CloseRequested {
            break;
        }
    }
    c.retire(window).unwrap();
    assert_eq!(wait(&mut c), Done::Written);
    assert_eq!(
        read(&mut c, File::Main).body,
        Body::Retired { window, cause: 1 }
    );
    assert!(matches!(
        read(&mut c, events).body,
        Body::Event {
            event: Event::End { cause: 1 },
            ..
        }
    ));
    io::stdout().flush().unwrap();
}
