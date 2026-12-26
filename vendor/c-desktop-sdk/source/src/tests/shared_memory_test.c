#define _GNU_SOURCE 1
#include "sophia_shared_memory.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>
#ifdef __APPLE__
#include <mach/mach.h>
#include <mach/mach_vm.h>
#endif

static void layout(const char *path)
{
    char line[128];
    size_t slots, capacity, expected, count = 0;
    FILE *file = fopen(path, "r");
    assert(file);
    while (fgets(line, sizeof(line), file)) {
        if (line[0] == '#')
            continue;
        assert(sscanf(line, "%zu %zu %zu", &slots, &capacity, &expected) == 3);
        assert(sophia_sm_source_size(slots, capacity) == expected);
        ++count;
    }
    assert(!ferror(file) && count == 10);
    assert(!fclose(file));
    assert(!sophia_sm_source_size(1, SIZE_MAX));
}

static void check(const unsigned char *data, size_t n, unsigned char expected)
{
    size_t i;
    for (i = 0; i < n; ++i)
        assert(data[i] == expected);
}

static void freeze(void)
{
    size_t sizes[] = {1, 4095, 16385, 921600, SOPHIA_SM_MAX_BYTES};
    size_t i, n;
    sophia_sm_writer *writer;
    sophia_sm_frozen *region;
    const unsigned char *data;
    assert(sophia_sm_new(0, &writer) == SOPHIA_SM_INVALID);
    assert(sophia_sm_new(SIZE_MAX, &writer) == SOPHIA_SM_INVALID);
    for (i = 0; i < sizeof(sizes) / sizeof(*sizes); ++i) {
        assert(!sophia_sm_new(sizes[i], &writer));
        check(sophia_sm_write(writer), sizes[i], 0);
        memset(sophia_sm_write(writer), 21, sizes[i]);
        assert(sophia_sm_try_transfer(writer) == SOPHIA_SM_UNSUPPORTED);
        assert(!sophia_sm_freeze(writer, &region));
#ifdef __linux__
        {
            int fd = sophia_sm_frozen_fd(region);
            sophia_sm_frozen *imported;
            int unguarded = dup(fd);
            assert(unguarded >= 0);
            assert(sophia_sm_import(unguarded, sizes[i], &imported) == SOPHIA_SM_INVALID);
            /* The consumed number is immediately reusable in this single thread. */
            assert(fcntl(fd, F_DUPFD_CLOEXEC, unguarded) == unguarded);
            assert(!close(unguarded));
            assert(ftruncate(fd, 0) < 0 && ftruncate(fd, (off_t)sizes[i]+1) < 0);
            assert(pwrite(fd, "x", 1, 0) < 0);
            assert(sophia_sm_import(fcntl(fd, F_DUPFD_CLOEXEC, 0), 1024, &imported) == SOPHIA_SM_INVALID);
            assert(!sophia_sm_import(fcntl(fd, F_DUPFD_CLOEXEC, 0), sizes[i], &imported));
            sophia_sm_frozen_free(region);
            region = imported;
        }
#endif
        data = sophia_sm_read(region, &n);
        assert(n == sizes[i]);
        check(data, n, 21);
        sophia_sm_frozen_free(region);
    }
}

static struct sophia_sm_offer publish(sophia_sm_ring *ring, size_t n, int value)
{
    unsigned char *data;
    struct sophia_sm_offer offer;
    assert(!sophia_sm_acquire(ring, n, &data));
    memset(data, value, n);
    assert(!sophia_sm_publish(ring, &offer));
    return offer;
}

