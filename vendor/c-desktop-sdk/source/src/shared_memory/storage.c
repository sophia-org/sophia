#define _GNU_SOURCE 1
#include "storage.h"
#include <fcntl.h>
#include <sys/socket.h>
#include <unistd.h>

#if defined(__linux__)
#include <errno.h>
#include <sys/stat.h>
#include <sys/mman.h>

#define SIZE_SEALS (F_SEAL_GROW | F_SEAL_SHRINK)
#define IMMUTABLE (SIZE_SEALS | F_SEAL_WRITE | F_SEAL_SEAL)
#define RING (SIZE_SEALS | F_SEAL_FUTURE_WRITE | F_SEAL_SEAL)

void sophia_sm_storage_close(struct sm_storage *s)
{
    if (s->addr)
        munmap(s->addr, s->extent);
    if (s->fd >= 0)
        close(s->fd);
    s->addr = NULL;
    s->fd = -1;
}

static int map_storage(struct sm_storage *s, int prot)
{
    void *p = mmap(NULL, s->extent, prot, MAP_SHARED, s->fd, 0);
    if (p == MAP_FAILED)
        return SOPHIA_SM_SYSTEM;
    if (!p || ((prot & PROT_WRITE) && madvise(p, s->extent, MADV_DONTFORK))) {
        munmap(p, s->extent);
        return SOPHIA_SM_SYSTEM;
    }
    s->addr = p;
    return SOPHIA_SM_OK;
}

/* Borrow the single handle from an authenticated Session. Its backing
 * type, seals and physical charge are the issuer's responsibility. */
int sophia_sm_storage_session_writer(int fd, size_t bytes, unsigned char **base)
{
    struct stat info;
    if (fstat(fd, &info))
        return SOPHIA_SM_SYSTEM;
    if (info.st_size < 0 || (uint64_t)info.st_size != bytes)
        return SOPHIA_SM_WRONG_LENGTH;
    struct sm_storage map = {NULL, bytes, bytes, fd};
    int rc = map_storage(&map, PROT_READ | PROT_WRITE);
    if (!rc)
        *base = map.addr;
    return rc;
}

int sophia_sm_storage_new(struct sm_storage *s, size_t len, int ring)
{
    int fd = memfd_create("sophia-memory", MFD_ALLOW_SEALING | MFD_CLOEXEC);
    if (fd < 0)
        return SOPHIA_SM_SYSTEM;
    *s = (struct sm_storage){NULL, len, len, fd};
    if (fallocate(fd, 0, 0, (off_t)len) || fcntl(fd, F_ADD_SEALS, SIZE_SEALS) ||
        map_storage(s, PROT_READ | PROT_WRITE) ||
        (ring && fcntl(fd, F_ADD_SEALS, RING & ~SIZE_SEALS))) {
        sophia_sm_storage_close(s);
        return SOPHIA_SM_SYSTEM;
    }
    return SOPHIA_SM_OK;
}

static int check_source(int fd, size_t len, int required)
{
    int flags = fcntl(fd, F_GETFD);
    struct stat st;
    if (flags < 0)
        return SOPHIA_SM_SYSTEM;
    if (!(flags & FD_CLOEXEC))
        return SOPHIA_SM_INVALID;
    /* Establish the size seals before inspecting the logical length. */
    flags = fcntl(fd, F_GET_SEALS);
    if (flags < 0)
        return errno == EINVAL ? SOPHIA_SM_BAD_SEALS : SOPHIA_SM_SYSTEM;
    if ((flags & required) != required)
        return SOPHIA_SM_BAD_SEALS;
    if (fstat(fd, &st))
        return SOPHIA_SM_SYSTEM;
    if (!S_ISREG(st.st_mode))
        return SOPHIA_SM_INVALID;
    return st.st_size == (off_t)len ? SOPHIA_SM_OK : SOPHIA_SM_WRONG_LENGTH;
}

int sophia_sm_storage_check_r10(int fd, size_t len)
{
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0)
        return SOPHIA_SM_SYSTEM;
    if ((flags & O_PATH) ||
        ((flags & O_ACCMODE) != O_RDONLY && (flags & O_ACCMODE) != O_RDWR))
        return SOPHIA_SM_INVALID;
    return check_source(fd, len, SIZE_SEALS);
}

int sophia_sm_storage_import(int fd, size_t len, int frozen, struct sm_storage *out)
{
    if (check_source(fd, len, frozen ? IMMUTABLE : RING)) {
        close(fd);
        return SOPHIA_SM_INVALID;
    }
    *out = (struct sm_storage){NULL, len, len, fd};
    if (frozen && map_storage(out, PROT_READ)) {
        sophia_sm_storage_close(out);
        return SOPHIA_SM_SYSTEM;
    }
    return SOPHIA_SM_OK;
}

int sophia_sm_storage_view(struct sm_storage *s, struct sm_storage *out, int frozen)
{
    int fd;
    if (frozen) {
        if (munmap(s->addr, s->extent))
            return SOPHIA_SM_SYSTEM;
        s->addr = NULL;
        if (fcntl(s->fd, F_ADD_SEALS, IMMUTABLE & ~SIZE_SEALS))
            return SOPHIA_SM_SYSTEM;
    }
    /* Only the fork-excluded mapping stays with a ring producer. */
    fd = s->fd;
    s->fd = -1;
    return sophia_sm_storage_import(fd, s->length, frozen, out);
}

