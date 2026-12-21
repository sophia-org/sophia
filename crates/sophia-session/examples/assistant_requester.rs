//! Disposable personal requester. It holds no key and signs nothing: it
//! rebuilds each statement from its own expectations and returns the binding.
#[path = "../tests/support/operator_agent_io.rs"]
mod agent_io;
use agent_io::{bounded, read, receive_stream};
use sophia_factotum::operator::Purpose;
use sophia_protocol::admin_files::{ADMIN_CATALOG_MAX_BYTES, decode_admin_catalog};
use sophia_protocol::{ControlCommand, ControlOwner};
use sophia_runtime::{AdminClient, OperatorProfile};
use sophia_session::operator::*;
use std::io::{Read, Write};
use std::num::NonZeroU64;
use std::os::unix::net::UnixStream;
use std::time::Duration;

const AGENT: u64 = 77;

fn number(wire: &mut UnixStream) -> u64 {
    u64::from_le_bytes(read(wire))
}

fn main() {
    // Every failure is a silent nonzero exit. Nothing here may reach a log.
    std::panic::set_hook(Box::new(|_| {}));
    let mut wire = bounded(UnixStream::connect("/run/sophia-assistant/owner").unwrap());
    let mut stopped = false;
    loop {
        let op = read::<1>(&mut wire);
        let purpose = match op[0] {
            1 | 3 => Purpose::Enroll,
            2 => Purpose::Admit,
            _ => panic!(),
        };
        let lease_ms = number(&mut wire);
        assert_eq!(lease_ms, if purpose == Purpose::Admit { 10_000 } else { 0 });

        // The record as checkpoint.rs encodes it, without the control magic.
        assert_eq!((read(&mut wire), number(&mut wire)), ([2], AGENT));
        let key = read(&mut wire);
        assert_eq!(read(&mut wire), [1]);
        let source = [(); 3].map(|()| number(&mut wire));
        assert_eq!(source, [AGENT, 2, 2]);
        let credential = number(&mut wire);
        match op[0] {
            1 | 3 => assert_eq!(credential, 0),
            2 => assert_ne!(credential, 0),
            _ => unreachable!(),
        }
        let expires_unix = number(&mut wire);
        assert_eq!(read(&mut wire), [2]);
        let consent = match read(&mut wire) {
            [0] => AssistantConsent::AskEveryTime,
            [1] => AssistantConsent::AlwaysAllowWhileUnlocked,
            _ => panic!(),
        };
        assert_eq!(number(&mut wire), 0);
        let count = u32::from_le_bytes(read(&mut wire)) as usize;
        assert!(count <= ADMIN_CATALOG_MAX_BYTES);
        let mut catalog = vec![0; count];
        wire.read_exact(&mut catalog).unwrap();
        let commands = decode_admin_catalog(&catalog).unwrap();
        assert!(matches!(commands.generation, 5 | 6));
        assert_eq!(
            consent == AssistantConsent::AlwaysAllowWhileUnlocked,
            commands.generation == 5 && !stopped
        );
        assert!(
            commands.commands
                == [ControlCommand {
                    owner: ControlOwner::Policy,
                    name: "focus next".into(),
                }]
        );

        let seat = read(&mut wire);
        let session = number(&mut wire);
        let launch = number(&mut wire);
        let attempt = number(&mut wire);
        let lock_epoch = number(&mut wire);
        assert_eq!(
            (number(&mut wire), number(&mut wire)),
            (commands.generation, 0)
        );
        assert!(launch != 0 && attempt != 0);
        let statement = Statement {
            purpose,
            seat,
            session,
            attempt,
            credential: if purpose == Purpose::Enroll {
                attempt
            } else {
                credential
            },
            lock_epoch,
            desktop: Desktop::Personal,
            policy: Policy {
                principal: Principal::ConfinedAgent(NonZeroU64::new(AGENT).unwrap()),
                key,
                expires_unix,
                profile: OperatorProfile::Assistant,
                consent,
                commands: commands.clone(),
                inspection: None,
                window_access: None,
                desktop_access: None,
            },
            channel: Channel::Launch {
                principal: AGENT,
                namespace: 2,
                launch,
                audience: 2,
            },
            lease_ms,
            window: None,
        };
        wire.write_all(&statement.binding().unwrap()).unwrap();
        if purpose == Purpose::Admit {
            let mut copy = receive_stream(&wire, b'C');
            let mut client = AdminClient::over(bounded(copy.try_clone().unwrap())).unwrap();
            assert!(client.commands().unwrap() == commands);
            // The owner stops us with a pending ticket. The library can close
            // its own handle on error, so check the peer on a retained copy.
            let started = std::time::Instant::now();
            if let Ok((_, outcome, _)) = client.invoke(commands.commands[0].clone()) {
                assert!(!outcome.success());
            }
            assert!(started.elapsed() < Duration::from_secs(2));
            copy.set_nonblocking(false).unwrap();
            copy.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            match copy.read(&mut [0; 1]) {
                Ok(0) => (),
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
                _ => panic!(),
            }
            if consent == AssistantConsent::AskEveryTime {
                return;
            }
            stopped = true;
        }
    }
}
