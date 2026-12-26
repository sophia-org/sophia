//! One authenticated 9P client with a registered pixel ring. Also mounted by
//! Session's tests, so nothing here knows which side serves it.
use super::raw;
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
use sophia_linux_peer::ProducerRing;
use sophia_protocol::{shell_files::*, *};
use sophia_runtime::owned_ring_protocol::{
    CAPABILITY, CONTROL_FILE, Event, EventKind, Identity, Offer, Registration,
};
use sophia_runtime::{OwnedCopyImageRequest, OwnedRingGeometry};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

pub const WIDTH: u32 = 1920;
pub const SLOTS: usize = 2;
pub const WAIT: Duration = Duration::from_secs(10);
/// `raw::Peer` owns fids 1 to 5, and 10 is the authentication fid.
const CONTROL: u32 = 7;
const PIXEL_OFFSET: usize = 4096;

/// Opaque pixels that depend on the frame and on the pixel's place, so a
/// stale, shifted or torn frame differs from the expected one.
pub fn paint(frame: u64, bytes: &mut [u8]) {
    let (pixels, rest) = bytes.as_chunks_mut::<4>();
    assert!(rest.is_empty());
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let mixed = (frame << 32 | index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        *pixel = ((mixed ^ mixed >> 29) as u32 | 0xff00_0000).to_le_bytes();
    }
}

/// Compares every byte of an accepted frame with an independent drawing of it.
pub fn check_pixels(frame: u64, height: u32, bytes: &[u8]) -> Result<(), String> {
    let mut expected = vec![0; WIDTH as usize * height as usize * 4];
    paint(frame, &mut expected);
    if bytes == expected {
        return Ok(());
    }
    let at = bytes.iter().zip(&expected).position(|(a, b)| a != b);
    Err(format!(
        "frame {frame}: {} bytes, expected {}, first difference at {at:?}",
        bytes.len(),
        expected.len()
    ))
}

pub struct RingClient {
    pub peer: raw::Peer,
    // Closing the image channel ends the ring.
    image: OwnedFd,
    ring: ProducerRing,
    geometry: OwnedRingGeometry,
    identity: Identity,
}

