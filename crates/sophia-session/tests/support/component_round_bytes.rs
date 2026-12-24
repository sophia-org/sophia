//! t107: input bytes per owner round. One component keeps its socket full
//! while its neighbor sends one small request a round.
use super::component_files::Harness;
use super::raw_files;
use std::io::{ErrorKind, Read, Write};

const ROUNDS: usize = 64;
const BUDGET: usize = 65536;
const PAYLOAD: usize = 16384;
/// Four writes are a little more than one round may read.
const WINDOW: usize = 4;

fn request(kind: u8, tag: u16, body: &[&[u8]]) -> Vec<u8> {
    let body = body.concat();
    let mut frame = ((7 + body.len()) as u32).to_le_bytes().to_vec();
    frame.push(kind);
    frame.extend(tag.to_le_bytes());
    frame.extend(body);
    frame
}

#[test]
fn a_component_with_a_full_socket_keeps_its_byte_budget_and_its_neighbors_turn() {
    let mut h = Harness::new();
    let bar = h.owner.reserve_attempt(0).unwrap();
    let mut busy = raw_files::connect(&mut h, bar, false);
    let menu = h.owner.reserve_attempt(1).unwrap();
    let neighbor = raw_files::connect(&mut h, menu, true);
    raw_files::drive(
        &mut h,
        bar,
        &mut busy,
        |peer| peer.open(5, b"transaction", 2),
        |_| {},
    );
    let (mut busy, mut neighbor) = (busy.into_stream(), neighbor.into_stream());

    // The start of one unfinished record. Repeating a staged range is valid.
    let mut payload = vec![0; PAYLOAD];
    payload[..4].copy_from_slice(&(BUDGET as u32).to_le_bytes());
    let mut tag = 1000;
    let mut write = |stream: &mut std::os::unix::net::UnixStream| {
        tag = if tag == 1000 + WINDOW as u16 {
            1001
        } else {
            tag + 1
        };
        let frame = request(
            118,
            tag,
            &[
                &5u32.to_le_bytes(),
                &0u64.to_le_bytes(),
                &(PAYLOAD as u32).to_le_bytes(),
                &payload,
            ],
        );
        stream.set_nonblocking(false).unwrap();
        stream.write_all(&frame).unwrap();
        frame.len()
    };
    let mut frame = 0;
    for _ in 0..WINDOW {
        frame = write(&mut busy);
    }
    assert!(WINDOW * frame > BUDGET);

    let (mut completed, mut replies) = (0, Vec::new());
    for round in 1..=ROUNDS {
        // Tgetattr on the root.
        neighbor
            .write_all(&request(
                24,
                2000,
                &[&1u32.to_le_bytes(), &0x7ffu64.to_le_bytes()],
            ))
            .unwrap();
        assert!(h.owner.turn_connected().iter().all(Option::is_none));

        neighbor.set_nonblocking(true).unwrap();
        let mut answer = [0; 512];
        let count = neighbor
            .read(&mut answer)
            .expect("the neighbor waited for a busy component");
        neighbor.set_nonblocking(false).unwrap();
        assert_eq!(
            u32::from_le_bytes(answer[..4].try_into().unwrap()),
            count as u32
        );
        assert_eq!(answer[4], 25);

        busy.set_nonblocking(true).unwrap();
        let mut bytes = [0; 512];
        loop {
            match busy.read(&mut bytes) {
                Ok(0) => panic!("busy component disconnected"),
                Ok(count) => replies.extend_from_slice(&bytes[..count]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => panic!("{error}"),
            }
        }
        // Each Rwrite is 11 bytes.
        let answered = replies.len() / 11;
        assert_eq!(replies.len() % 11, 0);
        assert!(replies.chunks(11).all(|reply| reply[4] == 119));
        replies.clear();
        assert!(answered > 0, "a busy component must also progress");
        completed += answered;
        // A round may finish a write whose first bytes an earlier round read,
        // so the budget holds for bytes read, not for the writes it answers.
        assert!(completed * frame <= round * BUDGET, "round {round}");
        for _ in 0..answered {
            write(&mut busy);
        }
    }
    h.owner.close(bar).unwrap();
    h.owner.close(menu).unwrap();
    assert!(h.owner.collect().quiescent());
}
