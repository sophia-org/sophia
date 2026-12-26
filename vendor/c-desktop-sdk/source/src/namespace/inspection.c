#define _GNU_SOURCE
#include "../sophia_namespace.h"
#include "../sophia_9p_local.h"
#include "../nine_p/ring.h"
#include <errno.h>
#include <poll.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

/* The same build gate as the switch itself, so an unsupported build never
 * opens a side channel it would only close again. */
#if SOPHIA_CONTROL_RING && defined(SO_PEERPIDFD)
#define INSPECTION_RING 1
#else
#define INSPECTION_RING 0
#endif

enum { TOTAL_MS = 3000, BUDGET = 65536 };

static int clock_ms(uint64_t *out)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) return -1;
    *out = (uint64_t)t.tv_sec * 1000u + (uint64_t)t.tv_nsec / 1000000u;
    return 0;
}

/* Fresh from launch authentication: root is the only fid and no tag is
 * outstanding. Room for the initial file fid is enough. */
static int quiescent(const struct sophia_9p_client *c, uint32_t root)
{
    unsigned i;
    if (c->terminal || c->phase != 2 || c->ring || c->barrier_serial ||
        c->confirm_serial || c->rx_used || c->fid_count != 1 || c->fids[0] != root ||
        c->fid_limit < 2 || !c->capacity || c->capacity > SOPHIA_9P_REQUESTS)
        return 0;
    for (i = 0; i < 2u * c->capacity; i++)
        if (c->slots[i].state) return 0;
    return 1;
}

/* Wait for the one reply this stream can have outstanding. */
static int answer(struct sophia_9p_client *c, struct sophia_9p_handle h, uint8_t type,
                  uint64_t end, uint32_t *remote_error)
{
    for (;;) {
        struct sophia_9p_reply r;
        struct pollfd f;
        uint64_t at;
        int rc = sophia_9p_service(c, BUDGET);
        if (rc < 0) return rc;
        rc = sophia_9p_peek(c, &r);
        if (rc == SOPHIA_9P_OK) {
            int matches = r.handle.serial == h.serial && r.handle.slot == h.slot;
            if (sophia_9p_consume(c, r.handle)) return SOPHIA_9P_INVALID;
            if (matches && r.type == 7) {
                *remote_error = r.error;
                return SOPHIA_9P_REMOTE;
            }
            if (matches && r.type == type && (type != 111 || r.count == 1)) return 0;
            errno = EPROTO;
            return SOPHIA_9P_INVALID;
        }
        if (rc != SOPHIA_9P_AGAIN) return rc;
        if (clock_ms(&at)) return SOPHIA_9P_IO;
        if (at >= end) {
            errno = ETIMEDOUT;
            return SOPHIA_9P_INVALID;
        }
        f.fd = c->fd;
        f.events = POLLIN | (sophia_9p_wants_write(c) ? POLLOUT : 0);
        f.revents = 0;
        if (poll(&f, 1, (int)(end - at)) < 0 && errno != EINTR) return SOPHIA_9P_IO;
    }
}

#if INSPECTION_RING
/* Our own deadline or poll failure ends the switch the way the switch ends itself. */
static int abandon(struct sophia_9p_local *s, int result)
{
    int saved = errno;
    if (s->wire) {
        shutdown(s->wire->fd, SHUT_RDWR);
        sophia_9p_local_end(s);
    }
    errno = saved;
    return result;
}

static int negotiate(struct sophia_9p_local *s, uint64_t end)
{
    while (s->deadline) {
        struct pollfd f[2];
        uint64_t at, until;
        int rc, immediate = sophia_9p_local_interest(s, &f[0].events, &f[1].events);
        if (immediate < 0) return abandon(s, immediate);
        if (clock_ms(&at)) return abandon(s, SOPHIA_9P_IO);
        if (at >= end) {
            errno = ETIMEDOUT;
            return abandon(s, SOPHIA_9P_INVALID);
        }
        until = s->deadline < end ? s->deadline : end;
        f[0].fd = s->wire->fd;
        f[1].fd = f[1].events ? s->side : -1;
        f[0].revents = f[1].revents = 0;
        if (!immediate && at < until && poll(f, 2, (int)(until - at)) < 0 &&
            errno != EINTR)
            return abandon(s, SOPHIA_9P_IO);
        if (clock_ms(&at)) return abandon(s, SOPHIA_9P_IO);
        rc = sophia_9p_local_service(s, BUDGET, at);
        if (rc) return abandon(s, rc);
    }
    return 0;
}
#endif

