/* One window, one offer at a time. Replacements wait for Released,
 * never for Presented. The two ring objects have fixed addresses. */
#include "colour.h"
#include <inttypes.h>
#include <string.h>
#ifdef __linux__

static int send_command(struct growth *g)
{
    g->retry = 0;
    return sophia_app_write_pixel(&g->session->app, SOPHIA_APP_PIXEL_RING,
                                  g->active->window, g->command, g->bytes);
}

static int request(struct growth *g)
{
    g->stage = ASKING;
    g->bytes = 96;
    g->backoff = 2;
    g->deadline = 0;
    report("COLOUR request slots=%u capacity=%zu", g->other->slots, g->other->capacity);
    return send_command(g);
}

int grow(struct growth *g, struct sm_px_configure size)
{
    if (g->stage != IDLE)
        return 0;
    struct session *s = g->session;
    unsigned char unused[40];
    /* Same connection and Channel, no second Hello. */
    if (g->number == UINT64_MAX ||
        sm_px_accept_stall_and_session_loss_v2(g->other, s->settings.data,
                                               s->settings.bytes, unused) ||
        sm_px_request_growth(g->other, s->ready.data, s->ready.bytes, size,
                             ++g->number, PREFERENCE, g->command))
        return -1;
    g->other->sequence = g->active->sequence;
    return request(g);
}

int growth_tick(struct growth *g)
{
    uint64_t now = now_ms();
    if (g->deadline && now >= g->deadline)
        return -1;
    if (!g->retry || now < g->retry)
        return 0;
    return send_command(g);
}

int growth_source(struct growth *g)
{
    unsigned char record[72];
    if (g->stage != SOURCE)
        return -1;
    int fd = source(record, g->deadline);
    if (fd < 0 || sm_px_bind_fd(g->other, g->grant.data, g->grant.bytes,
                                record, sizeof record, fd, g->command))
        return -1;
    g->stage = VALIDATING;
    g->bytes = 56;
    g->backoff = 2;
    return send_command(g);
}

static void finish(struct growth *g)
{
    sm_px_drop(g->other);
    g->stage = IDLE;
    g->retry = g->deadline = 0;
}

static int switch_ring(struct growth *g, const struct sophia_app_result *r)
{
    struct sm_px_producer *old = g->active;
    if (sm_px_ready(g->other, r->data, r->bytes) || sm_px_replace(old, g->other))
        return -1;
    g->active = g->other;
    g->other = old;
    /* Pending presentations are keyed by frame across the whole window.
     * The previous slot has already been released. */
    /* Growth only. The last answered size fits this larger ring.
     * Never carry over the old slot's damage baseline. */
    g->active->answered = old->answered;
    g->active->answered_width = old->answered_width;
    g->active->answered_height = old->answered_height;
    memcpy(g->active->pending, old->pending, sizeof old->pending);
    memset(old->pending, 0, sizeof old->pending);
    struct sm_px_record cmd = {.kind = PX_DISCARD};
    cmd.value[PX_CONNECTION] = old->channel.value[PX_CONNECTION];
    cmd.value[PX_CHANNEL] = old->channel.value[PX_CHANNEL];
    cmd.value[PX_GRANT] = old->channel.value[PX_GRANT];
    cmd.value[PX_RING] = old->ring;
    cmd.value[PX_RING_GENERATION] = old->ring_generation;
    g->bytes = sm_px_encode_version(PX_V2, PX_APP, PX_CONTROL, &cmd, g->command, 56);
    if (g->bytes != 56)
        return -1;
    g->stage = DISCARDING;
    g->deadline = 0;
    g->backoff = 2;
    report("COLOUR ring configure=%" PRIu64 " capacity=%zu", g->active->configure,
           g->active->capacity);
    return send_command(g);
}

int growth_reply(struct growth *g, const struct sophia_app_result *r, int status)
{
    if (g->stage == IDLE)
        return -1;
    if (status) {
        if (r->op != SOPHIA_APP_WRITE)
            return -1;
        if (r->remote_error == SOPHIA_9P_ESTALE && g->stage == VALIDATING) {
            /* Validation may have expired before RingMapped. Read the
             * refusal once on the original deadline. Never retry the map. */
            g->stage = REFUSAL_ONLY;
            return sophia_app_read_pixel(&g->session->app, SOPHIA_APP_PIXEL_RING,
                                         g->active->window);
        }
        if (r->remote_error == SOPHIA_9P_ESTALE && g->stage == DISCARDING) {
            finish(g);
            return 0;
        }
        if (r->remote_error != SOPHIA_9P_EAGAIN)
            return -1;
        unsigned limit = g->stage == ASKING ? REQUEST_RETRY_MS : 64;
        g->retry = now_ms() + g->backoff;
        g->backoff = g->backoff * 2 < limit ? g->backoff * 2 : limit;
        return 0;
    }
    if (r->op == SOPHIA_APP_WRITE) {
        /* No ring timer before admission. RingMapped never restarts it. */
        if (g->stage == ASKING)
            g->deadline = now_ms() + g->active->channel.value[PX_VALIDATION_TIMEOUT_MS] +
                          RING_DELIVERY_MS;
        return sophia_app_read_pixel(&g->session->app, SOPHIA_APP_PIXEL_RING, g->active->window);
    }
    struct sm_px_record event;
    if (r->op != SOPHIA_APP_READ ||
        !sm_px_decode_version(PX_V2, PX_APP, PX_EVENT, r->data, r->bytes, &event))
        return -1;
    const uint64_t *v = event.value;
    const uint64_t *live = g->active->channel.value;
    struct sm_px_producer *next = g->other;
    if (v[PX_CONNECTION] != live[PX_CONNECTION] || v[PX_CHANNEL] != live[PX_CHANNEL] ||
        v[PX_GRANT] != live[PX_GRANT] || v[PX_SEQUENCE] <= g->active->sequence)
        return -1;
    if (g->stage == DISCARDING) {
        if (event.kind != PX_CLOSED || v[PX_REASON] != 4 || v[PX_RING] != next->ring ||
            v[PX_RING_GENERATION] != next->ring_generation)
            return -1;
        g->active->sequence = v[PX_SEQUENCE];
        finish(g);
        return 0;
    }
    if (v[PX_REQUEST_NUMBER] != g->number || v[PX_SEQUENCE] <= next->sequence)
        return -1;
    if (event.kind == PX_REFUSED) {
        if (v[PX_RING] != next->ring || v[PX_RING_GENERATION] != next->ring_generation)
            return -1;
        g->active->sequence = v[PX_SEQUENCE];
        if (g->stage == ASKING) {
            int retry = 0;
            if (g->number == UINT64_MAX ||
                sm_px_retry_exact(next, r->data, r->bytes, g->number + 1, &retry, g->command))
                return -1;
            if (retry) {
                ++g->number;
                return request(g);
            }
        } else if (g->stage != VALIDATING && g->stage != REFUSAL_ONLY) {
            return -1;
        }
        g->refused = next->configure;
        report("COLOUR growth refused configure=%" PRIu64, g->refused);
        finish(g);
        return 0;
    }
    if (g->stage == ASKING && event.kind == PX_GRANTED && !v[PX_REUSED]) {
        g->grant = *r;
        g->stage = SOURCE;
        return 0;
    }
    if (g->stage == VALIDATING && event.kind == PX_READY)
        return switch_ring(g, r);
    return -1;
}
#endif
