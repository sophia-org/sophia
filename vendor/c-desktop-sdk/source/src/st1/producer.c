#include "producer.h"
#include "../shell_files/internal.h"

void st1_cancel(struct st1 *p)
{
    p->phase = FAILED;
}

static int advance(struct st1 *p, int valid, enum st1_phase next)
{
    p->phase = valid ? next : FAILED;
    return valid ? 0 : -1;
}

struct sophia_sf_negotiate st1_hello(const struct st1 *p)
{
    return (struct sophia_sf_negotiate){TRANSFER_REVISION, TRANSFER_REVISION,
        TRANSFER_BITS | (p->mode == ST1_FRAMES ? UINT64_C(0x40000) : 0)};
}

int st1_welcome(struct st1 *p, const struct sophia_sf_negotiated *w)
{
    return advance(p, p->phase == NEGOTIATING && p->epoch && w->connection_epoch == p->epoch &&
                   w->selected_revision == TRANSFER_REVISION && w->capabilities == (st1_hello(p).required_capabilities | 2),
                   DISCOVERY);
}

struct binding {
    uint64_t grant, channel, allocation, output, output_generation;
    uint32_t width, height;
    int window;
    uint64_t generation, topology, id, resource_generation;
};

static struct binding shell(const struct st1 *p)
{
    return (struct binding){p->epoch, p->epoch, 1, 1, 1, ST1_WIDTH, ST1_HEIGHT, 0, 1, 1, 0, 0};
}

static void scope(uint8_t *b, const char *magic, size_t length, uint64_t epoch, struct binding t)
{
    memcpy(b, magic, 4);
    sf_put(b + 4, length, 4);
    sf_put(b + 8, epoch, 8);
    sf_put(b + 16, t.grant, 8);
    sf_put(b + 24, t.channel, 8);
}

static void target(uint8_t *b, struct binding t)
{
    sf_put(b, t.allocation, 8);
    sf_put(b + 8, t.generation, 8);
    sf_put(b + 16, t.output, 8);
    sf_put(b + 24, t.output_generation, 8);
}

static int discover(struct st1 *p, struct binding t, const uint8_t *b, size_t length)
{
    uint8_t expected[88];
    scope(expected, TRANSFER_MAGIC "D", sizeof expected, p->epoch, t);
    sf_put(expected + 32, t.topology, 8);
    target(expected + 40, t);
    sf_put(expected + 72, t.width, 8);
    sf_put(expected + 80, t.height, 8);
    return advance(p, p->phase == DISCOVERY && p->epoch && length == sizeof expected &&
                   !memcmp(b, expected, sizeof expected), AVAILABLE);
}

int st1_discover(struct st1 *p, const uint8_t *b, size_t length)
{
    return discover(p, shell(p), b, length);
}

static void rectangle(uint8_t *b, struct binding t)
{
    memset(b, 0, 8);
    sf_put(b + 8, t.width, 4);
    sf_put(b + 12, t.height, 4);
}

static void resource(uint8_t *b, struct binding t, uint64_t frame)
{
    sf_put(b, t.id ? t.id : t.window ? 1 : frame, 8);
    sf_put(b + 8, t.id ? t.resource_generation : t.window ? frame : 1, 8);
}

static int offer(struct st1 *p, struct binding t, uint64_t topology, uint8_t out[128])
{
    if (advance(p, p->phase == AVAILABLE && p->frame < UINT64_MAX - 1000002, REQUEST))
        return -1;
    p->frame++;
    scope(out, TRANSFER_MAGIC "O", 128, p->epoch, t);
    sf_put(out + 32, p->frame, 8);
    resource(out + 40, t, p->frame);
    target(out + 56, t);
    sf_put(out + 88, topology, 8);
    sf_put(out + 96, t.width, 4);
    sf_put(out + 100, t.height, 4);
    sf_put(out + 104, t.width * 4, 4);
    sf_put(out + 108, 1, 4);
    rectangle(out + 112, t);
    return 0;
}

int st1_offer(struct st1 *p, uint8_t out[128])
{
    return offer(p, shell(p), 1, out);
}

