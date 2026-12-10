#define _GNU_SOURCE
#include "control.h"
#include "internal.h"
#if SOPHIA_CONTROL_RING
#include "../shell_files/internal.h"
#include "../image_producer/internal.h"
#include <errno.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

enum { IDLE, WALK, OPEN, PREPARE, SEND, RECEIVE, BARRIER, CONFIRM, DECLINE, ACTIVE, ENDED };

int ss_control_pending(const struct sophia_ss_image *img)
{
    return img && img->control.phase >= WALK && img->control.phase <= DECLINE;
}
short ss_control_events(const struct sophia_ss_image *img)
{
    return img->control.phase == SEND ? POLLOUT : 0;
}
void ss_control_close(struct sophia_ss_image *img)
{
    struct sophia_ss_control *c = &img->control;
    if (!c->phase || c->phase == ENDED)
        return;
    if (img->session && img->session->files.control_image == img) {
        struct sophia_sf_client *f = &img->session->files;
        f->control_image = NULL;
        f->wire->ring = NULL;
        sophia_9p_close(f->wire);
    }
    if (c->fd >= 0)
        close(c->fd);
    p9_ring_close(&c->queues);
    c->fd = -1;
    c->phase = ENDED;
}
static void packet(uint8_t b[48], const char *magic, const struct sophia_or_identity *i)
{
    sf_put(b, 48, 4);
    memcpy(b + 4, magic, 4);
    sf_put(b + 8, i->connection_epoch, 8);
    sf_put(b + 16, i->content_epoch, 8);
    sf_put(b + 24, i->channel_generation, 8);
    sf_put(b + 32, i->ring, 8);
    sf_put(b + 40, i->ring_generation, 8);
}
/* The kernel installs each right before the packet can be validated. */
static int receive_ready(int sock, const uint8_t expected[48], struct sophia_9p_ring *queues)
{
    uint8_t payload[48];
    struct iovec iov = { payload, sizeof payload };
    union { struct cmsghdr align; char bytes[256]; } control;
    struct msghdr msg = { 0 };
    struct cmsghdr *h;
    ssize_t n;
    int fd = -1, valid;
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.bytes;
    msg.msg_controllen = sizeof control.bytes;
    n = recvmsg(sock, &msg, MSG_DONTWAIT | MSG_CMSG_CLOEXEC);
    if (n < 0)
        return errno == EAGAIN || errno == EINTR ? 0 : -1;
    valid = n == sizeof payload && !(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC)) &&
            !memcmp(payload, expected, sizeof payload);
    for (h = CMSG_FIRSTHDR(&msg); h; h = CMSG_NXTHDR(&msg, h)) {
        size_t length = h->cmsg_len - CMSG_LEN(0), at;
        int rights = h->cmsg_level == SOL_SOCKET && h->cmsg_type == SCM_RIGHTS;
        /* SCM_PIDFD also installs a descriptor, even though we refuse the packet. */
        if (!rights || length != sizeof(int))
            valid = 0;
        if (rights || (h->cmsg_level == SOL_SOCKET && h->cmsg_type == 4)) {
            for (at = 0; at + sizeof(int) <= length; at += sizeof(int)) {
                int next;
                memcpy(&next, CMSG_DATA(h) + at, sizeof next);
                if (fd < 0)
                    fd = next;
                else {
                    valid = 0;
                    close(next);
                }
            }
        }
    }
    if (fd < 0)
        return -1;
    valid = valid && p9_ring_connect(queues, fd) == 0;
    close(fd);
    return valid ? 1 : -1;
}
static int current(const struct sophia_ss_image *img, uint64_t now)
{
    const struct sophia_or_identity *a = &img->control.identity, *b = &img->ring.registration.identity;
    return now < img->control.deadline && img->ring.state == SOPHIA_SS_RING_READY &&
           img->producer.channel == SOPHIA_IPC_READY && !img->lost &&
           a->connection_epoch == b->connection_epoch && a->content_epoch == b->content_epoch &&
           a->channel_generation == b->channel_generation && a->ring == b->ring &&
           a->ring_generation == b->ring_generation;
}
/* Descriptor I/O belongs to the existing image poll source. */
int ss_control_side(struct sophia_ss_image *img, short *events, uint64_t now)
{
    uint8_t b[48];
    int r, sock = img->producer.fd;
    struct sophia_ss_control *c = &img->control;
    if (!ss_control_pending(img))
        return 0;
    if (!current(img, now))
        return SOPHIA_9P_INVALID;
    if (c->phase == SEND && (*events & POLLOUT)) {
        packet(b, "Q1OF", &c->identity);
        r = ip_send_packet(sock, b, sizeof b, c->fd);
        if (r < 0)
            return SOPHIA_9P_IO;
        if (r) {
            close(c->fd);
            c->fd = -1;
            c->phase = RECEIVE;
        }
    }
    if (c->phase == RECEIVE && (*events & POLLIN)) {
        packet(b, "Q1RD", &c->identity);
        r = receive_ready(sock, b, &c->queues);
        if (r < 0)
            return SOPHIA_9P_INVALID;
        *events &= (short)~POLLIN;
        if (r)
            c->phase = BARRIER;
    }
    return 0;
}
int ss_control_drive(struct sophia_ss_image *img, uint64_t now)
{
    struct sophia_ss_control *c = &img->control;
    struct sophia_sf_client *f = &img->session->files;
    struct sophia_9p_client *wire = f->wire;
    const char *name = "control-ring-v1";
    int r;
    if (c->phase == IDLE) {
        if (f->profile != SOPHIA_SF_BAR ||
            (f->welcome.selected_revision != SOPHIA_SF_REVISION_OWNED_RING &&
             f->welcome.selected_revision != SOPHIA_SFT_REVISION) ||
            img->config.dma_buf || img->ring.state != SOPHIA_SS_RING_READY)
            return 0;
        c->identity = img->ring.registration.identity;
        c->deadline = now > UINT64_MAX - 2000 ? UINT64_MAX : now + 2000;
        c->fd = -1;
        c->phase = WALK;
        f->control_image = img;
    }
    if (!ss_control_pending(img))
        return 0;
    if (!current(img, now))
        return SOPHIA_9P_INVALID;
    if (c->request.serial)
        return 0;
    switch (c->phase) {
    case WALK: r = sophia_9p_walk(wire, f->root, &name, 1, &c->request, &c->fid); break;
    case OPEN: r = sophia_9p_lopen(wire, c->fid, 0, &c->request); break;
    case PREPARE: case BARRIER:
        r = sophia_9p_read(wire, c->fid, c->phase == BARRIER, 1, &c->request);
        if (!r && c->phase == BARRIER) {
            wire->barrier_serial = c->request.serial;
            wire->barrier_slot = c->request.slot;
        }
        break;
    case CONFIRM: case DECLINE:
        r = sophia_9p_clunk(wire, c->fid, &c->request);
        if (!r && c->phase == CONFIRM)
            wire->confirm_serial = c->request.serial;
        break;
    default: return 0;
    }
    return r == SOPHIA_9P_BUSY ? 0 : r;
}
int ss_control_reply(struct sophia_ss_image *img, const struct sophia_9p_reply *r)
{
    struct sophia_ss_control *c = &img->control;
    struct sophia_9p_client *wire = img->session->files.wire;
    c->request.serial = 0;
    switch (c->phase) {
    case WALK:
        if (r->type == 7 && r->error == ENOENT) {
            c->phase = ENDED;
            img->session->files.control_image = NULL;
            return 0;
        }
        if (r->type != 111 || r->count != 1) break;
        c->phase = OPEN;
        return 0;
    case OPEN:
        if (r->type != 13) break;
        c->phase = PREPARE;
        return 0;
    case PREPARE:
        if (r->type == 7 && r->error == EAGAIN) {
            c->phase = DECLINE;
            return 0;
        }
        if (r->type != 117 || r->count != 1 || *r->data != 'P') break;
        c->fd = p9_ring_create(&c->queues);
        c->phase = c->fd < 0 ? DECLINE : SEND;
        return 0;
    case BARRIER:
        if (r->type != 117 || r->count != 1 || *r->data != 'R' || wire->rx_used) break;
        wire->ring = &c->queues;
        c->phase = CONFIRM;
        return 0;
    case CONFIRM:
        if (r->type != 121) break;
        wire->barrier_serial = wire->confirm_serial = 0;
        c->phase = ACTIVE;
        return 0;
    case DECLINE:
        if (r->type != 121) break;
        c->phase = ENDED;
        img->session->files.control_image = NULL;
        return 0;
    }
    return SOPHIA_9P_INVALID;
}
#endif
int sophia_ss_image_uses_control_ring(const struct sophia_ss_image *img)
{
#if SOPHIA_CONTROL_RING
    return img && img->control.phase == ACTIVE;
#else
    (void)img;
    return 0;
#endif
}
