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
#if defined(SOPHIA_TEST_PULL) || defined(SOPHIA_APPLICATION_PULL) || defined(SOPHIA_LAUNCHER_PULL) || defined(SOPHIA_PANEL_PAIR)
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

#ifdef SOPHIA_PANEL_PAIR
#include "panel.h"

static struct binding site(const struct panel *p, unsigned i)
{
    const struct sophia_sf_allocation_result *a = &p->site[i];
    return (struct binding){p->grant,
                            p->channel,
                            a->allocation_id,
                            a->output_id,
                            a->output_generation,
                            a->pixel_width,
                            a->pixel_height,
                            0,
                            a->allocation_generation,
                            p->topology,
                            p->active ? p->active->id : 0,
                            p->active ? p->active->generation : 0};
}

int panel_ready(const struct panel *p)
{
    return p->wire && !p->wire->terminal && p->loan.phase == AVAILABLE && !p->writing && !p->active &&
           !p->filling;
}

static int discover_site(struct panel *p, const struct sophia_sf_allocation_result *a, unsigned i)
{
    const struct sophia_sf_allocation_result *bar = &p->site[0];
    if (!a->allocation_id || !a->allocation_generation || !a->output_id || !a->output_generation ||
        !a->scale_generation || !a->scale_numerator || !a->scale_denominator || a->status != 1 ||
        a->reason || a->grant_connection_epoch != p->loan.epoch || a->grant_content_epoch != p->grant ||
        !a->pixel_width || !a->pixel_height || a->pixel_width > PANEL_BYTES / 4 / a->pixel_height ||
        a->pixel_width > p->limits.max_width_px || a->pixel_height > p->limits.max_height_px ||
        a->pixel_width * a->pixel_height * 4 > p->limits.max_resource_bytes ||
        a->parent_id != (i ? bar->allocation_id : 0) ||
        a->parent_generation != (i ? bar->allocation_generation : 0))
        return -1;
    if (i &&
        (!p->limits.max_popouts_per_output || p->limits.max_allocations_per_output < 2 ||
         a->pixel_width > 1024 || a->pixel_height > 1024 ||
         a->pixel_width > p->limits.max_popout_extent_px ||
         a->pixel_height > p->limits.max_popout_extent_px || !panel_ready(p) || p->shown[1] ||
         p->next[1] || (p->site[1].allocation_id && !p->dismissed) ||
         a->allocation_id == bar->allocation_id || a->output_id != bar->output_id ||
         a->output_generation != bar->output_generation ||
         a->scale_generation != bar->scale_generation || a->scale_numerator != bar->scale_numerator ||
         a->scale_denominator != bar->scale_denominator ||
         (a->allocation_id == p->site[1].allocation_id &&
          a->allocation_generation <= p->site[1].allocation_generation)))
        return -1;
    if (sophia_9p_read(p->wire, p->fid, 0, 136, &p->op))
        return -1;
    p->site[i] = *a;
    p->loan.phase = DISCOVERY;
    p->dismissed = 0;
    return 0;
}

int panel_bind(struct panel *p, struct sophia_9p_client *wire, uint32_t fid,
               const struct sophia_sf_negotiate *h, const struct sophia_sf_negotiated *w,
               const struct sophia_sf_limits *limits, const struct sophia_sf_allocation_result *a,
               uint64_t channel, uint64_t topology, void *source, size_t capacity)
{
    if (!p || p->wire || !wire || !h || !w || !a || !channel || !topology || !source ||
        capacity != PANEL_BYTES || !a->grant_content_epoch || !limits ||
        limits->grant_connection_epoch != w->connection_epoch ||
        limits->grant_content_epoch != a->grant_content_epoch || !limits->max_resource_ids ||
        !limits->max_live_resources || h->minimum_revision != 19 || h->maximum_revision != 19 ||
        h->required_capabilities != PANEL_REQUIRED || w->selected_revision != 19 ||
        w->capabilities != PANEL_WELCOME || !w->connection_epoch || !w->limits_published)
        return -1;
    p->limits = *limits;
    p->wire = wire;
    p->fid = fid;
    p->source = source;
    p->loan.epoch = w->connection_epoch;
    p->grant = a->grant_content_epoch;
    p->channel = channel;
    p->topology = topology;
    return discover_site(p, a, 0);
}

int panel_popout(struct panel *p, const struct sophia_sf_allocation_result *a)
{
    return !a ? -1 : discover_site(p, a, 1);
}

int panel_release_popout(struct panel *p, uint64_t id, uint64_t generation)
{
    if (!id || p->dismissed || p->site[1].allocation_id != id ||
        p->site[1].allocation_generation != generation)
        return -1;
    /* Keep the loan's original binding through both Rwrite and SP1R. */
    p->dismissed = 1;
    /* Keep shown[1] for the eventual bar-only commit. */
    return 0;
}

