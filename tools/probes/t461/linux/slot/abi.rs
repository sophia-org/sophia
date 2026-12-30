//! Only linked into the diskless x86-64 lab. PID 1 supplies the sole
//! control descriptor on stdin. The producer only receives its own file.
use std::{
    io::{self, IoSliceMut},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    time::{Duration, Instant},
};

pub const CREATE: u64 = 0xe101;
pub const BIND: u64 = 0xe102;
pub const ARM: u64 = 0xe103;
const TAKE: u64 = 0xe104;
pub const STATUS: u64 = 0xe105;
pub const REVOKE: u64 = 0xe106;
pub const RESUME: u64 = 0xe107;
pub const RETIRE: u64 = 0xe108;
const SUBMIT: u64 = 0xe109;
pub const STATS: u64 = 0xe10a;
pub const EMPTY: usize = 3;
pub const COPYING: usize = 4;
pub const READY: usize = 5;
pub const CANCELLING: usize = 7;
pub const CLOSED: usize = 8;
pub const RELEASED: usize = 256;

#[repr(C)]
struct Args {
    fields: [u64; 5],
    rows: [[u64; 2]; 16],
}

unsafe extern "C" {
    fn ioctl(fd: i32, op: u64, ...) -> i32;
}

impl Args {
    fn call(&self, fd: i32, op: u64) -> io::Result<usize> {
        // SAFETY: guest PID 1 installed the control file on fd 0.
        // The synchronous call borrows these words until return. TAKE
        // only writes to the distinct live slices borrowed below.
        let result = unsafe { ioctl(fd, op, self as *const Self) };
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(result as usize)
        }
    }
}

#[derive(Clone, Copy)]
pub struct Key(pub u64, pub u64);

impl Key {
    fn args(self, frame: u64, offset: u64, size: u64) -> Args {
        Args {
            fields: [self.0, self.1, frame, offset, size],
            rows: [[0; 2]; 16],
        }
    }
    pub fn issue(self, op: u64, frame: u64, offset: u64, size: u64) -> io::Result<usize> {
        assert!(matches!(
            op,
            CREATE | BIND | ARM | TAKE | STATUS | REVOKE | RESUME | RETIRE | STATS
        ));
        self.args(frame, offset, size).call(0, op)
    }
    pub fn take(self, frame: u64, offset: u64, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        assert!((1..=16).contains(&to.len()));
        assert!(to.iter().map(|s| s.len()).sum::<usize>() <= 65536);
        let mut args = self.args(frame, offset, to.len() as u64);
        for (row, s) in args.rows.iter_mut().zip(to) {
            *row = [s.as_mut_ptr() as u64, s.len() as u64];
        }
        args.call(0, TAKE)
    }
    pub fn create(self) -> OwnedFd {
        let fd = self.issue(CREATE, 0, 0, 0).expect("create slot");
        assert!(fd > 2);
        // SAFETY: a successful CREATE installs a fresh owned descriptor.
        unsafe { OwnedFd::from_raw_fd(fd as i32) }
    }
    pub fn control(self, op: u64) -> usize {
        self.issue(op, 0, 0, 0).unwrap()
    }
    pub fn wait(self, state: usize) {
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            let seen = self.control(STATUS);
            if seen == state {
                return;
            }
            assert!(Instant::now() < end, "wanted state {state}, got {seen}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    pub fn cannot_retire(self) {
        assert_eq!(
            self.issue(RETIRE, 0, 0, 0).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }
    pub fn retire(self) {
        self.wait(CLOSED | RELEASED);
        assert_eq!(self.control(RETIRE), 0);
        assert_eq!(
            self.issue(RETIRE, 0, 0, 0).unwrap_err().raw_os_error(),
            Some(22)
        );
    }
    pub fn reject_other_owner(self, fd: &OwnedFd) {
        assert_eq!(
            self.args(0, 0, 0)
                .call(fd.as_raw_fd(), SUBMIT)
                .unwrap_err()
                .raw_os_error(),
            Some(1)
        );
    }
    pub fn reject_stale(self, frame: u64, offset: u64) {
        assert_eq!(self.control(STATUS), READY);
        for (f, pos, error) in [
            (frame - 1, offset, 116),
            (frame, offset + 1, 116),
            (frame, offset, 22),
        ] {
            assert_eq!(
                self.issue(TAKE, f, pos, 1).unwrap_err().raw_os_error(),
                Some(error)
            );
            assert_eq!(self.control(STATUS), READY);
        }
    }
}

#[cfg(t461_slot)]
impl Key {
    pub fn submit(
        self,
        writer: &OwnedFd,
        frame: u64,
        offset: u64,
        payload: &[u8],
    ) -> io::Result<()> {
        assert!((1..=65536).contains(&payload.len()));
        #[repr(C)]
        struct Packet {
            fields: [u64; 5],
            bytes: [u8; 65536],
        }
        let mut packet = Packet {
            fields: [self.0, self.1, frame, offset, payload.len() as u64],
            bytes: [0; 65536],
        };
        packet.bytes[..payload.len()].copy_from_slice(payload);
        // SAFETY: the owner passed the guest's writer file. SUBMIT reads a
        // 40-byte request and at most one 64 KiB payload synchronously.
        let result = unsafe { ioctl(writer.as_raw_fd(), SUBMIT, &raw const packet) };
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            assert_eq!(result, 0);
            Ok(())
        }
    }
}