static int control(struct st1 *p, struct binding t, const uint8_t *b, size_t length,
                   uint64_t sequence, unsigned reason)
{
    uint8_t expected[96] = {0};
    int request = p->phase == REQUEST;
    enum st1_phase released = p->mode == ST1_TRANSFER ? RETIRE :
                              p->frame == 1 ? OPEN : COMMIT;
#if defined(SOPHIA_TEST_PULL) || defined(SOPHIA_APPLICATION_PULL) || defined(SOPHIA_LAUNCHER_PULL)
    const enum st1_phase requested = STATUS; /* Bytes already in the loan. */
#else
    const enum st1_phase requested = SENDING;
#endif
    if (t.window || t.id)
        released = AVAILABLE;
    scope(expected, request ? TRANSFER_MAGIC "Q" : TRANSFER_MAGIC "R", sizeof expected, p->epoch, t);
    sf_put(expected + 32, sequence, 8);
    sf_put(expected + 40, p->frame, 8);
    resource(expected + 48, t, p->frame);
    if (request) {
        rectangle(expected + 64, t);
        sf_put(expected + 80, t.width * t.height * 4, 8);
    }
    if (!request)
        sf_put(expected + 88, reason, 8);
    return advance(p, (request || p->phase == RELEASE) && sequence &&
                   length == sizeof expected && !memcmp(b, expected, sizeof expected),
                   request ? requested : released);
}

int st1_control(struct st1 *p, const uint8_t *b, size_t length, uint64_t sequence)
{
    return control(p, shell(p), b, length, sequence, 0);
}

int st1_sent(struct st1 *p, size_t bytes)
{
    return advance(p, p->phase == SENDING && bytes == ST1_BYTES, STATUS);
}

static int status(struct st1 *p, struct binding t, const struct sophia_sf_resource_status *s)
{
    return advance(p, p->phase == STATUS && s->transaction == p->frame &&
                   s->grant_connection_epoch == p->epoch && s->grant_content_epoch == t.grant &&
                   s->resource_id == (t.window ? 1 : p->frame) &&
                   s->resource_generation == (t.window ? p->frame : 1) &&
                   s->status == 2 && !s->reason && !s->next_ordinal &&
                   s->admitted_bytes == t.width * t.height * 4, RELEASE);
}

int st1_status(struct st1 *p, const struct sophia_sf_resource_status *s)
{
    return status(p, shell(p), s);
}

#if defined(SOPHIA_TEST_PULL) || defined(SOPHIA_APPLICATION_PULL)
static struct binding window(const struct st1_window *w)
{
    return (struct binding){w->grant, w->channel, w->name, w->channel, w->grant,
                            w->width, w->height, 1, 1, 1, 0, 0};
}

int st1_window_discover(struct st1_window *w, const uint8_t *b, size_t length)
{
    if (advance(&w->state, w->state.phase == NEGOTIATING && w->grant && w->channel &&
                w->name && w->width && w->height && w->width <= (4 * 1024 * 1024 / 4) / w->height, DISCOVERY))
        return -1;
    return discover(&w->state, window(w), b, length);
}

int st1_window_offer(struct st1_window *w, uint64_t configure, uint8_t out[128])
{
    if (!configure || configure < w->serial || w->sequence > UINT64_MAX - 3 || !w->width ||
        !w->height || w->width > 1048576 / w->height)
        return advance(&w->state, 0, FAILED);
    w->reason = 0;
    w->serial = configure;
    return offer(&w->state, window(w), configure, out);
}

int st1_window_event(struct st1_window *w, const uint8_t *b, size_t length)
{
    struct st1 *p = &w->state;
    if (!b || w->sequence == UINT64_MAX)
        return advance(p, 0, FAILED);
    ++w->sequence;
    /* A waiting offer may be cancelled before SP1Q. Acceptance still
     * requires STATUS, and only the exact SP1R returns the source. */
    if (length == 88 && (p->phase == STATUS || p->phase == REQUEST)) {
        struct sophia_sf_record r;
        const struct sophia_sf_resource_status *s = &r.value.resource_status;
        if (sophia_sf_decode(b, length, &r) ||
            r.header.kind != SOPHIA_SF_RESOURCE_STATUS || r.header.epoch != p->epoch ||
            r.header.submission || r.header.sequence != w->sequence)
            return advance(p, 0, FAILED);
        if (s->status == 4 && s->reason == 11) {
            w->reason = s->reason;
            return advance(p, s->transaction == p->frame &&
                           s->grant_connection_epoch == p->epoch && s->grant_content_epoch == w->grant &&
                           s->resource_id == 1 && s->resource_generation == p->frame &&
                           !s->next_ordinal && !s->admitted_bytes, RELEASE);
        }
        return status(p, window(w), s);
    }
    return control(p, window(w), b, length, w->sequence, w->reason);
}
#endif

int st1_retired(struct st1 *p)
{
    return advance(p, p->phase == RETIRE, AVAILABLE);
}

