//! For the authenticated PAM manager. Hide the protected directories in
//! the launcher without changing the signer or the manager mount view.
use super::*;
use net::{AddressFamily, SocketFlags, SocketType, socketpair};
use std::{
    os::fd::AsRawFd,
    path::Path,
    process::{Child, Stdio},
};

pub enum AssistantStartup {
    Create(File),
    Resume,
    Reselect(File),
    ResumePending(File),
}

pub struct AssistantSupervisor {
    signer: Child,
    store: File,
    control: Option<OwnedFd>,
    manager_return: Option<OwnedFd>,
    deadline: Instant,
}

// The PAM manager selects the protected installation before exec. Never
// resolve login material relative to a home or a user-supplied environment.
struct Installation {
    profile: File,
    store: File,
    policies: File,
    receipts: File,
    startup: AssistantStartup,
}

impl Installation {
    fn open(mode: &str) -> io::Result<Self> {
        let root = File::open(".")?;
        protected_directory(&root)?;
        for parent in std::env::current_dir()?.ancestors().skip(1) {
            let m = parent.metadata()?;
            if m.uid() != 0 || m.mode() & 0o022 != 0 {
                return Err(denied());
            }
        }
        let open = |name: &str, kind: OFlags| -> io::Result<File> {
            let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
            Ok(openat(&root, name, flags | kind, Mode::empty())?.into())
        };
        let startup = match mode {
            "--create" => AssistantStartup::Create(open("selection", OFlags::empty())?),
            "--resume" => AssistantStartup::Resume,
            "--resume-pending" => {
                AssistantStartup::ResumePending(open("selection", OFlags::empty())?)
            }
            "--reselect" => AssistantStartup::Reselect(open("selection", OFlags::empty())?),
            _ => return Err(denied()),
        };
        Ok(Self {
            profile: open("profile", OFlags::empty())?,
            store: open("assistant", OFlags::DIRECTORY)?,
            policies: open("policies", OFlags::DIRECTORY)?,
            receipts: open("receipts", OFlags::DIRECTORY)?,
            startup,
        })
    }
}

fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Ok(socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )?)
}

impl AssistantSupervisor {
    /// Private entry for the login manager's root child. The caller must
    /// keep the authenticated login and trusted directories stable.
    pub fn run_installed(mode: &str, input: File) -> io::Result<()> {
        if !process::getuid().is_root() || !process::geteuid().is_root() {
            return Err(denied());
        }
        process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
        let launcher = std::env::current_exe()?;
        program::protected_executable(&launcher)?;
        let files = Installation::open(mode)?;
        // Check login1 before spawning a signer. The launcher checks again
        // before consuming a receipt.
        let profile: Profile = protected_object(files.profile.try_clone()?, 65536)?;
        profile.command()?;
        let (keyboard, manager_return) = if profile.button_lease_ms.is_some() {
            keyboard_directory(&input)?;
            (input, None)
        } else {
            let parent = OwnedFd::from(input);
            check_parent(&parent)?;
            let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
            let class = rustix::fs::open("/sys/class/input", flags, Mode::empty())?;
            (File::from(class), Some(parent))
        };
        let signer = launcher.with_file_name("sophia-assistant-signer");
        let mut supervisor = Self::start(&signer, files.store)?;
        supervisor.manager_return = manager_return;
        supervisor.run(
            &launcher,
            files.profile,
            files.policies,
            files.receipts,
            keyboard,
            files.startup,
        )
    }

    /// Call once in the protected login process. The store is dedicated
    /// to one preselected signer and must remain stable through startup.
    pub fn start(signer: &Path, store: File) -> io::Result<Self> {
        program::protected_executable(Path::new("/usr/bin/bwrap"))?;
        program::protected_executable(signer)?;
        Self::spawn(signer, store)
    }