static void ring_test(size_t slots)
{
    sophia_sm_ring *ring;
    sophia_sm_reader *reader;
    sophia_sm_pool *pool;
    sophia_sm_lease *saved, *held, *last;
    struct sophia_sm_offer first, wrong, second, third;
    size_t i, n;
    unsigned char *p;
    const unsigned char *data;
    assert(!sophia_sm_ring_new(slots, 921600, 77, &ring));
    assert(!sophia_sm_register(ring, &reader));
    assert(sophia_sm_register(ring, &reader) == SOPHIA_SM_BUSY);
#ifdef __linux__
    {
        int fd = sophia_sm_reader_fd(reader);
        sophia_sm_reader *imported;
        sophia_sm_frozen *invalid;
        assert(ftruncate(fd, 0) < 0 && pwrite(fd, "x", 1, 0) < 0);
        assert(sophia_sm_import(fcntl(fd, F_DUPFD_CLOEXEC, 0), sophia_sm_source_size(slots, 921600),
                                &invalid) == SOPHIA_SM_INVALID);
        assert(!sophia_sm_reader_import(fcntl(fd, F_DUPFD_CLOEXEC, 0), slots, 921600, 77, &imported));
        sophia_sm_reader_free(reader);
        reader = imported;
    }
#endif
    assert(!sophia_sm_pool_new(2, 921600, &pool));
    assert(!sophia_sm_acquire(ring, 4, &p));
    assert(sophia_sm_acquire(ring, 4, &p) == SOPHIA_SM_BUSY);
    sophia_sm_cancel(ring);
    assert(sophia_sm_publish(ring, &first) == SOPHIA_SM_INVALID);
    first = publish(ring, 921600, 7);
    for (i = 1; i < slots; ++i)
        publish(ring, 921600, (int)i + 7);
    assert(sophia_sm_acquire(ring, 4, &p) == SOPHIA_SM_BUSY);
    wrong = first;
    wrong.epoch++;
    assert(sophia_sm_release(ring, wrong) == SOPHIA_SM_STALE);
    assert(sophia_sm_capture(reader, wrong, pool, &saved) == SOPHIA_SM_STALE);
    wrong.slot = SIZE_MAX;
    assert(sophia_sm_capture(reader, wrong, pool, &saved) == SOPHIA_SM_INVALID);
    assert(!sophia_sm_capture(reader, first, pool, &saved));
    assert(sophia_sm_capture(reader, first, pool, &last) == SOPHIA_SM_STALE);
    assert(!sophia_sm_release(ring, first));
    assert(sophia_sm_release(ring, first) == SOPHIA_SM_STALE);
    second = publish(ring, 4, 42);
    assert(second.slot == first.slot && second.generation == first.generation + 2);
    assert(sophia_sm_release(ring, first) == SOPHIA_SM_STALE);
    assert(!sophia_sm_capture(reader, second, pool, &held));
    assert(!sophia_sm_retain(held));
    sophia_sm_drop(held);
    assert(!sophia_sm_release(ring, second));
    third = publish(ring, 4, 88);
    assert(sophia_sm_capture(reader, third, pool, &last) == SOPHIA_SM_BUSY);
    data = sophia_sm_bytes(held, &n);
    assert(n == 4);
    check(data, n, 42);
    sophia_sm_drop(held);
    sophia_sm_ring_free(ring);
    assert(!sophia_sm_capture(reader, third, pool, &last));
    sophia_sm_reader_free(reader);
    sophia_sm_pool_free(pool);
    data = sophia_sm_bytes(last, &n);
    assert(n == 4);
    check(data, n, 88);
    data = sophia_sm_bytes(saved, &n);
    assert(n == 921600);
    check(data, n, 7);
    sophia_sm_drop(last);
    sophia_sm_drop(saved);
}

static void child_reader(void)
{
    sophia_sm_ring *ring;
    sophia_sm_reader *reader;
    sophia_sm_pool *pool;
    struct sophia_sm_offer old, current;
    int fds[2], status;
    pid_t pid;
    assert(!sophia_sm_ring_new(1, 4096, 99, &ring));
    assert(!sophia_sm_register(ring, &reader));
#ifdef __APPLE__
    assert(!sophia_sm_inherit_read_only(reader));
#endif
    old = publish(ring, 16, 1);
    assert(!sophia_sm_release(ring, old));
    assert(!pipe(fds));
    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        sophia_sm_lease *frame;
        size_t n;
        const unsigned char *data;
        close(fds[1]);
        assert(read(fds[0], &current, sizeof(current)) == (ssize_t)sizeof(current));
        close(fds[0]);
        assert(!sophia_sm_pool_new(1, 4096, &pool));
        assert(sophia_sm_capture(reader, old, pool, &frame) == SOPHIA_SM_CHANGED);
        assert(sophia_sm_capture(reader, old, pool, &frame) == SOPHIA_SM_STALE);
        assert(!sophia_sm_capture(reader, current, pool, &frame));
        sophia_sm_pool_free(pool);
        sophia_sm_reader_free(reader);
        data = sophia_sm_bytes(frame, &n);
        assert(n == 16);
        check(data, n, 34);
        sophia_sm_drop(frame);
        _exit(0);
    }
    close(fds[0]);
    sophia_sm_reader_free(reader);
    current = publish(ring, 16, 34);
    sophia_sm_ring_free(ring);
    assert(write(fds[1], &current, sizeof(current)) == (ssize_t)sizeof(current));
    close(fds[1]);
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
}

