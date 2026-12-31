/* The revision 19 panel on the ordinary session: one wire, one journal. The
 * session parses each record once, so every event reaches the panel once. */
#include "internal.h"
#include "../shell_files/session_internal.h"

enum { STAGE_WALK = 1, STAGE_OPEN, STAGE_BIND, STAGE_BOUND };

static int fail(struct sophia_ss_panel *a)
{
    sophia_ss_frame_disconnect(&a->stream);
    return a->session->files.terminal = SOPHIA_9P_INVALID;
}

/* 0 when bound on a live session. */
static int bound(const struct sophia_ss_panel *a)
{
    if (!a || !a->session || a->session->files.panel != a)
        return SOPHIA_9P_ARGUMENT;
    if (ss_final(a->session))
        return ss_status(a->session);
    if (a->session->files.terminal)
        return a->session->files.terminal;
    return a->stage == STAGE_BOUND ? 0 : SOPHIA_9P_BUSY;
}

int sophia_ss_panel_bind(struct sophia_ss *s, struct sophia_ss_panel *a,
                         const struct sophia_sf_allocation_result *bar, uint64_t topology,
                         void *source, size_t bytes)
{
    if (!s || !a || !bar || !topology || !source || bytes != SOPHIA_PANEL_BYTES)
        return SOPHIA_9P_ARGUMENT;
    if (ss_final(s))
        return ss_status(s);
    if (s->state != SOPHIA_SS_READY)
        return SOPHIA_9P_BUSY;
    if (!sf_session_panel(&s->files) || s->files.panel)
        return SOPHIA_9P_ARGUMENT;
    sf_panel_begin(s, a, bar, topology, source);
    (void)ss_pump(s, 0);
    return 0;
}

void sf_panel_begin(struct sophia_ss *s, struct sophia_ss_panel *a,
                    const struct sophia_sf_allocation_result *bar, uint64_t topology, void *source)
{
    memset(a, 0, sizeof(*a));
    a->session = s;
    a->bar = *bar;
    a->topology = topology;
    a->source = source;
    a->stage = STAGE_WALK;
    s->files.panel = a;
}

int sf_panel_drive(struct sophia_ss_panel *a)
{
    static const char *const name = "pixel-pull-v1";
    struct sophia_sf_client *c = &a->session->files;
    int r;
    if (a->op.active || a->stage == STAGE_BOUND)
        return 0;
    if (a->stage == STAGE_WALK)
        r = sophia_9p_walk(c->wire, c->root, &name, 1, &a->op.handle, &a->fid);
    else if (a->stage == STAGE_OPEN)
        r = sophia_9p_lopen(c->wire, a->fid, 2, &a->op.handle);
    else {
        struct sophia_sf_limits limits = c->limits;
        if (sf_session_launcher(c)) {
            if (sf_launcher_waits(a))
                return 0;
            if (limits.max_resource_ids > SOPHIA_LAUNCHER_IDS)
                limits.max_resource_ids = SOPHIA_LAUNCHER_IDS;
        }
        if (sf_panel_start(&a->panel, c->wire, a->fid, c->epoch, &limits, &a->bar,
                           a->bar.grant_content_epoch, a->topology, a->source, SOPHIA_PANEL_BYTES))
            return SOPHIA_9P_INVALID;
        a->stage = STAGE_BOUND;
        return 0;
    }
    return sf_started(&a->op, r);
}

/* A launcher's picture belongs to its ns as soon as the loan settles. */
static int settled(struct sophia_ss_panel *a, const struct sophia_panel_resource *active)
{
    return sf_session_launcher(&a->session->files) ? sf_launcher_settled(a, active) : 0;
}

