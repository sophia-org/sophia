/* Draft shell revision 22: each AllocationResult against its AllocationRequest. */
#include "requests.h"
#include "../shell_files/internal.h"

enum { ACQUIRE = 1, CHANGE, RELEASE };
enum { GRANTED = 1, REJECTED, RELEASED, INVALIDATED };

int sf_r22_requests_init(struct sf_r22_requests *r, const struct sf_r22_limits *limits)
{
    const struct sophia_sf_limits *v = limits ? &limits->base.base : NULL;
    if (!r || !v || v->max_pending_allocation_requests > SF_R22_MAX_REQUESTS)
        return -4;
    memset(r, 0, sizeof(*r));
    r->most = v->max_pending_allocation_requests;
    r->max_width = v->max_width_px;
    r->max_height = v->max_height_px;
    r->max_bytes = v->max_resource_bytes;
    r->max_popout = v->max_popout_extent_px;
    r->max_margin = v->max_margin_logical;
    return 0;
}

static const struct sf_r22_target *held(const struct sf_r22_client *c, uint64_t id)
{
    uint32_t i;
    for (i = 0; i < c->held_count; i++)
        if (c->held[i].allocation_id == id)
            return &c->held[i];
    return NULL;
}

/* Would another request about this allocation collide? It has a child, or a request that
 * names it has no answer. */
static int busy(const struct sf_r22_requests *r, const struct sf_r22_client *c,
                const struct sf_r22_target *v, int children)
{
    uint32_t i;
    for (i = 0; i < r->count; i++)
        if (r->open[i].base.prior_id == v->allocation_id ||
            (children && r->open[i].base.parent_id == v->allocation_id))
            return 1;
    /* A binding has one bar, so what else is on it is a child of that bar. */
    for (i = 0; children && v->role == SF_R22_BAR && i < c->held_count; i++)
        if (c->held[i].role != SF_R22_BAR && c->held[i].binding_generation == v->binding_generation)
            return 1;
    return 0;
}

static int asked(const struct sf_r22_requests *r, uint32_t role, uint64_t binding)
{
    uint32_t i;
    for (i = 0; i < r->count; i++)
        if (r->open[i].base.operation == ACQUIRE && r->open[i].base.role == role &&
            (!binding || r->open[i].binding_generation == binding))
            return 1;
    return 0;
}

static int has_popout(const struct sf_r22_client *c)
{
    uint32_t i;
    for (i = 0; i < c->held_count && c->held[i].role != SF_R22_POPOUT; i++)
        ;
    return i < c->held_count;
}

static int margin_ok(const struct sf_r22_requests *r, int16_t v)
{
    return (v < 0 ? -(int32_t)v : v) <= (int32_t)r->max_margin;
}

static void aim(struct sf_r22_allocation_request *v, const struct sf_r22_target *at)
{
    v->base.output_id = at->output_id;
    v->base.output_generation = at->output_generation;
    v->binding_generation = at->binding_generation;
}

int sf_r22_requests_make(struct sf_r22_requests *r, const struct sf_r22_client *c,
                         const struct sophia_sf_allocation_request *want, uint64_t binding,
                         uint8_t out[SF_R22_REQUEST_BYTES])
{
    struct sf_r22_allocation_request v = {{0}, {0}, 0};
    const struct sf_r22_target *prior = NULL, *bar = NULL;
    size_t n;
    uint32_t i;
    int go = 0;
    if (!r || !c || !want || !out || !want->transaction || want->operation < ACQUIRE ||
        want->operation > RELEASE)
        return -4;
    if (c->ended)
        return -1;
    if (want->operation == RELEASE) {
        v.base.transaction = want->transaction;
        v.base.operation = RELEASE;
        v.base.edge = 1; /* it has to name one */
    } else
        v.base = *want;
    v.base.parent_id = v.base.parent_generation = v.base.prior_id = v.base.prior_generation = 0;
    if (want->operation != ACQUIRE) {
        prior = held(c, want->prior_id);
        if (!prior)
            return -1;
        v.base.role = (uint16_t)prior->role;
        v.base.prior_id = prior->allocation_id;
        v.base.prior_generation = prior->allocation_generation;
        aim(&v, prior);
        go = !busy(r, c, prior, 1) &&
             (want->operation == RELEASE || sf_r22_client_may_change(c, prior->allocation_id));
        for (i = 0; want->operation == CHANGE && prior->role == SF_R22_POPOUT && i < c->held_count;
             i++)
            if (c->held[i].role == SF_R22_BAR &&
                c->held[i].binding_generation == prior->binding_generation)
                bar = &c->held[i];
    } else if (want->role == SF_R22_BAR) {
        for (i = 0; i < c->bindings.count; i++)
            if (binding && c->bindings.rows[i].binding_generation == binding) {
                v.base.output_id = c->bindings.rows[i].output_id;
                v.base.output_generation = c->bindings.rows[i].output_generation;
                v.binding_generation = binding;
                go = sf_r22_client_may_ask(c, binding) && !asked(r, SF_R22_BAR, binding);
            }
        if (!v.binding_generation)
            return -1;
    } else if (want->role == SF_R22_POPOUT) {
        bar = held(c, want->parent_id);
        if (!bar)
            return -1;
        aim(&v, bar);
        go = sf_r22_client_may_change(c, bar->allocation_id) && !busy(r, c, bar, 0) &&
             !has_popout(c) && !asked(r, SF_R22_POPOUT, 0) && c->popouts;
    } else
        return -4;
    if (bar) {
        v.base.parent_id = bar->allocation_id;
        v.base.parent_generation = bar->allocation_generation;
    }
    v.base.grant_connection_epoch = c->connection_epoch;
    v.base.grant_content_epoch = c->content_epoch;
    v.base.allocation_request_id = r->last_id + 1;
    /* The queue gives the submission its number. */
    v.header = (struct sophia_sf_header){SOPHIA_SF_ALLOCATION_REQUEST, c->connection_epoch, 1, 0};
    /* The codec knows the shape of each role and operation. */
    if (!margin_ok(r, v.base.margin_top) || !margin_ok(r, v.base.margin_right) ||
        !margin_ok(r, v.base.margin_bottom) || !margin_ok(r, v.base.margin_left) ||
        sf_r22_request_encode(out, SF_R22_REQUEST_BYTES, &v, &n))
        return -4;
    if (!go || r->count >= r->most)
        return -1;
    sf_put(out + 16, 0, 8);
    r->last_id++;
    r->tickets[r->count] = 0;
    r->open[r->count++] = v;
    return 0;
}

