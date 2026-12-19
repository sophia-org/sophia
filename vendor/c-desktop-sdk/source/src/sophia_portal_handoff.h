#ifndef SOPHIA_PORTAL_HANDOFF_H
#define SOPHIA_PORTAL_HANDOFF_H
#include "sophia_9p_client.h"
#ifdef __cplusplus
extern "C" {
#endif
/* File and URI handoff, trial revision 1 (t362). One operation on a dedicated,
 * authenticated portal client connection. Files pair a SEQPACKET descriptor
 * channel with the stream. URIs use the stream alone. Never offer a ring on
 * this connection. */
#define SOPHIA_HANDOFF_HEADER_BYTES 32u
#define SOPHIA_HANDOFF_SELECTION_BYTES 40u
#define SOPHIA_HANDOFF_READ_BYTES 4128u
#define SOPHIA_HANDOFF_MIN_MSIZE 8192u
#define SOPHIA_HANDOFF_MAX_TYPES 16u
#define SOPHIA_HANDOFF_MAX_FILE 65536u
#define SOPHIA_HANDOFF_MAX_URI 2048u
#define SOPHIA_HANDOFF_MAX_WAIT_MS 10000u
/* A remote Rlerror other than idle EAGAIN on a read. Its errno is in
 * remote_error. ENOENT at the walk means unavailable. */
#define SOPHIA_HANDOFF_REMOTE (-16)
/* The single exchange deadline passed before a result or cancellation. */
#define SOPHIA_HANDOFF_EXPIRED (-17)
/* The caller's monotonic clock went backwards. */
#define SOPHIA_HANDOFF_CLOCK (-18)
/* The descriptor channel cannot be paired or verified here. */
#define SOPHIA_HANDOFF_UNAVAILABLE (-19)
enum sophia_handoff_operation {
    SOPHIA_HANDOFF_OPEN = 1,
    SOPHIA_HANDOFF_SAVE = 2,
    SOPHIA_HANDOFF_HTTP = 3,
    SOPHIA_HANDOFF_HTTPS = 4,
    SOPHIA_HANDOFF_MAILTO = 5,
    SOPHIA_HANDOFF_TEL = 6
};
/* The owner's offer. types[i] borrows lengths[i] ASCII bytes, not
 * NUL-terminated, until select, cancel or close. */
struct sophia_handoff_offer {
    uint16_t operation, count;
    uint64_t generation, transfer, source_generation;
    uint8_t lengths[SOPHIA_HANDOFF_MAX_TYPES];
    const uint8_t *types[SOPHIA_HANDOFF_MAX_TYPES];
};
/* The receipt. bytes is the file length or the URI length. uri borrows the
 * URI bytes (URI operations only, not NUL-terminated) until close. */
struct sophia_handoff_result {
    uint16_t operation, index;
    uint64_t generation, transfer, source_generation, bytes;
    const uint8_t *uri;
};
/* Caller-driven client. Private state; it must not move. It owns the wire's
 * reply queue and the descriptor channel: start it with no other request
 * outstanding and issue none while it runs. It reads only when the caller
 * polls, writes one selection, never retries or replays and never allocates.
 * Every call takes the caller's monotonic time in milliseconds. A clock that
 * goes backwards, any refused record or descriptor, a remote error, a short
 * acknowledgement, loss of either socket or the deadline is terminal: the
 * client closes every descriptor it holds and the caller closes the
 * connection. */
struct sophia_handoff {
    struct sophia_9p_client *wire;
    struct sophia_9p_handle pending;
    struct sophia_handoff_offer offer;
    struct sophia_handoff_result result;
    uint64_t generation, transfer, source_generation, length, bytes, deadline, clock;
    uint32_t root, fid, remote_error;
    uint16_t operation, index;
    int side, file, outgoing;
    unsigned stage, active, idle;
    int error;
    uint8_t out[SOPHIA_HANDOFF_SELECTION_BYTES], packet[SOPHIA_HANDOFF_SELECTION_BYTES];
    uint8_t receipt[SOPHIA_HANDOFF_SELECTION_BYTES];
    uint8_t offer_bytes[SOPHIA_HANDOFF_READ_BYTES], uri[SOPHIA_HANDOFF_MAX_URI];
};
/* Once after attach and before any file operation on the stream, connects
 * the granted directory's `transport` endpoint and binds both sockets to one
 * random abstract name. *side receives the owned SEQPACKET socket. Missing
 * endpoint or platform support returns SOPHIA_HANDOFF_UNAVAILABLE. */
int sophia_handoff_channel(int directory_fd, struct sophia_9p_client *, int *side);
/* Takes ownership of side on every path. The wire must be a live, versioned
 * SOCK_STREAM connection with no ring, switch barrier, partial receive or
 * outstanding request, exactly root as its only fid, room for one more fid
 * and a slot capacity of 1 to SOPHIA_9P_REQUESTS; otherwise it is refused
 * with SOPHIA_9P_ARGUMENT before any I/O. Open and save need the side
 * socket from sophia_handoff_channel. The client verifies that the stream
 * and side have the same live peer process (socket types, credentials and
 * pidfd identity) before any file operation. URI operations need side -1.
 * generation is the issuer's grant generation. deadline_ms is the single
 * exchange deadline, after now_ms and at most ten seconds after the
 * caller's startup. Then walks `handoff-v1` and opens it with flags 2. */
int sophia_handoff_init(struct sophia_handoff *, struct sophia_9p_client *, uint32_t root,
                        uint16_t operation, uint64_t generation, int side, uint64_t deadline_ms,
                        uint64_t now_ms);
/* One service step: expiry, the queued save descriptor, an incoming open
 * descriptor, then at most one 9P reply. Returns 0 or a latched terminal
 * error. */
int sophia_handoff_dispatch(struct sophia_handoff *, size_t budget, uint64_t now_ms);
int sophia_handoff_wants_write(const struct sophia_handoff *);
/* The descriptor channel to poll and its events, or -1 when none. */
int sophia_handoff_side(const struct sophia_handoff *, short *events);
/* Nonzero when a read may be polled: before the offer and before the
 * receipt. idle is nonzero when the last poll found nothing (EAGAIN). */
int sophia_handoff_ready(const struct sophia_handoff *);
int sophia_handoff_idle(const struct sophia_handoff *);
int sophia_handoff_poll(struct sophia_handoff *, uint64_t now_ms);
/* Nonzero with the decoded offer, awaiting select or cancel. */
int sophia_handoff_offer(const struct sophia_handoff *, const struct sophia_handoff_offer **);
/* Chooses an offered type, 1 to count. operation, generation, transfer and
 * source_generation are the offer identity the caller displayed, by value;
 * unless all four equal the current offer the call is refused, so a stale
 * callback from an earlier grant cannot select on a reused struct. A save
 * passes its sealed regular file, borrowed: the client checks it and keeps
 * its own close-on-exec duplicate until sent, then sends the descriptor
 * before the selection. Others pass -1. A local refusal returns
 * SOPHIA_9P_ARGUMENT and leaves the offer unchanged. */
int sophia_handoff_select(struct sophia_handoff *, uint16_t operation, uint64_t generation,
                          uint64_t transfer, uint64_t source_generation, uint16_t index,
                          int file_fd, uint64_t now_ms);
/* Writes cancellation (index 0) for the displayed offer identity, checked
 * as for select. It ends once acknowledged. */
int sophia_handoff_cancel(struct sophia_handoff *, uint16_t operation, uint64_t generation,
                          uint64_t transfer, uint64_t source_generation, uint64_t now_ms);
/* Nonzero once the cancellation is acknowledged. */
int sophia_handoff_cancelled(const struct sophia_handoff *);
/* Nonzero with the result after a matching receipt and, for open, a
 * matching sealed descriptor of exactly that size. */
int sophia_handoff_result(const struct sophia_handoff *, const struct sophia_handoff_result **);
/* Open only: transfers the verified sealed descriptor once. Read it from
 * offset zero. Returns -1 otherwise. */
int sophia_handoff_take_file(struct sophia_handoff *);
/* Closes every descriptor still held, scrubs retained bytes and stops the
 * client. The caller still closes the connection. */
void sophia_handoff_close(struct sophia_handoff *);
/* Creates a close-on-exec memfd holding bytes and sealed against write,
 * growth, shrinking and further sealing. n is 0 to 65536. */
int sophia_handoff_seal(const void *bytes, size_t n, int *fd);
#ifdef __cplusplus
}
#endif
#endif
