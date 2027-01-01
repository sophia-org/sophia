/* Draft shell revision 22: one frame stream for each binding. See streams.h. */
#include "streams.h"
#include "../shell_files/internal.h"
#include "../shell_session/internal.h"
#include "frame.h"

enum { BAR, POPOUT, PRESENTED = 2, PREPARED = 1, REASON_ANY = 3 };

void sf_r22_streams_init(struct sf_r22_streams *s, const struct sf_r22_limits *v)
{
    memset(s, 0, sizeof(*s));
    s->limits = v->base;
}

static const struct sf_r22_target *holds(const struct sf_r22_client *c, uint64_t id,
                                         uint64_t generation)
{
    uint32_t i;
    for (i = 0; i < c->held_count; i++)
        if (c->held[i].allocation_id == id && c->held[i].allocation_generation == generation)
            return &c->held[i];
    return NULL;
}

static const struct sf_r22_target *on(const struct sf_r22_client *c, uint64_t binding,
                                      uint32_t role)
{
    uint32_t i;
    for (i = 0; i < c->held_count; i++)
        if (c->held[i].binding_generation == binding && c->held[i].role == role)
            return &c->held[i];
    return NULL;
}

void sf_r22_streams_granted(struct sf_r22_streams *s, const struct sf_r22_client *c,
                            const struct sophia_sf_allocation_result *v)
{
    uint32_t i;
    /* As many places as allocations can be held, so one of them is this one or is over. */
    for (i = 0; i < SF_R22_MAX_TARGETS; i++)
        if (s->sites[i].allocation_id == v->allocation_id ||
            !holds(c, s->sites[i].allocation_id, s->sites[i].allocation_generation)) {
            s->sites[i] = *v;
            return;
        }
}

static const struct sophia_sf_allocation_result *site(const struct sf_r22_streams *s,
                                                      const struct sf_r22_target *t)
{
    uint32_t i;
    for (i = 0; i < SF_R22_MAX_TARGETS; i++)
        if (s->sites[i].allocation_id == t->allocation_id &&
            s->sites[i].allocation_generation == t->allocation_generation)
            return &s->sites[i];
    return NULL;
}

const struct sf_r22_stream *sf_r22_streams_find(const struct sf_r22_streams *s, uint64_t binding)
{
    uint32_t i;
    for (i = 0; binding && i < SF_R22_MAX_SOURCES; i++)
        if (s->of[i].binding_generation == binding)
            return &s->of[i];
    return NULL;
}

int sf_r22_streams_popout(const struct sf_r22_streams *s, uint64_t binding)
{
    const struct sf_r22_stream *v = sf_r22_streams_find(s, binding);
    return v && (v->shown[POPOUT].id || v->next[POPOUT].id);
}

static int same(struct sf_r22_name a, struct sf_r22_name b)
{
    return a.id == b.id && a.generation == b.generation;
}

static struct sf_r22_picture *live(struct sf_r22_loans *l, struct sf_r22_name v)
{
    uint32_t i;
    for (i = 0; v.id && i < l->picture_count; i++)
        if (l->pictures[i].live && l->pictures[i].loan.resource_id == v.id &&
            l->pictures[i].loan.resource_generation == v.generation)
            return &l->pictures[i];
    return NULL;
}

/* The newest accepted picture of this allocation, at the generation that is held. */
static struct sf_r22_name newest(const struct sf_r22_loans *l, const struct sf_r22_target *t)
{
    const struct sf_r22_loan *best = NULL;
    uint32_t i;
    for (i = 0; i < l->picture_count; i++) {
        const struct sf_r22_picture *p = &l->pictures[i];
        if (p->live && !p->retiring && p->loan.row.allocation_id == t->allocation_id &&
            p->loan.row.allocation_generation == t->allocation_generation &&
            (!best || p->loan.number > best->number))
            best = &p->loan;
    }
    return best ? (struct sf_r22_name){best->resource_id, best->resource_generation}
                : (struct sf_r22_name){0, 0};
}

static int encode(struct sophia_sft_record *r, uint64_t binding, void *out, size_t room, size_t *n)
{
    r->header.submission = 1;
    if (sf_r22_frame_encode(out, room, r, binding, n))
        return -4;
    sf_put((uint8_t *)out + 16, 0, 8); /* the queue gives its number */
    return 0;
}