static uint32_t find(const struct sf_r22_requests *r, uint64_t id)
{
    uint32_t i;
    for (i = 0; i < r->count && r->open[i].base.allocation_request_id != id; i++)
        ;
    return i;
}

static void answered(struct sf_r22_requests *r, uint32_t i)
{
    r->count--;
    r->open[i] = r->open[r->count];
    r->tickets[i] = r->tickets[r->count];
}

void sf_r22_requests_refused(struct sf_r22_requests *r, uint64_t id)
{
    const uint32_t i = find(r, id);
    if (i < r->count)
        answered(r, i);
}

/* The codec has refused a grant with a reason, or with no id, scale or size, so none is as
 * asked by a release, which has size 0. The client compares the generation of a change with what it holds. */
static int as_asked(const struct sf_r22_requests *r, const struct sophia_sf_allocation_request *q,
                    const struct sophia_sf_allocation_result *v)
{
    const uint32_t width = q->role == SF_R22_POPOUT && r->max_popout < r->max_width ? r->max_popout
                                                                                    : r->max_width;
    const uint32_t height = q->role == SF_R22_POPOUT && r->max_popout < r->max_height
                                ? r->max_popout
                                : r->max_height;
    return (q->operation == ACQUIRE
                ? v->allocation_generation == 1
                : v->allocation_id == q->prior_id) &&
           v->parent_id == q->parent_id && v->parent_generation == q->parent_generation &&
           v->margin_top == q->margin_top && v->margin_right == q->margin_right &&
           v->margin_bottom == q->margin_bottom && v->margin_left == q->margin_left &&
           v->logical_width == q->desired_width && v->logical_height == q->desired_height &&
           v->acknowledged_anchor_x == q->anchor_x && v->acknowledged_anchor_y == q->anchor_y &&
           v->acknowledged_anchor_width == q->anchor_width &&
           v->acknowledged_anchor_height == q->anchor_height &&
           v->pixel_width <= width && v->pixel_height <= height &&
           (uint64_t)v->pixel_width * v->pixel_height * 4 <= r->max_bytes;
}

/* Session ends no allocation that an unanswered request names, so the parent is there. */
static int has_parent(const struct sf_r22_client *c, const struct sophia_sf_allocation_request *q)
{
    const struct sf_r22_target *bar = q->parent_id ? held(c, q->parent_id) : NULL;
    return !q->parent_id || (bar && bar->allocation_generation == q->parent_generation);
}

static int answers(const struct sf_r22_requests *r, const struct sf_r22_client *c, uint32_t at,
                   const struct sf_r22_allocation_result *v)
{
    const struct sf_r22_allocation_request *q = &r->open[at];
    if (v->base.status == INVALIDATED)
        return held(c, v->base.allocation_id) != NULL;
    if (at == r->count || v->base.transaction != q->base.transaction ||
        v->base.output_id != q->base.output_id ||
        v->base.output_generation != q->base.output_generation ||
        v->binding_generation != q->binding_generation)
        return 0;
    if (v->base.status == GRANTED)
        return has_parent(c, &q->base) && as_asked(r, &q->base, &v->base);
    if (v->base.status == REJECTED)
        return v->base.reason != 0;
    return q->base.operation == RELEASE && !v->base.reason &&
           v->base.allocation_id == q->base.prior_id &&
           held(c, v->base.allocation_id);
}

int sf_r22_requests_result(struct sf_r22_requests *r, struct sf_r22_client *c, const void *src,
                           size_t bytes)
{
    struct sf_r22_allocation_result v;
    uint32_t at, role = 0;
    if (!r || !c || !src)
        return -4;
    if (c->ended)
        return -1;
    if (sf_r22_result_decode(src, bytes, &v))
        return sf_r22_client_end(c);
    at = find(r, v.base.allocation_request_id);
    if (!answers(r, c, at, &v))
        return sf_r22_client_end(c);
    if (v.base.status != INVALIDATED) {
        role = r->open[at].base.role;
        answered(r, at);
    }
    return sf_r22_client_result(c, src, bytes, role);
}
