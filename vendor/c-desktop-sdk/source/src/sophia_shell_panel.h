#ifndef SOPHIA_PANEL_PULL_H
#define SOPHIA_PANEL_PULL_H
/* Revision 19 retained bar and optional popout, Linux x86-64 only. The contract
 * is spec/sophia-shell-pull-v1.md. There are two levels:
 *
 * sophia_ss_panel, at the end of this file, is for ordinary clients. The shell
 * session owns the fid, the frame stream and the journal. It reads each SP1
 * record, status, release and frame event once. The caller owns the
 * authenticated wire, the allocations, the mapped source and the session pins.
 *
 * sophia_panel is the state machine below it, for a caller that runs its own
 * journal. That caller owns the authenticated shell, allocations, open O_RDWR
 * pixel-pull-v1 fid, frame stream, sole mapped source and journal, and must
 * keep all of them live until disconnect. Never mix the two levels on one
 * connection, and never copy or reset a live panel. */
#include "sophia_shell_files.h"
#include "sophia_9p_client.h"
#include "sophia_shell_frame_stream.h"
#include "sophia_shell_frames.h"

#define SOPHIA_PANEL_REQUIRED UINT64_C(0x30040781)
#define SOPHIA_PANEL_WELCOME UINT64_C(0x30040783)
enum { SOPHIA_PANEL_BYTES = 4194304, SOPHIA_PANEL_IDS = 4096 };

struct sophia_panel_resource {
    uint64_t id, generation, allocation, version, retiring;
    unsigned target, admitted;
};
struct sophia_panel_loan {
    uint64_t epoch, frame;
    unsigned phase;
};
struct sophia_panel {
    struct sophia_panel_loan loan;
    struct sophia_sf_limits limits;
    struct sophia_9p_client *wire;
    struct sophia_ss_frame_stream *stream;
    struct sophia_9p_handle op;
    uint32_t fid;
    uint8_t *source;
    uint64_t grant, channel, topology;
    struct sophia_sf_allocation_result site[2];
    struct sophia_panel_resource resources[SOPHIA_PANEL_IDS], *active, *shown[2], *next[2];
    struct sophia_panel_resource *predecessor;
    uint64_t retire;
    unsigned writing, filling, reason, dismissed;
};

/* Use this exact offer on the authenticated shell connection. */
struct sophia_sf_negotiate sophia_panel_hello(void);

/* SDK-owned fields. Keep this object at a stable address. Pointers passed
 * to these functions must be valid. During discovery or a pending write,
 * route only replies for the current op handle to sophia_panel_reply.
 * Zero initialize. The allocation results must already have passed the
 * ordinary allocation, output, scale and limits checks. */
int sophia_panel_bind(struct sophia_panel *, struct sophia_9p_client *, uint32_t fid,
                      const struct sophia_sf_negotiate *, const struct sophia_sf_negotiated *,
                      const struct sophia_sf_limits *, const struct sophia_sf_allocation_result *,
                      uint64_t channel, uint64_t topology, void *source, size_t capacity);
int sophia_panel_popout(struct sophia_panel *, const struct sophia_sf_allocation_result *);
int sophia_panel_release_popout(struct sophia_panel *, uint64_t allocation, uint64_t version);
int sophia_panel_reply(struct sophia_panel *, const struct sophia_9p_reply *);
/* Fill exactly one granted extent. Write only until abort or offer.
 * A successful write alone never frees a loan. Wait for the matching
 * status and return as well. A protocol or transport error ends the session. */
uint8_t *sophia_panel_fill(struct sophia_panel *, uint64_t allocation, uint64_t version, size_t bytes);
void sophia_panel_abort(struct sophia_panel *);
/* Nonzero is a refusal that changes nothing. SOPHIA_9P_BUSY: try again after dispatch. */
int sophia_panel_offer(struct sophia_panel *, uint64_t id, uint64_t generation);
/* Supply the next sequence from the single shell journal. Only ACK valid
 * events. A malformed reply/event or transport loss requires disconnect. */
int sophia_panel_event(struct sophia_panel *, const uint8_t *, size_t, uint64_t sequence);
int sophia_panel_ready(const struct sophia_panel *);

/* Caller owns stream open/close, queueing and Submitted. Commit spends the
 * credit on success. Disconnect if this exact record cannot be submitted. */
int sophia_panel_encode(uint64_t capabilities, const struct sophia_sft_record *, void *, size_t, size_t *);
int sophia_panel_decode(uint64_t capabilities, const void *, size_t, struct sophia_sft_record *);
int sophia_panel_commit(struct sophia_panel *, struct sophia_ss_frame_stream *, const struct sophia_sf_record *,
                        void *, size_t, size_t *);
