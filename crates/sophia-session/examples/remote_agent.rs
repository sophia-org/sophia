//! Diskless guest only. Report a fixture color index and EOF to the guest
//! supervisor, never image bytes. There is no key, input or human prompt.
use sophia_9p_client::{
    client::{Client, ClientError, ClientLimits},
    records::Errno,
};
use sophia_session::operator::{Channel, DesktopAccess, Principal, Statement, run_remote_agent};
use std::{io, os::unix::net::UnixStream, process::ExitCode, thread::sleep, time::Duration};

#[derive(serde::Deserialize)]
struct Pins {
    agent: [u8; 32],
    device: [u8; 32],
    host: [u8; 32],
    expires: u64,
}

fn accepts(human: Option<&Statement>, agent: &Statement) -> bool {
    let Some(pins) = std::fs::read("/usr/share/sophia-guest-agent.json")
        .ok()
        .and_then(|data| serde_json::from_slice::<Pins>(&data).ok())
    else {
        return false;
    };
    agent.credential == 2
        && agent.policy.key == pins.agent
        && agent.policy.expires_unix == pins.expires
        && agent.policy.desktop_access == Some(DesktopAccess::Frames)
        && matches!(agent.policy.principal, Principal::ConfinedAgent(id) if id.get() == 19)
        && matches!(
            agent.channel,
            Channel::Launch {
                principal: 77,
                namespace: 2,
                audience: 9,
                ..
            }
        )
        && human.is_none_or(|h| {
            matches!(h.policy.principal, Principal::HumanDevice(id) if id.get() == 71)
                && h.credential == 1
                && h.policy.key == pins.device
                && h.policy.expires_unix == pins.expires
                && h.lease_ms == 6000
                && matches!(h.channel, Channel::Ssh {host_key_sha256, ..} if host_key_sha256 == pins.host)
        })
}

fn observe(stream: UnixStream) -> io::Result<()> {
    let mut view = Client::over(stream, ClientLimits::default()).map_err(io::Error::other)?;
    let root = view.attach(b"", b"").map_err(io::Error::other)?;
    let mut file = view
        .walk(&root, &[b"frames-v1"])
        .map_err(io::Error::other)?;
    view.open(&mut file, false).map_err(io::Error::other)?;
    let mut previous = 0;
    let mut identity = None;
    loop {
        let header = match view.read(&file, 0, 48) {
            Ok(data) if data.len() == 48 => data,
            Err(ClientError::Remote(Errno(11))) => {
                sleep(Duration::from_millis(5));
                continue;
            }
            Err(ClientError::Io(
                io::ErrorKind::UnexpectedEof
                | io::ErrorKind::BrokenPipe
                | io::ErrorKind::ConnectionReset,
            )) if previous != 0 => {
                rustix::thread::set_name(c"frame-closed")?;
                sleep(Duration::from_millis(300));
                return Ok(());
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
        let serial = word(24);
        if serial == 0
            || serial < previous
            || word(28) != 1280
            || word(32) != 720
            || word(36) != 5120
            || &header[40..44] != b"XR24"
            || word(44) != 0
            || identity.get_or_insert_with(|| header[..24].to_vec()) != &header[..24]
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if serial == previous {
            sleep(Duration::from_millis(10));
            continue;
        }
        let row = view
            .read(&file, u64::from(serial) << 32, 4096)
            .map_err(io::Error::other)?;
        let colors = [0x6f12ceu32, 0x2360de, 0x179954, 0x9136c3, 0xe2a13f];
        let index = colors
            .iter()
            .position(|color| {
                let pixel = (color | 0xff000000).to_le_bytes();
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| **p == pixel)
                    .count()
                    > 100
            })
            .ok_or(io::ErrorKind::InvalidData)?;
        rustix::thread::set_name(
            [c"frame-0", c"frame-1", c"frame-2", c"frame-3", c"frame-4"][index],
        )?;
        previous = serial;
    }
}

fn main() -> ExitCode {
    if run_remote_agent(accepts, observe).is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
