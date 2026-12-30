//! Opt-in Linux ST1 bar producer for shell revision 18. The caller supplies
//! one role path and equal epochs. One full image can be in flight at a time.
//! Ordinary records reuse the revision 8 subset. Only explicit retained mode
//! adds base SFT record layouts. Neither mode permits fallback.
//!
//! Use a dedicated thread for these blocking operations. A failed operation
//! consumes the owner and closes both sockets. Draw returns source custody.
//! With experimental-panel-pull, PullPanel instead uses a single inherited
//! launch source and exact private revision 19 with no stream.
//! Collect confirms all destination returns. Neither proves presentation.
use sophia_9p_records::Fid;
use sophia_shell_protocol::{shell_files::*, *};
use std::{
    io::Write,
    os::unix::net::UnixStream,
    path::Path,
    time::{Duration, Instant},
};
mod frames;
use sophia_shell_protocol::pixel_records::Binding;
fn panel_binding(profile: Profile, grant: ContentGrant) -> Binding {
    Binding {
        prefix: profile.prefix,
        grant,
        channel: grant.connection_epoch,
        allocation: ALLOCATION,
        output: OUTPUT,
        width: WIDTH,
        height: HEIGHT,
    }
}

mod wire;
use wire::Wire;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(5);
#[derive(Clone, Copy, PartialEq, Eq)]
struct Profile {
    revision: u16,
    required: u64,
    prefix: [u8; 3],
    file: &'static [u8],
}

const ST1: Profile = Profile {
    revision: 18,
    required: 0x0800_0781,
    prefix: *b"ST1",
    file: b"pixel-transfer-v1",
};

#[cfg(feature = "experimental-panel-pull")]
const SP1: Profile = Profile {
    revision: 19,
    required: 0x1000_0781,
    prefix: *b"SP1",
    file: b"pixel-pull-v1",
};

/// Each carrier has two exact profiles.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Retire each upload immediately.
    Transfers,
    /// Present two retained scenes and retire only the predecessor.
    RetainedPair,
}

impl Mode {
    fn hello(self, profile: Profile) -> ShellV1ClientHello {
        let mut hello = ShellV1ClientHello {
            minimum_revision: profile.revision,
            maximum_revision: profile.revision,
            required_capabilities: profile.required,
        };
        if self == Self::RetainedPair {
            hello.required_capabilities |= SHELL_FRAME_CAPABILITY;
        }
        hello
    }
    fn check_return(self, grant: ContentGrant, n: u64, retired: u64, bytes: &[u8]) -> Result<()> {
        let id = match self {
            Self::Transfers => n + 2,
            Self::RetainedPair => 6,
        };
        let expected = transaction(
            id,
            ShellContentRecord::ResourceReleased(ContentResourceReleased {
                grant,
                resource: resource(n),
                reason: 0,
            }),
        );
        check(
            n <= retired && decode_shell_file_resource_released(bytes).map_err(codec)? == expected,
            "unexpected resource return",
        )
    }
}
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 24;
/// One tightly packed 1920 by 24 image.
pub const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;
const OUTPUT: ContentOutputId = ContentOutputId {
    id: 1,
    generation: 1,
};
const ALLOCATION: ContentAllocationId = ContentAllocationId {
    id: 1,
    generation: 1,
};

fn check(ok: bool, why: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(why.into()) }
}
fn codec(e: impl std::fmt::Debug) -> String {
    format!("panel shell codec: {e:?}")
}
fn resource(id: u64) -> ContentResourceId {
    ContentResourceId { id, generation: 1 }
}
fn header(epoch: u64, submission_id: u64, kind: ShellFileKind) -> ShellFileHeader {
    ShellFileHeader {
        kind,
        connection_epoch: epoch,
        submission_id,
        sequence: 0,
    }
}
fn transaction(id: u64, record: ShellContentRecord) -> ShellFileTransactionRecord {
    ShellFileTransactionRecord {
        transaction: TransactionId::from_raw(1_000_000 + id),
        record,
    }
}