int sf_r22_streams_open(struct sf_r22_streams *s, const struct sf_r22_client *c, uint64_t binding,
                        void *out, size_t room, size_t *written)
{
    const struct sf_r22_target *bar;
    const struct sf_r22_binding *row = NULL;
    struct sf_r22_stream *v;
    struct sophia_sft_record r = {0};
    uint32_t i;
    if (!s || !c || !out || !written)
        return -4;
    for (i = 0; i < c->bindings.count; i++)
        if (binding && c->bindings.rows[i].binding_generation == binding)
            row = &c->bindings.rows[i];
    if (c->ended || !row || row->state != SF_R22_BOUND || !(bar = on(c, binding, SF_R22_BAR)))
        return -1;
    v = &s->of[row->source - 1];
    /* What the last binding of this source showed comes back first. */
    if (v->frame.state != SOPHIA_SS_FRAME_CLOSED ||
        (v->binding_generation != binding && (v->shown[BAR].id || v->shown[POPOUT].id)))
        return -1;
    r.header = (struct sophia_sf_header){SOPHIA_SFT_OPEN, c->connection_epoch, 0, 0};
    r.value.stream.transaction = s->last_transaction + 1;
    r.value.stream.key = (struct sophia_sft_key){
        c->connection_epoch, c->content_epoch, bar->output_id, bar->output_generation,
        bar->allocation_id, bar->allocation_generation, 0, s->last_stream + 1};
    if (encode(&r, binding, out, room, written))
        return -4;
    if (v->binding_generation != binding)
        memset(v, 0, sizeof(*v));
    v->binding_generation = binding;
    v->frame.state = SOPHIA_SS_FRAME_OPENING;
    v->frame.key = r.value.stream.key;
    v->frame.key.facts_generation = binding;
    v->frame.opening = ++s->last_transaction;
    v->frame.closing = 0;
    v->frame.credit = v->frame.closed_notice = 0;
    s->last_stream++;
    return 0;
}

int sf_r22_streams_close(struct sf_r22_streams *s, uint64_t binding, void *out, size_t room,
                         size_t *written)
{
    struct sf_r22_stream *v;
    struct sophia_sft_record r = {0};
    if (!s || !out || !written)
        return -4;
    v = (struct sf_r22_stream *)sf_r22_streams_find(s, binding);
    if (!v || (v->frame.state != SOPHIA_SS_FRAME_OPEN && v->frame.state != SOPHIA_SS_FRAME_CLOSING) ||
        v->frame.closing || v->frame.closed_notice)
        return -1;
    r.header = (struct sophia_sf_header){SOPHIA_SFT_CLOSE, v->frame.key.connection_epoch, 0, 0};
    r.value.stream.transaction = s->last_transaction + 1;
    r.value.stream.key = v->frame.key;
    r.value.stream.key.facts_generation = 0;
    if (encode(&r, binding, out, room, written))
        return -4;
    v->frame.state = SOPHIA_SS_FRAME_CLOSING;
    v->frame.credit = 0;
    v->frame.closing = ++s->last_transaction;
    return 0;
}

/* The pictures after this commit. 0 if it cannot be made now. */
static int choose(const struct sf_r22_stream *v, const struct sf_r22_loans *l,
                  const struct sf_r22_target *const at[2], enum sf_r22_change change,
                  struct sf_r22_name next[2])
{
    const int changed = change == SF_R22_CHANGE_BAR ? BAR : POPOUT;
    uint32_t i;
    next[BAR] = v->shown[BAR];
    next[POPOUT] = v->shown[POPOUT];
    if (change == SF_R22_CHANGE_LEAVE) {
        if (!next[POPOUT].id)
            return 0;
        next[POPOUT] = (struct sf_r22_name){0, 0};
    } else if (change != SF_R22_CHANGE_NONE) {
        if (!at[changed])
            return 0;
        next[changed] = newest(l, at[changed]);
        if (!next[changed].id || same(next[changed], v->shown[changed]))
            return 0;
    }
    /* Each picture must be one of its allocation as it is held now. */
    for (i = BAR; i <= POPOUT; i++) {
        const struct sf_r22_picture *p = live((struct sf_r22_loans *)l, next[i]);
        if (i == POPOUT && !next[i].id)
            break;
        if (!p || !at[i] || p->loan.row.allocation_id != at[i]->allocation_id ||
            p->loan.row.allocation_generation != at[i]->allocation_generation)
            return 0;
    }
    return 1;
}

