#define _GNU_SOURCE
#include "pull.h"
#include "../application_files/wire.h"
#include "../portal_files/handoff_internal.h"
#include <fcntl.h>
#include <linux/magic.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/vfs.h>
#include <unistd.h>

static int read_for(const struct sophia_app_result *r, enum sophia_app_file file, uint64_t window)
{
    return r && r->op == SOPHIA_APP_READ && r->file == file && r->window == window;
}

int sophia_pull_hello(struct sophia_pull *p, struct sophia_app_client *a,
                      const struct sophia_app_result *r, unsigned char hello[40])
{
    if (!p || p->app || !a || !a->wire || a->terminal || a->pixel_version != 19 ||
        !hello || !read_for(r, SOPHIA_APP_PIXEL_CHANNEL, 0) ||
        !sm_px_decode(PX_APP, PX_CHANNEL_FILE, r->data, r->bytes, &p->channel) ||
        p->channel.kind != PX_CHANNEL_SETTINGS ||
        p->channel.value[PX_CHANNEL] != a->channel_generation)
        return -1;
    p->app = a;
    p->image = -1;
    memset(hello, 0, 40);
    hello[0] = 40;
    hello[4] = 19;
    hello[6] = 1;
    hello[8] = 3;
    app_put(hello + 16, p->channel.value[PX_CONNECTION], 8);
    app_put(hello + 24, p->channel.value[PX_CHANNEL], 8);
    return 0;
}

int sophia_pull_send(struct sophia_pull *p, int image, const unsigned char hello[40])
{
    if (!p || !p->app || !hello || p->image >= 0 ||
        !p9_handoff_same_peer(p->app->wire->fd, image) ||
        send(image, hello, 40, MSG_DONTWAIT | MSG_NOSIGNAL) != 40)
        return -1;
    p->image = image;
    return 0;
}

static size_t extent(const struct sophia_pull *p, struct sm_px_configure c,
                     uint32_t *width, uint32_t *height)
{
    const uint64_t *v = p->channel.value;
    uint64_t x = ((uint64_t)c.width * c.scale + 60) / 120;
    uint64_t y = ((uint64_t)c.height * c.scale + 60) / 120;
    if (!c.width || !c.height || !c.scale || x > v[PX_MAX_WIDTH] || y > v[PX_MAX_HEIGHT] ||
        x > UINT32_MAX || y > UINT32_MAX)
        return 0;
    *width = x ? (uint32_t)x : 1;
    *height = y ? (uint32_t)y : 1;
    size_t n = sm_px_image_bytes(4194304, *width, *height);
    return n <= v[PX_MAX_SLOT_BYTES] && n <= v[PX_MAX_GRANT_BYTES] ? n : 0;
}

int sophia_pull_fits(const struct sophia_pull *p, struct sm_px_configure c)
{
    uint32_t x, y;
    size_t n = extent(p, c, &x, &y);
    return c.window == p->loan.name && n && n <= p->capacity;
}

static const struct sophia_app_slot *configured(const struct sophia_pull *p, uint64_t window)
{
    const struct sophia_app_client *a = p->app;
    if (!a || a->terminal || !a->channel_ready)
        return NULL;
    for (unsigned i = 0; i < SOPHIA_APP_FILES; ++i) {
        const struct sophia_app_slot *s = &a->files[i];
        if (s->file == SOPHIA_APP_EVENTS && s->window == window &&
            s->opened && !s->ended && s->configure && !s->ack)
            return s;
    }
    return NULL;
}

/* Close all installed rights on malformed or truncated packets. */
static int receive(int image, uint8_t packet[88])
{
    union { struct cmsghdr align; unsigned char bytes[CMSG_SPACE(sizeof(int))]; } control;
    struct iovec iov = {packet, 88};
    struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = control.bytes,
                         .msg_controllen = sizeof control.bytes};
    ssize_t n = recvmsg(image, &msg, MSG_CMSG_CLOEXEC | MSG_DONTWAIT);
    if (n < 0)
        return -1;
    int fd = -1, valid = n == 88 && !(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC));
    for (struct cmsghdr *h = CMSG_FIRSTHDR(&msg); h; h = CMSG_NXTHDR(&msg, h)) {
        if (h->cmsg_level != SOL_SOCKET || h->cmsg_type != SCM_RIGHTS) {
            valid = 0;
            continue;
        }
        size_t bytes = h->cmsg_len - CMSG_LEN(0);
        if (bytes != sizeof(int))
            valid = 0;
        for (size_t i = 0; i + sizeof(int) <= bytes; i += sizeof(int)) {
            int next;
            memcpy(&next, CMSG_DATA(h) + i, sizeof next);
            if (fd >= 0) {
                close(next);
                valid = 0;
            } else {
                fd = next;
            }
        }
    }
    if (valid)
        return fd;
    if (fd >= 0)
        close(fd);
    return -1;
}