#[derive(Clone, Copy)]
enum Expect {
    Submitted(ShellFileHeader),
    Welcome(Mode),
    Frame(frames::Notice),
    Allocation,
    Request(u64),
    Status(u64),
    Release(u64),
    Returns,
}

impl Expect {
    // Only frame requests and their notices use the base SFT layout.
    // In particular, ST1 negotiation itself always uses the ordinary codec.
    fn layout(self) -> u16 {
        match self {
            Self::Frame(_)
            | Self::Submitted(ShellFileHeader {
                kind:
                    ShellFileKind::FrameStreamOpen
                    | ShellFileKind::FrameCommit
                    | ShellFileKind::FrameStreamClose,
                ..
            }) => SHELL_FRAME_REVISION,
            _ => 8,
        }
    }

    fn verify(self, profile: Profile, grant: ContentGrant, sequence: u64, b: &[u8]) -> Result<()> {
        let e = grant.connection_epoch;
        let frame = |n| panel_binding(profile, grant).frame(n, resource(n));
        let ok = match self {
            Self::Submitted(h) => {
                decode_shell_file_submitted_at_revision(b, self.layout()).map_err(codec)?
                    == ShellFileSubmitted {
                        submission_id: h.submission_id,
                        candidate_kind: h.kind,
                    }
            }
            Self::Frame(notice) => notice.matches(grant, b)?,
            Self::Welcome(mode) => {
                let w = decode_shell_file_negotiated(b).map_err(codec)?.welcome;
                (w.connection_epoch, w.selected_revision, w.capabilities)
                    == (
                        e,
                        profile.revision,
                        mode.hello(profile).required_capabilities | 2,
                    )
            }
            Self::Allocation => {
                let a = decode_shell_file_allocation_result(b).map_err(codec)?;
                let ShellContentRecord::AllocationResult(r) = a.record else {
                    return Err("allocation".into());
                };
                a.transaction.raw() == 1_000_002
                    && r.grant == grant
                    && r.allocation_request_id == 1
                    && (r.status, r.reason) == (1, 0)
                    && r.output == OUTPUT
                    && r.allocation == ALLOCATION
                    && r.pixel
                        == ContentPixelRect {
                            x: 0,
                            y: 0,
                            width: WIDTH,
                            height: HEIGHT,
                        }
                    && (r.scale_generation, r.scale_numerator, r.scale_denominator) == (1, 1, 1)
            }
            Self::Request(n) => b == frame(n).request(sequence),
            Self::Status(n) => frame(n).accepted(sequence, b).map_err(codec)?,
            Self::Release(n) => b == frame(n).release(sequence),
            Self::Returns => false,
        };
        check(ok, "unexpected panel event or identity")
    }
}

struct Journal {
    profile: Profile,
    wire: Wire,
    grant: ContentGrant,
    sequence: u64,
    mode: Mode,
    drawn: u64,
    retired: u64,
    returned: u64,
}

impl Journal {
    fn expect(&mut self, expected: Expect) -> Result<()> {
        let epoch = self.grant.connection_epoch;
        loop {
            let bytes = self.wire.next(self.profile)?;
            self.sequence += 1;
            let kind = if bytes.starts_with(&self.profile.prefix) {
                None
            } else {
                let h = decode_shell_file_record_at_revision(
                    &bytes,
                    ShellFileClass::Event,
                    expected.layout(),
                )
                .map_err(codec)?
                .header;
                check(
                    (h.connection_epoch, h.sequence) == (epoch, self.sequence),
                    "event identity",
                )?;
                Some(h.kind)
            };
            let done = match kind {
                Some(ShellFileKind::ObjectPublished) => {
                    decode_shell_file_object_published(&bytes).map_err(codec)?;
                    false
                }
                Some(ShellFileKind::ResourceReleased) => {
                    let n = self.returned + 1;
                    self.mode
                        .check_return(self.grant, n, self.retired, &bytes)?;
                    self.returned = n;
                    matches!(expected, Expect::Returns) && self.retired == n
                }
                _ => {
                    expected.verify(self.profile, self.grant, self.sequence, &bytes)?;
                    true
                }
            };
            self.wire.acknowledge(epoch, self.sequence)?;
            if done {
                return Ok(());
            }
        }
    }

