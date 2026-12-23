//! Only namespace root sees the throwaway key. The reader and signer use
//! separate socket pairs and share no handles in the installed login.
#![cfg(test)]
use super::*;
use crate::operator::remote::registered::tests::{agent, human, pins};
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use std::{os::unix::fs::DirBuilderExt, thread};

fn operation(resume: bool, key: [u8; 32]) -> (Intent, Fresh) {
    let mut intent = pins();
    intent.resume = resume;
    intent.selection.agent.as_mut().unwrap().key = key;
    let mut statement = agent();
    statement.policy.key = key;
    if !resume {
        statement.purpose = Purpose::Enroll;
        statement.attempt = 2;
        statement.lock_epoch = 0;
        statement.lease_ms = 0;
    }
    let fresh = intent
        .facts(resume.then(human).as_ref(), &statement)
        .unwrap();
    (intent, fresh)
}

#[test]
fn remote_pair_waits_for_the_owner_and_accepts_only_the_reviewed_stream() {
    for (resume, tag) in [
        (false, None),
        (false, Some(b'F')),
        (true, None),
        (true, Some(b'I')),
        (true, Some(b'F')),
    ] {
        let (intent, fresh) = operation(resume, agent().policy.key);
        let digest = intent.rebuild(&fresh).unwrap().digest().unwrap();
        let (mut server, client) = UnixStream::pair().unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let reader = thread::spawn(move || {
            serve_agent(
                client,
                |h, a| h.is_some() == resume && a.policy.key == agent().policy.key,
                |mut frames| {
                    assert!(resume && tag == Some(b'F'));
                    let mut b = [0];
                    frames.read_exact(&mut b)?;
                    assert_eq!(b, [77]);
                    Ok(())
                },
            )
        });
        let json = serde_json::to_vec(&Offer { intent, fresh }).unwrap();
        server
            .write_all(&(json.len() as u32).to_le_bytes())
            .unwrap();
        server.write_all(&json).unwrap();
        let mut replied = [0; 32];
        server.read_exact(&mut replied).unwrap();
        assert_eq!(replied, digest);
        // Digest acceptance precedes verification and presentation.
        thread::sleep(Duration::from_millis(20));
        assert!(!reader.is_finished());
        if let Some(tag) = tag {
            let (mut local, remote) = UnixStream::pair().unwrap();
            local.write_all(&[77]).unwrap();
            send_files(&server, &[tag], &[remote.as_fd()]).unwrap();
        }
        drop(server);
        assert_eq!(
            reader.join().unwrap().is_ok(),
            if resume {
                tag == Some(b'F')
            } else {
                tag.is_none()
            }
        );
    }
}

#[test]
fn remote_pair_signer_is_bound_to_a_single_launcher_selection() {
    crate::live_session::tests::checkpoint_process(
        "::remote_pair_signer_child",
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "spawned by remote_pair_signer_is_bound_to_a_single_launcher_selection"]
fn remote_pair_signer_child() {
    assert!(process::getuid().is_root());
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create("keys")
        .unwrap();
    let keys = File::open("keys").unwrap();
    AssistantKey::provision(&keys).unwrap();
    for fault in ["key", "mode", "fresh", "digest", "agent", "enroll", "admit"] {
        let signer = AssistantKey::load(&keys).unwrap();
        let key = signer.public_key();
        let resume = fault != "enroll";
        let (mut intent, fresh) = operation(resume, key);
        let expected = intent.rebuild(&fresh).unwrap().digest().unwrap();
        let (socket, child) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        let end = Instant::now() + Duration::from_secs(3);
        let worker = thread::spawn(move || signer.serve_remote(child, end));
        if fault == "key" {
            intent.selection.agent.as_mut().unwrap().key[0] ^= 1;
            assert!(register(&socket, intent, end).is_err());
        } else {
            register(&socket, intent, end).unwrap();
            control::send(
                &socket,
                if resume && fault != "mode" {
                    b"A"
                } else {
                    b"E"
                },
            )
            .unwrap();
            let nonce = [7; 32];
            if fault == "digest" || fault == "fresh" {
                let mut req = Request {
                    fresh,
                    expected,
                    nonce,
                };
                if fault == "fresh" {
                    let mut changed = agent();
                    changed.policy.key = key;
                    changed.channel = intent.selection.agent.unwrap().channel(9);
                    req.fresh = intent.facts(Some(&human()), &changed).unwrap();
                } else {
                    req.expected[0] ^= 1;
                }
                control::send(&socket, &serde_json::to_vec(&req).unwrap()).unwrap();
            } else if fault != "mode" {
                let (owner, client) = UnixStream::pair().unwrap();
                let reader = thread::spawn(move || {
                    serve_agent(
                        client,
                        |_, _| fault != "agent",
                        |_| panic!("no stream sent"),
                    )
                });
                let copy = socket.try_clone().unwrap();
                let proof = intent.proof(copy, &owner, fresh, nonce, end);
                if fault == "agent" {
                    assert!(proof.is_err());
                } else {
                    let purpose = if resume {
                        Purpose::Admit
                    } else {
                        Purpose::Enroll
                    };
                    let reference = AssistantKey::load(&keys)
                        .unwrap()
                        .sign(purpose, expected, nonce)
                        .unwrap();
                    assert!(proof.unwrap().as_bytes() == reference.as_bytes());
                }
                drop(owner);
                assert_eq!(reader.join().unwrap().is_ok(), !resume);
            }
        }
        let signed = matches!(fault, "enroll" | "admit");
        if fault == "agent" {
            drop(socket);
        } else {
            control::wait(&socket, Some(end), None).unwrap();
            // No second request or unconsumed signature after a refusal.
            assert_eq!(
                sophia_linux_peer::recv_plain(socket.as_fd(), &mut [0; MAX_PROOF_BYTES], false)
                    .unwrap(),
                0
            );
            assert!(control::send(&socket, b"A").is_err());
        }
        assert_eq!(worker.join().unwrap().is_ok(), signed, "{fault}");
    }
}
