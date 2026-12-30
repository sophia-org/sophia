// Private Linux x86-64 fixture. The supervisor owns residency, cancellation,
// exclusive destination leases and publication. A failed target is disposable.
#define _GNU_SOURCE
#include <fcntl.h>
#include <limits.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <signal.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysmacros.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#if !defined(__x86_64__) || defined(__ILP32__)
#error Linux x86-64 only
#endif

typedef uint64_t word;
enum { CHUNK = 1024 * 1024, OK = 0, LATE, PIXEL, FAULT };
struct job { word seq, dest, format, stride, x, y, width, height, deadline, reserved; };
struct result { word seq, status, copied, opaque, reads, completed; };
_Static_assert(sizeof(struct job) == 80 && sizeof(struct result) == 48, "wire size");

static int channel, source;
static word capacity;
static unsigned char *target[4];
static unsigned targets; // 2 or 4, from the trusted launcher's argument count only

static void require(bool ok)
{
    if (!ok) _exit(2);
}

static word decimal(const char *p, word limit)
{
    word n = 0;
    require(*p != 0);
    for (; *p; ++p) {
        unsigned d = (unsigned)*p - '0';
        require(d <= 9 && n <= (limit - d) / 10);
        n = 10 * n + d;
    }
    return n;
}

static void check_socket(void)
{
    struct sockaddr_un peer;
    socklen_t len = sizeof(peer);
    require(getpeername(channel, (struct sockaddr *)&peer, &len) == 0 &&
            peer.sun_family == AF_UNIX);
    int kind, flags = fcntl(channel, F_GETFL);
    len = sizeof(kind);
    require(flags >= 0 && !(flags & O_NONBLOCK) &&
            getsockopt(channel, SOL_SOCKET, SO_TYPE, &kind, &len) == 0 &&
            (kind == SOCK_DGRAM || kind == SOCK_SEQPACKET));
}

static void check_files(const int *fd, int files)
{
    struct stat st[5];
    for (int i = 0; i < files; ++i) {
        int mode = fcntl(fd[i], F_GETFL);
        int seals = fcntl(fd[i], F_GET_SEALS);
        int fixed = F_SEAL_SEAL | F_SEAL_GROW | F_SEAL_SHRINK;
        require(mode >= 0 && !(mode & O_PATH) &&
                (mode & O_ACCMODE) == (i ? O_RDWR : O_RDONLY));
        require(seals >= 0 && (seals & fixed) == fixed);
        if (i) require(!(seals & (F_SEAL_WRITE | F_SEAL_FUTURE_WRITE)));
        require(fstat(fd[i], &st[i]) == 0 && S_ISREG(st[i].st_mode) &&
                st[i].st_size == (off_t)capacity);
        for (int j = 0; j < i; ++j)
            require(st[i].st_ino != st[j].st_ino || st[i].st_dev != st[j].st_dev);
    }
}

static void isolate(void)
{
    for (int i = 0; i < 3; ++i) {
        struct stat st;
        require(fstat(i, &st) == 0 && S_ISCHR(st.st_mode) && st.st_rdev == makedev(1, 3));
    }
    int lo = channel < source ? channel : source;
    int hi = channel < source ? source : channel;
    if (lo > 3) require(close_range(3, lo - 1, 0) == 0);
    if (hi > lo + 1) require(close_range(lo + 1, hi - 1, 0) == 0);
    require(close_range((unsigned)hi + 1, UINT_MAX, 0) == 0);
}

// Each syscall block either returns or kills. Mappings and file identities
// cannot be changed after this filter is installed.
#define LOAD(field) BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, field))
#define EQ(v, yes, no) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, (uint32_t)(v), yes, no)
#define KILL BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS)
#define ALLOW BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW)
#define CHECK32(field, v) LOAD(field), EQ(v, 1, 0), KILL
#define CHECK64(i, v) CHECK32(args[i], v), \
    BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, args[i]) + 4), \
    EQ((word)(v) >> 32, 1, 0), KILL
#define ON_FD(nr, fd) EQ(nr, 0, 4), CHECK32(args[0], fd), ALLOW