int sf_panel_reply(struct sophia_ss_panel *a, const struct sophia_9p_reply *r)
{
    if (!a)
        return SOPHIA_9P_INVALID;
    if (!sf_same(&a->op, r->handle)) {
        const struct sophia_panel_resource *active = a->panel.active;
        return a->stage == STAGE_BOUND && !sophia_panel_reply(&a->panel, r) ? settled(a, active)
                                                                          : SOPHIA_9P_INVALID;
    }
    a->op.active = 0;
    /* A two-target discovery is 136 bytes and must arrive in one read. */
    if (a->stage == STAGE_WALK ? r->type != 111 || r->count != 1
                               : r->type != 13 || (r->iounit && r->iounit < 136))
        return SOPHIA_9P_INVALID;
    a->stage++;
    return 0;
}

int sf_panel_control(struct sophia_ss_panel *a, const uint8_t *b, uint64_t sequence)
{
    const struct sophia_panel_resource *active = a ? a->panel.active : NULL;
    return a && !sophia_panel_event(&a->panel, b, 96, sequence) ? settled(a, active) : SOPHIA_9P_INVALID;
}

int sf_panel_event(struct sophia_ss_panel *a, const struct sophia_sf_record *r, const uint8_t *b, size_t n)
{
    const uint16_t kind = r->header.kind;
    const int frame = kind >= SOPHIA_SFT_OPENED && kind <= SOPHIA_SFT_OUTCOME;
    int status;
    if (!frame && kind != SOPHIA_SF_RESOURCE_STATUS && kind != SOPHIA_SF_RESOURCE_RELEASED)
        return 0;
    if (!a)
        return SOPHIA_9P_INVALID;
    if (kind == SOPHIA_SF_RESOURCE_RELEASED && sf_session_launcher(&a->session->files)) {
        /* The ns decides about it, as at every launcher revision. */
        sf_launcher_released(a, r->value.resource_released.resource_id,
                             r->value.resource_released.resource_generation);
        return 0;
    }
    if (kind == SOPHIA_SF_RESOURCE_STATUS)
        status = sophia_panel_event(&a->panel, b, n, r->header.sequence);
    else if (kind == SOPHIA_SF_RESOURCE_RELEASED)
        status = sophia_panel_returned(&a->panel, &r->value.resource_released);
    else if (kind == SOPHIA_SFT_OUTCOME ||
             (kind == SOPHIA_SFT_REFUSED && r->value.frame.refused.request_kind == SOPHIA_SFT_COMMIT))
        status = sophia_panel_outcome(&a->panel, &a->stream, r);
    else
        status = sophia_ss_frame_observe(&a->stream, r);
    return status ? SOPHIA_9P_INVALID : 0;
}

/* Frame records and retirements move panel state, so only the panel sends them. */
int sf_panel_admits(const struct sophia_ss_panel *a, uint16_t kind)
{
    return (a && a->sending) ||
           !((kind >= SOPHIA_SFT_OPEN && kind <= SOPHIA_SFT_COMMIT) || kind == SOPHIA_SF_RESOURCE_RETIRE);
}

int sophia_ss_panel_ready(const struct sophia_ss_panel *a)
{
    return !bound(a) && sophia_panel_ready(&a->panel);
}

int sophia_ss_panel_popout(struct sophia_ss_panel *a, const struct sophia_sf_allocation_result *v)
{
    int r = bound(a);
    if (r)
        return r;
    if (!sophia_panel_ready(&a->panel))
        return SOPHIA_9P_BUSY;
    if (sophia_panel_popout(&a->panel, v))
        return SOPHIA_9P_ARGUMENT;
    (void)ss_pump(a->session, 0);
    return 0;
}

int sophia_ss_panel_release_popout(struct sophia_ss_panel *a, uint64_t id, uint64_t version)
{
    int r = bound(a);
    return r ? r : sophia_panel_release_popout(&a->panel, id, version) ? SOPHIA_9P_ARGUMENT : 0;
}

uint8_t *sophia_ss_panel_fill(struct sophia_ss_panel *a, uint64_t id, uint64_t version, size_t bytes)
{
    return bound(a) ? NULL : sophia_panel_fill(&a->panel, id, version, bytes);
}

void sophia_ss_panel_abort(struct sophia_ss_panel *a)
{
    if (a)
        sophia_panel_abort(&a->panel);
}

