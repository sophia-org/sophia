/* Draft shell revision 22: SP2D against Outputs, OutputBindings and the grants. */
#include "matching.h"
#include <string.h>

static enum sf_r22_pair pair(const struct sophia_sf_outputs *o, const struct sf_r22_bindings *b)
{
    uint32_t i, j, paired = 0;
    if (o->facts_generation != b->facts_generation)
        return SF_R22_PAIR_DIFFERS;
    for (i = 0; i < b->count; i++) {
        const struct sf_r22_binding *row = &b->rows[i];
        for (j = 0; j < o->output_count && o->outputs[j].output_id != row->output_id; j++)
            ;
        /* A retiring row can keep an older generation, or an output that has left. */
        if (row->state != SF_R22_RETIRING &&
            (j == o->output_count || o->outputs[j].output_generation != row->output_generation))
            return SF_R22_PAIR_MISMATCH;
        paired += j < o->output_count;
    }
    /* Neither object names an output twice. */
    return paired == o->output_count ? SF_R22_PAIR_SAME : SF_R22_PAIR_MISMATCH;
}

static int same_output(const struct sf_r22_target *a, uint64_t id, uint64_t generation)
{
    return a->output_id == id && a->output_generation == generation;
}

static enum sf_r22_row match(const struct sf_r22_known *k, const struct sf_r22_target *row)
{
    const struct sf_r22_target *held = NULL;
    const struct sf_r22_binding *b = NULL;
    uint32_t i;
    for (i = 0; i < k->held_count; i++)
        if (k->held[i].allocation_id == row->allocation_id)
            held = &k->held[i];
    for (i = 0; i < k->bindings->count; i++)
        if (k->bindings->rows[i].binding_generation == row->binding_generation)
            b = &k->bindings->rows[i];
    /* An allocation has one binding for life. Only a change gives it another size. */
    if (held && (held->role != row->role || held->binding_generation != row->binding_generation ||
                 !same_output(row, held->output_id, held->output_generation) ||
                 (held->allocation_generation == row->allocation_generation &&
                  (held->width != row->width || held->height != row->height))))
        return SF_R22_ROW_MISMATCH;
    if (!b)
        return row->binding_generation > k->highest_binding ? SF_R22_ROW_NEWER : SF_R22_ROW_STALE;
    if (b->source != row->source || !same_output(row, b->output_id, b->output_generation))
        return SF_R22_ROW_MISMATCH;
    if (b->state == SF_R22_RETIRING)
        return SF_R22_ROW_RETIRING;
    if (held && held->allocation_generation == row->allocation_generation)
        return SF_R22_ROW_HELD;
    return (held ? row->allocation_generation > held->allocation_generation
                 : row->allocation_id > k->highest_allocation)
               ? SF_R22_ROW_UNGRANTED
               : SF_R22_ROW_STALE;
}

int sf_r22_match(const struct sf_r22_known *k, const struct sf_r22_discovery *v,
                 struct sf_r22_match *out)
{
    struct sf_r22_match m;
    uint32_t i, j;
    if (!k || !v || !out || !k->outputs || !k->bindings || (k->held_count && !k->held) ||
        k->held_count > SF_R22_MAX_TARGETS || k->outputs->output_count > 16 || k->bindings->count > SF_R22_MAX_BINDINGS ||
        v->count > SF_R22_MAX_TARGETS)
        return -4;
    memset(&m, 0, sizeof(m));
    m.foreign = v->connection_epoch != k->connection_epoch ||
                v->content_epoch != k->content_epoch || v->channel != k->channel;
    if (!m.foreign) {
        m.pair = pair(k->outputs, k->bindings);
        for (i = 0; i < v->count; i++)
            m.rows[i] = match(k, &v->rows[i]);
        for (i = 0; i < k->held_count; i++) {
            for (j = 0; j < v->count && v->rows[j].allocation_id != k->held[i].allocation_id; j++)
                ;
            m.absent |= (uint32_t)(j == v->count) << i;
        }
        for (i = 0; i < k->bindings->count; i++) {
            const struct sf_r22_binding *b = &k->bindings->rows[i];
            /* A child row comes only with the row of its bar, so any row will do. */
            for (j = 0; j < v->count && v->rows[j].binding_generation != b->binding_generation; j++)
                ;
            m.no_bar |= (uint32_t)(b->state == SF_R22_BOUND && j == v->count) << i;
        }
    }
    *out = m;
    return 0;
}