int sophia_panel_outcome(struct sophia_panel *, struct sophia_ss_frame_stream *, const struct sophia_sf_record *);
int sophia_panel_retiring(struct sophia_panel *, const struct sophia_sf_resource_retire *);
int sophia_panel_returned(struct sophia_panel *, const struct sophia_sf_resource_released *);

/* Check and map the launcher's 4 MiB source: a sealed, unlinked, read-write
 * shared memory file of exactly SOPHIA_PANEL_BYTES. Map it once. fd stays the
 * caller's and is never closed here, on success or failure; keep it stable
 * until disconnect. The mapping is excluded from fork. Failure maps nothing and
 * leaves *source alone. These checks show that the file is suitable, not who
 * made it: that is what the pins are for. Unmap only after the session has
 * ended and no fill is running. Both return 0 or -1. */
int sophia_panel_source_map(int fd, void **source);
int sophia_panel_source_unmap(void *source);

/* Check that the role and relay sockets reach the same live Session, running as
 * this user, before sending anything on either. role and relay stay the
 * caller's; nothing is sent, read or closed. On success the pins hold one
 * process descriptor per socket, which polls readable once that process exits.
 * Keep them until disconnect, then close them. On failure (-1) both are -1 and
 * nothing is left open. Closing is safe to repeat. */
struct sophia_session_pins {
    int fd[2];
};
int sophia_session_pins_open(struct sophia_session_pins *, int role, int relay);
void sophia_session_pins_close(struct sophia_session_pins *);

/* One panel on one sophia_ss. Open the session with sophia_ss_open_attached or
 * its staging variant, profile SOPHIA_SF_BAR and the sophia_panel_hello offer.
 * No other bar offer or welcome at revision 19 is accepted. Fields are private.
 * Keep the panel at one address until the session has ended. sophia_ss_event
 * still delivers every status, release and frame event, already applied here
 * once however often it is peeked. SP1 records are never delivered.
 *
 * Calls return 0 or a sophia_9p_result. ARGUMENT and BUSY change nothing. After
 * the session ends they return its final status, and nothing is reusable. */
struct sophia_ss_panel {
    struct sophia_panel panel;
    struct sophia_ss_frame_stream stream;
    struct sophia_ss *session;
    struct sophia_sf_allocation_result bar;
    uint64_t topology;
    void *source;
    struct sophia_sf_operation op;
    uint32_t fid;
    uint8_t stage, sending;
};
/* Once, with the granted bar allocation, the output facts generation and the
 * mapped source. Opens pixel-pull-v1 and checks discovery during dispatch; wait
 * for ready. A mismatch there ends the session. */
int sophia_ss_panel_bind(struct sophia_ss *, struct sophia_ss_panel *,
                         const struct sophia_sf_allocation_result *bar, uint64_t topology,
                         void *source, size_t bytes);
/* 1 when the source is free to fill: discovery is checked and the last loan, if
 * any, has its matching status, its SP1R and its complete write reply, in any
 * order. A cancelled loan needs all three as well. Settlement is automatic. It
 * says nothing about the picture: a retained one still needs its retirement and
 * ResourceReleased before its id is used again. */
int sophia_ss_panel_ready(const struct sophia_ss_panel *);
/* After the popout's grant, when ready. Wait for ready again. */
int sophia_ss_panel_popout(struct sophia_ss_panel *, const struct sophia_sf_allocation_result *);
/* On dismissal or before releasing the allocation. An open loan still settles. */
int sophia_ss_panel_release_popout(struct sophia_ss_panel *, uint64_t allocation, uint64_t version);
/* Lend the source for exactly one whole picture, or NULL. Write only until
 * abort or offer. */
uint8_t *sophia_ss_panel_fill(struct sophia_ss_panel *, uint64_t allocation, uint64_t version,
                              size_t bytes);
void sophia_ss_panel_abort(struct sophia_ss_panel *);
/* The ResourceStatus event says whether the picture was accepted (2) or
 * cancelled (4, reason 11). */
int sophia_ss_panel_offer(struct sophia_ss_panel *, uint64_t id, uint64_t generation);
/* The panel's only frame stream, keyed to the bar. */
int sophia_ss_panel_open(struct sophia_ss_panel *, uint64_t transaction, uint64_t stream,
                         uint64_t *ticket);
int sophia_ss_panel_close(struct sophia_ss_panel *, uint64_t transaction, uint64_t *ticket);
int sophia_ss_panel_has_credit(const struct sophia_ss_panel *);
/* One whole scene: the bar, then the popout if shown. BUSY without credit,
 * while the source is not ready, or without queue room for the largest
 * candidate. Room is checked before the credit is spent. */
int sophia_ss_panel_commit(struct sophia_ss_panel *, const struct sophia_sft_commit *,
                           uint64_t *ticket);
/* An accepted picture that no scene shows or is about to show. */
int sophia_ss_panel_retire(struct sophia_ss_panel *, const struct sophia_sf_resource_retire *,
                           uint64_t *ticket);
#endif
