/* Draft shell revision 22: selection and Limits. The revision 20 codec checks
 * the first 296 bytes of Limits. */
#include "selection.h"
#include "../shell_files/internal.h"

/* Offsets in the file. The revision 21 fields start at R21_AT. */
enum {
    R21_AT = SF_R20_LIMITS_BYTES,
    SOURCES_AT = R21_AT + 16,
    SOURCE_BYTES_AT = SOURCES_AT + 4,
    TAIL_AT = SOURCE_BYTES_AT + 4,
    MAX_SOURCES = 3
};

int sf_r22_offer(uint64_t extensions, struct sophia_sf_negotiate *offer)
{
    if (!offer || extensions & ~SF_R20_POINTER)
        return -4;
    *offer = (struct sophia_sf_negotiate){SF_R22_REVISION, SF_R22_REVISION,
                                          SF_R22_BASE | extensions};
    return 0;
}

int sf_r22_select(const struct sophia_sf_negotiate *offer, uint64_t implemented,
                  uint64_t *capabilities)
{
    if (!offer || !capabilities || implemented & ~SF_R20_POINTER)
        return -4;
    if (offer->minimum_revision != SF_R22_REVISION || offer->maximum_revision != SF_R22_REVISION ||
        (offer->required_capabilities & ~implemented) != SF_R22_BASE)
        return -1;
    *capabilities = offer->required_capabilities | 2;
    return 0;
}

int sf_r22_reply(const struct sophia_sf_negotiate *offer, const struct sophia_sf_negotiated *reply)
{
    uint64_t expected;
    int status;
    if (!reply)
        return -4;
    status = sf_r22_select(offer, SF_R20_POINTER, &expected);
    if (status)
        return status;
    return reply->selected_revision == SF_R22_REVISION && reply->capabilities == expected &&
                   reply->limits_published == 1
               ? 0
               : -1;
}

/* Rules of revision 22 that the revision 20 codec does not have. */
static int base_ok(const struct sf_r20_limits *v)
{
    return v->header.epoch == v->base.grant_connection_epoch && v->base.max_panels_per_output == 1;
}

int sf_r22_limits_encode(void *dst, size_t capacity, uint64_t extensions,
                         const struct sf_r22_limits *v, size_t *written)
{
    uint8_t b[SF_R22_LIMITS_BYTES] = {0};
    size_t n;
    int status;
    if (!dst || !v || !written || capacity < sizeof(b) || extensions & ~SF_R20_POINTER)
        return -4;
    if (!v->max_bar_sources || v->max_bar_sources > MAX_SOURCES || !base_ok(&v->base))
        return -1;
    status = sf_r20_limits_encode(b, sizeof(b), extensions, &v->base, &n);
    if (status)
        return status;
    sf_put(b, sizeof(b), 4);
    sf_put(b + SOURCES_AT, v->max_bar_sources, 2);
    sf_put(b + SOURCE_BYTES_AT, SF_R22_BAR_SOURCE_BYTES, 4);
    memcpy(dst, b, sizeof(b));
    *written = sizeof(b);
    return 0;
}

int sf_r22_limits_decode(const void *src, size_t bytes, uint64_t extensions,
                         struct sf_r22_limits *out)
{
    const uint8_t *b = src;
    uint8_t base[SF_R20_LIMITS_BYTES];
    struct sf_r22_limits v;
    if (!src || !out || extensions & ~SF_R20_POINTER)
        return -4;
    if (bytes != SF_R22_LIMITS_BYTES || sf_get(b, 4) != bytes)
        return -1;
    v.max_bar_sources = (uint16_t)sf_get(b + SOURCES_AT, 2);
    /* Neither revision 21 extension can be selected, so its fields are 0. */
    if (!sf_zero(b + R21_AT, 16) || !v.max_bar_sources || v.max_bar_sources > MAX_SOURCES ||
        !sf_zero(b + SOURCES_AT + 2, 2) ||
        sf_get(b + SOURCE_BYTES_AT, 4) != SF_R22_BAR_SOURCE_BYTES || !sf_zero(b + TAIL_AT, 8))
        return -1;
    memcpy(base, b, sizeof(base));
    sf_put(base, sizeof(base), 4);
    if (sf_r20_limits_decode(base, sizeof(base), extensions, &v.base) || !base_ok(&v.base))
        return -1;
    *out = v;
    return 0;
}
