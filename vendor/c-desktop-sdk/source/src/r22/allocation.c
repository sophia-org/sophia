/* Draft shell revision 22: allocation records. The older codec checks every
 * field that revision 22 does not add. */
#include "allocation.h"
#include "../shell_files/internal.h"

enum {
    REQUEST_BASE = SOPHIA_SF_HEADER_BYTES + 128,
    OPENING_AT = REQUEST_BASE,
    REQUEST_BINDING_AT = OPENING_AT + 8,
    RESULT_BASE = SOPHIA_SF_HEADER_BYTES + 168
};

static int encode(uint8_t *b, size_t base, size_t size, const struct sophia_sf_record *r,
                  uint64_t binding)
{
    size_t n;
    if (!binding || sophia_sf_encode(b, base, r, &n))
        return -1;
    sf_put(b, size, 4);
    sf_put(b + size - 8, binding, 8);
    return 0;
}

static int decode(const uint8_t *b, size_t bytes, size_t base, size_t size, uint16_t kind,
                  struct sophia_sf_record *r, uint64_t *binding)
{
    uint8_t old[RESULT_BASE];
    if (bytes != size || sf_get(b, 4) != size || sf_get(b + 6, 2) != kind)
        return -1;
    memcpy(old, b, base);
    sf_put(old, base, 4);
    *binding = sf_get(b + size - 8, 8);
    return !*binding || sophia_sf_decode(old, base, r) ? -1 : 0;
}

int sf_r22_request_encode(void *dst, size_t capacity, const struct sf_r22_allocation_request *v,
                          size_t *written)
{
    uint8_t b[SF_R22_REQUEST_BYTES] = {0};
    struct sophia_sf_record r = {0};
    if (!dst || !v || !written || capacity < sizeof(b))
        return -4;
    r.header = v->header;
    r.value.allocation_request = v->base;
    if (v->header.kind != SOPHIA_SF_ALLOCATION_REQUEST ||
        encode(b, REQUEST_BASE, sizeof(b), &r, v->binding_generation))
        return -1;
    memcpy(dst, b, sizeof(b));
    *written = sizeof(b);
    return 0;
}

int sf_r22_request_decode(const void *src, size_t bytes, struct sf_r22_allocation_request *out)
{
    const uint8_t *b = src;
    struct sophia_sf_record r;
    uint64_t binding;
    if (!src || !out)
        return -4;
    if (decode(b, bytes, REQUEST_BASE, SF_R22_REQUEST_BYTES, SOPHIA_SF_ALLOCATION_REQUEST, &r,
               &binding) ||
        !sf_zero(b + OPENING_AT, 8))
        return -1;
    *out = (struct sf_r22_allocation_request){r.header, r.value.allocation_request, binding};
    return 0;
}

int sf_r22_result_encode(void *dst, size_t capacity, const struct sf_r22_allocation_result *v,
                         size_t *written)
{
    uint8_t b[SF_R22_RESULT_BYTES] = {0};
    struct sophia_sf_record r = {0};
    if (!dst || !v || !written || capacity < sizeof(b))
        return -4;
    r.header = v->header;
    r.value.allocation_result = v->base;
    if (v->header.kind != SOPHIA_SF_ALLOCATION_RESULT ||
        encode(b, RESULT_BASE, sizeof(b), &r, v->binding_generation))
        return -1;
    memcpy(dst, b, sizeof(b));
    *written = sizeof(b);
    return 0;
}

int sf_r22_result_decode(const void *src, size_t bytes, struct sf_r22_allocation_result *out)
{
    struct sophia_sf_record r;
    uint64_t binding;
    if (!src || !out)
        return -4;
    if (decode(src, bytes, RESULT_BASE, SF_R22_RESULT_BYTES, SOPHIA_SF_ALLOCATION_RESULT, &r,
               &binding))
        return -1;
    *out = (struct sf_r22_allocation_result){r.header, r.value.allocation_result, binding};
    return 0;
}
