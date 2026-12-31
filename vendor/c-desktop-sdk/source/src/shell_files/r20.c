/* Draft shell revision 20. The revision 19 codec checks the first 264 bytes of
 * Limits and stays as it is. */
#include "r20.h"
#include "internal.h"

#define EXTENSIONS (SF_R20_POINTER | SF_R20_OVERLAY)
#define BASE_BYTES (SOPHIA_SF_HEADER_BYTES + 264u)
#define TARGETS_AT (SOPHIA_SF_HEADER_BYTES + 136u)
#define POPOUT_AT (SOPHIA_SF_HEADER_BYTES + 196u)
enum { TARGETS = 128, TARGETS_R19 = 64, POPOUT = 2048, POPOUT_R19 = 1024 };

int sf_r20_offer(uint64_t extensions, struct sophia_sf_negotiate *offer)
{
    if (!offer || extensions & ~EXTENSIONS)
        return -4;
    *offer = (struct sophia_sf_negotiate){SF_R20_REVISION, SF_R20_REVISION,
                                          SF_R20_BASE | extensions};
    return 0;
}

int sf_r20_select(const struct sophia_sf_negotiate *offer, uint64_t implemented,
                  uint64_t *capabilities)
{
    if (!offer || !capabilities || implemented & ~EXTENSIONS)
        return -4;
    if (offer->minimum_revision != SF_R20_REVISION || offer->maximum_revision != SF_R20_REVISION ||
        (offer->required_capabilities & ~implemented) != SF_R20_BASE)
        return -1;
    *capabilities = offer->required_capabilities | 2;
    return 0;
}

int sf_r20_reply(const struct sophia_sf_negotiate *offer, const struct sophia_sf_negotiated *reply)
{
    uint64_t expected;
    int status;
    if (!reply)
        return -4;
    status = sf_r20_select(offer, EXTENSIONS, &expected);
    if (status)
        return status;
    return reply->selected_revision == SF_R20_REVISION && reply->capabilities == expected &&
                   reply->limits_published == 1
               ? 0
               : -1;
}

static int within(uint32_t v, uint32_t low, uint32_t high) { return v >= low && v <= high; }

static int check(const struct sf_r20_limits *v, uint64_t extensions)
{
    if (v->hover_granted > 1 || v->press_granted > 1 || v->drag_granted > 1 || v->max_overlays > 1)
        return -1;
    if (!(extensions & SF_R20_POINTER) &&
        (v->hover_granted || v->press_granted || v->drag_granted))
        return -1;
    if (!(extensions & SF_R20_OVERLAY) && v->max_overlays)
        return -1;
    if (v->drag_granted ? !within(v->drag_axis_steps, 16, 4096) ||
                              !within(v->drag_max_rate_millihz, 1000, 240000) ||
                              v->drag_max_rate_millihz % 1000
                        : v->drag_axis_steps || v->drag_max_rate_millihz)
        return -1;
    if (v->max_overlays ? !within(v->max_overlay_extent_px, 1, 1024) ||
                              !within(v->max_overlay_bytes, 1, 1048576) ||
                              !within(v->overlay_lifetime_ms, 1000, 10000)
                        : v->max_overlay_extent_px || v->max_overlay_bytes ||
                              v->overlay_lifetime_ms)
        return -1;
    return 0;
}

int sf_r20_limits_encode(void *dst, size_t capacity, uint64_t extensions,
                         const struct sf_r20_limits *v, size_t *written)
{
    struct sophia_sf_record r;
    uint8_t b[SF_R20_LIMITS_BYTES] = {0}, *x = b + BASE_BYTES;
    size_t n;
    if (!dst || !v || !written || capacity < sizeof(b) || extensions & ~EXTENSIONS)
        return -4;
    if (v->header.kind != SOPHIA_SF_LIMITS || v->base.max_candidate_targets > TARGETS ||
        v->base.max_popout_extent_px > POPOUT || check(v, extensions))
        return -1;
    memset(&r, 0, sizeof(r));
    r.header = v->header;
    r.value.limits = v->base;
    if (r.value.limits.max_candidate_targets > TARGETS_R19)
        r.value.limits.max_candidate_targets = TARGETS_R19;
    if (r.value.limits.max_popout_extent_px > POPOUT_R19)
        r.value.limits.max_popout_extent_px = POPOUT_R19;
    if (sophia_sf_encode(b, BASE_BYTES, &r, &n))
        return -1;
    sf_put(b, sizeof(b), 4);
    sf_put(b + TARGETS_AT, v->base.max_candidate_targets, 4);
    sf_put(b + POPOUT_AT, v->base.max_popout_extent_px, 4);
    sf_put(x, v->hover_granted, 2);
    sf_put(x + 2, v->press_granted, 2);
    sf_put(x + 4, v->drag_granted, 2);
    sf_put(x + 8, v->drag_axis_steps, 4);
    sf_put(x + 12, v->drag_max_rate_millihz, 4);
    sf_put(x + 16, v->max_overlays, 4);
    sf_put(x + 20, v->max_overlay_extent_px, 4);
    sf_put(x + 24, v->max_overlay_bytes, 4);
    sf_put(x + 28, v->overlay_lifetime_ms, 4);
    memcpy(dst, b, sizeof(b));
    *written = sizeof(b);
    return 0;
}

int sf_r20_limits_decode(const void *src, size_t bytes, uint64_t extensions,
                         struct sf_r20_limits *out)
{
    const uint8_t *b = src, *x;
    uint8_t base[BASE_BYTES];
    uint32_t targets, popout;
    struct sophia_sf_record r;
    struct sf_r20_limits v;
    if (!src || !out || extensions & ~EXTENSIONS)
        return -4;
    if (bytes != SF_R20_LIMITS_BYTES || sf_get(b, 4) != bytes ||
        sf_get(b + 6, 2) != SOPHIA_SF_LIMITS)
        return -1;
    targets = (uint32_t)sf_get(b + TARGETS_AT, 4);
    popout = (uint32_t)sf_get(b + POPOUT_AT, 4);
    if (targets > TARGETS || popout > POPOUT)
        return -1;
    memcpy(base, b, sizeof(base));
    sf_put(base, sizeof(base), 4);
    if (targets > TARGETS_R19)
        sf_put(base + TARGETS_AT, TARGETS_R19, 4);
    if (popout > POPOUT_R19)
        sf_put(base + POPOUT_AT, POPOUT_R19, 4);
    if (sophia_sf_decode(base, sizeof(base), &r))
        return -1;
    x = b + BASE_BYTES;
    v.header = r.header;
    v.base = r.value.limits;
    v.base.max_candidate_targets = targets;
    v.base.max_popout_extent_px = popout;
    v.hover_granted = (uint16_t)sf_get(x, 2);
    v.press_granted = (uint16_t)sf_get(x + 2, 2);
    v.drag_granted = (uint16_t)sf_get(x + 4, 2);
    v.drag_axis_steps = (uint32_t)sf_get(x + 8, 4);
    v.drag_max_rate_millihz = (uint32_t)sf_get(x + 12, 4);
    v.max_overlays = (uint32_t)sf_get(x + 16, 4);
    v.max_overlay_extent_px = (uint32_t)sf_get(x + 20, 4);
    v.max_overlay_bytes = (uint32_t)sf_get(x + 24, 4);
    v.overlay_lifetime_ms = (uint32_t)sf_get(x + 28, 4);
    if (!sf_zero(x + 6, 2) || check(&v, extensions))
        return -1;
    *out = v;
    return 0;
}
