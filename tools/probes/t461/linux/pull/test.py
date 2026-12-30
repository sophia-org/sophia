"""Run with python3 test.py after building intake. Uses only private memfds and socketpairs."""
import contextlib
import ctypes
import fcntl
import mmap
import os
from pathlib import Path
import socket
import struct
import subprocess
import time

BIN = str(Path(__file__).resolve().with_name("intake"))
MiB = 1024 * 1024
FIXED = fcntl.F_SEAL_GROW | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_SEAL
JOB = struct.Struct("=10Q")
REPLY = struct.Struct("=6Q")
now = time.monotonic_ns
libc = ctypes.CDLL(None, use_errno=True)

@contextlib.contextmanager
def fixture(n=4096, kind=socket.SOCK_DGRAM, bad=None):
    with contextlib.ExitStack() as stack:
        a, b = socket.socketpair(socket.AF_UNIX, kind)
        stack.callback(a.close)
        stack.callback(b.close)
        a.settimeout(2)
        if bad == "nonblocking":
            b.setblocking(False)
        if bad == "disconnected":
            b.close()
            b = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
            stack.callback(b.close)
        def keep(fd):
            stack.callback(os.close, fd)
            return fd
        def make(i):
            fd = keep(os.memfd_create("fixture", os.MFD_ALLOW_SEALING))
            os.ftruncate(fd, n)
            if bad != f"unsealed{i}":
                fcntl.fcntl(fd, fcntl.F_ADD_SEALS, FIXED)
            return fd
        def readonly(fd):
            return keep(os.open(f"/proc/self/fd/{fd}", os.O_RDONLY))
        src, x, y = map(make, range(3))
        files = [readonly(src), x, y]
        if bad == "alias": files[2] = keep(os.dup(x))
        if bad == "source-alias": files[1] = src
        if bad == "rw": files[0] = src
        if bad == "ro": files[2] = readonly(y)
        if not bad:
            for dest in (x,y):
                buf = stack.enter_context(mmap.mmap(dest, n))
                addr = ctypes.addressof(ctypes.c_char.from_buffer(buf))
                # Large chunk-boundary checks exercise copying only. Both small targets are pinned.
                if n <= 512 * 1024:
                    assert libc.mlock(ctypes.c_void_p(addr), ctypes.c_size_t(n)) == 0, ctypes.get_errno()
                buf[:] = b'Z' * n
        fds = [b.fileno()] + files
        cap = str(n + (bad == "capacity")) if bad != "decimal" else "-1"
        null = subprocess.DEVNULL
        p = subprocess.Popen([BIN, *map(str, fds), cap], pass_fds=fds,
                             stdin=null, stdout=null, stderr=null)
        b.close()
        try:
            if bad:
                assert p.wait(timeout=2) == 2, bad
            else:
                assert a.recv(128) == bytes(48)
            yield a, p, src, x, y
        finally:
            if p.poll() is None:
                p.kill()
            p.wait(timeout=2)

def job(**kw):
    values = dict(seq=1, dest=0, fmt=1, stride=16, x=0, y=0, w=4, h=1,
                  deadline=now()+2_000_000_000, reserved=0)
    assert kw.keys() <= values.keys()
    return JOB.pack(*{**values, **kw}.values())

def request(a, **kw):
    start = now()
    assert a.send(job(**kw)) == 80
    result = REPLY.unpack(a.recv(128))
    assert start <= result[-1] <= now()
    return result[:-1]