int sophia_sm_storage_copy(const struct sm_storage *s, size_t at, void *dst, size_t n)
{
    ssize_t got;
    if (at > s->length || n > s->length - at)
        return SOPHIA_SM_INVALID;
    got = pread(s->fd, dst, n, (off_t)at);
    if (got < 0)
        return SOPHIA_SM_SYSTEM;
    return (size_t)got == n ? SOPHIA_SM_OK : SOPHIA_SM_CHANGED;
}

#elif defined(__APPLE__)
#include <mach/mach.h>
#include <mach/mach_vm.h>

void sophia_sm_storage_close(struct sm_storage *s)
{
    if (s->addr)
        mach_vm_deallocate(mach_task_self(), (mach_vm_address_t)s->addr, s->extent);
    s->addr = NULL;
}

int sophia_sm_storage_new(struct sm_storage *s, size_t len, int ring)
{
    mach_vm_address_t addr = 0;
    mach_vm_size_t extent = mach_vm_round_page(len);
    (void)ring;
    if (mach_vm_allocate(mach_task_self(), &addr, extent, VM_FLAGS_ANYWHERE))
        return SOPHIA_SM_SYSTEM;
    if (!addr || vm_inherit(mach_task_self(), addr, extent, VM_INHERIT_NONE)) {
        mach_vm_deallocate(mach_task_self(), addr, extent);
        return SOPHIA_SM_SYSTEM;
    }
    *s = (struct sm_storage){(unsigned char *)addr, len, extent, -1};
    return SOPHIA_SM_OK;
}

int sophia_sm_storage_view(struct sm_storage *s, struct sm_storage *out, int frozen)
{
    mach_vm_address_t addr = 0;
    memory_object_size_t size = s->extent;
    mach_port_t port = MACH_PORT_NULL;
    int mode = frozen ? MAP_MEM_VM_COPY : MAP_MEM_VM_SHARE;
    kern_return_t kr = mach_make_memory_entry_64(mach_task_self(), &size,
        (memory_object_offset_t)s->addr, mode | VM_PROT_READ, &port, MACH_PORT_NULL);
    if (kr)
        return SOPHIA_SM_SYSTEM;
    if (size != s->extent) {
        mach_port_deallocate(mach_task_self(), port);
        return SOPHIA_SM_INVALID;
    }
    kr = mach_vm_map(mach_task_self(), &addr, size, 0, VM_FLAGS_ANYWHERE, port,
                     0, FALSE, VM_PROT_READ, VM_PROT_READ, VM_INHERIT_NONE);
    mach_port_deallocate(mach_task_self(), port);
    if (kr)
        return SOPHIA_SM_SYSTEM;
    if (!addr) {
        mach_vm_deallocate(mach_task_self(), addr, size);
        return SOPHIA_SM_SYSTEM;
    }
    *out = (struct sm_storage){(unsigned char *)addr, s->length, size, -1};
    return SOPHIA_SM_OK;
}

int sophia_sm_storage_inherit(struct sm_storage *s)
{
    return vm_inherit(mach_task_self(), (mach_vm_address_t)s->addr, s->extent,
                           VM_INHERIT_SHARE) ? SOPHIA_SM_SYSTEM : SOPHIA_SM_OK;
}

int sophia_sm_storage_copy(const struct sm_storage *s, size_t at, void *dst, size_t n)
{
    if (at > s->length || n > s->length - at)
        return SOPHIA_SM_INVALID;
    /* Larger requests caused page faults on the producer's next fill on ARM64. */
    while (n) {
        size_t step = n > 32768 ? 32768 : n;
        mach_vm_size_t copied = 0;
        if (mach_vm_read_overwrite(mach_task_self(), (mach_vm_address_t)s->addr + at,
                                   step, (mach_vm_address_t)dst, &copied))
            return SOPHIA_SM_SYSTEM;
        if (copied != step)
            return SOPHIA_SM_CHANGED;
        n -= step;
        at += step;
        dst = (unsigned char *)dst + step;
    }
    return SOPHIA_SM_OK;
}
#else
int sophia_sm_storage_new(struct sm_storage *s, size_t len, int ring)
{
    (void)s; (void)len; (void)ring;
    return SOPHIA_SM_UNSUPPORTED;
}
int sophia_sm_storage_view(struct sm_storage *s, struct sm_storage *out, int frozen)
{
    (void)s; (void)out; (void)frozen;
    return SOPHIA_SM_UNSUPPORTED;
}
int sophia_sm_storage_copy(const struct sm_storage *s, size_t at, void *dst, size_t n)
{
    (void)s; (void)at; (void)dst; (void)n;
    return SOPHIA_SM_UNSUPPORTED;
}
void sophia_sm_storage_close(struct sm_storage *s) { (void)s; }
#endif

int sophia_sm_notifications(int ends[2])
{
    if (!ends)
        return SOPHIA_SM_INVALID;
#ifdef __linux__
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0, ends))
        return SOPHIA_SM_SYSTEM;
#else
    /* Serialize creation against concurrent fork/exec until both flags are set. */
    int i;
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, ends))
        return SOPHIA_SM_SYSTEM;
    for (i = 0; i < 2; ++i) {
        int flags = fcntl(ends[i], F_GETFL);
        if (flags < 0 || fcntl(ends[i], F_SETFD, FD_CLOEXEC) ||
            fcntl(ends[i], F_SETFL, flags | O_NONBLOCK)) {
            close(ends[0]);
            close(ends[1]);
            return SOPHIA_SM_SYSTEM;
        }
    }
#endif
    return SOPHIA_SM_OK;
}