impl RingClient {
    /// `capabilities` are the role's, besides content and the pixel ring.
    pub fn connect(path: &Path, grant: ContentGrant, capabilities: u64, height: u32) -> Self {
        let epoch = grant.connection_epoch;
        let identity = Identity {
            grant,
            channel: epoch,
            ring: 1,
            generation: 1,
        };
        let mut peer = raw::Peer::connect(path);
        peer.set_revision(10);
        let version = [
            65_536u32.to_le_bytes().as_slice(),
            &8u16.to_le_bytes(),
            b"9P2000.L",
        ]
        .concat();
        assert_eq!(peer.rpc(100, &version).unwrap().0, 101);
        let auth = [
            10u32.to_le_bytes().as_slice(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(peer.rpc(102, &auth).unwrap().0, 103);
        let attach = [
            1u32.to_le_bytes().as_slice(),
            &10u32.to_le_bytes(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(peer.rpc(104, &attach).unwrap().0, 105);
        peer.open(2, b"events", 0);
        peer.open(3, b"submit", 1);
        peer.open(4, b"ack", 1);
        let negotiate = encode_shell_file_negotiate(
            ShellFileHeader {
                kind: ShellFileKind::Negotiate,
                connection_epoch: epoch,
                submission_id: 1,
                sequence: 0,
            },
            ShellV1ClientHello {
                minimum_revision: 10,
                maximum_revision: 10,
                required_capabilities: capabilities
                    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                    | CAPABILITY,
            },
        )
        .unwrap();
        peer.submit_acknowledged(&negotiate, 1);
        let negotiated = event(&mut peer);
        decode_shell_file_negotiated(&negotiated).unwrap();

        let image = rustix::net::socket_with(
            rustix::net::AddressFamily::UNIX,
            rustix::net::SocketType::SEQPACKET,
            rustix::net::SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        let endpoint = path.with_file_name(sophia_runtime::image_channel::IMAGE_ENDPOINT_BASENAME);
        rustix::net::connect(
            &image,
            &rustix::net::SocketAddrUnix::new(&endpoint).unwrap(),
        )
        .unwrap();
        let hello = ShellImagePacket::Hello {
            connection_epoch: epoch,
            channel_generation: epoch,
        }
        .encode()
        .unwrap();
        rustix::net::send(&image, &hello, SendFlags::NOSIGNAL).unwrap();
        let ready = event(&mut peer);
        let record =
            decode_shell_file_record_at_revision(&ready, ShellFileClass::Event, 10).unwrap();
        assert_eq!(record.header.kind, ShellFileKind::ChannelReady);

        let registration = Registration {
            identity,
            slots: SLOTS,
            pixels: WIDTH as usize * height as usize * 4,
        };
        let geometry = registration.geometry().unwrap();
        peer.open(CONTROL, CONTROL_FILE, 1);
        assert_eq!(peer.write(CONTROL, &registration.encode()).0, 119);
        ring_event(&mut peer, identity, EventKind::RingAdmitted);
        let ring = ProducerRing::create(geometry.source_bytes()).unwrap();
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let rights = [ring.source_fd()];
        assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
        rustix::net::sendmsg(
            &image,
            &[std::io::IoSlice::new(&registration.source_packet())],
            &mut control,
            SendFlags::NOSIGNAL,
        )
        .unwrap();
        ring_event(&mut peer, identity, EventKind::RingReady);
        Self {
            peer,
            image,
            ring,
            geometry,
            identity,
        }
    }

    /// Fills the slot under generation word `written`, then offers it.
    pub fn offer(
        &mut self,
        request: OwnedCopyImageRequest,
        written: u64,
        fill: impl FnOnce(&mut [u8]),
    ) {
        let offer = request.slot.offer;
        let start = request.slot.slot * self.geometry.slot_extent();
        let bytes = &mut self.ring.bytes_mut()[start..start + self.geometry.slot_extent()];
        bytes[..8].copy_from_slice(&written.to_le_bytes());
        fill(&mut bytes[PIXEL_OFFSET..][..self.geometry.pixel_bytes()]);
        let record = Offer {
            identity: self.identity,
            request,
        }
        .encode();
        let deadline = Instant::now() + WAIT;
        // EAGAIN: Session has not taken the previous offer yet.
        loop {
            match self.peer.write(CONTROL, &record) {
                (119, _) => break,
                (7, error) => assert_eq!(error, 11u32.to_le_bytes(), "offer {offer}"),
                reply => panic!("offer {offer}: {reply:?}"),
            }
            assert!(Instant::now() < deadline, "offer {offer} was never taken");
            std::thread::yield_now();
        }
    }

    /// The bare stream, and the channel that keeps the ring registered.
    #[allow(dead_code)] // Only Session's tests misuse the stream.
    pub fn into_stream(self) -> (UnixStream, OwnedFd) {
        (self.peer.into_stream(), self.image)
    }

    /// The next journal record, acknowledged.
    pub fn event(&mut self) -> Vec<u8> {
        event(&mut self.peer)
    }
}

/// Skips announcements of new objects; no client here reads them again.
fn event(peer: &mut raw::Peer) -> Vec<u8> {
    loop {
        let bytes = peer.next_event();
        if let Some(event) = Event::decode(&bytes) {
            acknowledge(peer, event.identity.grant.connection_epoch, event.sequence);
            return bytes;
        }
        let header = decode_shell_file_record_at_revision(&bytes, ShellFileClass::Event, 10)
            .unwrap()
            .header;
        acknowledge(peer, header.connection_epoch, header.sequence);
        if header.kind != ShellFileKind::ObjectPublished {
            return bytes;
        }
    }
}

fn acknowledge(peer: &mut raw::Peer, connection_epoch: u64, sequence: u64) {
    let ack = encode_shell_file_ack(ShellFileAck {
        connection_epoch,
        sequence,
    })
    .unwrap();
    assert_eq!(peer.write(4, &ack).0, 119);
}

fn ring_event(peer: &mut raw::Peer, identity: Identity, kind: EventKind) {
    let event = Event::decode(&event(peer)).unwrap();
    assert_eq!((event.kind, event.identity), (kind, identity));
}
