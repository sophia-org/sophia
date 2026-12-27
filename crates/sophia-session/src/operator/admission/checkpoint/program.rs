//! One trusted launch registration. Only the launcher issues instructions.
//! Session never reads a program path, lease or policy from the requester.
use super::*;
use rustix::net::{AddressFamily, SendFlags, SocketFlags, SocketType, send, socketpair};
use std::{os::unix::ffi::OsStrExt, path::PathBuf};

const MAGIC: &[u8; 8] = b"SOPHAP01";
const BUTTON_MAGIC: &[u8; 8] = b"SOPHAP02";
const PATH_LIMIT: usize = 4095;

pub struct AssistantRegistration {
    pub agent: NonZeroU64,
    pub source: EnrollmentSource,
    pub program: PathBuf,
    pub sha256: [u8; 32],
}

// The protected installation must stay fixed through exec. Never follow
// an alias selected outside that tree, even to another trusted program.
pub(super) fn protected_executable(path: &std::path::Path) -> io::Result<File> {
    let canonical = sophia_factotum::agent::check_helper(path).map_err(|_| denied())?;
    if canonical.as_os_str() != path.as_os_str() {
        return Err(denied());
    }
    let file = File::open(path)?;
    if file.metadata()?.mode() & 0o6000 != 0 {
        return Err(denied());
    }
    Ok(file)
}

