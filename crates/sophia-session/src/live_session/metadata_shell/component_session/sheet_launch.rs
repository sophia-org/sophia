//! Choose the private bar before reserving a process. Ordinary recovery uses
//! the original component plan and its unchanged lean-frame options.
use super::*;
use sophia_engine::HeadlessOutput;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Both values come from the desktop build. The environment of the
/// running session cannot select an executable or a verifier.
struct Release {
    file: &'static str,
    digest: [u8; 32],
}
fn reviewed_release(file: &'static str, hex: &str) -> Option<Release> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut digest = [0u8; 32];
    for (dst, pair) in digest.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        *dst = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(Release { file, digest })
}

fn installed() -> Option<Release> {
    reviewed_release(
        option_env!("SOPHIA_PANEL_PROGRAM_NAME")?,
        option_env!("SOPHIA_PANEL_PROGRAM_SHA256")?,
    )
}

fn connect_owner() -> std::io::Result<UnixStream> {
    use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    use sophia_linux_peer::byte_stream;
    use std::os::fd::AsFd;
    let socket = net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    byte_stream::restrict(socket.as_fd())?;
    net::connect(
        &socket,
        &SocketAddrUnix::new("/run/sophia-panel/owner.sock")?,
    )?;
    byte_stream::verify(socket.as_fd())?;
    if !net::sockopt::socket_peercred(&socket)?.uid.is_root() {
        return Err(std::io::Error::other("panel owner must be root"));
    }
    Ok(UnixStream::from(socket))
}

// Bind the authenticated role and the supervisor's actual namespace peer to
// this connection before the renderer is allowed to register any bytes.
pub(super) fn identify(
    verifier: &UnixStream,
    key: ComponentConnectionKey,
    peer: (u64, u64),
    render: (u32, u32),
) -> Result<()> {
    use rustix::net::{SendFlags, send};
    let fields = [
        peer.0,
        peer.1,
        key.grant.connection_epoch,
        key.grant.content_grant_epoch,
        u64::from(render.0),
        u64::from(render.1),
    ];
    let mut header = [0u8; 52];
    header[..4].copy_from_slice(b"SES1");
    for (word, value) in header[4..].as_chunks_mut::<8>().0.iter_mut().zip(fields) {
        word.copy_from_slice(&value.to_le_bytes());
    }
    if send(verifier, &header, SendFlags::DONTWAIT | SendFlags::NOSIGNAL) != Ok(header.len()) {
        return Err("panel owner registration failed".into());
    }
    Ok(())
}

// A failed reservation also spends this process's launch. The renderer has
// a separate claim that must precede its own memory reservation.
static CLAIMED: AtomicBool = AtomicBool::new(false);

enum Stage {
    Candidate(PathBuf),
    Launching(HeadlessOutput),
    Started(ComponentConnectionKey, HeadlessOutput),
}

struct Selection {
    slot: usize,
    // The trusted caller must already own this exclusive login channel.
    verifier: UnixStream,
    stage: Stage,
}

pub(super) struct Startup {
    selected: Option<Selection>,
    lean: bool,
    output: Option<HeadlessOutput>,
}

fn record(slot: usize, cause: &'static str) {
    crate::session_println!("sophia_panel_sheet schema=1 status=launch slot={slot} cause={cause}");
}

impl Startup {
    pub(super) fn configured(
        roles: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
    ) -> Self {
        let release = if cfg!(feature = "native-pixel-pull") {
            None
        } else {
            installed()
        };
        let owner = release.as_ref().and_then(|_| {
            connect_owner()
                .map_err(|_| {
                    if let Some(slot) = roles.iter().position(|r| r.role == ShellComponentRole::Bar)
                    {
                        record(slot, "owner");
                    }
                })
                .ok()
        });
        Self::select(
            roles,
            policy,
            release,
            owner,
            crate::namespace_launch::reviewed_programs::ReviewedPrograms::panel,
        )
    }