int sf_r22_streams_commit(struct sf_r22_streams *s, struct sf_r22_loans *l,
                          const struct sf_r22_client *c, const struct sf_r22_scene *want,
                          void *out, size_t room, size_t *written)
{
    struct sf_r22_stream *v;
    const struct sf_r22_target *at[2];
    struct sophia_sf_record record = {0};
    struct sophia_sft_record r = {0};
    struct sophia_sf_candidate *to = &r.value.commit.candidate;
    struct sf_r22_name next[2];
    const struct sf_r22_picture *old = NULL;
    uint32_t i;
    if (!s || !l || !c || !want || !out || !written || (unsigned)want->change > SF_R22_CHANGE_LEAVE ||
        (want->count && !want->targets))
        return -4;
    v = (struct sf_r22_stream *)sf_r22_streams_find(s, want->binding_generation);
    if (c->ended || !v || !sophia_ss_frame_has_credit(&v->frame) || v->frame.pending_transaction)
        return -1;
    at[BAR] = on(c, want->binding_generation, SF_R22_BAR);
    at[POPOUT] = on(c, want->binding_generation, SF_R22_POPOUT);
    /* A bar that has changed needs a new stream. */
    if (!at[BAR] || at[BAR]->allocation_id != v->frame.key.allocation_id ||
        at[BAR]->allocation_generation != v->frame.key.allocation_generation ||
        !choose(v, l, at, want->change, next))
        return -1;
    for (i = BAR; i <= POPOUT; i++)
        if (!same(next[i], v->shown[i]))
            old = live(l, v->shown[i]);
    to->surface_count = to->placement_count = next[POPOUT].id ? 2 : 1;
    if (to->surface_count > s->limits.base.max_candidate_surfaces ||
        to->placement_count > s->limits.base.max_candidate_placements)
        return -1;
    r.header = (struct sophia_sf_header){SOPHIA_SFT_COMMIT, c->connection_epoch, 1, 0};
    to->transaction = s->last_transaction + 1;
    to->grant_connection_epoch = c->connection_epoch;
    to->grant_content_epoch = c->content_epoch;
    to->candidate_generation = s->last_candidate + 1;
    to->output_id = v->frame.key.output_id;
    to->output_generation = v->frame.key.output_generation;
    to->pacing_permit = v->frame.key.stream_id;
    to->interaction_generation = 1; /* the only value that Session takes */
    for (i = 0; i < to->surface_count; i++) {
        const struct sophia_sf_allocation_result *a = site(s, at[i]);
        if (!a)
            return -1;
        if (!i && want->reservation_extent > a->allowed_reservation_extent)
            return -4;
        to->surfaces[i] = (struct sophia_sf_content_surface){
            a->allocation_id, a->allocation_generation, a->scale_generation, (uint16_t)(i + 1), 1,
            a->margin_top, a->margin_right, a->margin_bottom, a->margin_left,
            i ? 0 : want->reservation_extent, i ? 0 : UINT16_MAX, a->acknowledged_anchor_x,
            a->acknowledged_anchor_y, a->acknowledged_anchor_width, a->acknowledged_anchor_height};
        to->placements[i] =
            (struct sophia_sf_content_placement){next[i].id, next[i].generation, (uint16_t)i, 0, 0};
    }
    if (old && !old->retiring) {
        r.value.commit.has_retire = 1;
        r.value.commit.retire = (struct sophia_sft_retire){
            s->last_transaction + 2, old->loan.resource_id, old->loan.resource_generation};
    }
    if (room > s->limits.base.max_candidate_bytes)
        room = s->limits.base.max_candidate_bytes;
    if (sf_r22_commit_encode(out, room, &s->limits, &r, want->binding_generation, want->targets,
                             want->count, written))
        return -4;
    sf_put((uint8_t *)out + 16, 0, 8);
    record.value.frame.commit.candidate.transaction = to->transaction;
    record.value.frame.commit.candidate.candidate_generation = to->candidate_generation;
    ss_frame_submitted(&v->frame, &record);
    s->last_candidate++;
    s->last_transaction += 1 + r.value.commit.has_retire;
    v->retire = r.value.commit.has_retire ? r.value.commit.retire.transaction : 0;
    v->next[BAR] = next[BAR];
    v->next[POPOUT] = next[POPOUT];
    return 0;
}

