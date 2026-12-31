/* TARGET_POINTER of draft shell revision 20: target flags, the pointer records
 * and what a client keeps of them. */
#include "internal.h"
#include "r20.h"

#define FLAGS_AT 44u
#define ACTION_KIND_AT (SOPHIA_SF_HEADER_BYTES + 112u)
enum {
    STEPS = SF_R20_STEPS_VERTICAL | SF_R20_STEPS_HORIZONTAL,
    DRAG = SF_R20_DRAG_X | SF_R20_DRAG_Y
};

static int flags_allowed(const struct sf_r20_limits *v, uint32_t flags)
{
    return !(flags & ~(uint32_t)(SF_R20_HOVER | SF_R20_PRESS | STEPS | DRAG)) &&
           (!(flags & SF_R20_HOVER) || v->hover_granted) &&
           (!(flags & (SF_R20_PRESS | STEPS)) || v->press_granted) &&
           (!(flags & DRAG) || (v->drag_granted && flags & SF_R20_PRESS));
}

static int target_ok(const struct sophia_sf_content_target *t)
{
    return !sf_check_content_target(t) &&
           sf_rect(t->bounds_x, t->bounds_y, t->bounds_width, t->bounds_height);
}

int sf_r20_target_encode(uint8_t row[SF_R20_TARGET_BYTES], const struct sf_r20_limits *limits,
                         const struct sophia_sf_content_target *target, uint32_t flags)
{
    if (!row || !limits || !target)
        return -4;
    if (!flags_allowed(limits, flags) || !target_ok(target))
        return -1;
    sf_put_content_target(row, target);
    sf_put(row + FLAGS_AT, flags, 4);
    return 0;
}

int sf_r20_target_decode(const uint8_t row[SF_R20_TARGET_BYTES], const struct sf_r20_limits *limits,
                         struct sophia_sf_content_target *target, uint32_t *flags)
{
    uint8_t old[SF_R20_TARGET_BYTES];
    struct sophia_sf_content_target t;
    uint32_t f;
    if (!row || !limits || !target || !flags)
        return -4;
    f = (uint32_t)sf_get(row + FLAGS_AT, 4);
    memcpy(old, row, sizeof(old));
    sf_put(old + FLAGS_AT, 0, 4);
    if (!flags_allowed(limits, f) || sf_take_content_target(old, &t) || !target_ok(&t))
        return -1;
    *target = t;
    *flags = f;
    return 0;
}

static size_t body_bytes(uint16_t kind)
{
    switch (kind) {
    case SF_R20_POINTER_HOVER:
    case SF_R20_POINTER_PRESS:
    case SF_R20_POINTER_STEPS:
        return 128;
    case SF_R20_POINTER_PRESS_END:
        return 48;
    case SF_R20_POINTER_DRAG:
        return 64;
    case SF_R20_POINTER_ACK:
        return 40;
    default:
        return 0;
    }
}

static void put_place(uint8_t *b, const struct sf_r20_place *p)
{
    sf_put(b + 24, p->output_id, 8);
    sf_put(b + 32, p->output_generation, 8);
    sf_put(b + 40, p->candidate_generation, 8);
    sf_put(b + 48, p->presentation_epoch, 8);
    sf_put(b + 56, p->interaction_generation, 8);
    sf_put(b + 64, p->allocation_id, 8);
    sf_put(b + 72, p->allocation_generation, 8);
    sf_put(b + 80, p->target_id, 8);
    sf_put(b + 88, p->target_generation, 8);
    sf_put(b + 96, p->action_id, 8);
}

static void take_place(const uint8_t *b, struct sf_r20_place *p)
{
    p->output_id = sf_get(b + 24, 8);
    p->output_generation = sf_get(b + 32, 8);
    p->candidate_generation = sf_get(b + 40, 8);
    p->presentation_epoch = sf_get(b + 48, 8);
    p->interaction_generation = sf_get(b + 56, 8);
    p->allocation_id = sf_get(b + 64, 8);
    p->allocation_generation = sf_get(b + 72, 8);
    p->target_id = sf_get(b + 80, 8);
    p->target_generation = sf_get(b + 88, 8);
    p->action_id = sf_get(b + 96, 8);
}

static int place_full(const struct sf_r20_place *p)
{
    return p->output_id && p->output_generation && p->candidate_generation &&
           p->presentation_epoch && p->interaction_generation && p->allocation_id &&
           p->allocation_generation && p->target_id && p->target_generation && p->action_id;
}

static int place_empty(const struct sf_r20_place *p)
{
    return !(p->output_id | p->output_generation | p->candidate_generation |
             p->presentation_epoch | p->interaction_generation | p->allocation_id |
             p->allocation_generation | p->target_id | p->target_generation | p->action_id);
}