static void notifications(void)
{
    int ends[2];
    char byte;
    struct pollfd wait;
    assert(!sophia_sm_notifications(ends));
    wait = (struct pollfd){ends[1], POLLIN, 0};
    assert(poll(&wait, 1, 20) == 0);
    assert(write(ends[0], "x", 1) == 1);
    assert(poll(&wait, 1, 100) == 1 && (wait.revents & POLLIN));
    assert(read(ends[1], &byte, 1) == 1);
    assert(read(ends[1], &byte, 1) < 0 && errno == EAGAIN);
    assert(poll(&wait, 1, 20) == 0);
    close(ends[0]);
    assert(poll(&wait, 1, 100) == 1 && !read(ends[1], &byte, 1));
    close(ends[1]);
}

/* Experiment only. Lowering one view's protections is not global revocation. */
static void transfer_control(void)
{
    size_t size = (size_t)sysconf(_SC_PAGESIZE);
    volatile unsigned char *original, *alias;
#if defined(__linux__)
    int fd = memfd_create("transfer-control", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    assert(fd >= 0 && !ftruncate(fd, (off_t)size));
    original = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    alias = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    assert(original != MAP_FAILED && alias != MAP_FAILED);
    assert(!fcntl(fd, F_ADD_SEALS, F_SEAL_FUTURE_WRITE));
    assert(fcntl(fd, F_ADD_SEALS, F_SEAL_WRITE) < 0 && errno == EBUSY);
    close(fd);
#elif defined(__APPLE__)
    mach_port_t port;
    mach_vm_address_t addr = 0;
    memory_object_size_t len = size;
    original = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    assert(original != MAP_FAILED);
    assert(!mach_make_memory_entry_64(mach_task_self(), &len, (memory_object_offset_t)original,
        MAP_MEM_VM_SHARE | VM_PROT_DEFAULT, &port, MACH_PORT_NULL));
    assert(len == size);
    assert(!mach_vm_map(mach_task_self(), &addr, size, 0, VM_FLAGS_ANYWHERE, port, 0,
                        FALSE, VM_PROT_DEFAULT, VM_PROT_DEFAULT, VM_INHERIT_NONE));
    assert(!mach_port_deallocate(mach_task_self(), port));
    alias = (unsigned char *)addr;
#else
    return;
#endif
    original[0] = 21;
    assert(!mprotect((void *)original, size, PROT_READ));
    alias[0] = 42;
    assert(original[0] == 42);
    assert(!munmap((void *)alias, size));
    assert(!munmap((void *)original, size));
    puts("transfer control: writable alias survived");
}

int main(int argc, char **argv)
{
    size_t i;
    assert(argc == 2);
#ifdef __linux__
    /* Optional cross-SDK fixture. The exec boundary passed only stdin. */
    if (!strcmp(argv[1], "--frozen-stdin")) {
        sophia_sm_frozen *region;
        size_t n;
        const unsigned char *p;
        assert(!sophia_sm_import(fcntl(0, F_DUPFD_CLOEXEC, 0), 4097, &region));
        p = sophia_sm_read(region, &n);
        assert(n == 4097);
        check(p, n, 81);
        sophia_sm_frozen_free(region);
        return 0;
    }
    if (!strcmp(argv[1], "--ring-stdin")) {
        sophia_sm_reader *reader;
        sophia_sm_pool *pool;
        sophia_sm_lease *frame;
        struct sophia_sm_offer offer = {77, 4, 1, 4100};
        size_t n;
        const unsigned char *p;
        assert(!sophia_sm_reader_import(fcntl(0, F_DUPFD_CLOEXEC, 0), 2, 4100, 77, &reader));
        assert(!sophia_sm_pool_new(1, 4100, &pool));
        assert(!sophia_sm_capture(reader, offer, pool, &frame));
        sophia_sm_pool_free(pool);
        sophia_sm_reader_free(reader);
        p = sophia_sm_bytes(frame, &n);
        assert(n == 4100);
        check(p, n, 4);
        sophia_sm_drop(frame);
        return 0;
    }
#endif
    layout(argv[1]);
    assert(!sophia_sm_capabilities().reversible_transfer);
    if (!sophia_sm_capabilities().ring)
        return 0;
    alarm(15);
    freeze();
    for (i = 1; i <= 4; ++i)
        ring_test(i);
    child_reader();
    notifications();
    transfer_control();
    puts("C custody PASS");
    return 0;
}