static int suitable(int fd, size_t bytes)
{
    struct stat st;
    struct statfs fs;
    int flags = fcntl(fd, F_GETFL);
    return fd >= 3 && flags >= 0 && (flags & (O_ACCMODE | O_APPEND | O_PATH)) == O_RDWR &&
           fcntl(fd, F_GETFD) == FD_CLOEXEC &&
           fcntl(fd, F_GET_SEALS) == (F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL) &&
           !fstat(fd, &st) && S_ISREG(st.st_mode) && !st.st_nlink && st.st_size == (off_t)bytes &&
           !fstatfs(fd, &fs) && fs.f_type == TMPFS_MAGIC;
}

int sophia_pull_receive(struct sophia_pull *p, uint64_t window)
{
    int image = p->image;
    const struct sophia_app_slot *s = configured(p, window);
    struct st1_window *w = &p->loan;
    if (!s || s->configure != 1 || p->capacity || !p9_handoff_same_peer(p->app->wire->fd, image))
        return -1;
    struct sm_px_configure c = {window, 1, s->width, s->height, s->scale};
    p->capacity = extent(p, c, &w->width, &w->height);
    if (!p->capacity)
        return -1;
    int fd = receive(image, p->packet);
    if (fd < 0)
        return -1;
    w->state.epoch = p->channel.value[PX_CONNECTION];
    w->grant = p->channel.value[PX_GRANT];
    w->channel = p->channel.value[PX_CHANNEL];
    w->name = window;
    if (!suitable(fd, p->capacity) || st1_window_discover(w, p->packet, sizeof p->packet)) {
        close(fd);
        return -1;
    }
    p->source = fd;
    w->state.phase = DISCOVERY;
    return 0;
}

int sophia_pull_bind(struct sophia_pull *p, const struct sophia_app_result *r)
{
    int fd = p->source;
    if (fd < 3 || p->loan.state.phase != DISCOVERY)
        return -1;
    p->source = -1;
    void *map = MAP_FAILED;
    if (read_for(r, SOPHIA_APP_PULL, p->loan.name) && r->bytes == sizeof p->packet &&
        !memcmp(p->packet, r->data, r->bytes) && suitable(fd, p->capacity))
        map = mmap(NULL, p->capacity, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    if (map == MAP_FAILED) {
        st1_cancel(&p->loan.state);
        return -1;
    }
    p->mapping = map;
    p->loan.state.phase = AVAILABLE;
    return 0;
}

int sophia_pull_draw(struct sophia_pull *p, struct sm_px_configure c, sm_px_fill fill, void *arg)
{
    struct st1_window *w = &p->loan;
    const struct sophia_app_slot *s = configured(p, w->name);
    unsigned char offer[128];
    if (!s || w->state.phase != AVAILABLE || !fill || c.serial != s->configure ||
        c.window != s->window || c.width != s->width || c.height != s->height || c.scale != s->scale)
        return -1;
    size_t n = extent(p, c, &w->width, &w->height);
    if (!n || n > p->capacity || st1_window_offer(w, c.serial, offer) ||
        !fill(arg, p->mapping, n) ||
        sophia_app_write_pixel(p->app, SOPHIA_APP_PULL, w->name, offer, sizeof offer)) {
        st1_cancel(&w->state);
        return -1;
    }
    return 0;
}

int sophia_pull_event(struct sophia_pull *p, const struct sophia_app_result *r)
{
    if (!read_for(r, SOPHIA_APP_PULL, p->loan.name))
        return -1;
    return st1_window_event(&p->loan, r->data, r->bytes);
}

void sophia_pull_drop(struct sophia_pull *p)
{
    if (p->source >= 3)
        close(p->source);
    p->source = -1;
    if (p->mapping)
        munmap(p->mapping, p->capacity);
    p->mapping = NULL;
    st1_cancel(&p->loan.state);
}
