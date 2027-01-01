#ifndef SOPHIA_R22_DISCOVERY_H
#define SOPHIA_R22_DISCOVERY_H
/* Draft shell revision 22: SP2D, what a read of pixel-pull-v1 returns. Layout
 * from Sophia's draft in spec/sophia-shell-r22.kdl. Only Session writes it, so
 * there is no encoder, and no session here reads it yet. Private like
 * selection.h. */
#include <stddef.h>
#include <stdint.h>

#define SF_R22_MAX_TARGETS 5u /* three bars, one popout and one overlay */
#define SF_R22_DISCOVERY_BYTES (40u + SF_R22_MAX_TARGETS * 64u)

enum { SF_R22_BAR = 1, SF_R22_POPOUT = 2, SF_R22_OVERLAY = 4 };

struct sf_r22_target {
    uint64_t allocation_id, allocation_generation;
    uint64_t output_id, output_generation;
    uint64_t width, height;
    uint64_t binding_generation;
    uint32_t source; /* 1 to 3 */
    uint32_t role;
};
struct sf_r22_discovery {
    uint64_t connection_epoch, content_epoch, channel;
    uint32_t count;
    struct sf_r22_target rows[SF_R22_MAX_TARGETS]; /* in no order */
};

/* `overlay` is 1 if CONTENT_OVERLAY was selected, otherwise 0. Returns 0, -1
 * for a value the contract refuses, or -4 for a bad argument, and writes `out`
 * only on success. The caller compares the epochs and the channel with
 * its connection, and each row with OutputBindings and the grants it holds. A
 * row is never a grant. */
int sf_r22_discovery_decode(const void *src, size_t bytes, int overlay,
                            struct sf_r22_discovery *out);
#endif
