/* FocusedLabels, object kind 8 (Sophia t043). Only the revision codecs reach
 * it, at revision 10; sophia_sf_decode and sophia_sf_encode refuse the kind. */
#include "roles_internal.h"

#define PREFIX_BYTES 32u
#define ROW_BYTES 152u
#define TEXT_BYTES 128u
#define MAX_ROWS 16u

static int row_check(const struct sophia_sf_focused_label *v)
{
    if (!v->output_id || !v->output_generation || v->label_present > 1 || v->label_redacted > 1 ||
        (v->label_present ? !v->label.size : v->label_redacted || v->label.size))
        return -1;
    return sf_launcher_text_check(v->label, TEXT_BYTES);
}
int sophia_sf_focused_label_encode(uint8_t b[152], const struct sophia_sf_focused_label *v)
{
    if (!b || !v)
        return -4;
    if (row_check(v))
        return -1;
    sf_put(b, v->output_id, 8);
    sf_put(b + 8, v->output_generation, 8);
    sf_put(b + 16, v->label_present, 2);
    sf_put(b + 18, v->label_redacted, 2);
    sf_text_put(b + 20, TEXT_BYTES, v->label);
    return 0;
}
int sophia_sf_focused_label_decode(const uint8_t b[152], struct sophia_sf_focused_label *out)
{
    struct sophia_sf_focused_label v;
    if (!b || !out)
        return -4;
    memset(&v, 0, sizeof(v));
    v.output_id = sf_get(b, 8);
    v.output_generation = sf_get(b + 8, 8);
    v.label_present = (uint16_t)sf_get(b + 16, 2);
    v.label_redacted = (uint16_t)sf_get(b + 18, 2);
    if (sf_text_take(b + 20, TEXT_BYTES, &v.label) || row_check(&v))
        return -1;
    *out = v;
    return 0;
}
static int check(const struct sophia_sf_record *r)
{
    const struct sophia_sf_focused_labels *v = &r->value.focused_labels;
    struct sophia_sf_focused_label row;
    size_t i, j;
    if (!r->header.epoch || r->header.submission || r->header.sequence || !v->transaction ||
        v->connection_epoch != r->header.epoch || !v->generation || v->row_count > MAX_ROWS ||
        v->rows_bytes != (size_t)v->row_count * ROW_BYTES || (v->rows_bytes && !v->rows))
        return -1;
    for (i = 0; i < v->row_count; i++) {
        if (sophia_sf_focused_label_decode(v->rows + i * ROW_BYTES, &row))
            return -1;
        for (j = 0; j < i; j++)
            if (sf_get(v->rows + j * ROW_BYTES, 8) == row.output_id)
                return -1;
    }
    return 0;
}
int sf_focused_labels_encode(uint8_t *b, size_t capacity, const struct sophia_sf_record *r,
                             size_t *written)
{
    const struct sophia_sf_focused_labels *v = &r->value.focused_labels;
    size_t n;
    if (check(r))
        return -1;
    n = SOPHIA_SF_HEADER_BYTES + PREFIX_BYTES + v->rows_bytes;
    if (n > capacity)
        return -4;
    memset(b, 0, SOPHIA_SF_HEADER_BYTES + PREFIX_BYTES);
    sf_put(b, n, 4);
    sf_put(b + 4, 1, 2);
    sf_put(b + 6, r->header.kind, 2);
    sf_put(b + 8, r->header.epoch, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    sf_put(b, v->transaction, 8);
    sf_put(b + 8, v->connection_epoch, 8);
    sf_put(b + 16, v->generation, 8);
    sf_put(b + 24, v->row_count, 2);
    if (v->rows_bytes)
        memcpy(b + PREFIX_BYTES, v->rows, v->rows_bytes);
    *written = n;
    return 0;
}
int sf_focused_labels_decode(const uint8_t *b, size_t n, struct sophia_sf_record *out)
{
    struct sophia_sf_record r;
    struct sophia_sf_focused_labels *v = &r.value.focused_labels;
    if (n < SOPHIA_SF_HEADER_BYTES + PREFIX_BYTES || sf_get(b, 4) != n || sf_get(b + 4, 2) != 1)
        return -1;
    memset(&r, 0, sizeof(r));
    r.header.kind = (uint16_t)sf_get(b + 6, 2);
    r.header.epoch = sf_get(b + 8, 8);
    r.header.submission = sf_get(b + 16, 8);
    r.header.sequence = sf_get(b + 24, 8);
    b += SOPHIA_SF_HEADER_BYTES;
    v->transaction = sf_get(b, 8);
    v->connection_epoch = sf_get(b + 8, 8);
    v->generation = sf_get(b + 16, 8);
    v->row_count = (uint16_t)sf_get(b + 24, 2);
    v->rows = b + PREFIX_BYTES;
    v->rows_bytes = n - SOPHIA_SF_HEADER_BYTES - PREFIX_BYTES;
    if (!sf_zero(b + 26, 6) || check(&r))
        return -1;
    *out = r;
    return 0;
}