static int open_initial_file(int directory_fd, struct sophia_9p_client *c, uint32_t root,
                             struct sophia_9p_local *local, uint32_t *opened,
                             uint32_t *remote_error, const char *name)
{
    struct sophia_9p_handle h;
    uint64_t start, end;
    uint32_t fid = SOPHIA_9P_NOFID;
    int rc, side = -1;
    if (remote_error) *remote_error = 0;
    if (opened) *opened = SOPHIA_9P_NOFID;
    if (!remote_error || opened == remote_error) return SOPHIA_9P_ARGUMENT;
    if (directory_fd < 0 || !c || !local || !opened || root == SOPHIA_9P_NOFID ||
        local->wire || local->phase || local->deadline || !quiescent(c, root))
        return SOPHIA_9P_ARGUMENT;
    if (clock_ms(&start) || start > UINT64_MAX - TOTAL_MS) return SOPHIA_9P_IO;
    end = start + TOTAL_MS;
#if INSPECTION_RING
    /* Discovery needs a third fid. Without one, never offer a side channel. */
    if (c->fid_limit >= 3) {
        side = sophia_ns_inspection_channel(directory_fd, c->fd);
        if (side < 0 && errno != ENOENT && errno != ENOTSUP) return SOPHIA_9P_IO;
    }
#endif
    /* File round trips on the socket come first: by the time the host
     * answers them it has accepted the side channel, before discovery. */
    rc = sophia_9p_walk(c, root, &name, 1, &h, &fid);
    if (!rc) rc = answer(c, h, 111, end, remote_error);
    if (!rc) rc = sophia_9p_lopen(c, fid, 0, &h);
    if (!rc) rc = answer(c, h, 13, end, remote_error);
    if (rc) {
        int saved = rc == SOPHIA_9P_REMOTE ? 0 : errno;
        if (side >= 0) close(side);
        errno = saved;
        return rc;
    }
#if INSPECTION_RING
    if (side >= 0) {
        uint64_t at;
        if (clock_ms(&at)) {
            close(side);
            return SOPHIA_9P_IO;
        }
        /* Begin owns side on every path, including its terminal peer check. */
        rc = sophia_9p_local_begin(local, c, root, side, at);
        if (!rc) rc = negotiate(local, end);
        if (rc) return rc;
    }
#endif
    *opened = fid;
    return 0;
}

int sophia_ns_inspection_open(int directory_fd, struct sophia_9p_client *c, uint32_t root,
                              struct sophia_9p_local *local, uint32_t *snapshot)
{
    uint32_t ignored;
    return sophia_ns_inspection_open_with_error(directory_fd, c, root, local, snapshot, &ignored);
}

int sophia_ns_portal_open(int directory_fd, struct sophia_9p_client *c, uint32_t root,
                          struct sophia_9p_local *local, uint32_t *api)
{
    uint32_t ignored;
    return sophia_ns_portal_open_with_error(directory_fd, c, root, local, api, &ignored);
}

int sophia_ns_inspection_open_with_error(int directory_fd, struct sophia_9p_client *c,
                                         uint32_t root, struct sophia_9p_local *local,
                                         uint32_t *snapshot, uint32_t *remote_error)
{
    return open_initial_file(directory_fd, c, root, local, snapshot, remote_error, "snapshot");
}

int sophia_ns_portal_open_with_error(int directory_fd, struct sophia_9p_client *c,
                                     uint32_t root, struct sophia_9p_local *local,
                                     uint32_t *api, uint32_t *remote_error)
{
    return open_initial_file(directory_fd, c, root, local, api, remote_error, "api");
}
