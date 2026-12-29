/* Trusted bootstrap for one synthetic producer in a private IPC namespace.
 * The writer arrives as stdout. Stdin is a read-only test barrier.
 * The filter applies before any commands or image bytes. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <mqueue.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <unistd.h>

#if !defined(__x86_64__) || defined(__ILP32__)
#error This disposable sender requires the Linux x86-64 syscall ABI.
#endif

enum { WIDTH = 1920, HEIGHT = 24, CHUNK = 8192, WRITER = STDOUT_FILENO };
#define CHECK(expr) do { if (!(expr)) _exit(70); } while (0)
#define ALLOW(nr) BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, (nr), 0, 1), \
                  BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW)

static void confine(void)
{
    struct mq_attr a;
    CHECK(close_range(2, UINT_MAX, 0) == 0);
    CHECK((fcntl(WRITER, F_GETFL) & O_ACCMODE) == O_WRONLY);
    CHECK(mq_getattr(WRITER, &a) == 0 && a.mq_msgsize == CHUNK &&
          a.mq_maxmsg == 2 && !(a.mq_flags & O_NONBLOCK));
    /* Only two descriptors remain. One is a read-only pipe, the other
     * a write-only queue. No descriptor or task creation after this. */
    struct sock_filter rules[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, arch)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, AUDIT_ARCH_X86_64, 1, 0),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_KILL_PROCESS),
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, nr)),
        ALLOW(SYS_read),
        ALLOW(SYS_mq_timedsend),
        ALLOW(SYS_exit),
        ALLOW(SYS_exit_group),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO | EPERM)
    };
    struct sock_fprog program = {
        .len = sizeof rules / sizeof rules[0], .filter = rules
    };
    CHECK(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0);
    CHECK(prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &program) == 0);
    CHECK(dup(WRITER) == -1 && errno == EPERM);
    CHECK(fcntl(WRITER, F_GETFL) == -1 && errno == EPERM);
    CHECK(syscall(SYS_getpid) == -1 && errno == EPERM);
}

static void picture(unsigned frame, int short_frame)
{
    const size_t bytes = WIDTH * HEIGHT * 4;
    const uint64_t header[] = { frame, bytes };
    const size_t end = sizeof header + bytes - short_frame;
    const unsigned char pixel[] = { frame, 0x93, 0x55, 0xff };
    for (size_t offset = 0; offset < end;) {
        unsigned char block[CHUNK];
        size_t count = end - offset < CHUNK ? end - offset : CHUNK;
        for (size_t i = 0; i < count; ++i) {
            size_t pos = offset + i;
            block[i] = pos < sizeof header ? ((const unsigned char *)header)[pos]
                                           : pixel[pos % 4];
        }
        CHECK(mq_send(WRITER, (const char *)block, count, 0) == 0);
        offset += count;
    }
}

int main(void)
{
    confine();
    CHECK(mq_send(WRITER, "R", 1, 0) == 0);
    for (;;) {
        unsigned char command;
        CHECK(read(STDIN_FILENO, &command, 1) == 1);
        if (command == 0)
            _exit(0);
        picture(command & 127, command & 128 ? 1 : 0);
    }
}
