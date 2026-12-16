#ifndef SOPHIA_9P_LOCAL_H
#define SOPHIA_9P_LOCAL_H
#include "sophia_9p_client.h"
#include "sophia_9p_ring.h"
/* Isolated trial. Initialize only after attach on an authorized role.
 * The channel is dedicated to this admission. Begin takes ownership of
 * side on every path. The ordinary stream is still borrowed. Keep this
 * object zero-initialized at a stable address. Begin once, then call end
 * before retiring the client. A negative service result is terminal. */
struct sophia_9p_local {
    struct sophia_9p_ring queues;
    struct sophia_9p_client *wire;
    struct sophia_9p_handle request;
    uint64_t deadline;
    uint32_t fid;
    int fd, side, phase;
    uint8_t binding[72];
};
int sophia_9p_local_begin(struct sophia_9p_local *, struct sophia_9p_client *,
                          uint32_t root, int side, uint64_t monotonic_ms);
/* Use this in place of sophia_9p_service. Ordinary replies remain with
 * the caller. Poll the stream for input and the returned interests.
 * Poll again immediately if interest returns 1. Zero deadline means none. */
int sophia_9p_local_service(struct sophia_9p_local *, size_t, uint64_t monotonic_ms);
int sophia_9p_local_interest(struct sophia_9p_local *, short *stream, short *side);
int sophia_9p_local_active(const struct sophia_9p_local *);
void sophia_9p_local_end(struct sophia_9p_local *);
#endif
