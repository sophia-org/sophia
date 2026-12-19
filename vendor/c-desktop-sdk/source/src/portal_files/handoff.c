#define _POSIX_C_SOURCE 200809L
#include "handoff_internal.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

enum {
    WALK = 1,
    OPEN,
    AWAIT_OFFER,
    READ_OFFER,
    OFFERED,
    SEND_FD,
    WRITE,
    AWAIT_RECEIPT,
    READ_RECEIPT,
    AWAIT_FD,
    DONE,
    CANCELLED,
    CLOSED
};

static uint64_t get(const uint8_t *p, unsigned n)
{
    uint64_t v = 0;
    while (n--)
        v = v << 8 | p[n];
    return v;
}
static void put(uint8_t *p, uint64_t v, unsigned n)
{
    unsigned i;
    for (i = 0; i < n; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}
static int file_operation(uint16_t op)
{
    return op == SOPHIA_HANDOFF_OPEN || op == SOPHIA_HANDOFF_SAVE;
}
static int alnum(uint8_t c)
{
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}
/* type/subtype, each starting alphanumeric, no parameters. */
static int media_type(const uint8_t *t, size_t n)
{
    size_t i, slash = n;
    for (i = 0; i < n; i++) {
        if (t[i] == '/') {
            if (slash != n)
                return 0;
            slash = i;
        } else if (!alnum(t[i]) && !memchr("!#$&^_.+-", t[i], 9)) {
            return 0;
        }
    }
    return slash != n && slash > 0 && slash + 1 < n && alnum(t[0]) && alnum(t[slash + 1]);
}
/* Visible ASCII without backslash, with the operation's exact scheme. */
static int uri(uint16_t op, const uint8_t *u, size_t n)
{
    static const char *const schemes[] = {"http://", "https://", "mailto:", "tel:"};
    const char *scheme = schemes[op - SOPHIA_HANDOFF_HTTP];
    size_t k = strlen(scheme), i;
    for (i = 0; i < n; i++)
        if (u[i] < 0x21 || u[i] > 0x7e || u[i] == '\\')
            return 0;
    if (n <= k || memcmp(u, scheme, k))
        return 0;
    /* http and https need a nonempty authority. */
    return op > SOPHIA_HANDOFF_HTTPS || (u[k] != '/' && u[k] != '?' && u[k] != '#');
}
/* The 32-byte header. The offer fixes transfer and source generation. */
static int header(struct sophia_handoff *s, const uint8_t *b, const char *magic, int first)
{
    uint64_t transfer = get(b + 16, 8), source = get(b + 24, 8);
    if (memcmp(b, magic, 4) || get(b + 4, 2) != s->operation || get(b + 8, 8) != s->generation ||
        !transfer || !source)
        return 0;
    if (first) {
        s->transfer = transfer;
        s->source_generation = source;
        return 1;
    }
    return transfer == s->transfer && source == s->source_generation;
}
static int decode_offer(struct sophia_handoff *s, const uint8_t *b, size_t n)
{
    struct sophia_handoff_offer *o = &s->offer;
    size_t at = SOPHIA_HANDOFF_HEADER_BYTES, i, j, length = 0;
    unsigned count;
    if (n < SOPHIA_HANDOFF_HEADER_BYTES || n > SOPHIA_HANDOFF_READ_BYTES || !header(s, b, "SHO1", 1))
        return 0;
    count = (unsigned)get(b + 6, 2);
    if (!count || count > SOPHIA_HANDOFF_MAX_TYPES)
        return 0;
    memcpy(s->offer_bytes, b, n);
    memset(o, 0, sizeof *o);
    for (i = 0; i < count; i++) {
        if (at >= n)
            return 0;
        length = s->offer_bytes[at++];
        if (!length || length > n - at || !media_type(s->offer_bytes + at, length))
            return 0;
        /* Distinct, compared exactly. */
        for (j = 0; j < i; j++)
            if (o->lengths[j] == length && !memcmp(o->types[j], s->offer_bytes + at, length))
                return 0;
        o->lengths[i] = (uint8_t)length;
        o->types[i] = s->offer_bytes + at;
        at += length;
    }
    if (at != n)
        return 0;
    if (!file_operation(s->operation) &&
        (count != 1 || length != 13 || memcmp(o->types[0], "text/uri-list", 13)))
        return 0;
    o->operation = s->operation;
    o->count = (uint16_t)count;
    o->generation = s->generation;
    o->transfer = s->transfer;
    o->source_generation = s->source_generation;
    return 1;
}
static int decode_receipt(struct sophia_handoff *s, const uint8_t *b, size_t n)
{
    uint64_t count;
    if (n < SOPHIA_HANDOFF_SELECTION_BYTES || !header(s, b, "SHR1", 0) ||
        get(b + 6, 2) != s->index)
        return 0;
    count = get(b + 32, 8);
    if (file_operation(s->operation)) {
        if (n != SOPHIA_HANDOFF_SELECTION_BYTES || count > SOPHIA_HANDOFF_MAX_FILE ||
            (s->operation == SOPHIA_HANDOFF_SAVE && count != s->length))
            return 0;
    } else {
        if (!count || count > SOPHIA_HANDOFF_MAX_URI ||
            n != SOPHIA_HANDOFF_SELECTION_BYTES + count ||
            !uri(s->operation, b + SOPHIA_HANDOFF_SELECTION_BYTES, (size_t)count))
            return 0;
        memcpy(s->uri, b + SOPHIA_HANDOFF_SELECTION_BYTES, (size_t)count);
    }
    memcpy(s->receipt, b, SOPHIA_HANDOFF_SELECTION_BYTES);
    s->bytes = count;
    return 1;
}
static void drop(int *fd)
{
    if (*fd >= 0)
        close(*fd);
    *fd = -1;
}
/* Terminal: close every held descriptor and scrub retained bytes. */
static int fail(struct sophia_handoff *s, int r)
{
    drop(&s->side);
    drop(&s->file);
    drop(&s->outgoing);
    memset(&s->offer, 0, sizeof s->offer);
    memset(&s->result, 0, sizeof s->result);
    memset(s->offer_bytes, 0, sizeof s->offer_bytes);
    memset(s->uri, 0, sizeof s->uri);
    memset(s->packet, 0, sizeof s->packet);
    s->active = 0;
    return s->error = r;
}
static int finished(const struct sophia_handoff *s)
{
    return s->stage == DONE || s->stage == CANCELLED;
}
static int tick(struct sophia_handoff *s, uint64_t now)
{
    if (now < s->clock)
        return fail(s, SOPHIA_HANDOFF_CLOCK);
    s->clock = now;
    if (!finished(s) && now >= s->deadline)
        return fail(s, SOPHIA_HANDOFF_EXPIRED);
    return 0;
}
static int drive(struct sophia_handoff *s)
{
    static const char *name = "handoff-v1";
    int r;
    switch (s->stage) {
    case WALK:
        r = sophia_9p_walk(s->wire, s->root, &name, 1, &s->pending, &s->fid);
        break;
    case OPEN:
        r = sophia_9p_lopen(s->wire, s->fid, 2, &s->pending);
        break;
    case READ_OFFER:
    case READ_RECEIPT:
        r = sophia_9p_read(s->wire, s->fid, 0, SOPHIA_HANDOFF_READ_BYTES, &s->pending);
        break;
    case WRITE:
        r = sophia_9p_write(s->wire, s->fid, 0, s->out, sizeof s->out, &s->pending);
        break;
    default:
        return 0;
    }
    if (r)
        return fail(s, r < 0 ? r : SOPHIA_9P_INVALID);
    s->active = 1;
    return 0;
}
/* Open: the descriptor counts only once it matches the receipt. */
static int finish_open(struct sophia_handoff *s)
{
    uint8_t extra[40];
    uint64_t bytes;
    int fd = -1, r;
    if (memcmp(s->packet, "SHF1", 4) || memcmp(s->packet + 4, s->receipt + 4, 36) ||
        !p9_handoff_sealed(s->file, &bytes) || bytes != s->bytes)
        return fail(s, SOPHIA_9P_INVALID);
    /* A second packet already waiting is a replay. One sent later is
     * discarded unread when the channel closes. */
    r = p9_handoff_receive(s->side, extra, &fd);
    memset(extra, 0, sizeof extra);
    if (r == 1)
        close(fd);
    if (r == 1 || (r < 0 && r != SOPHIA_9P_CLOSED))
        return fail(s, SOPHIA_9P_INVALID);
    drop(&s->side);
    s->stage = DONE;
    return 0;
}
static int complete(struct sophia_handoff *s)
{
    struct sophia_handoff_result *r = &s->result;
    r->operation = s->operation;
    r->index = s->index;
    r->generation = s->generation;
    r->transfer = s->transfer;
    r->source_generation = s->source_generation;
    r->bytes = s->bytes;
    r->uri = file_operation(s->operation) ? NULL : s->uri;
    if (s->operation == SOPHIA_HANDOFF_OPEN) {
        s->stage = AWAIT_FD;
        return s->file >= 0 ? finish_open(s) : 0;
    }
    drop(&s->side);
    s->stage = DONE;
    return 0;
}
static int accept_reply(struct sophia_handoff *s, const struct sophia_9p_reply *r)
{
    if (r->type == 7) {
        if ((s->stage == READ_OFFER || s->stage == READ_RECEIPT) && r->error == EAGAIN) {
            s->idle = 1;
            s->stage = s->stage == READ_OFFER ? AWAIT_OFFER : AWAIT_RECEIPT;
            return 0;
        }
        s->remote_error = r->error;
        return SOPHIA_HANDOFF_REMOTE;
    }
    switch (s->stage) {
    case WALK:
        if (r->type != 111 || r->count != 1 || r->qid.type)
            return SOPHIA_9P_INVALID;
        s->stage = OPEN;
        return 0;
    case OPEN:
        if (r->type != 13 || r->qid.type ||
            (r->iounit && r->iounit < SOPHIA_HANDOFF_READ_BYTES))
            return SOPHIA_9P_INVALID;
        s->stage = AWAIT_OFFER;
        return 0;
    case READ_OFFER:
        if (r->type != 117 || !r->data || !decode_offer(s, r->data, r->count))
            return SOPHIA_9P_INVALID;
        s->stage = OFFERED;
        return 0;
    case WRITE:
        /* Only the full count acknowledges, and acknowledgement is not success. */
        if (r->type != 119 || r->count != SOPHIA_HANDOFF_SELECTION_BYTES)
            return SOPHIA_9P_INVALID;
        if (!s->index) {
            drop(&s->side);
            s->stage = CANCELLED;
        } else {
            s->stage = AWAIT_RECEIPT;
        }
        return 0;
    case READ_RECEIPT:
        if (r->type != 117 || !r->data || !decode_receipt(s, r->data, r->count))
            return SOPHIA_9P_INVALID;
        return complete(s);
    default:
        return SOPHIA_9P_INVALID;
    }
}
/* Open accepts one descriptor, only after its selection was written. */
static int receive(struct sophia_handoff *s)
{
    int fd = -1, r;
    if (s->operation != SOPHIA_HANDOFF_OPEN || s->side < 0 || s->file >= 0 || finished(s))
        return 0;
    r = p9_handoff_receive(s->side, s->packet, &fd);
    if (r <= 0)
        return r;
    if (s->stage < WRITE || !s->index) {
        close(fd);
        return SOPHIA_9P_INVALID;
    }
    s->file = fd;
    return 0;
}
static int send_file(struct sophia_handoff *s)
{
    int r = p9_handoff_send(s->side, s->packet, s->outgoing);
    if (r <= 0)
        return r;
    /* The descriptor has left: never resend it. */
    drop(&s->outgoing);
    drop(&s->side);
    s->stage = WRITE;
    return drive(s);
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
        c->msize < SOPHIA_HANDOFF_MIN_MSIZE)
        return 0;
    for (i = 0; i < 2u * c->capacity; i++)
        if (c->slots[i].state)
            return 0;
    return !getsockopt(c->fd, SOL_SOCKET, SO_TYPE, &type, &size) && type == SOCK_STREAM;
}
int sophia_handoff_init(struct sophia_handoff *s, struct sophia_9p_client *w, uint32_t root,
                        uint16_t operation, uint64_t generation, int side, uint64_t deadline_ms,
                        uint64_t now_ms)
{
    int file = file_operation(operation);
    if (!s || !w || root == SOPHIA_9P_NOFID || !quiescent(w, root) ||
        operation < SOPHIA_HANDOFF_OPEN || operation > SOPHIA_HANDOFF_TEL || !generation ||
        deadline_ms <= now_ms || deadline_ms - now_ms > SOPHIA_HANDOFF_MAX_WAIT_MS ||
        file != (side >= 0))
        goto refuse;
    if (file && !p9_handoff_files_supported()) {
        close(side);
        return SOPHIA_HANDOFF_UNAVAILABLE;
    }
    memset(s, 0, sizeof *s);
    s->wire = w;
    s->root = root;
    s->fid = SOPHIA_9P_NOFID;
    s->operation = operation;
    s->generation = generation;
    s->side = side;
    s->file = s->outgoing = -1;
    s->deadline = deadline_ms;
    s->clock = now_ms;
    /* Verify the pairing before any file operation on the stream. */
    if (file && !p9_handoff_same_peer(w->fd, side))
        return fail(s, SOPHIA_9P_INVALID);
    s->stage = WALK;
    return drive(s);
refuse:
    if (side >= 0)
        close(side);
    return SOPHIA_9P_ARGUMENT;
}
int sophia_handoff_dispatch(struct sophia_handoff *s, size_t budget, uint64_t now_ms)
{
    struct sophia_9p_reply reply;
    int r;
    if (!s)
        return SOPHIA_9P_ARGUMENT;
    if (s->error)
        return s->error;
    if ((r = tick(s, now_ms)))
        return r;
    if (s->stage == SEND_FD) {
        if ((r = send_file(s)) < 0)
            return fail(s, r);
        if (s->stage == SEND_FD)
            return 0;
    }
    if ((r = receive(s)))
        return fail(s, r);
    if (s->stage == AWAIT_FD && s->file >= 0)
        return finish_open(s);
    if (!s->active)
        return 0;
    r = sophia_9p_service(s->wire, budget);
    if (r < 0)
        return fail(s, r);
    r = sophia_9p_peek(s->wire, &reply);
    if (r == SOPHIA_9P_AGAIN)
        return 0;
    if (r)
        return fail(s, r);
    if (reply.handle.slot != s->pending.slot || reply.handle.serial != s->pending.serial)
        return fail(s, SOPHIA_9P_INVALID);
    s->active = 0;
    r = accept_reply(s, &reply);
    if (sophia_9p_consume(s->wire, reply.handle) && !r)
        r = SOPHIA_9P_INVALID;
    if (r || s->error)
        return r ? fail(s, r) : s->error;
    return drive(s);
}
int sophia_handoff_wants_write(const struct sophia_handoff *s)
{
    return s && !s->error && s->wire && sophia_9p_wants_write(s->wire);
}
int sophia_handoff_side(const struct sophia_handoff *s, short *events)
{
    if (!s || !events || s->error || s->side < 0 || finished(s))
        return -1;
    if (s->stage == SEND_FD)
        *events = POLLOUT;
    else if (s->operation == SOPHIA_HANDOFF_OPEN && s->file < 0)
        *events = POLLIN;
    else
        return -1;
    return s->side;
}
int sophia_handoff_ready(const struct sophia_handoff *s)
{
    return s && !s->error && (s->stage == AWAIT_OFFER || s->stage == AWAIT_RECEIPT);
}
int sophia_handoff_idle(const struct sophia_handoff *s)
{
    return sophia_handoff_ready(s) && s->idle;
}
int sophia_handoff_poll(struct sophia_handoff *s, uint64_t now_ms)
{
    int r;
    if (!sophia_handoff_ready(s))
        return SOPHIA_9P_ARGUMENT;
    if ((r = tick(s, now_ms)))
        return r;
    s->idle = 0;
    s->stage = s->stage == AWAIT_OFFER ? READ_OFFER : READ_RECEIPT;
    return drive(s);
}
int sophia_handoff_offer(const struct sophia_handoff *s, const struct sophia_handoff_offer **o)
{
    if (!s || !o || s->error || s->stage != OFFERED)
        return 0;
    *o = &s->offer;
    return 1;
}
static void selection(struct sophia_handoff *s, uint16_t index, uint64_t length)
{
    memcpy(s->out, "SHS1", 4);
    put(s->out + 4, s->operation, 2);
    put(s->out + 6, index, 2);
    put(s->out + 8, s->generation, 8);
    put(s->out + 16, s->transfer, 8);
    put(s->out + 24, s->source_generation, 8);
    put(s->out + 32, length, 8);
    /* The descriptor packet repeats the selection from offset 4. */
    memcpy(s->packet, s->out, sizeof s->packet);
    memcpy(s->packet, "SHF1", 4);
    s->index = index;
    s->length = length;
    memset(&s->offer, 0, sizeof s->offer);
    memset(s->offer_bytes, 0, sizeof s->offer_bytes);
}
/* The displayed identity, by value, must be the current offer's. */
static int current(const struct sophia_handoff *s, uint16_t operation, uint64_t generation,
                   uint64_t transfer, uint64_t source_generation)
{
    return s && !s->error && s->stage == OFFERED && operation == s->operation &&
           generation == s->generation && transfer == s->transfer &&
           source_generation == s->source_generation;
}
int sophia_handoff_select(struct sophia_handoff *s, uint16_t operation, uint64_t generation,
                          uint64_t transfer, uint64_t source_generation, uint16_t index,
                          int file_fd, uint64_t now_ms)
{
    uint64_t length = 0;
    int save, r;
    if (!current(s, operation, generation, transfer, source_generation) || !index ||
        index > s->offer.count)
        return SOPHIA_9P_ARGUMENT;
    save = s->operation == SOPHIA_HANDOFF_SAVE;
    if (save != (file_fd >= 0) || (save && !p9_handoff_sealed(file_fd, &length)))
        return SOPHIA_9P_ARGUMENT;
    if ((r = tick(s, now_ms)))
        return r;
    if (save) {
        s->outgoing = fcntl(file_fd, F_DUPFD_CLOEXEC, 0);
        if (s->outgoing < 0)
            return fail(s, SOPHIA_9P_IO);
    }
    selection(s, index, length);
    if (!save) {
        s->stage = WRITE;
        return drive(s);
    }
    s->stage = SEND_FD;
    r = send_file(s);
    return r < 0 ? fail(s, r) : s->error;
}
int sophia_handoff_cancel(struct sophia_handoff *s, uint16_t operation, uint64_t generation,
                          uint64_t transfer, uint64_t source_generation, uint64_t now_ms)
{
    int r;
    if (!current(s, operation, generation, transfer, source_generation))
        return SOPHIA_9P_ARGUMENT;
    if ((r = tick(s, now_ms)))
        return r;
    selection(s, 0, 0);
    memset(s->packet, 0, sizeof s->packet);
    s->stage = WRITE;
    return drive(s);
}
int sophia_handoff_cancelled(const struct sophia_handoff *s)
{
    return s && !s->error && s->stage == CANCELLED;
}
int sophia_handoff_result(const struct sophia_handoff *s, const struct sophia_handoff_result **r)
{
    if (!s || !r || s->error || s->stage != DONE)
        return 0;
    *r = &s->result;
    return 1;
}
int sophia_handoff_take_file(struct sophia_handoff *s)
{
    int fd;
    if (!s || s->error || s->stage != DONE || s->operation != SOPHIA_HANDOFF_OPEN)
        return -1;
    fd = s->file;
    s->file = -1;
    return fd;
}
void sophia_handoff_close(struct sophia_handoff *s)
{
    if (!s)
        return;
    fail(s, s->error ? s->error : SOPHIA_9P_CLOSED);
    memset(s->receipt, 0, sizeof s->receipt);
    memset(s->out, 0, sizeof s->out);
    s->stage = CLOSED;
}