static void restrict_loop(void)
{
    const struct sock_filter common[] = {
        CHECK32(arch, AUDIT_ARCH_X86_64),
        LOAD(nr),
        EQ(SYS_exit_group, 0, 1), ALLOW,
        ON_FD(SYS_clock_gettime, CLOCK_MONOTONIC),
        ON_FD(SYS_recvfrom, channel),
        ON_FD(SYS_sendto, channel),
        ON_FD(SYS_pread64, source),
        EQ(SYS_mprotect, 1, 0), KILL,
        CHECK64(1, capacity),
        LOAD(args[2]), EQ(PROT_NONE, 2, 0), EQ(PROT_READ | PROT_WRITE, 1, 0), KILL,
    };
    enum { COMMON = sizeof common / sizeof common[0] };
    struct sock_filter rules[COMMON + 4 * 7];
    unsigned short len = 0;
    #define ADD(...) do { \
        const struct sock_filter add[] = { __VA_ARGS__ }; \
        for (size_t k = 0; k < sizeof add / sizeof add[0]; ++k) rules[len++] = add[k]; \
    } while (0)
    for (; len < COMMON; ++len) rules[len] = common[len];
    // Exactly the supplied destinations. The last one kills on a mismatch.
    for (unsigned i = 0; i < targets - 1; ++i)
        ADD(LOAD(args[0]), EQ((uintptr_t)target[i], 0, 3),
            BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, args[0]) + 4),
            EQ((uintptr_t)target[i] >> 32, 0, 1), ALLOW);
    ADD(CHECK64(0, (uintptr_t)target[targets - 1]), ALLOW);
    struct sock_fprog program = { .len = len, .filter = rules };
    require(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
    require(prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &program) == 0);
}

static word now(void)
{
    struct timespec ts;
    require(clock_gettime(CLOCK_MONOTONIC, &ts) == 0);
    return (word)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static bool valid(const struct job *j, word expected)
{
    if (j->seq != expected || j->dest >= targets || j->reserved ||
        (j->format != 1 && j->format != 2) || !j->width || !j->height ||
        !j->stride || j->stride > capacity || j->x > j->stride / 4 ||
        j->width > j->stride / 4 - j->x)
        return false;
    word last = (capacity - 4 * (j->x + j->width)) / j->stride;
    return j->y <= last && j->height - 1 <= last - j->y;
}

static int transfer(const struct job *j, struct result *r)
{
    word start = j->y * j->stride + 4 * j->x;
    word span = j->width * 4, rows = j->height;
    if (span == j->stride) {
        span *= rows;
        rows = 1;
    }
    bool opaque = true;
    for (word row = 0; row < rows; ++row) {
        for (word pos = 0; pos < span; ) {
            word offset = start + row * j->stride + pos;
            unsigned char *p = target[j->dest] + offset;
            size_t n = span - pos > CHUNK ? CHUNK : span - pos;
            if (now() >= j->deadline) return LATE;
            ++r->reads;
            ssize_t got = pread(source, p, n, (off_t)offset);
            if (got > 0) r->copied += (word)got;
            if (got != (ssize_t)n) return FAULT;
            for (size_t i = 0; i < n; i += 4) {
                if (j->format == 2) {
                    p[i+3] = 255;
                } else {
                    unsigned a = p[i+3];
                    if (p[i] > a || p[i+1] > a || p[i+2] > a) return PIXEL;
                    opaque &= a == 255;
                }
            }
            pos += n;
        }
    }
    r->opaque = opaque;
    return OK;
}

static void report(const struct result *r)
{
    require(send(channel, r, sizeof *r, MSG_NOSIGNAL) == (ssize_t)sizeof *r);
}

int main(int argc, char **argv)
{
    pid_t parent = getppid();
    require(parent > 0 && prctl(PR_SET_PDEATHSIG, SIGKILL) == 0 && getppid() == parent);
    require(prctl(PR_SET_DUMPABLE, 0) == 0 && (argc == 6 || argc == 8));
    targets = argc - 4;
    channel = decimal(argv[1], INT_MAX);
    int fd[5], files = targets + 1;
    for (int i = 0; i < files; ++i) {
        fd[i] = decimal(argv[i+2], INT_MAX);
        require(fd[i] > 2 && fd[i] != channel);
    }
    source = fd[0];
    capacity = decimal(argv[argc-1], INT64_MAX);
    require(channel > 2 && capacity >= 4);
    check_socket();
    check_files(fd, files);
    for (unsigned i = 0; i < targets; ++i) {
        target[i] = mmap(NULL, capacity, PROT_NONE, MAP_SHARED, fd[i+1], 0);
        require(target[i] != MAP_FAILED && close(fd[i+1]) == 0);
    }
    isolate();
    restrict_loop();
    report(&(struct result){0});
    for (word expected = 1; expected; ++expected) {
        struct job j;
        require(recv(channel, &j, sizeof j, MSG_TRUNC) == (ssize_t)sizeof j);
        struct result r = { .seq = j.seq, .status = FAULT };
        if (valid(&j, expected)) {
            unsigned char *dst = target[j.dest];
            if (now() >= j.deadline) r.status = LATE;
            else if (mprotect(dst, capacity, PROT_READ | PROT_WRITE) == 0) {
                r.status = transfer(&j, &r);
                require(mprotect(dst, capacity, PROT_NONE) == 0);
            }
        }
        r.completed = now();
        if (r.status == OK && r.completed >= j.deadline) r.status = LATE;
        if (r.status != OK) r.opaque = 0;
        report(&r);
        if (r.status != OK) _exit(1);
    }
    _exit(0);
}
