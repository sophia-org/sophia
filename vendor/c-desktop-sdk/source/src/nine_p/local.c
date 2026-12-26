#define _GNU_SOURCE
#include "../sophia_9p_local.h"
#include "internal.h"
#include "ring.h"
#include <errno.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

#if SOPHIA_CONTROL_RING && defined(SO_PEERPIDFD)
#include <linux/magic.h>
#include <sys/stat.h>
#include <sys/vfs.h>
enum { CLOSED, WALK, OPEN, PREPARE, SEND, RECEIVE, BARRIER, CONFIRM, DECLINE, SOCKET, ACTIVE };

static int same_peer(int stream, int side)
{
    int type, ok = 0, i, fd[2];
    struct ucred who[2];
    struct pollfd pins[2] = {{-1, POLLIN, 0}, {-1, POLLIN, 0}};
    socklen_t size;
    fd[0] = stream;
    fd[1] = side;
    for (i = 0; i < 2; i++) {
        size = sizeof type;
        if (getsockopt(fd[i], SOL_SOCKET, SO_TYPE, &type, &size) ||
            type != (i ? SOCK_SEQPACKET : SOCK_STREAM))
            goto done;
        size = sizeof who[i];
        if (getsockopt(fd[i], SOL_SOCKET, SO_PEERCRED, &who[i], &size) ||
            size != sizeof who[i] || who[i].pid < 0)
            goto done;
        size = sizeof(int);
        if (getsockopt(fd[i], SOL_SOCKET, SO_PEERPIDFD, &pins[i].fd, &size) ||
            size != sizeof(int) || pins[i].fd < 0)
            goto done;
    }
    /* Outside the PID namespace zero is not an identity. Anonymous
     * pidfds share an inode, so only compare handles backed by pidfs. */
    if (!who[0].pid) {
#ifdef PID_FS_MAGIC
        struct stat st[2];
        struct statfs fs;
        for (i = 0; i < 2; i++)
            if (fstatfs(pins[i].fd, &fs) || fs.f_type != PID_FS_MAGIC ||
                fstat(pins[i].fd, &st[i])) goto done;
        if (st[0].st_dev != st[1].st_dev || st[0].st_ino != st[1].st_ino) goto done;
#else
        goto done;
#endif
    }
    ok = who[0].pid == who[1].pid && who[0].uid == who[1].uid &&
         who[0].gid == who[1].gid && poll(pins, 2, 0) == 0;
done:
    for (i = 0; i < 2; i++)
        if (pins[i].fd >= 0) close(pins[i].fd);
    return ok;
}

static void retire_side(struct sophia_9p_local *s)
{
    if (s->side >= 0) close(s->side);
    if (s->fd >= 0) close(s->fd);
    s->fd = s->side = -1;
    s->deadline = 0;
    p9_scrub(s->binding, sizeof s->binding);
}

void sophia_9p_local_end(struct sophia_9p_local *s)
{
    if (!s || !s->wire) return;
    s->wire->ring = NULL;
    sophia_9p_close(s->wire);
    retire_side(s);
    p9_ring_close(&s->queues);
    s->wire = NULL;
    s->phase = CLOSED;
}

static int failed(struct sophia_9p_local *s, int result)
{
    shutdown(s->wire->fd, SHUT_RDWR);
    sophia_9p_local_end(s);
    return result;
}

int sophia_9p_local_begin(struct sophia_9p_local *s, struct sophia_9p_client *c,
                          uint32_t root, int side, uint64_t now)
{
    const char *name = "transport-ring-v1";
    int rc;
    if (!s || s->wire || !c || c->ring || c->terminal || c->barrier_serial || side < 0) {
        if (side >= 0) close(side);
        return SOPHIA_9P_ARGUMENT;
    }
    memset(s, 0, sizeof *s);
    s->wire = c;
    s->fd = -1;
    s->side = side;
    if (now > UINT64_MAX - 2000 || !same_peer(c->fd, side))
        return failed(s, SOPHIA_9P_INVALID);
    s->deadline = now + 2000;
    s->phase = WALK;
    rc = sophia_9p_walk(c, root, &name, 1, &s->request, &s->fid);
    if (rc == SOPHIA_9P_BUSY) {
        s->phase = SOCKET;
        retire_side(s);
        return 0;
    }
    return rc ? failed(s, rc) : 0;
}

