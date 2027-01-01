/* Draft shell revision 22: OutputBindings, object kind 9. */
#include "bindings.h"
#include "../shell_files/internal.h"

enum { PREFIX = 48, ROW = 40, MAX_OUTPUTS = 16, MAX_SOURCES = 3, MAX_REASON = 5 };

static int row_check(const struct sf_r22_binding *v, uint32_t sources)
{
    if (!v->output_id || !v->output_generation)
        return -1;
    if (v->state == SF_R22_NONE)
        return v->binding_generation || v->source || !v->reason || v->reason > MAX_REASON ? -1 : 0;
    return (v->state != SF_R22_BOUND && v->state != SF_R22_RETIRING) || !v->binding_generation ||
                   !v->source || v->source > sources || v->reason
               ? -1
               : 0;
}

static int check(const struct sf_r22_bindings *v, uint32_t sources)
{
    uint32_t i, j, current = 0;
    if (!v->transaction || !v->connection_epoch || !v->content_epoch || !v->facts_generation ||
        !v->bindings_revision || v->count > SF_R22_MAX_BINDINGS)
        return -1;
    for (i = 0; i < v->count; i++) {
        const struct sf_r22_binding *a = &v->rows[i];
        if (row_check(a, sources))
            return -1;
        /* Only a retiring row can outlive its place in Outputs. */
        current += a->state != SF_R22_RETIRING;
        for (j = 0; j < i; j++) {
            const struct sf_r22_binding *b = &v->rows[j];
            if (a->output_id == b->output_id ||
                (a->source && (a->source == b->source ||
                               a->binding_generation == b->binding_generation)))
                return -1;
        }
    }
    return current > MAX_OUTPUTS ? -1 : 0;
}

int sf_r22_bindings_encode(void *dst, size_t capacity, uint32_t sources,
                           const struct sf_r22_bindings *v, size_t *written)
{
    uint8_t *b = dst;
    uint32_t i;
    size_t n;
    if (!dst || !v || !written || !sources || sources > MAX_SOURCES)
        return -4;
    if (check(v, sources))
        return -1;
    n = SOPHIA_SF_HEADER_BYTES + PREFIX + (size_t)v->count * ROW;
    if (capacity < n)
        return -4;
    memset(b, 0, n);
    sf_put(b, n, 4);
    sf_put(b + 4, 1, 2);
    sf_put(b + 6, SF_R22_OUTPUT_BINDINGS, 2);
    sf_put(b + 8, v->connection_epoch, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    sf_put(b, v->transaction, 8);
    sf_put(b + 8, v->connection_epoch, 8);
    sf_put(b + 16, v->content_epoch, 8);
    sf_put(b + 24, v->facts_generation, 8);
    sf_put(b + 32, v->count, 4);
    sf_put(b + 40, v->bindings_revision, 8);
    b += PREFIX;
    for (i = 0; i < v->count; i++, b += ROW) {
        sf_put(b, v->rows[i].output_id, 8);
        sf_put(b + 8, v->rows[i].output_generation, 8);
        sf_put(b + 16, v->rows[i].binding_generation, 8);
        sf_put(b + 24, v->rows[i].state, 2);
        sf_put(b + 26, v->rows[i].reason, 2);
        sf_put(b + 28, v->rows[i].source, 4);
    }
    *written = n;
    return 0;
}

int sf_r22_bindings_decode(const void *src, size_t bytes, uint32_t sources,
                           struct sf_r22_bindings *out)
{
    const uint8_t *b = src;
    struct sf_r22_bindings v;
    uint32_t i;
    if (!src || !out || !sources || sources > MAX_SOURCES)
        return -4;
    if (bytes < SOPHIA_SF_HEADER_BYTES + PREFIX || sf_get(b, 4) != bytes || sf_get(b + 4, 2) != 1 ||
        sf_get(b + 6, 2) != SF_R22_OUTPUT_BINDINGS || !sf_zero(b + 16, 16))
        return -1;
    memset(&v, 0, sizeof(v));
    v.connection_epoch = sf_get(b + 8, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    v.transaction = sf_get(b, 8);
    v.content_epoch = sf_get(b + 16, 8);
    v.facts_generation = sf_get(b + 24, 8);
    v.count = (uint32_t)sf_get(b + 32, 4);
    v.bindings_revision = sf_get(b + 40, 8);
    if (sf_get(b + 8, 8) != v.connection_epoch || !sf_zero(b + 36, 4) ||
        v.count > SF_R22_MAX_BINDINGS ||
        bytes != SOPHIA_SF_HEADER_BYTES + PREFIX + (size_t)v.count * ROW)
        return -1;
    b += PREFIX;
    for (i = 0; i < v.count; i++, b += ROW) {
        v.rows[i].output_id = sf_get(b, 8);
        v.rows[i].output_generation = sf_get(b + 8, 8);
        v.rows[i].binding_generation = sf_get(b + 16, 8);
        v.rows[i].state = (uint16_t)sf_get(b + 24, 2);
        v.rows[i].reason = (uint16_t)sf_get(b + 26, 2);
        v.rows[i].source = (uint32_t)sf_get(b + 28, 4);
        if (!sf_zero(b + 32, 8))
            return -1;
    }
    if (check(&v, sources))
        return -1;
    *out = v;
    return 0;
}

int sf_r22_published_decode(const void *src, size_t bytes, struct sophia_sf_record *out)
{
    uint8_t b[SOPHIA_SF_HEADER_BYTES + 24];
    uint16_t kind;
    if (!src || !out || bytes != sizeof(b))
        return -1;
    memcpy(b, src, sizeof(b));
    if (sf_get(b + 6, 2) != SOPHIA_SF_OBJECT_PUBLISHED)
        return -1;
    kind = (uint16_t)sf_get(b + SOPHIA_SF_HEADER_BYTES, 2);
    if (kind == SF_R22_OUTPUT_BINDINGS)
        sf_put(b + SOPHIA_SF_HEADER_BYTES, SOPHIA_SF_OUTPUTS, 2);
    if (sophia_sf_decode(b, sizeof(b), out))
        return -1;
    out->value.object_published.object_kind = kind;
    return 0;
}
