/* Draft shell revision 22: SP2D, the discovery record of pixel-pull-v1. */
#include "discovery.h"
#include "../shell_files/internal.h"

enum { PREFIX = 40, ROW = 64, MAX_SOURCES = 3 };

static int row_check(const struct sf_r22_target *v, int overlay)
{
    return v->allocation_id && v->allocation_generation && v->output_id && v->output_generation &&
                   v->width && v->height && v->binding_generation && v->source &&
                   v->source <= MAX_SOURCES &&
                   (v->role == SF_R22_BAR || v->role == SF_R22_POPOUT ||
                    (overlay && v->role == SF_R22_OVERLAY))
               ? 0
               : -1;
}

static int check(const struct sf_r22_discovery *v, int overlay)
{
    uint32_t i, j;
    if (!v->connection_epoch || !v->content_epoch || !v->channel)
        return -1;
    /* Three sources and one popout leave at most 4 rows without an overlay. */
    for (i = 0; i < v->count; i++) {
        const struct sf_r22_target *a = &v->rows[i];
        int parent = a->role == SF_R22_BAR;
        if (row_check(a, overlay))
            return -1;
        for (j = 0; j < v->count; j++) {
            const struct sf_r22_target *b = &v->rows[j];
            if (i == j)
                continue;
            if (a->allocation_id == b->allocation_id)
                return -1;
            if (b->role != SF_R22_BAR) {
                if (a->role == b->role)
                    return -1;
            } else if (a->role != SF_R22_BAR) {
                parent |= a->binding_generation == b->binding_generation &&
                          a->source == b->source && a->output_id == b->output_id &&
                          a->output_generation == b->output_generation;
            } else if (a->binding_generation == b->binding_generation || a->source == b->source ||
                       a->output_id == b->output_id)
                return -1;
        }
        if (!parent)
            return -1;
    }
    return 0;
}

int sf_r22_discovery_decode(const void *src, size_t bytes, int overlay,
                            struct sf_r22_discovery *out)
{
    const uint8_t *b = src;
    struct sf_r22_discovery v;
    uint32_t i;
    if (!src || !out || (overlay != 0 && overlay != 1))
        return -4;
    if (bytes < PREFIX || memcmp(b, "SP2D", 4) || sf_get(b + 4, 4) != bytes || !sf_zero(b + 36, 4))
        return -1;
    memset(&v, 0, sizeof(v));
    v.connection_epoch = sf_get(b + 8, 8);
    v.content_epoch = sf_get(b + 16, 8);
    v.channel = sf_get(b + 24, 8);
    v.count = (uint32_t)sf_get(b + 32, 4);
    if (v.count > SF_R22_MAX_TARGETS || bytes != PREFIX + (size_t)v.count * ROW)
        return -1;
    for (i = 0, b += PREFIX; i < v.count; i++, b += ROW)
        v.rows[i] = (struct sf_r22_target){
            sf_get(b, 8),      sf_get(b + 8, 8),  sf_get(b + 16, 8),
            sf_get(b + 24, 8), sf_get(b + 32, 8), sf_get(b + 40, 8),
            sf_get(b + 48, 8), (uint32_t)sf_get(b + 56, 4), (uint32_t)sf_get(b + 60, 4)};
    if (check(&v, overlay))
        return -1;
    *out = v;
    return 0;
}