static int offer(struct sophia_9p_local *s)
{
    union { struct cmsghdr align; char bytes[CMSG_SPACE(sizeof(int))]; } ancillary;
    struct iovec io = {s->binding, sizeof s->binding};
    struct msghdr m = {0};
    struct cmsghdr *h;
    ssize_t n;
    memset(&ancillary, 0, sizeof ancillary);
    m.msg_iov = &io;
    m.msg_iovlen = 1;
    m.msg_control = ancillary.bytes;
    m.msg_controllen = sizeof ancillary.bytes;
    h = CMSG_FIRSTHDR(&m);
    h->cmsg_level = SOL_SOCKET;
    h->cmsg_type = SCM_RIGHTS;
    h->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(h), &s->fd, sizeof(int));
    n = sendmsg(s->side, &m, MSG_DONTWAIT | MSG_NOSIGNAL);
    if (n < 0 && (errno == EINTR || errno == EAGAIN)) return 0;
    if (n != sizeof s->binding) return SOPHIA_9P_IO;
    memcpy(s->binding + 4, "T1RD", 4);
    s->phase = RECEIVE;
    return 0;
}

static int transition(struct sophia_9p_local *s, const struct sophia_9p_reply *r)
{
    struct sophia_9p_client *c = s->wire;
    size_t i;
    switch (s->phase) {
    case WALK:
        if (r->type == 7 && r->error == SOPHIA_9P_ENOENT) { s->phase = SOCKET; break; }
        if (r->type != 111 || r->count != 1) return SOPHIA_9P_INVALID;
        s->phase = OPEN;
        break;
    case OPEN:
        if (r->type != 13) return SOPHIA_9P_INVALID;
        s->phase = PREPARE;
        break;
    case PREPARE:
        if (r->type == 7 && r->error == SOPHIA_9P_EAGAIN) { s->phase = DECLINE; break; }
        if (r->type != 117 || r->count != sizeof s->binding ||
            p9_u32(r->data) != sizeof s->binding || memcmp(r->data + 4, "T1PR", 4))
            return SOPHIA_9P_INVALID;
        for (i = 8; i < 40; i += 8)
            if (!p9_u64(r->data + i)) return SOPHIA_9P_INVALID;
        /* Discovery used only the admitted stream. Recheck both sockets
         * before creating the mapping or sending the first Offer. */
        if (!same_peer(c->fd, s->side)) return SOPHIA_9P_INVALID;
        memcpy(s->binding, r->data, sizeof s->binding);
        memcpy(s->binding + 4, "T1OF", 4);
        s->fd = p9_ring_create(&s->queues);
        s->phase = s->fd < 0 ? DECLINE : SEND;
        break;
    case BARRIER:
        if (r->type != 117 || r->count != 1 || *r->data != 'R' || c->rx_used)
            return SOPHIA_9P_INVALID;
        c->ring = &s->queues;
        s->phase = CONFIRM;
        break;
    case CONFIRM: case DECLINE:
        if (r->type != 121) return SOPHIA_9P_INVALID;
        c->barrier_serial = c->confirm_serial = 0;
        s->phase = s->phase == DECLINE ? SOCKET : ACTIVE;
        break;
    default: return SOPHIA_9P_INVALID;
    }
    if (s->phase >= SOCKET) retire_side(s);
    return 0;
}

static int progress(struct sophia_9p_local *s)
{
    struct sophia_9p_client *c = s->wire;
    struct sophia_9p_reply r;
    int rc;
    /* Consume only our own completion. All other handles remain caller-owned. */
    if (s->request.serial) {
        if (c->slots[s->request.slot].state != P9_DONE) return 0;
        if (p9_decode(c, s->request.slot, &r) || r.handle.serial != s->request.serial ||
            transition(s, &r) || sophia_9p_consume(c, s->request))
            return SOPHIA_9P_INVALID;
        s->request.serial = 0;
    }
    switch (s->phase) {
    case OPEN: return sophia_9p_lopen(c, s->fid, 0, &s->request);
    case PREPARE: return sophia_9p_read(c, s->fid, 0, 72, &s->request);
    case SEND: return offer(s);
    case RECEIVE:
        rc = p9_ring_ready(s->side, s->binding, sizeof s->binding, s->fd, &s->queues);
        if (rc <= 0) return rc < 0 ? SOPHIA_9P_INVALID : 0;
        close(s->fd);
        s->fd = -1;
        s->phase = BARRIER;
        /* fall through */
    case BARRIER:
        rc = sophia_9p_read(c, s->fid, 1, 1, &s->request);
        if (!rc) {
            c->barrier_serial = s->request.serial;
            c->barrier_slot = s->request.slot;
        }
        return rc;
    case CONFIRM: case DECLINE:
        rc = sophia_9p_clunk(c, s->fid, &s->request);
        if (!rc && s->phase == CONFIRM) c->confirm_serial = s->request.serial;
        return rc;
    default: return 0;
    }
}