    fn submit(&mut self, h: ShellFileHeader, body: Vec<u8>) -> Result<()> {
        let tx = self.wire.stage(h, &body)?;
        self.expect(Expect::Submitted(h))?;
        self.wire.clear(tx)
    }
}

/// Drop to cancel. An incomplete operation cannot be resumed or replayed.
pub struct Panel {
    journal: Journal,
    control: Fid,
    stream: Option<UnixStream>,
}

impl Panel {
    /// The caller supplies a trusted test role path and equal connection and grant epochs.
    pub fn connect(path: &Path, epoch: u64) -> Result<Self> {
        Self::connect_with_mode(path, epoch, Mode::Transfers)
    }

    /// Select a single profile before authentication. A mismatch closes the connection.
    pub fn connect_with_mode(path: &Path, epoch: u64, mode: Mode) -> Result<Self> {
        Self::open(path, epoch, mode, ST1, None)
    }

    fn open(
        path: &Path,
        epoch: u64,
        mode: Mode,
        profile: Profile,
        verified: Option<UnixStream>,
    ) -> Result<Self> {
        check(
            path.is_absolute() && path.file_name().is_some() && epoch != 0,
            "role path or epoch",
        )?;
        let grant = ContentGrant {
            connection_epoch: epoch,
            content_grant_epoch: epoch,
        };
        let protected = verified.is_some();
        let mut journal = Journal {
            profile,
            wire: Wire::connect(path, verified)?,
            grant,
            sequence: 0,
            mode,
            drawn: 0,
            retired: 0,
            returned: 0,
        };
        let h = header(epoch, 1, ShellFileKind::Negotiate);
        journal.submit(
            h,
            encode_shell_file_negotiate(h, mode.hello(profile)).map_err(codec)?,
        )?;
        journal.expect(Expect::Welcome(mode))?;
        if !protected {
            journal.wire.check_peer()?;
        }
        let stream = if profile == ST1 {
            Some(journal.wire.stream(path)?)
        } else {
            None
        };
        let h = header(epoch, 2, ShellFileKind::AllocationRequest);
        let request = ContentAllocationRequest {
            grant,
            output: OUTPUT,
            allocation_request_id: 1,
            operation: 1,
            role: 1,
            edge: 1,
            prior: Default::default(),
            parent: Default::default(),
            parent_presentation_epoch: 0,
            anchor_parent_rect: Default::default(),
            desired_width: WIDTH,
            desired_height: HEIGHT,
            margins: Default::default(),
        };
        journal.submit(
            h,
            encode_shell_file_allocation_request(
                h,
                transaction(2, ShellContentRecord::AllocationRequest(request)),
            )
            .map_err(codec)?,
        )?;
        journal.expect(Expect::Allocation)?;
        let control = journal.wire.control(profile.file)?;
        check(
            journal.wire.discover(control)? == panel_binding(profile, grant).discovery(1),
            "discovery",
        )?;
        Ok(Self {
            journal,
            control,
            stream,
        })
    }

    /// Wait for source release, then either submit retirement or present the retained scene.
    /// The destination may still have a reader.
    pub fn draw(self, pixels: &[u8]) -> Result<Self> {
        check(pixels.len() == FRAME_BYTES, "frame length")?;
        self.submit_picture(Some(pixels))
    }

    fn submit_picture(mut self, pixels: Option<&[u8]>) -> Result<Self> {
        let j = &mut self.journal;
        let epoch = j.grant.connection_epoch;
        let n = j.drawn + 1;
        check(
            j.mode != Mode::RetainedPair || n <= 2,
            "two retained frames only",
        )?;
        check(n <= u32::MAX as u64, "frame limit")?;
        j.wire.until = Instant::now() + WAIT;
        let frame = panel_binding(j.profile, j.grant).frame(n, resource(n));
        j.wire.write(self.control, &frame.offer(1))?;
        j.expect(Expect::Request(n))?;
        match (&mut self.stream, pixels) {
            (Some(stream), Some(bytes)) => send(stream, n, bytes, j.wire.until)?,
            (None, None) => {} // SP1Q confirms the exact extent. Session pulls it.
            _ => return Err("wrong pixel carrier".into()),
        }
        j.expect(Expect::Status(n))?;
        j.expect(Expect::Release(n))?;
        j.drawn = n;
        if j.mode == Mode::RetainedPair {
            j.present(n)?;
            return Ok(self);
        }
        let h = header(epoch, n + 2, ShellFileKind::ResourceRetire);
        let retire = ShellContentRecord::ResourceRetire(ContentResourceRetire {
            grant: j.grant,
            resource: resource(n),
        });
        j.submit(
            h,
            encode_shell_file_resource_retire(h, &transaction(n + 2, retire)).map_err(codec)?,
        )?;
        j.retired = n;
        Ok(self)
    }

