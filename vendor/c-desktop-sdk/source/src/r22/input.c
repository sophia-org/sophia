/* Draft shell revision 22: input. See input.h. */
#include "input.h"
#include "../shell_files/internal.h"

void sf_r22_input_init(struct sf_r22_input *in, const struct sf_r22_limits *v)
{
    memset(in, 0, sizeof(*in));
    in->limits = v->base;
    sf_r20_pointer_start(&in->state, &v->base);
}

static int pointer(uint16_t kind)
{
    return kind >= SF_R20_POINTER_HOVER && kind <= SF_R20_POINTER_STEPS;
}

int sf_r22_input_kind(uint16_t kind) { return kind == SOPHIA_SF_ACTION || pointer(kind); }

/* Can Session know this place? */
static int known(const struct sf_r22_client *c, const struct sf_r22_streams *s, uint64_t output,
                 uint64_t output_generation, uint64_t candidate, uint64_t id, uint64_t generation)
{
    uint32_t i;
    if (candidate > s->last_candidate || id > c->highest_allocation)
        return 0;
    for (i = 0; i < c->held_count; i++)
        if (c->held[i].allocation_id == id)
            return c->held[i].output_id == output &&
                   c->held[i].output_generation == output_generation &&
                   generation <= c->held[i].allocation_generation;
    return 1;
}

static const struct sf_r20_place *place(const struct sf_r20_pointer *v)
{
    switch (v->header.kind) {
    case SF_R20_POINTER_HOVER:
        return v->value.hover.state == 1 ? &v->value.hover.place : NULL;
    case SF_R20_POINTER_PRESS:
        return &v->value.press.place;
    case SF_R20_POINTER_STEPS:
        return &v->value.steps.place;
    default: /* the others name a press */
        return NULL;
    }
}

int sf_r22_input_event(struct sf_r22_input *in, const struct sf_r22_client *c,
                       const struct sf_r22_streams *s, const void *src, size_t bytes)
{
    struct sophia_sf_record r;
    struct sf_r20_pointer v;
    const struct sf_r20_place *at;
    if (!in || !c || !s || !src || bytes < SOPHIA_SF_HEADER_BYTES || c->ended)
        return -1;
    if (!pointer((uint16_t)sf_get((const uint8_t *)src + 6, 2))) {
        const struct sophia_sf_action *a = &r.value.action;
        return sf_r20_action_decode(src, bytes, &in->limits, &r) ||
                       !known(c, s, a->output_id, a->output_generation, a->candidate_generation,
                              a->allocation_id, a->allocation_generation) ||
                       sf_r20_pointer_action(&in->state, a) < 0
                   ? -1
                   : 0;
    }
    if (sf_r20_pointer_decode(src, bytes, &v))
        return -1;
    at = place(&v);
    if (at && (!known(c, s, at->output_id, at->output_generation, at->candidate_generation,
                      at->allocation_id, at->allocation_generation) ||
               (v.header.kind == SF_R20_POINTER_HOVER && in->state.hovering &&
                in->state.hover.output_id != at->output_id)))
        return -1;
    if (sf_r20_pointer_event(&in->state, &v))
        return -1;
    in->pointer = v;
    return 0;
}

int sf_r22_input_answer(struct sf_r22_input *in, struct sf_r22_streams *s, uint64_t event,
                        uint16_t disposition, void *out, size_t room, size_t *written)
{
    struct sf_r20_pointer_state next;
    struct sophia_sf_action a;
    struct sophia_sf_record r = {0};
    if (!in || !s || !out || !written || disposition < 1 || disposition > 2)
        return -4;
    next = in->state;
    if (!sf_r20_pointer_answer(&next, event, &a))
        return -1;
    r.header = (struct sophia_sf_header){SOPHIA_SF_ACTION_ACK, a.grant_connection_epoch, 1, 0};
    r.value.action_ack = (struct sophia_sf_action_ack){
        s->last_transaction + 1, a.grant_connection_epoch, a.grant_content_epoch,
        a.output_id,             a.output_generation,      a.candidate_generation,
        a.presentation_epoch,    a.interaction_generation, a.allocation_id,
        a.allocation_generation, a.target_id,              a.target_generation,
        a.action_id,             a.event_id,               disposition};
    if (sophia_sf_encode(out, room, &r, written))
        return -4;
    sf_put((uint8_t *)out + 16, 0, 8); /* the queue gives its number */
    in->state = next;
    s->last_transaction++;
    if (disposition == 1 && a.kind == 1) {
        if (in->consumed_count == SF_R20_MAX_ACTIONS)
            memmove(in->consumed, in->consumed + 1,
                    --in->consumed_count * sizeof(in->consumed[0]));
        in->consumed[in->consumed_count++] = a;
    }
    return 0;
}

int sf_r22_input_activate(struct sf_r22_input *in, struct sf_r22_streams *s, uint64_t event,
                          uint64_t snapshot, void *out, size_t room, size_t *written)
{
    const struct sophia_sf_action *a;
    struct sophia_sf_record r = {0};
    uint32_t i;
    if (!in || !s || !snapshot || !out || !written)
        return -4;
    for (i = 0; i < in->consumed_count && in->consumed[i].event_id != event; i++)
        ;
    if (i == in->consumed_count)
        return -1;
    a = &in->consumed[i];
    r.header = (struct sophia_sf_header){SOPHIA_SF_INDICATOR_ACTIVATE, a->grant_connection_epoch,
                                         1, 0};
    r.value.indicator_activate = (struct sophia_sf_indicator_activate){
        s->last_transaction + 1, a->grant_connection_epoch, snapshot, a->output_id,
        a->target_id,            a->action_id,              a->event_id};
    if (sophia_sf_encode(out, room, &r, written))
        return -4;
    sf_put((uint8_t *)out + 16, 0, 8);
    in->consumed_count--;
    memmove(&in->consumed[i], &in->consumed[i + 1],
            (in->consumed_count - i) * sizeof(in->consumed[0]));
    s->last_transaction++;
    return 0;
}

int sf_r22_input_ack(struct sf_r22_input *in, struct sf_r22_streams *s, void *out, size_t room,
                     size_t *written)
{
    struct sf_r20_pointer_state next;
    struct sf_r20_pointer ack;
    if (!in || !s || !out || !written)
        return -4;
    next = in->state;
    if (!sf_r20_pointer_ack(&next, s->last_transaction + 1, 1, &ack))
        return -1;
    if (sf_r20_pointer_encode(out, room, &ack, written))
        return -4;
    sf_put((uint8_t *)out + 16, 0, 8);
    in->state = next;
    s->last_transaction++;
    return 0;
}