    fn spawn(signer: &Path, store: File) -> io::Result<Self> {
        if !process::getuid().is_root() || !process::geteuid().is_root() {
            return Err(denied());
        }
        protected_directory(&store)?;
        let (control, input) = pair()?;
        let signer_store = store.try_clone()?;
        let mut sandbox = Command::new("/usr/bin/bwrap");
        sandbox
            .env_clear()
            .current_dir("/")
            .stdin(input)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "--die-with-parent",
                "--new-session",
                "--unshare-all",
                "--unshare-user",
                "--uid",
                "0",
                "--gid",
                "0",
                "--cap-drop",
                "ALL",
                "--clearenv",
                "--ro-bind",
                "/usr/lib",
                "/usr/lib",
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib",
                "/lib64",
                "--ro-bind",
                "/etc/ld.so.cache",
                "/etc/ld.so.cache",
                "--ro-bind",
            ])
            .arg(signer)
            .args(["/signer", "--ro-bind-fd"])
            .arg(signer_store.as_raw_fd().to_string())
            .args(["/key", "--chdir", "/key", "/signer"]);
        sophia_linux_peer::inherit_one_fd_on_exec(&mut sandbox, signer_store.into())?;
        let deadline = Instant::now() + Duration::from_millis(CHALLENGE_MSEC);
        Ok(Self {
            signer: sandbox.spawn()?,
            store,
            control: Some(control),
            manager_return: None,
            deadline,
        })
    }

    /// Keep the same parent and PAM login. Keep all three roots at stable, disjoint paths
    /// without aliases until spawn. Wait through logout and checkpoint commit.
    pub fn run(
        self,
        launcher: &Path,
        profile: File,
        policies: File,
        receipts: File,
        keyboard: File,
        startup: AssistantStartup,
    ) -> io::Result<()> {
        program::protected_executable(launcher)?;
        let mut command = Command::new(launcher);
        command
            .env_clear()
            .current_dir("/")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        self.run_prepared(command, profile, policies, receipts, keyboard, startup)
    }

    fn run_prepared(
        mut self,
        mut command: Command,
        profile: File,
        policies: File,
        receipts: File,
        keyboard: File,
        startup: AssistantStartup,
    ) -> io::Result<()> {
        let config: Profile = protected_object(profile.try_clone()?, 65536)?;
        if config.button_lease_ms.is_some() == self.manager_return.is_some()
            || Instant::now() >= self.deadline
        {
            return Err(denied());
        }
        let (mode, selection) = match startup {
            AssistantStartup::Create(file) => (1, Some(file)),
            AssistantStartup::Resume => (2, None),
            AssistantStartup::Reselect(file) => (3, Some(file)),
            AssistantStartup::ResumePending(file) => (4, Some(file)),
        };
        protected_pair(&self.store, &policies)?;
        protected_pair(&self.store, &receipts)?;
        protected_pair(&policies, &receipts)?;
        sophia_linux_peer::mask_directories_on_exec(
            &mut command,
            &[&self.store, &policies, &receipts],
        )?;
        let (manager, input) = pair()?;
        let mut header = *b"SOPHLM01_";
        header[8] = mode;
        send_files(
            &manager,
            &header,
            &[
                profile.as_fd(),
                policies.as_fd(),
                receipts.as_fd(),
                keyboard.as_fd(),
            ],
        )?;
        header[5] = b'S';
        let control = self.control.take().ok_or_else(denied)?;
        let mut files = vec![control.as_fd()];
        files.extend(selection.as_ref().map(AsFd::as_fd));
        send_files(&manager, &header, &files)?;
        command.stdin(input);
        sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
        let mut launcher = command.spawn()?;
        drop(command);
        // The launcher's copy must be the last one. Otherwise the signer
        // cannot see EOF if the launcher dies before taking custody.
        drop(control);
        let ready = control::wait(&manager, Some(self.deadline), None).and_then(|()| {
            let mut reply = [0];
            if sophia_linux_peer::recv_plain(manager.as_fd(), &mut reply, false)? != 1
                || reply != *b"R"
            {
                return Err(denied());
            }
            if let Some(parent) = self.manager_return.take() {
                if !owner::quiet(&parent) {
                    return Err(denied());
                }
                send_files(&parent, b"R", &[manager.as_fd()])?;
            }
            Ok(())
        });
        if ready.is_err() {
            let _ = net::shutdown(&manager, net::Shutdown::Both);
        }
        // The external manager must hold the only copy so its close revokes access.
        let button_guard = config.button_lease_ms.map(|_| manager);
        let status = self.signer.wait();
        drop(button_guard);
        let result = launcher.wait()?;
        ready?;
        if !result.success() || !status?.success() {
            return Err(denied());
        }
        Ok(())
    }
}

impl Drop for AssistantSupervisor {
    fn drop(&mut self) {
        if !matches!(self.signer.try_wait(), Ok(Some(_))) {
            let _ = self.signer.kill();
            let _ = self.signer.wait();
        }
    }
}

#[cfg(test)]
impl AssistantSupervisor {
    pub(crate) fn test_login(
        signer: &Path,
        command: Command,
        keyboard: File,
        manager_return: Option<OwnedFd>,
        mode: &str,
    ) -> io::Result<()> {
        let files = Installation::open(mode)?;
        let mut supervisor = Self::spawn(signer, files.store)?;
        supervisor.manager_return = manager_return;
        supervisor.run_prepared(
            command,
            files.profile,
            files.policies,
            files.receipts,
            keyboard,
            files.startup,
        )
    }
}
