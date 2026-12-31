/* TARGET_POINTER on the panel session. See panel.h. */
#include "panel.h"
#include "../shell_files/session_internal.h"
#include "../shell_session/internal.h"

struct sophia_sf_negotiate sf_r20_panel_hello(void)
{
    struct sophia_sf_negotiate v = {0};
    (void)sf_r20_offer(SF_R20_POINTER, &v);
    return v;
}

int sf_r20_pointer_offer(const struct sophia_sf_negotiate *v)
{
    const struct sophia_sf_negotiate exact = sf_r20_panel_hello();
    return v->minimum_revision == exact.minimum_revision &&
           v->maximum_revision == exact.maximum_revision &&
           v->required_capabilities == exact.required_capabilities;
}

int sf_r20_session_limits(struct sophia_sf_client *c, size_t bytes)
{
    struct sf_r20_limits v;
    if (sf_r20_limits_decode(c->object_storage, bytes, SF_R20_POINTER, &v))
        return -1;
    memset(&c->object, 0, sizeof(c->object));
    c->object.header = v.header;
    c->object.value.limits = v.base;
    /* The object is immutable for the connection. */
    if (!c->have_limits) {
        c->r20.limits = v;
        sf_r20_pointer_start(&c->r20.state, &v);
    }
    return 0;
}

int sf_r20_session_event(const struct sophia_sf_client *c, const uint8_t *b, size_t n,
                         struct sophia_sf_record *r)
{
    const uint16_t kind = (uint16_t)sf_get(b + 6, 2);
    if (kind >= SF_R20_POINTER_HOVER && kind <= SF_R20_POINTER_STEPS) {
        struct sf_r20_pointer v;
        if (!c->have_limits || sf_r20_pointer_decode(b, n, &v))
            return -1;
        memset(r, 0, sizeof(*r));
        r->header = v.header;
        return 0;
    }
    if (kind == SOPHIA_SF_ACTION)
        return c->have_limits ? sf_r20_action_decode(b, n, &c->r20.limits, r) : -1;
    if (kind == SOPHIA_SF_SUBMITTED && n == SOPHIA_SF_HEADER_BYTES + 16u &&
        sf_get(b + SOPHIA_SF_HEADER_BYTES + 8, 2) == SF_R20_POINTER_ACK) {
        /* The older codec does not know the kind that this receipt names. */
        uint8_t copy[SOPHIA_SF_HEADER_BYTES + 16];
        memcpy(copy, b, n);
        sf_put(copy + SOPHIA_SF_HEADER_BYTES + 8, SOPHIA_SF_ACTION_ACK, 2);
        if (sophia_sf_decode(copy, n, r))
            return -1;
        r->value.submitted.candidate_kind = SF_R20_POINTER_ACK;
        return 0;
    }
    return sophia_sf_decode_revision(b, n, sf_submission_revision(c), r) ? -1 : 0;
}

int sf_r20_session_follow(struct sophia_sf_client *c, size_t n)
{
    c->r20.current = 0;
    if (c->event.header.kind == SOPHIA_SF_ACTION)
        return sf_r20_pointer_action(&c->r20.state, &c->event.value.action) < 0 ? -1 : 0;
    if (c->event.header.kind < SF_R20_POINTER_HOVER || c->event.header.kind > SF_R20_POINTER_STEPS)
        return 0;
    if (sf_r20_pointer_decode(c->event_bytes, n, &c->r20.pointer) ||
        sf_r20_pointer_event(&c->r20.state, &c->r20.pointer))
        return -1;
    c->r20.current = 1;
    return 0;
}

int sf_r20_session_request(const struct sophia_sf_client *c, const uint8_t *b, size_t n)
{
    if (sf_get(b + 6, 2) == SF_R20_POINTER_ACK) {
        struct sf_r20_pointer ack;
        return sf_r20_pointer_decode(b, n, &ack);
    } else {
        struct sophia_sft_record scene;
        struct sf_r20_target targets[SF_R20_MAX_TARGETS];
        size_t count;
        return sf_r20_commit_decode(b, n, &c->r20.limits, &scene, targets, &count);
    }
}

