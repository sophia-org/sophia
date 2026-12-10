/* The peer owns its writable mapping. Only aligned atomic words cross that boundary. */
#define _GNU_SOURCE
#include "ring.h"
#include <errno.h>
#include <string.h>
#if SOPHIA_CONTROL_RING
#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>

enum { TAIL = 0, HEAD = 128, WAIT = 256, DATA = 384, SLOTS = 16, BLOCK = 4096,
       STRIDE = BLOCK + 8, SIZE = DATA + SLOTS * STRIDE,
       SEALS = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_FUTURE_WRITE | F_SEAL_SEAL };
static uint64_t read_word(const void *map, size_t offset, int order)
{
    return __atomic_load_n((const uint64_t *)map + offset / 8, order);
}
static void write_word(void *map, size_t offset, uint64_t value, int order)
{
    __atomic_store_n((uint64_t *)map + offset / 8, value, order);
}
static int bad(void) { errno = EPROTO; return -1; }

int p9_ring_create(struct sophia_9p_ring *r)
{
    int fd = memfd_create("sophia-control-ring", MFD_ALLOW_SEALING | MFD_CLOEXEC);
    void *map;
    if (fd < 0)
        return -1;
    if (ftruncate(fd, SIZE) < 0)
        goto failed;
    map = mmap(NULL, SIZE, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED)
        goto failed;
    if (madvise(map, SIZE, MADV_DONTFORK) < 0 || fcntl(fd, F_ADD_SEALS, SEALS) < 0) {
        munmap(map, SIZE);
        goto failed;
    }
    r->writer = map;
    return fd;
failed:
    close(fd);
    return -1;
}
int p9_ring_connect(struct sophia_9p_ring *r, int fd)
{
    struct stat st;
    void *map;
    int flags = fcntl(fd, F_GET_SEALS);
    if (flags < 0 || fstat(fd, &st) < 0)
        return -1;
    if ((flags & SEALS) != SEALS || st.st_size != SIZE)
        return bad();
    map = mmap(NULL, SIZE, PROT_READ, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED)
        return -1;
    if (read_word(map, HEAD, __ATOMIC_SEQ_CST) || read_word(map, TAIL, __ATOMIC_SEQ_CST) ||
        read_word(map, WAIT, __ATOMIC_SEQ_CST)) {
        munmap(map, SIZE);
        return bad();
    }
    r->reader = map;
    return 0;
}
void p9_ring_close(struct sophia_9p_ring *r)
{
    if (r->reader)
        munmap((void *)r->reader, SIZE);
    if (r->writer)
        munmap(r->writer, SIZE);
    memset(r, 0, sizeof *r);
}
static int counts(const struct sophia_9p_ring *r, uint64_t *available, uint64_t *used)
{
    *available = read_word(r->reader, TAIL, __ATOMIC_SEQ_CST) - r->head;
    *used = r->tail - read_word(r->reader, HEAD, __ATOMIC_SEQ_CST);
    return *available > SLOTS || *used > SLOTS ? bad() : 0;
}
int p9_ring_wait(const struct sophia_9p_ring *r, int writing)
{
    uint64_t available, used;
    write_word(r->writer, WAIT, writing ? 3 : 1, __ATOMIC_SEQ_CST);
    if (counts(r, &available, &used) < 0)
        return -1;
    return available || r->start != r->end || (writing && used < SLOTS);
}
int p9_ring_hint(struct sophia_9p_ring *r, int bell)
{
    uint8_t hints[256];
    ssize_t n = recv(bell, hints, sizeof hints, MSG_DONTWAIT);
    uint64_t available, used;
    if (n > 0 || (n < 0 && (errno == EAGAIN || errno == EINTR)))
        return 0;
    if ((n < 0 && errno != ECONNRESET) || counts(r, &available, &used) < 0)
        return -1;
    if (available || r->start < r->end)
        return 0;
    return n < 0 ? -1 : 1;
}
static int notify(const struct sophia_9p_ring *r, int bell, unsigned interest)
{
    ssize_t n;
    if (!(read_word(r->reader, WAIT, __ATOMIC_SEQ_CST) & interest))
        return 0;
    do n = send(bell, "w", 1, MSG_DONTWAIT | MSG_NOSIGNAL); while (n < 0 && errno == EINTR);
    return n == 1 || (n < 0 && errno == EAGAIN) ? 0 : -1;
}
ssize_t p9_ring_send(struct sophia_9p_ring *r, int bell, const void *buf, size_t n)
{
    size_t sent = 0;
    uint64_t available, used;
    if (!n)
        return 0;
    write_word(r->writer, WAIT, 0, __ATOMIC_SEQ_CST);
    if (counts(r, &available, &used) < 0)
        return -1;
    if (used == SLOTS) { errno = EAGAIN; return -1; }
    while (sent < n && used < SLOTS) {
        size_t i, slot = DATA + (r->tail % SLOTS) * STRIDE;
        size_t bytes = n - sent < BLOCK ? n - sent : BLOCK;
        for (i = 0; i < bytes; i += 8) {
            uint64_t word = 0;
            memcpy(&word, (const uint8_t *)buf + sent + i, bytes - i < 8 ? bytes - i : 8);
            write_word(r->writer, slot + 8 + i, word, __ATOMIC_RELAXED);
        }
        write_word(r->writer, slot, bytes, __ATOMIC_RELAXED);
        r->tail++;
        used++;
        sent += bytes;
    }
    write_word(r->writer, TAIL, r->tail, __ATOMIC_SEQ_CST);
    return notify(r, bell, 1) < 0 ? -1 : (ssize_t)sent;
}
ssize_t p9_ring_recv(struct sophia_9p_ring *r, int bell, void *buf, size_t n)
{
    if (!n)
        return 0;
    write_word(r->writer, WAIT, 0, __ATOMIC_SEQ_CST);
    if (r->start == r->end) {
        size_t i, slot = DATA + (r->head % SLOTS) * STRIDE;
        uint64_t available, used, bytes;
        uint8_t *destination;
        if (counts(r, &available, &used) < 0)
            return -1;
        if (!available) { errno = EAGAIN; return -1; }
        bytes = read_word(r->reader, slot, __ATOMIC_RELAXED);
        if (!bytes || bytes > BLOCK)
            return bad();
        destination = bytes <= n ? buf : r->snapshot;
        for (i = 0; i < bytes; i += 8) {
            uint64_t word = read_word(r->reader, slot + 8 + i, __ATOMIC_RELAXED);
            memcpy(destination + i, &word, bytes - i < 8 ? bytes - i : 8);
        }
        if (bytes > n) {
            r->start = 0;
            r->end = (size_t)bytes;
        }
        write_word(r->writer, HEAD, ++r->head, __ATOMIC_SEQ_CST);
        if (notify(r, bell, 2) < 0) {
            int err = errno, rc;
            struct pollfd fd = { bell, 0, 0 };
            if (err != EPIPE && err != ECONNRESET)
                return -1;
            /* After hangup the peer cannot use credit. Deliver its committed bytes first. */
            do rc = poll(&fd, 1, 0); while (rc < 0 && errno == EINTR);
            if (rc < 0)
                return -1;
            if (!(fd.revents & POLLHUP)) { errno = err; return -1; }
        }
        if (bytes <= n)
            return (ssize_t)bytes;
    }
    if (n > r->end - r->start)
        n = r->end - r->start;
    memcpy(buf, r->snapshot + r->start, n);
    r->start += n;
    return (ssize_t)n;
}
#endif
