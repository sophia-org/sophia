// Link only into the test executable. Keep the actual copy and protection
// syscalls and advance a private monotonic clock between checkpoints.
#define _GNU_SOURCE
#include <stdint.h>
#include <time.h>
#include <unistd.h>

static int expired;

int __wrap_clock_gettime(clockid_t id, struct timespec *ts)
{
    if (id != CLOCK_MONOTONIC) _exit(3);
    *ts = (struct timespec){ .tv_sec = expired ? 2 : 1 };
    return 0;
}

ssize_t __real_pread(int fd, void *dst, size_t size, off_t off);
ssize_t __wrap_pread(int fd, void *dst, size_t size, off_t off)
{
    if (size == 8) return __real_pread(fd, dst, 4, off);
    ssize_t n = __real_pread(fd, dst, size, off);
    expired = 1;
    return n;
}