int sophia_9p_local_service(struct sophia_9p_local *s, size_t budget, uint64_t now)
{
    int rc, unused_output;
    if (!s || !s->wire || !budget) return SOPHIA_9P_ARGUMENT;
    if (s->deadline && (now >= s->deadline ||
        (s->phase >= SEND && !same_peer(s->wire->fd, s->side))))
        return failed(s, SOPHIA_9P_INVALID);
    if (s->wire->ring && p9_ring_hint(&s->queues, s->wire->fd))
        return failed(s, SOPHIA_9P_CLOSED);
    unused_output = s->phase < SOCKET && !sophia_9p_wants_write(s->wire);
    rc = p9_service_visit(s->wire, budget, 1);
    if (!rc && s->phase < SOCKET) {
        rc = progress(s);
        if (rc == SOPHIA_9P_BUSY) return 0;
        /* A read-only visit still owns its entire output budget. */
        if (!rc && unused_output && s->phase != DECLINE && s->request.serial &&
            s->wire->slots[s->request.slot].state == P9_QUEUED) {
            if (s->wire->ring && p9_ring_hint(&s->queues, s->wire->fd))
                return failed(s, SOPHIA_9P_CLOSED);
            rc = p9_output(s->wire, budget, 1);
        }
    }
    return rc ? failed(s, rc) : 0;
}

int sophia_9p_local_interest(struct sophia_9p_local *s, short *stream, short *side)
{
    int writing;
    if (!s || !s->wire || !stream || !side) return SOPHIA_9P_ARGUMENT;
    *side = s->phase == SEND ? POLLOUT : s->phase == RECEIVE ? POLLIN : 0;
    writing = sophia_9p_wants_write(s->wire);
    *stream = POLLIN;
    if (!s->request.serial && (s->phase == BARRIER || s->phase == DECLINE ||
                               s->phase == CONFIRM || s->phase == OPEN ||
                               s->phase == PREPARE)) {
        int slot;
        if (!p9_available(s->wire, &slot)) return 1;
    }
    if (s->wire->ring) {
        int rc = p9_ring_wait(&s->queues, writing);
        return rc < 0 ? failed(s, SOPHIA_9P_INVALID) : rc;
    }
    if (writing) *stream |= POLLOUT;
    return 0;
}

int sophia_9p_local_active(const struct sophia_9p_local *s)
{
    return s && s->phase == ACTIVE;
}
#else
/* No compatible mapping or peer verification. Keep using the role socket. */
int sophia_9p_local_begin(struct sophia_9p_local *s, struct sophia_9p_client *c,
                          uint32_t root, int side, uint64_t now)
{
    (void)root;
    (void)now;
    if (side >= 0) close(side);
    if (!s || s->wire || !c || c->ring || c->terminal || side < 0)
        return SOPHIA_9P_ARGUMENT;
    s->wire = c;
    s->side = s->fd = -1;
    return 0;
}
int sophia_9p_local_service(struct sophia_9p_local *s, size_t budget, uint64_t now)
{
    (void)now;
    return s && s->wire ? sophia_9p_service(s->wire, budget) : SOPHIA_9P_ARGUMENT;
}
int sophia_9p_local_interest(struct sophia_9p_local *s, short *stream, short *side)
{
    if (!s || !s->wire || !stream || !side) return SOPHIA_9P_ARGUMENT;
    *stream = POLLIN | (sophia_9p_wants_write(s->wire) ? POLLOUT : 0);
    *side = 0;
    return 0;
}
int sophia_9p_local_active(const struct sophia_9p_local *s) { (void)s; return 0; }
void sophia_9p_local_end(struct sophia_9p_local *s)
{
    if (s && s->wire) { sophia_9p_close(s->wire); s->wire = NULL; }
}
#endif