int st1_return(struct st1 *p, const struct sophia_sf_resource_released *r)
{
    uint64_t n = p->returned + 1;
    if (p->mode == ST1_FRAMES) {
        if (p->phase != CLOSE && p->phase != CLOSING && p->phase != CLOSED)
            return advance(p, 0, FAILED);
        if (n != 1 || r->transaction != 1000006)
            return advance(p, 0, FAILED);
    } else if (r->transaction != 1000002 + n)
        return advance(p, 0, FAILED);
    if (advance(p, p->phase != FAILED && n <= p->frame &&
                (n < p->frame || p->phase == AVAILABLE) &&
                r->grant_connection_epoch == p->epoch && r->grant_content_epoch == p->epoch &&
                r->resource_id == n && r->resource_generation == 1 && !r->reason, p->phase))
        return -1;
    p->returned = n;
    return 0;
}

#ifdef SOPHIA_LAUNCHER_PULL
#include "launcher.h"
#include "../shell_files/session_internal.h"

static struct binding launcher(const struct sophia_launcher_pull *p)
{
    return (struct binding){p->grant, p->grant, p->allocation, p->output, p->output_generation,
                            p->width, p->height, 0, p->generation, p->topology, p->id,
                            p->id ? p->generations[p->id - 1] : 0};
}

int sophia_launcher_ready(struct sophia_ns *n)
{
    struct sophia_sf_client *c = &n->ss->files;
    struct sophia_launcher_pull *p = c->pull;
    size_t count;
    uint32_t error;
    int r;
    if (!p || c->terminal)
        return SOPHIA_9P_INVALID;
    if (p->loan.phase != DISCOVERY)
        return p->loan.phase == FAILED ? SOPHIA_9P_INVALID : 0;
    r = sf_session_file_result(c, &count, &error);
    if (r == SOPHIA_9P_BUSY)
        return r;
    if (r || !c->ctl_open || discover(&p->loan, launcher(p), p->discovery, count))
        return SOPHIA_9P_INVALID;
    return 0;
}

int sophia_launcher_offer(struct sophia_ns *n, uint64_t topology, void *source,
                          const void *pixels, size_t bytes, uint64_t id)
{
    struct sophia_sf_client *c = &n->ss->files;
    struct sophia_launcher_pull *p = c->pull;
    const struct sophia_sf_allocation_result *a = sophia_ns_allocation(n);
    uint8_t out[128];
    unsigned i;
    if (!a || !p || !source || !pixels || !c->ctl_open || c->terminal ||
        p->loan.phase != AVAILABLE || p->id || !id || id > 2 ||
        p->generations[id - 1] == UINT64_MAX || bytes != p->width * p->height * 4 ||
        a->allocation_request_id != p->request ||
        a->allocation_id != p->allocation || a->allocation_generation != p->generation ||
        topology != p->topology || topology != n->facts_installed ||
        (n->facts_announced && topology != n->facts_announced))
        return SOPHIA_9P_INVALID;
    for (i = 0; i < SOPHIA_NS_RESOURCES; ++i)
        if (n->resources[i].state != SOPHIA_NS_RESOURCE_FREE && n->resources[i].id == id)
            return SOPHIA_9P_INVALID;
    p->id = id;
    ++p->generations[id - 1];
    p->reason = 0;
    if (offer(&p->loan, launcher(p), topology, out))
        return SOPHIA_9P_INVALID;
    memcpy(source, pixels, bytes);
    return sf_session_control_write(c, out, sizeof out);
}

int sf_pull_control(struct sophia_launcher_pull *p, const uint8_t *b, uint64_t sequence)
{
    return !p->id || control(&p->loan, launcher(p), b, 96, sequence, p->reason);
}

int sf_pull_status(struct sophia_launcher_pull *p, const struct sophia_sf_resource_status *s)
{
    int cancel = s->status == 4 && s->reason == 11 && !s->admitted_bytes;
    if (!p->id || (p->loan.phase != STATUS && !(cancel && p->loan.phase == REQUEST)) ||
        s->transaction != p->loan.frame || s->grant_connection_epoch != p->loan.epoch ||
        s->grant_content_epoch != p->grant || s->resource_id != p->id ||
        s->resource_generation != p->generations[p->id - 1] || s->next_ordinal ||
        (!cancel && (s->status != 2 || s->reason || s->admitted_bytes != p->width * p->height * 4)))
        return -1;
    p->reason = s->reason;
    p->loan.phase = RELEASE;
    return 0;
}
#endif
