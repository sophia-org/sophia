//! Pin the task of a directly supervised Darwin child, independently of
//! connections it makes. No PID, token or grant is accepted from a client.
use std::{io, os::fd::AsRawFd, os::unix::net::UnixStream, process::Child};

// mach/message.h defines audit_token_t as eight opaque unsigned words.
// mach/task_info.h expresses the result count in integer_t words.
type Token = [u32; 8];
const TASK_AUDIT_TOKEN: libc::task_flavor_t = 15;

unsafe extern "C" {
    static mach_task_self_: libc::mach_port_t;
    fn task_name_for_pid(
        target: libc::mach_port_t,
        pid: libc::pid_t,
        name: *mut libc::mach_port_t,
    ) -> libc::kern_return_t;
    fn mach_port_deallocate(
        task: libc::mach_port_t,
        name: libc::mach_port_t,
    ) -> libc::kern_return_t;
}

struct TaskName(libc::mach_port_t);

impl Drop for TaskName {
    fn drop(&mut self) {
        // SAFETY: we own exactly the reference returned by task_name_for_pid.
        unsafe { mach_port_deallocate(mach_task_self_, self.0) };
    }
}

impl TaskName {
    fn token(&self) -> io::Result<Token> {
        let mut token = Token::default();
        let mut count = token.len() as libc::mach_msg_type_number_t;
        // SAFETY: the output is an aligned audit_token_t with count words.
        let kr = unsafe {
            libc::task_info(
                self.0,
                TASK_AUDIT_TOKEN,
                token.as_mut_ptr().cast(),
                &mut count,
            )
        };
        if kr != libc::KERN_SUCCESS || count as usize != token.len() {
            return Err(io::Error::other("cannot read child audit token"));
        }
        Ok(token)
    }
}

/// Observation only. The owner must exclusively supervise and reap the
/// child. This does not establish confinement, a role or a right to attach.
pub struct DarwinChild {
    task: TaskName,
    initial: Token,
    pid: libc::id_t,
}

impl DarwinChild {
    /// Capture once on the supervisor's direct spawn path after exec.
    /// Neither a wrapper nor a PID discovered through a socket is suitable.
    pub fn pin(child: &mut Child) -> io::Result<Self> {
        if child.try_wait()?.is_some() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Self::pin_spawned(child.id())
    }

    pub(super) fn pin_spawned(pid: libc::id_t) -> io::Result<Self> {
        let mut name = 0;
        // SAFETY: name is writable and the PID belongs to this Child.
        let kr = unsafe { task_name_for_pid(mach_task_self_, pid as libc::pid_t, &mut name) };
        if kr != libc::KERN_SUCCESS || name == 0 || name == libc::mach_port_t::MAX {
            return Err(io::Error::other("cannot pin child task name"));
        }
        let task = TaskName(name);
        let initial = task.token()?;
        let pin = Self { task, initial, pid };
        pin.check_live()?;
        Ok(pin)
    }

    /// Require the same unreaped task and its original audit identity.
    pub fn check_live(&self) -> io::Result<()> {
        if self.task.token()? != self.initial {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // SAFETY: a zero siginfo_t is valid storage. WNOWAIT preserves
        // the owner's exit status even if exit races the task query.
        let mut info = unsafe { std::mem::zeroed::<libc::siginfo_t>() };
        // SAFETY: waitid fills info or leaves si_pid zero for a live child.
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                self.pid,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }
        if info.si_pid != 0 {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(())
    }

    pub(super) fn check_sender(&self, token: Token) -> io::Result<()> {
        if token != self.initial {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.check_live()
    }

    /// Compare the kernel's original connector to the pinned live task.
    /// A transferred socket identifies its connector, not every later writer.
    pub fn check_connector(&self, stream: &UnixStream) -> io::Result<()> {
        let mut token = Token::default();
        let mut len = size_of::<Token>() as libc::socklen_t;
        // SAFETY: the borrowed stream remains open and both outputs are sized.
        let result = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_LOCAL,
                libc::LOCAL_PEERTOKEN,
                token.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }
        if len as usize != size_of::<Token>() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.check_sender(token)
    }
}