def positive(kind, n):

    with fixture(n, kind) as (a, p, src, x, y):
        data = b'\x01\x02\x03\xff' * (n // 4)
        os.pwrite(src, data, 0)
        assert request(a, h=n//16) == (1,0,n,1,1+(n>MiB))
        assert os.pread(x,n,0) == data and os.pread(y,n,0) == b'Z'*n
        part = b'\x05\x04\x80\x00' * 2
        want = bytearray(b'Z'*n)
        for off in (20,36,52):
            os.pwrite(src, part, off)
            want[off:off+8] = b'\x05\x04\x80\xff' * 2
        assert request(a,seq=2,dest=1,fmt=2,x=1,y=1,w=2,h=3) == (2,0,24,1,3)
        assert os.pread(y,n,0) == want and os.pread(x,n,0) == data
        assert os.pread(src,8,20) == part
        os.pwrite(src, b'\x05\x04\x03\x05', n-4)
        assert request(a,seq=3,x=3,y=n//16-1,w=1) == (3,0,4,0,1)
        assert os.pread(x,4,n-4) == b'\x05\x04\x03\x05'
        assert request(a,seq=3) == (3,3,0,0,0)
        assert p.wait(timeout=2) == 1

if __name__ == "__main__":
    for kind in (socket.SOCK_DGRAM, socket.SOCK_SEQPACKET):
        positive(kind, 4096)
        positive(kind, MiB + 16)
    print("PASS both transports, reuse, offsets, alpha, two chunks, canaries, replay")
    startup = ["unsealed0", "unsealed1", "unsealed2", "alias", "source-alias",
               "rw", "ro", "capacity", "decimal", "nonblocking", "disconnected", "stream"]
    for bad in startup:
        kind = socket.SOCK_STREAM if bad == "stream" else socket.SOCK_DGRAM
        with fixture(kind=kind, bad=bad):
            pass
    print("PASS",len(startup),"setup refusals")

    maximum = 2**64 - 1
    invalid = [dict(seq=0), dict(seq=2), dict(dest=2), dict(fmt=0), dict(fmt=3),
               dict(stride=0), dict(stride=15), dict(x=1), dict(y=256), dict(w=0),
               dict(h=0), dict(y=255,h=2), dict(reserved=1)]
    invalid.extend({field: maximum} for field in ("x","y","w","h","stride"))
    for bad in invalid + [dict(deadline=now()-1)]:
        with fixture() as (a,p,src,x,y):
            assert request(a,**bad) == (bad.get("seq",1),1 if "deadline" in bad else 3,0,0,0), bad
            assert p.wait(timeout=2) == 1
            assert all(os.pread(fd,4096,0) == b'Z'*4096 for fd in (x,y))
    print("PASS",len(invalid),"invalid jobs and expired job without writing")

    for size in (0,79,81,160):
        with fixture() as (a,p,src,x,y):
            a.send((job()*2)[:size])
            assert p.wait(timeout=2) == 2
            assert os.pread(x,4096,0) == b'Z'*4096
    print("PASS short, empty, oversized and doubled datagrams")

    for color in range(3):
        with fixture() as (a,p,src,x,y):
            os.pwrite(src,bytes([100]),20+color)
            assert request(a,x=1,w=1,h=3) == (1,2,8,0,2)
            assert p.wait(timeout=2) == 1
            assert os.pread(x,4,36) == b'Z'*4 and os.pread(y,4096,0) == b'Z'*4096
    print("PASS invalid B/G/R in second row stops before third row and exits")
    with fixture() as (a,p,src,x,y):
        p.kill()
        assert p.wait(timeout=2) == -9
    print("PASS parent cancellation while idle")

    # Deterministic deadline after one chunk, after the last chunk, and a short pread.
    import tempfile
    with tempfile.TemporaryDirectory(dir=Path(BIN).parent) as tmp:
        base = Path(BIN).parent
        BIN = str(Path(tmp) / "fault")
        subprocess.run(["cc","-std=c11","-static","-O2","-Wall","-Wextra","-Werror",
                        base/"intake.c",base/"test_fault.c","-Wl,--wrap=clock_gettime,--wrap=pread",
                        "-o",BIN],check=True)
        for width,height,expected in [(4,65537,(1,1,MiB,0,1,2_000_000_000)),
                                      (4,1,(1,1,16,0,1,2_000_000_000)),
                                      (2,1,(1,3,4,0,1,1_000_000_000))]:
            n = 16*height
            with fixture(n) as (a,p,src,x,y):
                a.send(job(w=width,h=height,deadline=2_000_000_000))
                assert REPLY.unpack(a.recv(128)) == expected
                assert p.wait(timeout=2) == 1
                assert os.pread(x,n,0) == bytes(expected[2]) + b'Z'*(n-expected[2])
    print("PASS test-only injected expiry after one chunk, at completion, and short read")
