#ifndef SM_APPLICATION_PRODUCER_H
#define SM_APPLICATION_PRODUCER_H

/* Private application producer for a fresh BGRA ring. The caller serializes
 * operations and owns the file state and deadlines. Call sm_px_drop
 * on revocation or an uncertain disconnect. No host admission.
 * Zero-initialize each state and do not copy it once in use. */
#include "pixel.h"
#include "../sophia_shared_memory.h"

struct sm_px_configure {
    uint64_t window, serial;
    uint32_t width, height, scale;
};

struct sm_px_slot {
    uint64_t generation, frame, result;
};

/* The caller must have an approved launch and a fresh opt-in to both
 * risks. A zero minimum says nothing about permission or host evidence. */
#define SM_PX_COOPERATIVE_MINIMUM UINT64_C(0)

static inline int sm_px_meets_minimum(uint64_t reported, uint64_t required)
{
    return (reported & required) == required;
}

struct sm_px_producer {
    enum sm_px_version version;
    uint64_t guarantees;
    struct sm_px_record channel;
    uint64_t window, configure, request, ring, ring_generation, sequence;
    uint64_t last_frame, last_serial, pending[6];
    uint32_t width, height, slots;
    size_t capacity, extent, source_bytes;
    struct sm_px_slot slot[4];
    unsigned phase;
    unsigned char *mapping;
};

/* Supply complete records, in order. Keep an early source unopened until
 * its grant arrives. Send Hello without a handle once on the checked channel. */
int sm_px_settings(struct sm_px_producer *, const void *, size_t, unsigned char hello[40]);
/* This application accepts that the desktop may stall or the desktop
 * session may end. Call only for an explicitly selected v2 connection.
 * The caller supplies the authenticated Channel. Never fall back. */
int sm_px_accept_stall_and_session_loss_v2(struct sm_px_producer *, const void *, size_t,
                                           unsigned char hello[40]);
int sm_px_request(struct sm_px_producer *, const void *ready, size_t, struct sm_px_configure,
                  uint64_t request, uint32_t slots, unsigned char out[96]);
/* Reserve the full slot ceiling once. A newer Configure for the same
 * window changes future draws only. No slot is released or remapped. */
int sm_px_request_max(struct sm_px_producer *, const void *ready, size_t, struct sm_px_configure,
                      uint64_t request, uint32_t slots, unsigned char out[96]);
int sm_px_reconfigure(struct sm_px_producer *, struct sm_px_configure);
int sm_px_bind(struct sm_px_producer *, const void *grant, size_t, const void *source, size_t);
/* Consume one authenticated Session handle on every path. Match both
 * records before mapping. On success send out once, then wait for Ready.
 * The producer owns the mapping. Drop it on every terminal path. */
int sm_px_bind_fd(struct sm_px_producer *, const void *grant, size_t, const void *source,
                  size_t, int fd, unsigned char out[56]);
void sm_px_drop(struct sm_px_producer *);
/* For externally managed storage only. Check and map the source,
 * then close the received handle before this call.
 * Pass the logical source length. Host allocation rounding is separate. */
int sm_px_mapped(struct sm_px_producer *, size_t, unsigned char out[56]);
int sm_px_ready(struct sm_px_producer *, const void *, size_t);
/* Only on an explicit ESTALE for the last new Offer write. Never for
 * EAGAIN, an Outcome, a repeat of an admitted Offer, or transport loss. */
int sm_px_not_admitted(struct sm_px_producer *, uint32_t slot, uint64_t frame);
int sm_px_free(const struct sm_px_producer *, uint32_t slot);

/* The host adapter supplies an aligned word at the slot offset and the exact
 * pixel span at offset + 4096. The callback sees only the active image, keeps no
 * pointer and never reenters the producer. Zero abandons the generation. */
struct sm_px_view {
    size_t offset;
    uint64_t *word;
    unsigned char *pixels;
    size_t length;
};
typedef int (*sm_px_fill)(void *, unsigned char *, size_t);
int sm_px_draw(struct sm_px_producer *, uint32_t slot, uint64_t frame, struct sm_px_view,
               sm_px_fill, void *context, unsigned char offer[80]);
int sm_px_draw_mapped(struct sm_px_producer *, uint32_t slot, uint64_t frame, sm_px_fill,
                      void *context, unsigned char offer[80]);
/* Feed this window's frames in order. Only the matching Released after
 * Outcome frees a slot. Presented remains independent of later slot uses. */
int sm_px_receipt(struct sm_px_producer *, const void *, size_t, struct sm_px_record *out);
#endif
