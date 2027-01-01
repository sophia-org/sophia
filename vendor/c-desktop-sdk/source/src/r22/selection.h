#ifndef SOPHIA_R22_SELECTION_H
#define SOPHIA_R22_SELECTION_H
/* Draft shell revision 22: selection and Limits (spec/sophia-shell-r22.md).
 * Only the two selections of the first Linux host: the base, alone or with
 * TARGET_POINTER. Private: only its
 * test and the OUTPUT_BAR=1 trial build this; the ordinary libraries do not
 * contain it, and no ordinary client offers the revision. */
#include "../shell_files/r20.h"

#define SF_R22_REVISION 22u
#define SF_R22_BASE UINT64_C(0x430040781)
#define SF_R22_LIMITS_BYTES (SOPHIA_SF_HEADER_BYTES + 328u)
#define SF_R22_BAR_SOURCE_BYTES 4194304u

struct sf_r22_limits {
    struct sf_r20_limits base; /* every overlay field is 0 */
    uint16_t max_bar_sources;  /* 1 to 3: the most bars this launch can show */
};

/* `extensions` and `implemented` are SF_R20_POINTER or 0. Each function returns
 * 0, -1 for a value the contract refuses, or -4 for a bad argument. The output
 * is written only on success. */
int sf_r22_offer(uint64_t extensions, struct sophia_sf_negotiate *offer);
/* A host's answer to an offer, given the extensions it implements in full. */
int sf_r22_select(const struct sophia_sf_negotiate *offer, uint64_t implemented,
                  uint64_t *capabilities);
/* The client's check of the answer to its own offer. */
int sf_r22_reply(const struct sophia_sf_negotiate *offer, const struct sophia_sf_negotiated *reply);
int sf_r22_limits_encode(void *dst, size_t capacity, uint64_t extensions,
                         const struct sf_r22_limits *limits, size_t *written);
int sf_r22_limits_decode(const void *src, size_t bytes, uint64_t extensions,
                         struct sf_r22_limits *out);
#endif
