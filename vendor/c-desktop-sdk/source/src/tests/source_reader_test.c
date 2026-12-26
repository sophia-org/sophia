#define _GNU_SOURCE 1
#include "sophia_shared_memory.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#ifdef __linux__
#include <pthread.h>
#include <sys/mman.h>
#endif

typedef struct sophia_sm_source_layout layout;

static void geometry(void)
{
    static const struct {
        layout l;
        size_t bytes;
    } cases[] = {
        {{SOPHIA_SM_SHELL_R10, 1, 4, 4}, 8192},
        {{SOPHIA_SM_SHELL_R10, 4, 4194304, SIZE_MAX}, 16793600},
        {{SOPHIA_SM_SHELL, 2, 4194304, 4194304}, 8396800},
        {{SOPHIA_SM_APPLICATION, 2, 4194308, 4194308}, 8404992},
        {{SOPHIA_SM_APPLICATION, 3, 8294400, 33177600}, 24895488},
        {{SOPHIA_SM_APPLICATION, 3, 33177600, 33177600}, 99545088},
        {{SOPHIA_SM_APPLICATION, 4, 33177600, SIZE_MAX}, 132726784},
    };
    static const layout invalid[] = {
        {0, 2, 4, 4}, {SOPHIA_SM_SHELL_R10, 0, 4, 4},
        {SOPHIA_SM_SHELL_R10, 1, 4194308, SIZE_MAX},
        {SOPHIA_SM_SHELL, 1, 4, 4}, {SOPHIA_SM_SHELL, 2, 4194308, SIZE_MAX},
        {SOPHIA_SM_APPLICATION, 1, 4, 4}, {SOPHIA_SM_APPLICATION, 5, 4, 4},
        {SOPHIA_SM_APPLICATION, 2, 0, 4}, {SOPHIA_SM_APPLICATION, 2, 6, 8},
        {SOPHIA_SM_APPLICATION, 2, 33177604, SIZE_MAX},
        {SOPHIA_SM_APPLICATION, SIZE_MAX, 4, 4}, {SOPHIA_SM_APPLICATION, 2, SIZE_MAX, SIZE_MAX}
    };
    size_t i, extent;
    uint64_t at;
    for (i = 0; i < sizeof cases / sizeof *cases; ++i) {
        layout l = cases[i].l;
        assert(sophia_sm_source_bytes(l, &extent) == cases[i].bytes);
        assert(extent == cases[i].bytes / l.slots);
        assert(!sophia_sm_slot_offset(l, l.slots - 1, &at));
        assert(at == cases[i].bytes - extent);
        assert(sophia_sm_slot_offset(l, l.slots, &at) == SOPHIA_SM_INVALID);
        assert(sophia_sm_slot_offset(l, SIZE_MAX, &at) == SOPHIA_SM_INVALID);
        l.max_slot_bytes = l.capacity - 1;
        assert(!sophia_sm_source_bytes(l, NULL));
    }
    for (i = 0; i < sizeof invalid / sizeof *invalid; ++i) {
        extent = 17;
        assert(!sophia_sm_source_bytes(invalid[i], &extent) && extent == 17);
    }
    assert(!sophia_sm_source_size(2, 4194308));
}

