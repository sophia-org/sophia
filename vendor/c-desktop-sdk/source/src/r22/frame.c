/* Draft shell revision 22: frame records. The older codecs check every field and
 * already refuse a zero in the one that changes its meaning. */
#include "frame.h"
#include "../shell_files/internal.h"

/* Where the older record holds what is now the binding, or NULL. */
static uint64_t *slot(struct sophia_sft_record *r)
{
    switch (r->header.kind) {
    case SOPHIA_SFT_OPEN:
    case SOPHIA_SFT_CLOSE:
    case SOPHIA_SFT_OPENED:
    case SOPHIA_SFT_CLOSED:
        return &r->value.stream.key.facts_generation;
    case SOPHIA_SFT_OUTCOME:
        return &r->value.outcome.facts_generation;
    case SOPHIA_SFT_COMMIT:
        return &r->value.commit.candidate.facts_generation;
    }
    return NULL;
}

static int bind(struct sophia_sft_record *r, uint64_t binding)
{
    uint64_t *at = slot(r);
    if (!at || *at)
        return -1;
    *at = binding;
    return 0;
}

static uint64_t unbind(struct sophia_sft_record *r)
{
    uint64_t *at = slot(r), binding = *at;
    *at = 0;
    return binding;
}

int sf_r22_frame_encode(void *dst, size_t capacity, const struct sophia_sft_record *v,
                        uint64_t binding, size_t *written)
{
    struct sophia_sft_record r;
    if (!dst || !v || !written)
        return -4;
    r = *v;
    if (r.header.kind == SOPHIA_SFT_COMMIT || bind(&r, binding))
        return -1;
    return sophia_sft_encode(dst, capacity, SOPHIA_SFT_REVISION, &r, written);
}

int sf_r22_frame_decode(const void *src, size_t bytes, struct sophia_sft_record *out,
                        uint64_t *binding)
{
    struct sophia_sft_record r;
    uint16_t kind;
    if (!src || !out || !binding)
        return -4;
    if (bytes < SOPHIA_SF_HEADER_BYTES)
        return -1;
    kind = (uint16_t)sf_get((const uint8_t *)src + 6, 2);
    if (kind == SOPHIA_SFT_COMMIT || kind == SOPHIA_SFT_REFUSED ||
        sophia_sft_decode(src, bytes, kind >= SOPHIA_SFT_OPEN ? SOPHIA_SFT_REQUEST : SOPHIA_SFT_EVENT,
                          SOPHIA_SFT_REVISION, SOPHIA_SFT_MAX_BYTES, &r))
        return -1;
    *binding = unbind(&r);
    *out = r;
    return 0;
}

int sf_r22_commit_encode(void *dst, size_t capacity, const struct sf_r20_limits *limits,
                         const struct sophia_sft_record *v, uint64_t binding,
                         const struct sf_r20_target *targets, size_t count, size_t *written)
{
    struct sophia_sft_record r;
    if (!v)
        return -4;
    r = *v;
    if (bind(&r, binding))
        return -1;
    /* This refuses every other kind. */
    return sf_r20_commit_encode(dst, capacity, limits, &r, targets, count, written);
}

int sf_r22_commit_decode(const void *src, size_t bytes, const struct sf_r20_limits *limits,
                         struct sophia_sft_record *out, uint64_t *binding,
                         struct sf_r20_target *targets, size_t *count)
{
    struct sophia_sft_record r;
    int status;
    if (!out || !binding)
        return -4;
    status = sf_r20_commit_decode(src, bytes, limits, &r, targets, count);
    if (status)
        return status;
    *binding = unbind(&r);
    *out = r;
    return 0;
}
