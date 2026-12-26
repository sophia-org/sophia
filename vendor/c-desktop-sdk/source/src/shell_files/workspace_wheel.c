/* WheelSteps, event 59, and IndicatorStep, submission 282 (Sophia t040). Only
 * the revision codecs reach them, at revision 10; sophia_sf_decode and
 * sophia_sf_encode refuse both kinds. A WheelSteps body is an ActionAck body
 * with the signed count in place of the disposition. */
#include "roles_internal.h"

#define COUNT_AT 112u

static int check(const struct sophia_sf_record *r)
{
    const struct sophia_sf_wheel_steps *w = &r->value.wheel_steps;
    const struct sophia_sf_indicator_step *s = &r->value.indicator_step;
    struct sophia_sf_action_ack ack;
    if (!r->header.epoch)
        return -1;
    if (r->header.kind == SOPHIA_SF_INDICATOR_STEP)
        return !r->header.submission || r->header.sequence || !s->transaction ||
                       s->grant_connection_epoch != r->header.epoch || !s->grant_content_epoch ||
                       !s->event_id || !s->snapshot_generation
                   ? -1
                   : 0;
    ack = w->ack;
    ack.disposition = 1;
    return r->header.submission || !r->header.sequence || w->ack.disposition ||
                   ack.grant_connection_epoch != r->header.epoch || !ack.target_id ||
                   !ack.target_generation || !ack.action_id || !w->steps ||
                   w->steps < -SOPHIA_SF_MAX_WHEEL_STEPS || w->steps > SOPHIA_SF_MAX_WHEEL_STEPS
               ? -1
               : sf_check_action_ack(&ack);
}
int sf_workspace_wheel_encode(uint8_t *b, size_t capacity, const struct sophia_sf_record *r,
                              size_t *written)
{
    const struct sophia_sf_indicator_step *s = &r->value.indicator_step;
    size_t n = r->header.kind == SOPHIA_SF_INDICATOR_STEP ? SOPHIA_SF_INDICATOR_STEP_BYTES
                                                          : SOPHIA_SF_WHEEL_STEPS_BYTES;
    if (check(r))
        return -1;
    if (capacity < n)
        return -4;
    sf_put(b, n, 4);
    sf_put(b + 4, 1, 2);
    sf_put(b + 6, r->header.kind, 2);
    sf_put(b + 8, r->header.epoch, 8);
    sf_put(b + 16, r->header.submission, 8);
    sf_put(b + 24, r->header.sequence, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    if (r->header.kind == SOPHIA_SF_INDICATOR_STEP) {
        sf_put(b, s->transaction, 8);
        sf_put(b + 8, s->grant_connection_epoch, 8);
        sf_put(b + 16, s->grant_content_epoch, 8);
        sf_put(b + 24, s->event_id, 8);
        sf_put(b + 32, s->snapshot_generation, 8);
    } else {
        sf_put_action_ack(b, &r->value.wheel_steps.ack);
        sf_put(b + COUNT_AT, (uint64_t)r->value.wheel_steps.steps, 2);
    }
    *written = n;
    return 0;
}
int sf_workspace_wheel_decode(const uint8_t *b, size_t n, struct sophia_sf_record *out)
{
    struct sophia_sf_record r;
    struct sophia_sf_indicator_step *s = &r.value.indicator_step;
    uint8_t body[SOPHIA_SF_WHEEL_STEPS_BYTES - SOPHIA_SF_HEADER_BYTES];
    memset(&r, 0, sizeof(r));
    r.header.kind = (uint16_t)sf_get(b + 6, 2);
    if (n != (r.header.kind == SOPHIA_SF_INDICATOR_STEP ? SOPHIA_SF_INDICATOR_STEP_BYTES
                                                        : SOPHIA_SF_WHEEL_STEPS_BYTES) ||
        sf_get(b, 4) != n || sf_get(b + 4, 2) != 1)
        return -1;
    r.header.epoch = sf_get(b + 8, 8);
    r.header.submission = sf_get(b + 16, 8);
    r.header.sequence = sf_get(b + 24, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    if (r.header.kind == SOPHIA_SF_INDICATOR_STEP) {
        s->transaction = sf_get(b, 8);
        s->grant_connection_epoch = sf_get(b + 8, 8);
        s->grant_content_epoch = sf_get(b + 16, 8);
        s->event_id = sf_get(b + 24, 8);
        s->snapshot_generation = sf_get(b + 32, 8);
    } else {
        memcpy(body, b, sizeof(body));
        sf_put(body + COUNT_AT, 1, 2);
        if (sf_take_action_ack(body, &r.value.wheel_steps.ack))
            return -1;
        r.value.wheel_steps.ack.disposition = 0;
        r.value.wheel_steps.steps = (int16_t)sf_signed(b + COUNT_AT, 2);
    }
    if (check(&r))
        return -1;
    *out = r;
    return 0;
}