static void refused(int fd, layout l, int reason)
{
    sophia_sm_source_reader *out = NULL;
    assert(sophia_sm_import_r10(fd, l, &out) == reason);
    assert(!out);
    assert(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
}

#ifdef __linux__
#define SIZE_SEALS (F_SEAL_GROW | F_SEAL_SHRINK)
#define UNIT SOPHIA_SM_MAX_READ_BYTES

static int source(size_t n, int seals)
{
    int fd = memfd_create("test-ring", MFD_ALLOW_SEALING | MFD_CLOEXEC);
    assert(fd >= 0);
    assert(!ftruncate(fd, (off_t)n));
    assert(!fcntl(fd, F_ADD_SEALS, seals));
    return fd;
}

/* Only the test program wraps pread. Make a second call an observable failure. */
static int fault, calls;
ssize_t __real_pread(int fd, void *dst, size_t n, off_t offset);
ssize_t __wrap_pread(int fd, void *dst, size_t n, off_t offset)
{
    if (!fault)
        return __real_pread(fd, dst, n, offset);
    assert(++calls == 1);
    if (fault == SOPHIA_SM_SHORT_READ)
        return (ssize_t)n - 1;
    errno = EINTR;
    return -1;
}

static void setup(void)
{
    layout l = {SOPHIA_SM_SHELL_R10, 1, 4, 4};
    size_t n = sophia_sm_source_bytes(l, NULL);
    int fd, wo, ro;
    char path[64];
    sophia_sm_reader *legacy = NULL;
    sophia_sm_source_reader *reader = NULL;
    unsigned char byte;
    refused(source(n + 1, 0), l, SOPHIA_SM_BAD_SEALS);
    refused(source(n, F_SEAL_GROW), l, SOPHIA_SM_BAD_SEALS);
    refused(source(n, F_SEAL_SHRINK), l, SOPHIA_SM_BAD_SEALS);
    refused(source(n + 1, SIZE_SEALS), l, SOPHIA_SM_WRONG_LENGTH);
    refused(source(n - 1, SIZE_SEALS), l, SOPHIA_SM_WRONG_LENGTH);
    fd = source(n, SIZE_SEALS);
    assert(!fcntl(fd, F_SETFD, 0));
    refused(fd, l, SOPHIA_SM_INVALID);
    fd = source(n, SIZE_SEALS);
    snprintf(path, sizeof path, "/proc/self/fd/%d", fd);
    wo = open(path, O_WRONLY | O_CLOEXEC);
    assert(wo >= 0);
    refused(wo, l, SOPHIA_SM_INVALID);
    assert(sophia_sm_reader_import(fd, 1, 4, 1, &legacy) == SOPHIA_SM_INVALID);
    assert(!legacy);
    fd = source(n, SIZE_SEALS | F_SEAL_FUTURE_WRITE | F_SEAL_SEAL);
    snprintf(path, sizeof path, "/proc/self/fd/%d", fd);
    ro = open(path, O_RDONLY | O_CLOEXEC);
    assert(ro >= 0);
    close(fd);
    assert(!sophia_sm_import_r10(ro, l, &reader));
    assert(!sophia_sm_read_at(reader, n - 1, &byte, 1) && !byte);
    sophia_sm_source_reader_free(reader);
    l.slots = 2;
    l.role = SOPHIA_SM_SHELL;
    refused(source(n * 2, SIZE_SEALS), l, SOPHIA_SM_INVALID);
    l.role = SOPHIA_SM_APPLICATION;
    refused(source(n * 2, SIZE_SEALS), l, SOPHIA_SM_INVALID);
}

struct job { const sophia_sm_source_reader *reader; uint64_t at; };
static unsigned char bytes[2 * UNIT];

static void *worker(void *arg)
{
    const struct job *job = arg;
    size_t i;
    assert(!sophia_sm_read_at(job->reader, job->at, bytes, UNIT));
    /* The owner cancels at the first unit. No implicit read of the next one. */
    for (i = 0; i < UNIT; ++i)
        assert(bytes[i] == 7 && !bytes[i + UNIT]);
    return NULL;
}

static void reads(void)
{
    layout l = {SOPHIA_SM_SHELL_R10, 1, 4194304, 4194304};
    size_t n = sophia_sm_source_bytes(l, NULL);
    sophia_sm_source_reader *reader = NULL;
    int fd = source(n, SIZE_SEALS);
    unsigned char header[8] = {42}, got[8];
    pthread_t thread;
    struct job job;
    memset(bytes, 7, UNIT);
    assert(pwrite(fd, header, 8, 0) == 8);
    assert(pwrite(fd, bytes, UNIT, 4096) == UNIT);
    assert(pwrite(fd, "x", 1, 4096 + UNIT) == 1);
    assert(pwrite(fd, "z", 1, (off_t)n - 1) == 1);
    memset(bytes, 0, sizeof bytes);
    assert(!sophia_sm_import_r10(fd, l, &reader));
    job = (struct job){reader, 4096};
    assert(!pthread_create(&thread, NULL, worker, &job));
    assert(!sophia_sm_read_at(reader, 0, got, 8) && !memcmp(got, header, 8));
    assert(!pthread_join(thread, NULL));
    assert(!sophia_sm_read_at(reader, 1, got, 1) && !got[0]);
    assert(!sophia_sm_read_at(reader, n - 1, got, 1) && got[0] == 'z');
    fault = SOPHIA_SM_SHORT_READ;
    assert(sophia_sm_read_at(reader, 0, bytes, 0) == SOPHIA_SM_INVALID);
    assert(sophia_sm_read_at(reader, 0, bytes, UNIT + 1) == SOPHIA_SM_INVALID);
    assert(sophia_sm_read_at(reader, n - 1, got, 2) == SOPHIA_SM_INVALID);
    assert(sophia_sm_read_at(reader, UINT64_MAX, got, 1) == SOPHIA_SM_INVALID);
    assert(!calls);
    assert(sophia_sm_read_at(reader, 0, got, 8) == SOPHIA_SM_SHORT_READ && calls == 1);
    calls = 0;
    fault = SOPHIA_SM_SYSTEM;
    assert(sophia_sm_read_at(reader, 0, got, 8) == SOPHIA_SM_SYSTEM && calls == 1);
    assert(errno == EINTR);
    sophia_sm_source_reader_free(reader);
    assert(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
}
#endif

int main(void)
{
    geometry();
#ifdef __linux__
    setup();
    reads();
    puts("r10 source: Linux import, one-unit worker reads and failure controls passed");
#else
    layout l = {SOPHIA_SM_SHELL_R10, 1, 4, 4};
    int fds[2];
    assert(!pipe(fds));
    refused(fds[0], l, SOPHIA_SM_UNSUPPORTED);
    close(fds[1]);
    puts("r10 source: geometry and unsupported import passed");
#endif
    return 0;
}