static int steps_ok(int16_t n) { return n >= -16 && n <= 16; }

static int check(const struct sf_r20_pointer *r)
{
    int ack = r->header.kind == SF_R20_POINTER_ACK;
    if (!r->header.epoch || !r->transaction || !r->grant_content_epoch ||
        (ack ? !r->header.submission || r->header.sequence || r->event_id
             : r->header.submission || !r->header.sequence || !r->event_id))
        return -1;
    switch (r->header.kind) {
    case SF_R20_POINTER_HOVER:
        if (!r->value.hover.sequence)
            return -1;
        if (r->value.hover.state == 1)
            return place_full(&r->value.hover.place) && !r->value.hover.reason ? 0 : -1;
        return r->value.hover.state == 2 && place_empty(&r->value.hover.place) &&
                       r->value.hover.reason >= 1 && r->value.hover.reason <= 8
                   ? 0
                   : -1;
    case SF_R20_POINTER_PRESS:
        return place_full(&r->value.press.place) && r->value.press.press_id ? 0 : -1;
    case SF_R20_POINTER_PRESS_END:
        if (!r->value.press_end.press_id)
            return -1;
        /* Reason 1, the pointer left, is for hover only. */
        if (r->value.press_end.outcome == 3)
            return r->value.press_end.reason >= 2 && r->value.press_end.reason <= 8 ? 0 : -1;
        return (r->value.press_end.outcome == 1 || r->value.press_end.outcome == 2) &&
                       !r->value.press_end.reason
                   ? 0
                   : -1;
    case SF_R20_POINTER_DRAG:
        return r->value.drag.press_id && r->value.drag.sequence && r->value.drag.x <= 4096 &&
                       r->value.drag.y <= 4096 && r->value.drag.final <= 1
                   ? 0
                   : -1;
    case SF_R20_POINTER_STEPS:
        return place_full(&r->value.steps.place) && r->value.steps.sequence &&
                       steps_ok(r->value.steps.vertical) && steps_ok(r->value.steps.horizontal) &&
                       (r->value.steps.vertical || r->value.steps.horizontal)
                   ? 0
                   : -1;
    case SF_R20_POINTER_ACK:
        return r->value.ack.sequence && r->value.ack.kind >= 1 && r->value.ack.kind <= 3 ? 0 : -1;
    default:
        return -1;
    }
}