int sophia_ss_panel_offer(struct sophia_ss_panel *a, uint64_t id, uint64_t generation)
{
    int r = bound(a);
    if (r)
        return r;
    if (!a->panel.filling || sophia_panel_offer(&a->panel, id, generation))
        return SOPHIA_9P_ARGUMENT;
    (void)ss_pump(a->session, 0);
    return 0;
}

int sophia_ss_panel_open(struct sophia_ss_panel *a, uint64_t transaction, uint64_t stream,
                         uint64_t *ticket)
{
    struct sophia_sft_key key;
    int r = bound(a);
    if (r)
        return r;
    key = (struct sophia_sft_key){a->bar.grant_connection_epoch, a->bar.grant_content_epoch,
                                  a->bar.output_id, a->bar.output_generation, a->bar.allocation_id,
                                  a->bar.allocation_generation, a->topology, stream};
    a->sending = 1;
    r = sophia_ss_frame_open(a->session, &a->stream, transaction, &key, ticket);
    a->sending = 0;
    return r;
}

int sophia_ss_panel_close(struct sophia_ss_panel *a, uint64_t transaction, uint64_t *ticket)
{
    int r = bound(a);
    if (r)
        return r;
    a->sending = 1;
    r = sophia_ss_frame_close(a->session, &a->stream, transaction, ticket);
    a->sending = 0;
    return r;
}

int sophia_ss_panel_has_credit(const struct sophia_ss_panel *a)
{
    return !bound(a) && sophia_ss_frame_has_credit(&a->stream) && !a->stream.pending_transaction;
}

int sophia_ss_panel_commit(struct sophia_ss_panel *a, const struct sophia_sft_commit *v, uint64_t *ticket)
{
    return ss_panel_commit(a, v, NULL, ticket);
}

int ss_panel_commit(struct sophia_ss_panel *a, const struct sophia_sft_commit *v,
                    const struct sf_r20_scene_targets *extra, uint64_t *ticket)
{
    struct sophia_sf_record record = {0};
    struct sophia_ss *s;
    uint8_t *dst;
    size_t need, n;
    int r = bound(a);
    if (r)
        return r;
    if (!v || !ticket)
        return SOPHIA_9P_ARGUMENT;
    s = a->session;
    need = s->files.limits.max_candidate_bytes;
    if (need > s->files.tx_capacity)
        need = s->files.tx_capacity;
    if (need > s->queue_capacity)
        need = s->queue_capacity;
    /* Room comes first: encoding the scene spends the credit. */
    if (!sophia_ss_panel_has_credit(a) || !sophia_panel_ready(&a->panel) || !ss_room(s, need))
        return SOPHIA_9P_BUSY;
    record.header = (struct sophia_sf_header){SOPHIA_SFT_COMMIT, s->files.epoch, 1, 0};
    record.value.frame.commit = *v;
    dst = s->queue + s->queue_used;
    if (ss_panel_encode(&a->panel, &a->stream, &record, extra, dst, need, &n))
        return SOPHIA_9P_ARGUMENT;
    if (ss_admit_encoded(s, dst, n, ticket))
        return fail(a);
    (void)ss_pump(s, 0);
    return 0;
}

int sophia_ss_panel_retire(struct sophia_ss_panel *a, const struct sophia_sf_resource_retire *v,
                           uint64_t *ticket)
{
    struct sophia_sf_record record = {0};
    size_t n;
    int r = bound(a);
    if (r)
        return r;
    if (!v || !ticket)
        return SOPHIA_9P_ARGUMENT;
    record.header.kind = SOPHIA_SF_RESOURCE_RETIRE;
    record.value.resource_retire = *v;
    n = sophia_ss_record_bytes(&record);
    if (!n)
        return SOPHIA_9P_ARGUMENT;
    if (!ss_room(a->session, n))
        return SOPHIA_9P_BUSY;
    if (sophia_panel_retiring(&a->panel, v))
        return SOPHIA_9P_ARGUMENT;
    a->sending = 1;
    r = sophia_ss_submit(a->session, &record, 1, ticket);
    a->sending = 0;
    return r ? fail(a) : 0;
}