int sf_r22_streams_retire(struct sf_r22_streams *s, struct sf_r22_loans *l, uint64_t id, void *out,
                          size_t room, size_t *written)
{
    struct sophia_sf_record r = {0};
    struct sf_r22_picture *p = NULL;
    uint32_t i, j;
    if (!s || !l || !out || !written)
        return -4;
    for (i = 0; i < l->picture_count; i++)
        if (l->pictures[i].live && l->pictures[i].loan.resource_id == id)
            p = &l->pictures[i];
    if (!p || p->retiring)
        return -1;
    for (i = 0; i < SF_R22_MAX_SOURCES; i++)
        for (j = 0; j < 2; j++)
            if (s->of[i].shown[j].id == id || s->of[i].next[j].id == id)
                return -1;
    r.header = (struct sophia_sf_header){SOPHIA_SF_RESOURCE_RETIRE, l->connection_epoch, 1, 0};
    r.value.resource_retire = (struct sophia_sf_resource_retire){
        s->last_transaction + 1, l->connection_epoch, l->content_epoch, id,
        p->loan.resource_generation};
    if (sophia_sf_encode(out, room, &r, written))
        return -4;
    sf_put((uint8_t *)out + 16, 0, 8);
    p->retiring = ++s->last_transaction;
    return 0;
}

/* The commit in flight has its last answer. */
static void over(struct sf_r22_stream *v, struct sf_r22_loans *l, int presented)
{
    uint32_t i;
    for (i = BAR; i <= POPOUT; i++) {
        struct sf_r22_picture *old = live(l, v->shown[i]);
        if (presented && !same(v->shown[i], v->next[i])) {
            if (old && v->retire)
                old->retiring = v->retire;
            /* Session can have returned the new one already, at the end of the binding. */
            v->shown[i] = live(l, v->next[i]) ? v->next[i] : (struct sf_r22_name){0, 0};
        }
        v->next[i] = (struct sf_r22_name){0, 0};
    }
    v->retire = 0;
}

int sf_r22_streams_event(struct sf_r22_streams *s, struct sf_r22_loans *l,
                         const struct sophia_sf_record *r)
{
    const union sophia_sft_value *v = &r->value.frame;
    const uint64_t id = r->header.kind == SOPHIA_SFT_REFUSED   ? v->refused.stream_id
                        : r->header.kind == SOPHIA_SFT_OUTCOME ? v->outcome.stream_id
                                                               : v->stream.key.stream_id;
    uint32_t i;
    for (i = 0; i < SF_R22_MAX_SOURCES; i++)
        if (id && s->of[i].frame.key.stream_id == id)
            break;
    if (i == SF_R22_MAX_SOURCES || sophia_ss_frame_observe(&s->of[i].frame, r))
        return -1;
    if (r->header.kind == SOPHIA_SFT_OUTCOME && v->outcome.candidate.kind != PREPARED) {
        const int presented = v->outcome.candidate.kind == PRESENTED;
        over(&s->of[i], l, presented);
        if (presented)
            s->of[i].presentation_epoch = v->outcome.candidate.presentation_epoch;
    } else if (r->header.kind == SOPHIA_SFT_REFUSED && v->refused.request_kind == SOPHIA_SFT_COMMIT)
        over(&s->of[i], l, 0);
    return 0;
}

int sf_r22_streams_refused(struct sf_r22_streams *s, struct sf_r22_loans *l, uint16_t kind,
                           uint64_t transaction)
{
    struct sophia_sf_record r = {0};
    uint32_t i;
    if (kind == SOPHIA_SF_RESOURCE_RETIRE) {
        for (i = 0; i < l->picture_count; i++)
            if (l->pictures[i].live && l->pictures[i].retiring == transaction)
                l->pictures[i].retiring = 0;
        return 0;
    }
    for (i = 0; i < SF_R22_MAX_SOURCES; i++) {
        const struct sophia_ss_frame_stream *f = &s->of[i].frame;
        const struct sophia_sft_key *k = &f->key;
        if (transaction != (kind == SOPHIA_SFT_OPEN    ? f->opening
                            : kind == SOPHIA_SFT_CLOSE ? f->closing
                                                       : f->pending_transaction))
            continue;
        /* As if Session had said so. */
        r.header = (struct sophia_sf_header){SOPHIA_SFT_REFUSED, k->connection_epoch, 0, 1};
        r.value.frame.refused = (struct sophia_sft_refused){
            transaction, k->connection_epoch, k->content_epoch, k->output_id, k->output_generation,
            k->stream_id, kind == SOPHIA_SFT_COMMIT ? f->pending_generation : 0, kind, REASON_ANY};
        return sf_r22_streams_event(s, l, &r);
    }
    return -1;
}

void sf_r22_streams_returned(struct sf_r22_streams *s, const struct sf_r22_loan *loan)
{
    const struct sf_r22_name v = {loan->resource_id, loan->resource_generation};
    uint32_t i, j;
    for (i = 0; i < SF_R22_MAX_SOURCES; i++)
        for (j = 0; j < 2; j++)
            if (same(s->of[i].shown[j], v))
                s->of[i].shown[j] = (struct sf_r22_name){0, 0};
}
