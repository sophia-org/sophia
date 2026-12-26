#define _POSIX_C_SOURCE 200809L
#include "notification_internal.h"
#include <string.h>
#include <sys/socket.h>

uint64_t p9n_get(const uint8_t *p, unsigned n)
{
    uint64_t v = 0;
    while (n--)
        v = v << 8 | p[n];
    return v;
}
void p9n_put(uint8_t *p, uint64_t v, unsigned n)
{
    unsigned i;
    for (i = 0; i < n; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}
/* The contract's forbidden ranges, inclusive. */
static const uint32_t forbidden[][2] = {
    {0x0000, 0x001F},   {0x007F, 0x009F},   {0x00AD, 0x00AD},   {0x0600, 0x0605},
    {0x061C, 0x061C},   {0x06DD, 0x06DD},   {0x070F, 0x070F},   {0x0890, 0x0891},
    {0x08E2, 0x08E2},   {0x180E, 0x180E},   {0x200B, 0x200F},   {0x2028, 0x202E},
    {0x2060, 0x206F},   {0xFEFF, 0xFEFF},   {0xFFF9, 0xFFFB},   {0x110BD, 0x110BD},
    {0x110CD, 0x110CD}, {0x13430, 0x1343F}, {0x1BCA0, 0x1BCA3}, {0x1D173, 0x1D17A},
    {0xE0001, 0xE0001}, {0xE0020, 0xE007F},
};
int p9n_text(const uint8_t *p, size_t n)
{
    size_t i = 0, k;
    while (i < n) {
        uint32_t c = p[i], min;
        unsigned more;
        if (c < 0x80)
            more = 0, min = 0;
        else if (c >= 0xC2 && c <= 0xDF)
            more = 1, min = 0x80, c &= 0x1F;
        else if (c >= 0xE0 && c <= 0xEF)
            more = 2, min = 0x800, c &= 0x0F;
        else if (c >= 0xF0 && c <= 0xF4)
            more = 3, min = 0x10000, c &= 0x07;
        else
            return 0;
        if (more > n - i - 1)
            return 0;
        for (k = 1; k <= more; k++) {
            if ((p[i + k] & 0xC0) != 0x80)
                return 0;
            c = c << 6 | (p[i + k] & 0x3F);
        }
        /* Overlong, surrogate or beyond Unicode. */
        if (c < min || (c >= 0xD800 && c <= 0xDFFF) || c > 0x10FFFF)
            return 0;
        for (k = 0; k < sizeof forbidden / sizeof *forbidden; k++)
            if (c >= forbidden[k][0] && c <= forbidden[k][1])
                return 0;
        i += more + 1;
    }
    return 1;
}
static int string(const uint8_t *b, size_t *at, size_t n, size_t min, size_t max,
                  struct sophia_notify_text *t)
{
    size_t length;
    if (n - *at < 2)
        return 0;
    length = (size_t)p9n_get(b + *at, 2);
    *at += 2;
    if (length < min || length > max || length > n - *at || !p9n_text(b + *at, length))
        return 0;
    t->bytes = length ? b + *at : NULL;
    t->length = (uint16_t)length;
    *at += length;
    return 1;
}
int p9n_strings(const uint8_t *b, size_t at, size_t n, uint16_t count,
                struct sophia_notify_text *summary, struct sophia_notify_text *body,
                struct sophia_notify_text *labels)
{
    unsigned i;
    if (count > SOPHIA_NOTIFY_MAX_LABELS || at > n ||
        !string(b, &at, n, 1, SOPHIA_NOTIFY_MAX_SUMMARY, summary) ||
        !string(b, &at, n, 0, SOPHIA_NOTIFY_MAX_BODY, body))
        return 0;
    for (i = 0; i < count; i++)
        if (!string(b, &at, n, 1, SOPHIA_NOTIFY_MAX_LABEL, labels + i))
            return 0;
    return at == n;
}
/* As inspection.c: attached, versioned and quiet, with root the only fid. */
static int quiescent(const struct sophia_9p_client *c, uint32_t root)
{
    unsigned i;
    int type;
    socklen_t size = sizeof type;
    if (c->fd < 0 || c->terminal || c->phase != 2 || c->ring || c->barrier_serial ||
        c->confirm_serial || c->rx_used || c->fid_count != 1 || c->fids[0] != root ||
        c->fid_limit < 2 || !c->capacity || c->capacity > SOPHIA_9P_REQUESTS ||
        c->msize < SOPHIA_NOTIFY_MIN_MSIZE)
        return 0;
    for (i = 0; i < 2u * c->capacity; i++)
        if (c->slots[i].state)
            return 0;
    return !getsockopt(c->fd, SOL_SOCKET, SO_TYPE, &type, &size) && type == SOCK_STREAM;
}
int p9n_init(struct sophia_notify_link *l, struct sophia_9p_client *w, uint32_t root,
             uint64_t deadline, uint64_t now)
{
    if (!l || !w || root == SOPHIA_9P_NOFID || deadline <= now || !quiescent(w, root))
        return SOPHIA_9P_ARGUMENT;
    memset(l, 0, sizeof *l);
    l->wire = w;
    l->root = root;
    l->fid = SOPHIA_9P_NOFID;
    l->deadline = deadline;
    l->clock = now;
    l->stage = P9N_WALK;
    return 0;
}
int p9n_fail(struct sophia_notify_link *l, int error)
{
    if (!l->error)
        l->error = error;
    l->stage = P9N_FINISHED;
    l->active = 0;
    return l->error;
}
/* The deadline binds only while an operation is in flight. */
int p9n_tick(struct sophia_notify_link *l, uint64_t now)
{
    if (now < l->clock)
        return p9n_fail(l, SOPHIA_NOTIFY_CLOCK);
    l->clock = now;
    if (l->stage != P9N_READY && l->stage != P9N_FINISHED && now >= l->deadline)
        return p9n_fail(l, SOPHIA_NOTIFY_EXPIRED);
    return 0;
}
int p9n_drive(struct sophia_notify_link *l, const char *name, int flags, const uint8_t *out)
{
    int r;
    switch (l->stage) {
    case P9N_WALK:
        r = sophia_9p_walk(l->wire, l->root, &name, 1, &l->pending, &l->fid);
        break;
    case P9N_OPEN:
        r = sophia_9p_lopen(l->wire, l->fid, (uint32_t)flags, &l->pending);
        break;
    case P9N_READ:
        r = sophia_9p_read(l->wire, l->fid, 0, SOPHIA_NOTIFY_READ_BYTES, &l->pending);
        break;
    case P9N_WRITE:
        r = sophia_9p_write(l->wire, l->fid, 0, out, l->length, &l->pending);
        break;
    default:
        return 0;
    }
    if (r)
        return p9n_fail(l, r < 0 ? r : SOPHIA_9P_INVALID);
    l->active = 1;
    return 0;
}
int p9n_start(struct sophia_notify_link *l, int stage, const uint8_t *out, uint32_t length,
              uint64_t deadline, uint64_t now)
{
    int r;
    if ((r = p9n_tick(l, now)))
        return r;
    l->deadline = deadline;
    l->length = length;
    l->idle = 0;
    l->stage = stage;
    return p9n_drive(l, NULL, 0, out);
}
int p9n_step(struct sophia_notify_link *l, size_t budget, uint64_t now, const char *name,
             int flags, struct sophia_9p_reply *reply)
{
    int r;
    if (l->error)
        return l->error;
    if ((r = p9n_tick(l, now)))
        return r;
    if (!l->active)
        return 0;
    if ((r = sophia_9p_service(l->wire, budget)) < 0)
        return p9n_fail(l, r);
    r = sophia_9p_peek(l->wire, reply);
    if (r == SOPHIA_9P_AGAIN)
        return 0;
    if (r)
        return p9n_fail(l, r);
    if (reply->handle.slot != l->pending.slot || reply->handle.serial != l->pending.serial)
        return p9n_fail(l, SOPHIA_9P_INVALID);
    l->active = 0;
    if (reply->type == 7) {
        r = l->stage == P9N_READ && reply->error == SOPHIA_9P_EAGAIN
                ? 0
                : SOPHIA_NOTIFY_REMOTE;
        if (r)
            l->remote_error = reply->error;
        else
            l->idle = 1, l->stage = P9N_READY;
    } else if (l->stage == P9N_WALK) {
        r = reply->type == 111 && reply->count == 1 && !reply->qid.type ? 0 : SOPHIA_9P_INVALID;
        l->stage = P9N_OPEN;
    } else if (l->stage == P9N_OPEN) {
        r = reply->type == 13 && !reply->qid.type &&
                    (!reply->iounit || reply->iounit >= SOPHIA_NOTIFY_READ_BYTES)
                ? 0
                : SOPHIA_9P_INVALID;
        l->stage = P9N_READY;
    } else {
        /* A read or write reply for the caller to judge. */
        return 1;
    }
    if (sophia_9p_consume(l->wire, reply->handle) && !r)
        r = SOPHIA_9P_INVALID;
    if (r)
        return p9n_fail(l, r);
    return p9n_drive(l, name, flags, NULL);
}
int p9n_finish(struct sophia_notify_link *l, const struct sophia_9p_reply *reply, int verdict)
{
    if (sophia_9p_consume(l->wire, reply->handle) && !verdict)
        verdict = SOPHIA_9P_INVALID;
    return verdict ? p9n_fail(l, verdict) : 0;
}
void p9n_close(struct sophia_notify_link *l)
{
    l->stage = P9N_FINISHED;
    l->active = 0;
}