    /// Wait for all retirements. In retained mode the second image stays live until drop.
    pub fn collect(mut self) -> Result<Self> {
        let j = &mut self.journal;
        j.wire.until = Instant::now() + WAIT;
        check(
            j.mode != Mode::RetainedPair || j.drawn == 2,
            "incomplete retained pair",
        )?;
        if j.returned < j.retired {
            j.expect(Expect::Returns)?;
        }
        check(j.wire.batch_finished(), "trailing event after final return")?;
        Ok(self)
    }
}

/// Private revision 19 test peer. The launcher supplies a dedicated source
/// and authenticates its association with this role. Never fork or pass it on.
#[cfg(feature = "experimental-panel-pull")]
pub struct PullPanel {
    panel: Panel,
    source: sophia_image_producer::PullSource,
    _pins: Option<[std::os::fd::OwnedFd; 2]>,
}

#[cfg(feature = "experimental-panel-pull")]
impl PullPanel {
    pub fn connect(path: &Path, epoch: u64, mode: Mode, fd: i32) -> Result<Self> {
        const _: () = assert!(sophia_image_producer::PullSource::BYTES == FRAME_BYTES);
        let source = sophia_image_producer::PullSource::inherited(fd)?;
        let panel = Panel::open(path, epoch, mode, SP1, None)?;
        Ok(Self {
            panel,
            source,
            _pins: None,
        })
    }

    /// Private guest fixture. The launch relay stays open and silent through exit.
    #[cfg(target_arch = "x86_64")]
    #[doc(hidden)]
    pub fn connect_protected(
        path: &Path,
        epoch: u64,
        mode: Mode,
        fd: i32,
        relay: i32,
    ) -> Result<Self> {
        use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
        use sophia_image_producer::PullSource;
        use std::os::fd::AsFd;
        check(
            path.is_absolute() && epoch != 0 && relay >= 3 && relay != fd,
            "protected launch",
        )?;
        let source = PullSource::inherited(fd)?;
        let role = net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
            None,
        )?;
        net::connect(&role, &SocketAddrUnix::new(path)?)?;
        let pins =
            PullSource::session_pins(role.as_fd(), relay, rustix::process::geteuid().as_raw())?;

        let panel = Panel::open(path, epoch, mode, SP1, Some(UnixStream::from(role)))?;
        Ok(Self {
            panel,
            source,
            _pins: Some(pins),
        })
    }

    /// Consuming self prevents reuse before both successful status and SP1R.
    pub fn draw(mut self, pixel: impl FnMut(usize) -> [u8; 4]) -> Result<Self> {
        self.source.paint(pixel);
        self.panel = self.panel.submit_picture(None)?;
        Ok(self)
    }

    pub fn collect(mut self) -> Result<Self> {
        self.panel = self.panel.collect()?;
        Ok(self)
    }
}

fn send(stream: &mut UnixStream, n: u64, pixels: &[u8], until: Instant) -> Result<()> {
    for mut data in [
        &n.to_le_bytes()[..],
        &(FRAME_BYTES as u64).to_le_bytes(),
        pixels,
    ] {
        while !data.is_empty() {
            let left = until
                .checked_duration_since(Instant::now())
                .ok_or("stream deadline")?;
            stream.set_write_timeout(Some(left))?;
            let sent = stream.write(data)?;
            check(sent > 0, "short transfer")?;
            data = &data[sent..];
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/support/private_panel.rs"]
mod tests;