static void finish(struct panel *p)
{
    if (p->loan.phase == AVAILABLE && !p->writing) {
        p->active->admitted = !p->reason;
        p->active = NULL;
    }
}

int panel_reply(struct panel *p, const struct sophia_9p_reply *r)
{
    if (!r || r->handle.serial != p->op.serial || r->handle.slot != p->op.slot)
        return advance(&p->loan, 0, FAILED);
    if (p->loan.phase == DISCOVERY) {
        unsigned i, count = p->site[1].allocation_id ? 2 : 1;
        uint8_t b[136];
        size_t n = 40 + 48 * count;
        scope(b, "SP1D", n, p->loan.epoch, site(p, 0));
        sf_put(b + 32, p->topology, 8);
        for (i = 0; i < count; i++) {
            struct binding t = site(p, i);
            uint8_t *row = b + 40 + 48 * i;
            target(row, t);
            sf_put(row + 32, t.width, 8);
            sf_put(row + 40, t.height, 8);
        }
        return advance(&p->loan, r->type == 117 && r->count == n && r->data && !memcmp(b, r->data, n),
                       AVAILABLE);
    }
    if (p->loan.phase == FAILED || !p->writing || r->type != 119 || r->count != 128)
        return advance(&p->loan, 0, FAILED);
    p->writing = 0;
    finish(p);
    return 0;
}

uint8_t *panel_fill(struct panel *p, uint64_t id, uint64_t generation, size_t bytes)
{
    unsigned i = id != p->site[0].allocation_id;
    struct binding t = site(p, i);
    if (!panel_ready(p) || !id || t.allocation != id || generation != t.generation ||
        (i && p->dismissed) || bytes != t.width * t.height * 4)
        return NULL;
    p->filling = i + 1;
    return p->source;
}

void panel_abort(struct panel *p)
{
    p->filling = 0;
}

int panel_offer(struct panel *p, uint64_t id, uint64_t generation)
{
    unsigned i, live = 0, index = p->filling - 1;
    struct panel_resource *r;
    uint8_t out[128];
    if (!id || !generation || index > 1 || (index && p->dismissed) || p->loan.phase != AVAILABLE)
        return -1;
    for (i = 0; i < PANEL_IDS && p->resources[i].id && p->resources[i].id != id; ++i) {
    }
    if (i == PANEL_IDS || i >= p->limits.max_resource_ids)
        return -1;
    r = &p->resources[i];
    /* New IDs share a high-water mark, including cancelled offers. */
    if (!r->id && i && id <= p->resources[i - 1].id)
        return -1;
    for (i = 0; i < PANEL_IDS && p->resources[i].id; ++i)
        live += p->resources[i].admitted;
    if (live >= p->limits.max_live_resources || r->admitted || (r->id && r->target != index) ||
        generation != r->generation + 1)
        return -1;
    *r = (struct panel_resource){
        id,    generation, p->site[index].allocation_id, p->site[index].allocation_generation, 0,
        index, 0};
    p->active = r;
    p->reason = p->filling = 0;
    if (offer(&p->loan, site(p, index), p->topology, out) ||
        sophia_9p_write(p->wire, p->fid, 0, out, sizeof out, &p->op))
        return advance(&p->loan, 0, FAILED);
    p->writing = 1;
    return 0;
}

int panel_event(struct panel *p, const uint8_t *b, size_t n, uint64_t seq)
{
    struct binding t;
    if (!p->active || !b || !seq)
        return advance(&p->loan, 0, FAILED);
    t = site(p, p->active->target);
    if (n == 88) {
        struct sophia_sf_record r;
        const struct sophia_sf_resource_status *s = &r.value.resource_status;
        if (sophia_sf_decode(b, n, &r) || r.header.kind != SOPHIA_SF_RESOURCE_STATUS ||
            r.header.sequence != seq || r.header.submission || r.header.epoch != p->loan.epoch ||
            s->transaction != p->loan.frame || s->grant_connection_epoch != p->loan.epoch ||
            s->grant_content_epoch != t.grant || s->resource_id != t.id ||
            s->resource_generation != t.resource_generation || s->next_ordinal)
            return advance(&p->loan, 0, FAILED);
        p->reason = s->reason;
        if (s->status == 4 && s->reason == 11 && !s->admitted_bytes)
            return advance(&p->loan, p->loan.phase == REQUEST || p->loan.phase == STATUS, RELEASE);
        return advance(&p->loan,
                       p->loan.phase == STATUS && s->status == 2 && !s->reason &&
                           s->admitted_bytes == t.width * t.height * 4,
                       RELEASE);
    }
    if (control(&p->loan, t, b, n, seq, p->reason))
        return -1;
    finish(p);
    return 0;
}
#endif