    fn select(
        roles: &[ShellComponentConfig],
        policy: ShellContentAdmissionPolicy,
        release: Option<Release>,
        owner: Option<UnixStream>,
        check: impl FnOnce(&Path, [u8; 32]) -> bool,
    ) -> Self {
        let selected = release.zip(owner).and_then(|(release, verifier)| {
            let mut bars = roles
                .iter()
                .enumerate()
                .filter(|(_, role)| role.role == ShellComponentRole::Bar);
            let (slot, bar) = bars.next()?;
            if bars.next().is_some()
                || bar.gpu != ShellGpuMode::Direct
                || !matches!(
                    policy,
                    ShellContentAdmissionPolicy::Granted {
                        discrete_input: true
                    }
                )
            {
                record(slot, "profile");
                return None;
            }
            let path = &bar.executable;
            let file = Path::new(release.file);
            if !path.is_absolute()
                || path.file_name().is_none()
                || file.file_name() != Some(file.as_os_str())
                || path.file_name() == file.file_name()
            {
                record(slot, "program");
                return None;
            }
            let program = path.with_file_name(file);
            if !check(&program, release.digest) {
                record(slot, "program");
                return None;
            }
            Some(Selection {
                slot,
                verifier,
                stage: Stage::Candidate(program),
            })
        });
        Self {
            selected,
            lean: false,
            output: None,
        }
    }

    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(super) fn frames_enabled(&mut self) {
        self.lean = true;
    }

    pub(super) fn take(&mut self, slot: usize) -> Option<(PathBuf, HeadlessOutput)> {
        self.claim(slot, &CLAIMED)
    }

    fn claim(&mut self, slot: usize, claimed: &AtomicBool) -> Option<(PathBuf, HeadlessOutput)> {
        // An ordinary retry of this slot closes any earlier attempt.
        let mut selected = self.selected.take_if(|s| s.slot == slot)?;
        let Stage::Candidate(program) = selected.stage else {
            return None;
        };

        if !self.lean {
            record(slot, "recovery");
            return None;
        }
        let Some(output) = self.output else {
            record(slot, "outputs");
            return None;
        };
        if claimed.swap(true, Ordering::AcqRel) {
            record(slot, "spent");
            return None;
        }
        selected.stage = Stage::Launching(output);
        self.selected = Some(selected);
        record(slot, "selected");
        Some((program, output))
    }

    pub(super) fn started(
        &mut self,
        slot: usize,
        output: HeadlessOutput,
        key: Option<ComponentConnectionKey>,
    ) {
        let Some(selected) = self.selected.as_mut().filter(|s| s.slot == slot) else {
            return;
        };
        if let Some(key) = key
            && key.slot == slot
            && matches!(selected.stage, Stage::Launching(expected) if expected == output)
        {
            selected.stage = Stage::Started(key, output);
        } else {
            self.cancel();
            record(slot, "launch");
        }
    }

    pub(super) fn stop(&mut self, key: ComponentConnectionKey) {
        self.selected
            .take_if(|s| matches!(s.stage, Stage::Started(active, _) if active == key));
    }

    // Native startup may take multiple turns to publish the first output.
    // Nothing has been attempted or tied to an output during that interval.
    // Once bound, any pause closes the channel, including during launch.
    pub(super) fn unavailable(&mut self, stopping: bool) {
        if !stopping
            && self.output.is_none()
            && matches!(
                self.selected.as_ref().map(|s| &s.stage),
                Some(Stage::Candidate(_))
            )
        {
            return;
        }
        self.cancel();
    }

    pub(super) fn cancel(&mut self) {
        self.selected = None;
    }

    pub(super) fn take_verifier(
        &mut self,
        key: ComponentConnectionKey,
        output: HeadlessOutput,
    ) -> Option<UnixStream> {
        self.check_output(key, output).ok()?;
        self.selected.take().map(|selected| selected.verifier)
    }

    pub(super) fn check_output(
        &self,
        key: ComponentConnectionKey,
        output: HeadlessOutput,
    ) -> Result<()> {
        if !matches!(self.selected.as_ref().map(|s| &s.stage),
            Some(Stage::Started(active, expected)) if *active == key && *expected == output)
        {
            return Err("sheet launch changed before join".into());
        }
        Ok(())
    }
}

impl ShellComponentSession {
    pub(in crate::live_session) fn sheet_start_outputs(&mut self, outputs: &[HeadlessOutput]) {
        if matches!(
            self.sheet_start.selected.as_ref().map(|s| &s.stage),
            Some(Stage::Candidate(_))
        ) {
            self.sheet_start.output = match outputs {
                [one] => Some(*one),
                _ => None,
            };
        }
    }
}

#[path = "../../../../tests/support/panel_sheet_launch.rs"]
mod tests;
