#ifndef SOPHIA_APP_WIRE_H
#define SOPHIA_APP_WIRE_H
#include <stdint.h>

static inline uint64_t app_get(const uint8_t *p, unsigned n)
{
    uint64_t v = 0;
    while (n)
        v = (v << 8) | p[--n];
    return v;
}
static inline void app_put(uint8_t *p, uint64_t v, unsigned n)
{
    while (n--) {
        *p++ = (uint8_t)v;
        v >>= 8;
    }
}
static inline void app_name(char *p, uint64_t v)
{
    for (unsigned i = 16; i; v >>= 4)
        p[--i] = "0123456789abcdef"[v & 15];
}
#endif
