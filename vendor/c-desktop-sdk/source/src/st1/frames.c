/* Two retained pictures on the opt-in ST1 peer's single allocation. */
#include "producer.h"

int st1_frame_layout(const struct sophia_sf_record *r)
{
    return r->header.kind == SOPHIA_SFT_OPEN || r->header.kind == SOPHIA_SFT_CLOSE ||
           (r->header.kind == SOPHIA_SFT_COMMIT && !r->value.frame.commit.has_image);
}

int st1_frame_request(struct st1 *p, struct sophia_sf_record *r)
{
    struct sophia_sft_commit *v = &r->value.frame.commit;
    struct sophia_sf_candidate *c = &v->candidate;
    if (p->mode != ST1_FRAMES)
        return -1;
    *r = (struct sophia_sf_record){0};
    r->header.epoch = p->epoch;
    if (p->phase == OPEN || p->phase == CLOSE) {
        int open = p->phase == OPEN;
        r->header.kind = open ? SOPHIA_SFT_OPEN : SOPHIA_SFT_CLOSE;
        r->header.submission = open ? 3 : 6;
        r->value.frame.stream.transaction = open ? 1000003 : 1000007;
        r->value.frame.stream.key = (struct sophia_sft_key){p->epoch, p->epoch, 1, 1, 1, 1, 1, 1};
        p->phase = open ? OPENING : CLOSING;
        return 0;
    }
    if (p->phase != COMMIT || !p->frame || p->frame > 2)
        return -1;
    r->header.kind = SOPHIA_SFT_COMMIT;
    r->header.submission = 3 + p->frame;
    c->transaction = 1000003 + p->frame;
    c->grant_connection_epoch = c->grant_content_epoch = p->epoch;
    c->candidate_generation = p->frame;
    c->output_id = c->output_generation = c->facts_generation = 1;
    c->pacing_permit = c->interaction_generation = 1;
    c->surface_count = c->placement_count = 1;
    c->surfaces[0] = (struct sophia_sf_content_surface){
        .allocation_id = 1, .allocation_generation = 1, .scale_generation = 1,
        .role = 1, .edge = 1, .reservation_extent = ST1_HEIGHT, .parent_surface_index = UINT16_MAX};
    c->placements[0].resource_id = p->frame;
    c->placements[0].resource_generation = 1;
    if (p->frame == 2) {
        v->has_retire = 1;
        v->retire = (struct sophia_sft_retire){1000006, 1, 1};
    }
    p->phase = PREPARING;
    return 0;
}

/* The caller checks journal sequence, shape and Submitted before advancing. */
int st1_frame_event(struct st1 *p, const struct sophia_sf_record *r)
{
    if (p->mode != ST1_FRAMES || r->header.epoch != p->epoch)
        goto fail;
    if (p->phase == OPENING || p->phase == CLOSING) {
        int open = p->phase == OPENING;
        const struct sophia_sft_stream *s = &r->value.frame.stream;
        const struct sophia_sft_key *k = &s->key;
        if (r->header.kind != (open ? SOPHIA_SFT_OPENED : SOPHIA_SFT_CLOSED) ||
            s->transaction != (open ? 1000003 : 1000007) ||
            k->connection_epoch != p->epoch || k->content_epoch != p->epoch ||
            k->output_id != 1 || k->output_generation != 1 || k->allocation_id != 1 ||
            k->allocation_generation != 1 || k->facts_generation != 1 || k->stream_id != 1 ||
            (open ? (!s->ttl_ms || s->ttl_ms > 250) : s->reason != 11))
            goto fail;
        p->phase = open ? COMMIT : CLOSED;
        return 0;
    }
    if ((p->phase == PREPARING || p->phase == PRESENT) && r->header.kind == SOPHIA_SFT_OUTCOME) {
        const struct sophia_sft_outcome *o = &r->value.frame.outcome;
        const struct sophia_sf_candidate_outcome *c = &o->candidate;
        int prepared = p->phase == PREPARING;
        if (o->stream_id != 1 || o->allocation_id != 1 || o->allocation_generation != 1 ||
            o->facts_generation != 1 || c->transaction != 1000003 + p->frame ||
            c->grant_connection_epoch != p->epoch || c->grant_content_epoch != p->epoch ||
            c->output_id != 1 || c->output_generation != 1 || c->candidate_generation != p->frame ||
            c->kind != (prepared ? 1 : 2) || c->reason || !c->work_area_generation ||
            !c->wm_commit_generation || !!c->presentation_epoch != !prepared ||
            (prepared ? o->credit_expires_msec != 0 : !o->credit_expires_msec))
            goto fail;
        p->phase = prepared ? PRESENT : p->frame == 1 ? AVAILABLE : CLOSE;
        return 0;
    }
fail:
    st1_cancel(p);
    return -1;
}