pub(super) fn check_digest(path: &std::path::Path, expected: [u8; 32]) -> io::Result<()> {
    let mut file = protected_executable(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    if <[u8; 32]>::from(hash.finalize()) != expected {
        return Err(denied());
    }
    Ok(())
}

impl AssistantRegistration {
    fn check(&self) -> io::Result<()> {
        let path = &self.program;
        if path.as_os_str().len() > PATH_LIMIT || path.starts_with("/run/sophia-assistant") {
            return Err(denied());
        }
        check_digest(path, self.sha256)
    }

    pub(super) fn prepare(self, record: &[u8], button: bool) -> io::Result<(OwnedFd, OwnedFd)> {
        self.check()?;
        let (owner, session) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        let bytes = [
            if button {
                BUTTON_MAGIC.as_slice()
            } else {
                MAGIC.as_slice()
            },
            record,
            &self.sha256,
            self.program.as_os_str().as_bytes(),
        ]
        .concat();
        if send(&owner, &bytes, SendFlags::DONTWAIT | SendFlags::NOSIGNAL)? != bytes.len() {
            return Err(denied());
        }
        Ok((owner, session))
    }
}

pub(crate) struct AssistantProgram {
    button: bool,
    waiting: bool,
    pub registration: AssistantRegistration,
    initial: Policy,
    generation: u64,
    instructions: OwnedFd,
    sequence: u64,
}

impl SessionHandoff {
    pub(crate) fn take_program(&mut self) -> io::Result<AssistantProgram> {
        let instructions = self.instructions.take().ok_or_else(denied)?;
        let mut buf = vec![0; ADMIN_CATALOG_MAX_BYTES + 160 + PATH_LIMIT];
        let n = sophia_linux_peer::recv_plain(instructions.as_fd(), &mut buf, false)?;
        let mut bytes = &buf[..n];
        let button = match &read::<8>(&mut bytes)? {
            MAGIC => false,
            BUTTON_MAGIC => true,
            _ => return Err(denied()),
        };
        let (initial, source, generation) = decode_record(&mut bytes)?;
        let Principal::ConfinedAgent(agent) = initial.principal else {
            return Err(denied());
        };
        if self.assistant_key(agent) != Some(initial.key)
            || !initial.offered_by_login()
            || !matches!(source, EnrollmentSource::Launch { .. })
            || !source.supports(initial.principal)
            || !owner::quiet(&instructions)
        {
            return Err(denied());
        }
        remaining(initial.expires_unix)?;
        let sha256 = read(&mut bytes)?;
        let program = std::ffi::OsStr::from_bytes(bytes).into();
        let registration = AssistantRegistration {
            agent,
            source,
            program,
            sha256,
        };
        registration.check()?;
        if generation != 0 && !self.resumed() {
            return Err(denied());
        }
        Ok(AssistantProgram {
            button,
            waiting: false,
            registration,
            initial,
            generation,
            instructions,
            sequence: 0,
        })
    }
}

impl AssistantProgram {
    pub(crate) fn demo(&self) -> Option<DemoSteps> {
        self.initial.demo()
    }

    pub(crate) fn check_seat(&self, seat: &mut AuthenticatedSeat) -> io::Result<()> {
        match seat.record(self.initial.principal) {
            Some(r)
                if r.policy == self.initial
                    && r.source == self.registration.source
                    && r.generation == self.generation =>
            {
                Ok(())
            }
            None if self.generation == 0 => Ok(()),
            _ => Err(denied()),
        }?;
        seat.assistant_principal = Some(self.initial.principal);
        if self.button {
            seat.enable_button();
        }
        Ok(())
    }

    pub(crate) fn next_instruction(
        &mut self,
    ) -> io::Result<Option<(SignerInstruction, bool, Instant)>> {
        let mut packet = [0; 25];
        match sophia_linux_peer::recv_plain(self.instructions.as_fd(), &mut packet, false) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Ok(25) if owner::quiet(&self.instructions) => (),
            _ => return Err(denied()),
        }
        self.sequence = self.sequence.checked_add(1).ok_or_else(denied)?;
        self.waiting = false;
        let now = Instant::now();
        let (op, standing_only, left) = SignerInstruction::decode_session(packet, self.sequence)?;
        Ok((!left.is_zero()).then_some((op, standing_only, now + left)))
    }

    /// At most one packet per turn. A consumed instruction is never replayed.
    pub(crate) fn start_request(
        &mut self,
        seat: &mut AuthenticatedSeat,
        worker: &WorkerAuthority,
        wire: &UnixStream,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        inspection: Option<NonZeroU64>,
        offer: &mut dyn FnMut() -> Option<WindowInput>,
    ) -> io::Result<()> {
        let principal = self.initial.principal;
        if self.button && !self.waiting {
            if lock.holds_input() || !seat.button_pending() {
                return Ok(());
            }
            if self.initial.inspection.is_some() && inspection.is_none() {
                seat.report_assistant(AssistantStage::InspectionUnavailable);
                seat.cancel_button(AssistantStage::InspectionUnavailable);
                return Ok(());
            }
            let kind = match seat.record(principal) {
                None if self.generation == 0 => 1,
                None => return Err(denied()),
                Some(r)
                    if r.policy.commands.generation != catalog.generation
                        || (r.policy.inspection.is_some() && r.policy.inspection != inspection) =>
                {
                    3
                }
                Some(r) if r.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked => {
                    control::STANDING_ONLY
                }
                Some(_) => 2,
            };
            // Nobody is asked about a window that is not there.
            if kind == 2 && self.demo().is_some() && offer().is_none() {
                seat.report_assistant(AssistantStage::WindowUnavailable);
                seat.cancel_button(AssistantStage::WindowUnavailable);
                return Ok(());
            }
            if seat.request_button(kind) {
                control::send(&self.instructions, &[kind])?;
                self.waiting = true;
                seat.report_assistant(AssistantStage::WaitingForOwner);
            }
            return Ok(());
        }
        let Some((op, standing_only, deadline)) = self.next_instruction()? else {
            return Ok(());
        };
        let source = self.registration.source;
        let (kind, lease_ms) = op.fields(seat.record(principal).is_some())?;
        if self.button
            && !seat.take_button(if standing_only {
                control::STANDING_ONLY
            } else {
                kind
            })
        {
            seat.report_assistant(AssistantStage::RequestRejected);
            return Ok(());
        }
        let previous = seat.record(principal);
        // Stop may have withdrawn standing consent since the last owner review.
        // Spend stale intent before the requester starts waiting for a stream.
        if standing_only
            && previous
                .is_none_or(|r| r.policy.consent != AssistantConsent::AlwaysAllowWhileUnlocked)
        {
            return Ok(());
        }
        let inspection = if self.initial.inspection.is_some() {
            let Some(generation) = inspection else {
                return Ok(());
            };
            Some(generation)
        } else {
            None
        };
        let (policy, generation) = if let Some(r) = previous {
            if r.source != source || r.policy.key != self.initial.key {
                return Err(denied());
            }
            match op {
                SignerInstruction::Admit { .. } if r.policy.inspection == inspection => {
                    (r.policy.clone(), r.generation)
                }
                SignerInstruction::ReapproveCatalog => {
                    let Ok(policy) = r.policy.refreshed(catalog.generation, inspection) else {
                        return Ok(());
                    };
                    (policy, 0)
                }
                _ => return Ok(()),
            }
        } else {
            let mut policy = self.initial.clone();
            policy.commands.generation = catalog.generation;
            policy.inspection = inspection;
            (policy, 0)
        };
        let mut bytes = vec![kind];
        bytes.extend(lease_ms.to_le_bytes());
        encode_record(&mut bytes, &policy, source, generation)?;
        let request = if generation == 0 {
            Request::Enroll(policy)
        } else if policy.demo().is_some() {
            let Some(window) = offer() else {
                seat.report_assistant(AssistantStage::WindowUnavailable);
                return Ok(());
            };
            Request::Drive {
                principal,
                lease_ms,
                window,
            }
        } else {
            Request::Admit {
                principal,
                lease_ms,
            }
        };
        // No challenge or intent has left Session. A stale catalog spends
        // this instruction but permits a later explicit reapproval.
        if seat
            .begin_assistant(request, worker.clone(), wire, lock, catalog)
            .is_err()
        {
            seat.report_assistant(AssistantStage::BeginRefused);
            return Ok(());
        }
        seat.report_assistant(AssistantStage::ProofStarted);
        // The owner started the review clock before Session received the instruction.
        let pending = seat.pending.as_mut().ok_or_else(denied)?;
        pending.deadline = pending.deadline.min(deadline);
        pending.exchange.as_mut().ok_or_else(denied)?.intent = bytes;
        Ok(())
    }
}