int sf_r20_pointer_encode(void *dst, size_t capacity, const struct sf_r20_pointer *r,
                          size_t *written)
{
    uint8_t *b = dst;
    size_t n;
    if (!dst || !r || !written)
        return -4;
    if (check(r))
        return -1;
    n = SOPHIA_SF_HEADER_BYTES + body_bytes(r->header.kind);
    if (capacity < n)
        return -4;
    memset(b, 0, n);
    sf_put(b, n, 4);
    sf_put(b + 4, 1, 2);
    sf_put(b + 6, r->header.kind, 2);
    sf_put(b + 8, r->header.epoch, 8);
    sf_put(b + 16, r->header.submission, 8);
    sf_put(b + 24, r->header.sequence, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    sf_put(b, r->transaction, 8);
    sf_put(b + 8, r->header.epoch, 8);
    sf_put(b + 16, r->grant_content_epoch, 8);
    switch (r->header.kind) {
    case SF_R20_POINTER_HOVER:
        put_place(b, &r->value.hover.place);
        sf_put(b + 104, r->event_id, 8);
        sf_put(b + 112, r->value.hover.state, 2);
        sf_put(b + 114, r->value.hover.reason, 2);
        sf_put(b + 120, r->value.hover.sequence, 8);
        break;
    case SF_R20_POINTER_PRESS:
        put_place(b, &r->value.press.place);
        sf_put(b + 104, r->event_id, 8);
        sf_put(b + 112, r->value.press.press_id, 8);
        break;
    case SF_R20_POINTER_PRESS_END:
        sf_put(b + 24, r->event_id, 8);
        sf_put(b + 32, r->value.press_end.press_id, 8);
        sf_put(b + 40, r->value.press_end.outcome, 2);
        sf_put(b + 42, r->value.press_end.reason, 2);
        break;
    case SF_R20_POINTER_DRAG:
        sf_put(b + 24, r->event_id, 8);
        sf_put(b + 32, r->value.drag.press_id, 8);
        sf_put(b + 40, r->value.drag.x, 4);
        sf_put(b + 44, r->value.drag.y, 4);
        sf_put(b + 48, r->value.drag.final, 2);
        sf_put(b + 56, r->value.drag.sequence, 8);
        break;
    case SF_R20_POINTER_STEPS:
        put_place(b, &r->value.steps.place);
        sf_put(b + 104, r->event_id, 8);
        sf_put(b + 112, (uint64_t)r->value.steps.vertical, 2);
        sf_put(b + 114, (uint64_t)r->value.steps.horizontal, 2);
        sf_put(b + 120, r->value.steps.sequence, 8);
        break;
    default: /* the ack: check() refused everything else */
        sf_put(b + 24, r->value.ack.sequence, 8);
        sf_put(b + 32, r->value.ack.kind, 2);
    }
    *written = n;
    return 0;
}

int sf_r20_pointer_decode(const void *src, size_t bytes, struct sf_r20_pointer *out)
{
    const uint8_t *b = src;
    struct sf_r20_pointer r;
    size_t body;
    int reserved_zero;
    if (!src || !out)
        return -4;
    if (bytes < SOPHIA_SF_HEADER_BYTES)
        return -1;
    memset(&r, 0, sizeof(r));
    r.header.kind = (uint16_t)sf_get(b + 6, 2);
    body = body_bytes(r.header.kind);
    if (!body || bytes != SOPHIA_SF_HEADER_BYTES + body || sf_get(b, 4) != bytes ||
        sf_get(b + 4, 2) != 1)
        return -1;
    r.header.epoch = sf_get(b + 8, 8);
    r.header.submission = sf_get(b + 16, 8);
    r.header.sequence = sf_get(b + 24, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    r.transaction = sf_get(b, 8);
    if (sf_get(b + 8, 8) != r.header.epoch)
        return -1;
    r.grant_content_epoch = sf_get(b + 16, 8);
    switch (r.header.kind) {
    case SF_R20_POINTER_HOVER:
        take_place(b, &r.value.hover.place);
        r.event_id = sf_get(b + 104, 8);
        r.value.hover.state = (uint16_t)sf_get(b + 112, 2);
        r.value.hover.reason = (uint16_t)sf_get(b + 114, 2);
        r.value.hover.sequence = sf_get(b + 120, 8);
        reserved_zero = sf_zero(b + 116, 4);
        break;
    case SF_R20_POINTER_PRESS:
        take_place(b, &r.value.press.place);
        r.event_id = sf_get(b + 104, 8);
        r.value.press.press_id = sf_get(b + 112, 8);
        reserved_zero = sf_zero(b + 120, 8);
        break;
    case SF_R20_POINTER_PRESS_END:
        r.event_id = sf_get(b + 24, 8);
        r.value.press_end.press_id = sf_get(b + 32, 8);
        r.value.press_end.outcome = (uint16_t)sf_get(b + 40, 2);
        r.value.press_end.reason = (uint16_t)sf_get(b + 42, 2);
        reserved_zero = sf_zero(b + 44, 4);
        break;
    case SF_R20_POINTER_DRAG:
        r.event_id = sf_get(b + 24, 8);
        r.value.drag.press_id = sf_get(b + 32, 8);
        r.value.drag.x = (uint32_t)sf_get(b + 40, 4);
        r.value.drag.y = (uint32_t)sf_get(b + 44, 4);
        r.value.drag.final = (uint16_t)sf_get(b + 48, 2);
        r.value.drag.sequence = sf_get(b + 56, 8);
        reserved_zero = sf_zero(b + 50, 6);
        break;
    case SF_R20_POINTER_STEPS:
        take_place(b, &r.value.steps.place);
        r.event_id = sf_get(b + 104, 8);
        r.value.steps.vertical = (int16_t)sf_signed(b + 112, 2);
        r.value.steps.horizontal = (int16_t)sf_signed(b + 114, 2);
        r.value.steps.sequence = sf_get(b + 120, 8);
        reserved_zero = sf_zero(b + 116, 4);
        break;
    default: /* the ack: body_bytes() knows no other kind */
        r.value.ack.sequence = sf_get(b + 24, 8);
        r.value.ack.kind = (uint16_t)sf_get(b + 32, 2);
        reserved_zero = sf_zero(b + 34, 6);
    }
    if (!reserved_zero || check(&r))
        return -1;
    *out = r;
    return 0;
}

/* Kind 4 has the fields and rules of kind 1, which the revision 19 codec checks. */
int sf_r20_action_encode(void *dst, size_t capacity, const struct sf_r20_limits *limits,
                         const struct sophia_sf_record *action, size_t *written)
{
    struct sophia_sf_record r;
    int secondary, status;
    if (!dst || !limits || !action || !written)
        return -4;
    if (action->header.kind != SOPHIA_SF_ACTION)
        return -1;
    r = *action;
    secondary = r.value.action.kind == SF_R20_ACTION_SECONDARY;
    if (secondary && !limits->press_granted)
        return -1;
    if (secondary)
        r.value.action.kind = 1;
    status = sophia_sf_encode(dst, capacity, &r, written);
    if (!status && secondary)
        sf_put((uint8_t *)dst + ACTION_KIND_AT, SF_R20_ACTION_SECONDARY, 2);
    return status;
}

int sf_r20_action_decode(const void *src, size_t bytes, const struct sf_r20_limits *limits,
                         struct sophia_sf_record *out)
{
    const uint8_t *b = src;
    uint8_t old[SOPHIA_SF_HEADER_BYTES + 120u];
    struct sophia_sf_record r;
    int secondary;
    if (!src || !limits || !out)
        return -4;
    if (bytes != sizeof(old) || sf_get(b + 6, 2) != SOPHIA_SF_ACTION)
        return -1;
    memcpy(old, b, sizeof(old));
    secondary = sf_get(old + ACTION_KIND_AT, 2) == SF_R20_ACTION_SECONDARY;
    if (secondary && !limits->press_granted)
        return -1;
    if (secondary)
        sf_put(old + ACTION_KIND_AT, 1, 2);
    if (sophia_sf_decode(old, sizeof(old), &r))
        return -1;
    if (secondary)
        r.value.action.kind = SF_R20_ACTION_SECONDARY;
    *out = r;
    return 0;
}

void sf_r20_pointer_start(struct sf_r20_pointer_state *s, const struct sf_r20_limits *v)
{
    memset(s, 0, sizeof(*s));
    s->connection_epoch = v->base.grant_connection_epoch;
    s->content_epoch = v->base.grant_content_epoch;
    s->hover_granted = v->hover_granted;
    s->press_granted = v->press_granted;
    s->drag_granted = v->drag_granted;
    s->drag_axis_steps = v->drag_axis_steps;
    s->max_held = v->base.max_pending_actions < SF_R20_MAX_ACTIONS ? v->base.max_pending_actions
                                                                   : SF_R20_MAX_ACTIONS;
}

/* A sequence counts from 1 in the order sent, so none is missing. */
static int next(uint64_t received, uint64_t sequence) { return sequence - 1 == received; }

/* A repaint may change the other fields of a place. */
static int same_target(const struct sf_r20_place *a, const struct sf_r20_place *b)
{
    return a->output_id == b->output_id && a->output_generation == b->output_generation &&
           a->allocation_id == b->allocation_id &&
           a->allocation_generation == b->allocation_generation && a->target_id == b->target_id &&
           a->target_generation == b->target_generation;
}

/* Before a record about a target, hover names it or nothing. */
static int current(const struct sf_r20_pointer_state *s, const struct sf_r20_place *p)
{
    return !s->hovering || same_target(&s->hover, p);
}

int sf_r20_pointer_event(struct sf_r20_pointer_state *s, const struct sf_r20_pointer *r)
{
    if (!s || !r)
        return -4;
    if (check(r) || r->header.epoch != s->connection_epoch ||
        r->grant_content_epoch != s->content_epoch || r->event_id <= s->last_event)
        return -1;
    switch (r->header.kind) {
    case SF_R20_POINTER_HOVER:
        if (!s->hover_granted || !next(s->received[0], r->value.hover.sequence))
            return -1;
        /* A press keeps hover on its own target. */
        if (s->pressed && r->value.hover.state == 1 &&
            !same_target(&s->press, &r->value.hover.place))
            return -1;
        s->received[0]++;
        s->hovering = r->value.hover.state == 1;
        s->hover = r->value.hover.place;
        break;
    case SF_R20_POINTER_PRESS:
        if (!s->press_granted || s->pressed || r->value.press.press_id <= s->last_press ||
            !current(s, &r->value.press.place))
            return -1;
        s->pressed = 1;
        s->drag = 0;
        s->last_press = r->value.press.press_id;
        s->press = r->value.press.place;
        break;
    case SF_R20_POINTER_PRESS_END:
        /* The final value comes before the end. */
        if (!s->pressed || r->value.press_end.press_id != s->last_press || s->drag == 1 ||
            (r->value.press_end.outcome == 1 && !current(s, &s->press)))
            return -1;
        s->pressed = 0;
        memset(&s->press, 0, sizeof(s->press));
        break;
    case SF_R20_POINTER_DRAG:
        if (!s->drag_granted || !s->pressed || r->value.drag.press_id != s->last_press ||
            s->drag > 1 || r->value.drag.x > s->drag_axis_steps ||
            r->value.drag.y > s->drag_axis_steps || !next(s->received[1], r->value.drag.sequence))
            return -1;
        s->received[1]++;
        s->drag = r->value.drag.final ? 2 : 1;
        break;
    case SF_R20_POINTER_STEPS:
        if (!s->press_granted || !next(s->received[2], r->value.steps.sequence) ||
            !current(s, &r->value.steps.place) ||
            (s->pressed && (!same_target(&s->press, &r->value.steps.place) || s->drag == 1 ||
                            s->drag == 2)))
            return -1;
        /* A press that drags has no steps. */
        if (s->pressed)
            s->drag = 3;
        s->received[2]++;
        break;
    default:
        return -1;
    }
    s->last_event = r->event_id;
    return 0;
}

/* The transaction, kind and reason of a cancel are its own. */
static int same_action(const struct sophia_sf_action *a, const struct sophia_sf_action *b)
{
    return a->output_id == b->output_id && a->output_generation == b->output_generation &&
           a->candidate_generation == b->candidate_generation &&
           a->presentation_epoch == b->presentation_epoch &&
           a->interaction_generation == b->interaction_generation &&
           a->allocation_id == b->allocation_id &&
           a->allocation_generation == b->allocation_generation && a->target_id == b->target_id &&
           a->target_generation == b->target_generation && a->action_id == b->action_id;
}

/* The place of a held action, or held_count. */
static uint32_t held(const struct sf_r20_pointer_state *s, uint64_t event_id)
{
    uint32_t i = 0;
    while (i < s->held_count && s->held[i].event_id != event_id)
        i++;
    return i;
}

static void let_go(struct sf_r20_pointer_state *s, uint32_t i)
{
    s->held[i] = s->held[--s->held_count];
    memset(&s->held[s->held_count], 0, sizeof(*s->held));
}

int sf_r20_pointer_action(struct sf_r20_pointer_state *s, const struct sophia_sf_action *a)
{
    uint32_t i;
    if (!s || !a)
        return -4;
    if (a->grant_connection_epoch != s->connection_epoch ||
        a->grant_content_epoch != s->content_epoch)
        return -1;
    /* A cancel repeats the event_id of its action and leaves last_event alone. */
    if (a->kind == 3) {
        if (!a->event_id || a->event_id > s->last_event)
            return -1;
        i = held(s, a->event_id);
        if (i == s->held_count)
            return SF_R20_ANSWERED;
        if (!same_action(a, &s->held[i]))
            return -1;
        let_go(s, i);
        return 0;
    }
    /* Session keeps a place for each action until it is answered or cancelled. */
    if (a->kind < 1 || a->kind > SF_R20_ACTION_SECONDARY || a->event_id <= s->last_event ||
        (a->kind == SF_R20_ACTION_SECONDARY && !s->press_granted) || s->held_count == s->max_held)
        return -1;
    /* A dismissal is not about the pointer. */
    if (a->kind != 2) {
        const struct sf_r20_place place = {a->output_id, a->output_generation,
                                           a->candidate_generation, a->presentation_epoch,
                                           a->interaction_generation, a->allocation_id,
                                           a->allocation_generation, a->target_id,
                                           a->target_generation, a->action_id};
        if (!current(s, &place))
            return -1;
    }
    s->held[s->held_count++] = *a;
    s->last_event = a->event_id;
    return 0;
}

int sf_r20_pointer_answer(struct sf_r20_pointer_state *s, uint64_t event_id,
                          struct sophia_sf_action *action)
{
    uint32_t i;
    if (!s || !action)
        return -4;
    i = held(s, event_id);
    if (i == s->held_count)
        return 0;
    *action = s->held[i];
    let_go(s, i);
    return 1;
}

int sf_r20_pointer_ack(struct sf_r20_pointer_state *s, uint64_t transaction, uint64_t submission,
                       struct sf_r20_pointer *ack)
{
    unsigned i;
    if (!s || !transaction || !submission || !ack)
        return -4;
    for (i = 0; i < 3; i++) {
        if (s->received[i] == s->acknowledged[i])
            continue;
        memset(ack, 0, sizeof(*ack));
        ack->header.kind = SF_R20_POINTER_ACK;
        ack->header.epoch = s->connection_epoch;
        ack->header.submission = submission;
        ack->transaction = transaction;
        ack->grant_content_epoch = s->content_epoch;
        ack->value.ack.kind = (uint16_t)(i + 1);
        ack->value.ack.sequence = s->acknowledged[i] = s->received[i];
        return 1;
    }
    return 0;
}
