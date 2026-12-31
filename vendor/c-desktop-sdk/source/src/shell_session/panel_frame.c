/* Only the explicitly negotiated two-site adapter calls the expanded codec. */
#include "../sophia_shell_panel.h"
#include "internal.h"
#include "../shell_files/r20.h"

static struct sophia_panel_resource *accepted(struct sophia_panel *p, uint64_t id, uint64_t generation)
{
    unsigned i;
    for (i = 0; i < SOPHIA_PANEL_IDS && p->resources[i].id; ++i) {
        struct sophia_panel_resource *r = &p->resources[i];
        if (r->id == id && r->generation == generation && r->admitted)
            return r;
    }
    return NULL;
}

static int matches(const struct sophia_sf_allocation_result *a,
                   const struct sophia_sf_content_surface *s, const struct sophia_panel_resource *r)
{
    return r && !r->retiring && r->allocation == a->allocation_id &&
           r->version == a->allocation_generation && s->allocation_id == a->allocation_id &&
           s->allocation_generation == a->allocation_generation &&
           s->scale_generation == a->scale_generation && s->anchor_x == a->acknowledged_anchor_x &&
           s->anchor_y == a->acknowledged_anchor_y && s->anchor_width == a->acknowledged_anchor_width &&
           s->anchor_height == a->acknowledged_anchor_height;
}

int sophia_panel_commit(struct sophia_panel *p, struct sophia_ss_frame_stream *f, const struct sophia_sf_record *r,
                        void *dst, size_t capacity, size_t *written)
{
    return ss_panel_encode(p, f, r, NULL, dst, capacity, written);
}

int ss_panel_encode(struct sophia_panel *p, struct sophia_ss_frame_stream *f,
                    const struct sophia_sf_record *r, const struct sf_r20_scene_targets *extra,
                    void *dst, size_t capacity, size_t *written)
{
    const struct sophia_sft_commit *v = &r->value.frame.commit;
    const struct sophia_sf_candidate *c = &v->candidate;
    const struct sophia_sft_key *k = &f->key;
    const struct sophia_sf_allocation_result *a = p->site;
    struct sophia_panel_resource *next[2] = {0}, *old = NULL;
    struct sophia_sft_record frame;
    unsigned i, changes = 0;
    if (!sophia_panel_ready(p) || (p->stream && p->stream != f) || !sophia_ss_frame_has_credit(f) || f->pending_transaction || p->next[0] ||
        r->header.kind != SOPHIA_SFT_COMMIT || v->has_image ||
        c->candidate_generation <= f->last_candidate || !k->stream_id ||
        c->pacing_permit != k->stream_id || c->grant_connection_epoch != k->connection_epoch ||
        c->grant_content_epoch != k->content_epoch || c->output_id != k->output_id ||
        c->output_generation != k->output_generation || c->facts_generation != k->facts_generation ||
        k->connection_epoch != p->loan.epoch || k->content_epoch != p->grant ||
        k->allocation_id != a->allocation_id || k->allocation_generation != a->allocation_generation ||
        k->output_id != a->output_id || k->output_generation != a->output_generation ||
        k->facts_generation != p->topology || !c->surface_count || c->surface_count > 2 ||
        c->surface_count > p->limits.max_candidate_surfaces ||
        c->placement_count > p->limits.max_candidate_placements ||
        c->target_count > p->limits.max_candidate_targets || c->surface_count != c->placement_count ||
        (c->surface_count == 2 && p->dismissed))
        return -1;
    for (i = 0; i < c->surface_count; ++i) {
        const struct sophia_sf_content_placement *x = &c->placements[i];
        next[i] = accepted(p, x->resource_id, x->resource_generation);
        if (!matches(&a[i], &c->surfaces[i], next[i]) || next[i]->target != i)
            return -1;
    }
    for (i = 0; i < 2; ++i)
        if (p->shown[i] != next[i]) {
            ++changes;
            old = p->shown[i];
        }
    if (changes > 1 || (p->shown[1] && !next[1] && !v->has_retire) ||
        (v->has_retire && (!old || old->id != v->retire.resource_id ||
                           old->generation != v->retire.resource_generation)))
        return -1;
    if (capacity > p->limits.max_candidate_bytes)
        capacity = p->limits.max_candidate_bytes;
    frame.header = r->header;
    frame.value.commit = *v;
    if (extra ? sf_r20_commit_encode(dst, capacity, extra->limits, &frame, extra->targets,
                                     extra->count, written)
              : sophia_panel_encode(SOPHIA_PANEL_WELCOME, &frame, dst, capacity, written))
        return -1;
    ss_frame_submitted(f, r);
    p->stream = f;
    memcpy(p->next, next, sizeof next);
    p->predecessor = old;
    p->retire = v->has_retire ? v->retire.transaction : 0;
    return 0;
}

int sophia_panel_outcome(struct sophia_panel *p, struct sophia_ss_frame_stream *f, const struct sophia_sf_record *r)
{
    if (p->stream != f || !p->next[0] ||
        (r->header.kind != SOPHIA_SFT_OUTCOME &&
         !(r->header.kind == SOPHIA_SFT_REFUSED &&
           r->value.frame.refused.request_kind == SOPHIA_SFT_COMMIT)) ||
        sophia_ss_frame_observe(f, r))
        return -1;
    if (r->header.kind == SOPHIA_SFT_OUTCOME) {
        unsigned kind = r->value.frame.outcome.candidate.kind;
        if (kind == 1)
            return 0;
        if (kind == 2) {
            if (p->retire)
                p->predecessor->retiring = p->retire;
            p->shown[0] = p->next[0];
            p->shown[1] = p->next[1];
        }
    }
    p->next[0] = p->next[1] = p->predecessor = NULL;
    return 0;
}

/* Rejection leaves an admitted picture live until explicitly retired. */
int sophia_panel_retiring(struct sophia_panel *p, const struct sophia_sf_resource_retire *v)
{
    struct sophia_panel_resource *r = accepted(p, v->resource_id, v->resource_generation);
    if (!r || r->retiring || !v->transaction || v->grant_connection_epoch != p->loan.epoch ||
        v->grant_content_epoch != p->grant || p->shown[0] == r || p->shown[1] == r || p->next[0] == r ||
        p->next[1] == r || p->predecessor == r)
        return -1;
    r->retiring = v->transaction;
    return 0;
}

int sophia_panel_returned(struct sophia_panel *p, const struct sophia_sf_resource_released *v)
{
    struct sophia_panel_resource *r = accepted(p, v->resource_id, v->resource_generation);
    if (!r || v->reason || !r->retiring || r->retiring != v->transaction ||
        v->grant_connection_epoch != p->loan.epoch || v->grant_content_epoch != p->grant)
        return -1;
    r->admitted = 0;
    return 0;
}