static int ready(const struct sophia_ss *s)
{
    if (!s)
        return SOPHIA_9P_ARGUMENT;
    if (ss_final(s))
        return ss_status(s);
    if (s->files.terminal)
        return s->files.terminal;
    if (s->state != SOPHIA_SS_READY)
        return SOPHIA_9P_BUSY;
    return sf_session_pointer(&s->files) && s->files.have_limits ? 0 : SOPHIA_9P_ARGUMENT;
}

const struct sf_r20_limits *sf_r20_panel_limits(const struct sophia_ss *s)
{
    return ready(s) ? NULL : &s->files.r20.limits;
}

const struct sf_r20_pointer_state *sf_r20_panel_state(const struct sophia_ss *s)
{
    return ready(s) ? NULL : &s->files.r20.state;
}

const struct sf_r20_pointer *sf_r20_panel_pointer(const struct sophia_ss *s)
{
    return !ready(s) && s->files.event_ready && s->files.r20.current ? &s->files.r20.pointer : NULL;
}

int sf_r20_panel_commit(struct sophia_ss_panel *a, const struct sophia_sft_commit *v,
                        const struct sf_r20_target *targets, size_t count, uint64_t *ticket)
{
    struct sf_r20_scene_targets extra = {NULL, targets, count};
    int r;
    if (!a || (count && !targets))
        return SOPHIA_9P_ARGUMENT;
    r = ready(a->session);
    if (r)
        return r;
    extra.limits = &a->session->files.r20.limits;
    return ss_panel_commit(a, v, &extra, ticket);
}

int sf_r20_panel_ack(struct sophia_ss *s, uint64_t transaction, uint64_t *ticket)
{
    struct sf_r20_pointer_state next;
    struct sf_r20_pointer ack;
    uint8_t b[SF_R20_POINTER_MAX_BYTES];
    size_t n;
    int r = ready(s);
    if (r)
        return r;
    if (!transaction || !ticket)
        return SOPHIA_9P_ARGUMENT;
    next = s->files.r20.state;
    /* The hand-off assigns the submission id. */
    if (!sf_r20_pointer_ack(&next, transaction, 1, &ack))
        return SOPHIA_9P_AGAIN;
    if (sf_r20_pointer_encode(b, sizeof(b), &ack, &n))
        return SOPHIA_9P_ARGUMENT;
    r = ss_admit_encoded(s, b, n, ticket);
    if (r)
        return r;
    s->files.r20.state = next;
    (void)ss_pump(s, 0);
    return 0;
}

int sf_r20_panel_answer(struct sophia_ss *s, uint64_t transaction, uint64_t event_id,
                        uint16_t disposition, uint64_t *ticket)
{
    struct sf_r20_pointer_state next;
    struct sophia_sf_record r = {0};
    struct sophia_sf_action a;
    int status = ready(s);
    if (status)
        return status;
    next = s->files.r20.state;
    if (!sf_r20_pointer_answer(&next, event_id, &a))
        return SOPHIA_9P_AGAIN;
    r.header.kind = SOPHIA_SF_ACTION_ACK;
    r.value.action_ack = (struct sophia_sf_action_ack){
        transaction,          a.grant_connection_epoch, a.grant_content_epoch,
        a.output_id,          a.output_generation,      a.candidate_generation,
        a.presentation_epoch, a.interaction_generation, a.allocation_id,
        a.allocation_generation, a.target_id,           a.target_generation,
        a.action_id,          a.event_id,               disposition};
    s->files.r20.answering = 1;
    status = sophia_ss_submit(s, &r, 1, ticket);
    s->files.r20.answering = 0;
    if (!status)
        s->files.r20.state = next;
    return status;
}
