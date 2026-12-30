#ifndef ST1_PANEL_H
#define ST1_PANEL_H
/* Private retained bar profile. The caller owns the authenticated shell,
 * allocations, open O_RDWR pixel-pull-v1 fid, sole mapped source and journal.
 * Keep all of them live until disconnect. Never copy or reset a live panel. */
#include "producer.h"
#include "../sophia_9p_client.h"
#include "../sophia_shell_frame_stream.h"
#include "../sophia_shell_frames.h"

#define PANEL_REQUIRED UINT64_C(0x30040781)
#define PANEL_WELCOME UINT64_C(0x30040783)
enum { PANEL_BYTES = 4194304, PANEL_IDS = 4096 };

struct panel_resource {
    uint64_t id, generation, allocation, version, retiring;
    unsigned target, admitted;
};
struct panel {
    struct st1 loan;
    struct sophia_sf_limits limits;
    struct sophia_9p_client *wire;
    struct sophia_ss_frame_stream *stream;
    struct sophia_9p_handle op;
    uint32_t fid;
    uint8_t *source;
    uint64_t grant, channel, topology;
    struct sophia_sf_allocation_result site[2];
    struct panel_resource resources[PANEL_IDS], *active, *shown[2], *next[2];
    struct panel_resource *predecessor;
    uint64_t retire;
    unsigned writing, filling, reason, dismissed;
};

/* Zero initialize. The allocation results must already have passed the
 * ordinary allocation, output, scale and limits checks. */
int panel_bind(struct panel *, struct sophia_9p_client *, uint32_t fid,
               const struct sophia_sf_negotiate *, const struct sophia_sf_negotiated *,
               const struct sophia_sf_limits *, const struct sophia_sf_allocation_result *,
               uint64_t channel, uint64_t topology, void *source, size_t capacity);
int panel_popout(struct panel *, const struct sophia_sf_allocation_result *);
int panel_release_popout(struct panel *, uint64_t allocation, uint64_t version);
int panel_reply(struct panel *, const struct sophia_9p_reply *);
uint8_t *panel_fill(struct panel *, uint64_t allocation, uint64_t version, size_t bytes);
void panel_abort(struct panel *);
int panel_offer(struct panel *, uint64_t id, uint64_t generation);
/* Supply the next sequence from the single shell journal. Only ACK valid
 * events. A malformed reply/event or transport loss requires disconnect. */
int panel_event(struct panel *, const uint8_t *, size_t, uint64_t sequence);
int panel_ready(const struct panel *);

/* Caller owns stream open/close, queueing and Submitted. Commit spends the
 * credit on success. Disconnect if this exact record cannot be submitted. */
int panel_encode(uint64_t capabilities, const struct sophia_sft_record *, void *, size_t, size_t *);
int panel_decode(uint64_t capabilities, const void *, size_t, struct sophia_sft_record *);
int panel_commit(struct panel *, struct sophia_ss_frame_stream *, const struct sophia_sf_record *,
                 void *, size_t, size_t *);
int panel_outcome(struct panel *, struct sophia_ss_frame_stream *, const struct sophia_sf_record *);
int panel_retiring(struct panel *, const struct sophia_sf_resource_retire *);
int panel_returned(struct panel *, const struct sophia_sf_resource_released *);
#endif
