#ifndef SOPHIA_PORTAL_POLICY_H
#define SOPHIA_PORTAL_POLICY_H
#include "sophia_9p_client.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Portal policy files, trial revision 1 (t360). A provider walks `policy-v1`
 * from an authenticated, attached portal client root and answers one
 * question at a time. */
#define SOPHIA_POLICY_QUESTION_BYTES 64u
#define SOPHIA_POLICY_ANSWER_BYTES 24u
#define SOPHIA_POLICY_MIN_MSIZE 512u
#define SOPHIA_POLICY_MIN_IOUNIT 64u
#define SOPHIA_POLICY_MAX_REMAINING 30000u
/* A remote Rlerror other than idle EAGAIN on a read; its errno is in
 * remote_error. ENOENT at the walk means unavailable, EAGAIN at the open means
 * another provider is active, EINVAL and ESTALE refuse an answer. */
#define SOPHIA_POLICY_REMOTE (-16)
/* The local deadline passed with a question unanswered or unacknowledged. */
#define SOPHIA_POLICY_EXPIRED (-17)
enum sophia_policy_decision { SOPHIA_POLICY_DENY = 1, SOPHIA_POLICY_ALLOW_ONCE = 2 };
/* Operations 1 clipboard through 7 notification, as in the portal
 * TransferRequest. A number grants no support for that operation. */
struct sophia_policy_question {
    uint16_t operation;
    uint64_t generation, question, source, destination, source_generation;
    /* A hint, never a limit or proof. */
    uint64_t declared_bytes;
    uint64_t remaining_ms;
    /* Local monotonic deadline: the caller's time at the read plus remaining. */
    uint64_t deadline_ms;
};
/* Exact codecs. decode checks magic, length, operation, reserved bytes, nonzero
 * identities, distinct namespaces and remaining 1..30000; it refuses with
 * SOPHIA_9P_INVALID and leaves deadline_ms zero. encode writes an answer and
 * refuses a bad decision or zero identity with SOPHIA_9P_ARGUMENT. */
int sophia_policy_decode(const void *in, size_t length, struct sophia_policy_question *);
int sophia_policy_encode(uint16_t decision, uint64_t generation, uint64_t question, void *out,
                         size_t capacity, size_t *length);

/* Caller-driven provider. Private state; it must not move. It owns the wire's
 * reply queue: start it with no other request outstanding and issue none while
 * it runs. It reads only when the caller polls, never rereads a pending
 * question, never replays or retries a decision and never allocates. Every
 * call takes the caller's monotonic time in milliseconds; a clock that goes
 * backwards is refused locally. Any refused record, remote error, short
 * acknowledgement or expiry is terminal and stops all I/O: the caller
 * discards the question and closes the connection, which withdraws the
 * provider. */
struct sophia_policy {
    struct sophia_9p_client *wire;
    struct sophia_9p_handle pending;
    struct sophia_policy_question current;
    uint64_t generation, answered, read_at, deadline, clock;
    uint32_t root, fid, remote_error;
    uint8_t out[SOPHIA_POLICY_ANSWER_BYTES];
    unsigned stage, active, idle;
    int error;
};
/* Walks `policy-v1` from the attached root and opens it read/write. generation
 * is the nonzero grant generation from the provision result; every question,
 * the first included, must carry it. */
int sophia_policy_init(struct sophia_policy *, struct sophia_9p_client *, uint32_t root,
                       uint64_t generation, uint64_t now_ms);
/* One service step. Returns 0 or a latched terminal error. At or past the
 * deadline of a question that is unanswered, queued or awaiting its
 * acknowledgement it fails with SOPHIA_POLICY_EXPIRED before any I/O, and a
 * question whose read reply arrives after its deadline expires on decode. */
int sophia_policy_dispatch(struct sophia_policy *, size_t budget, uint64_t now_ms);
int sophia_policy_wants_write(const struct sophia_policy *);
/* Nonzero when the file is open and nothing is outstanding: the caller may
 * poll. sophia_policy_idle is nonzero when the last poll found no question
 * (EAGAIN); schedule the next poll on a timer. */
int sophia_policy_ready(const struct sophia_policy *);
int sophia_policy_idle(const struct sophia_policy *);
/* Sends one 64-byte read. now_ms is the caller's monotonic clock; the local
 * deadline counts from it, so a late reply can only shorten the wait. */
int sophia_policy_poll(struct sophia_policy *, uint64_t now_ms);
/* Nonzero with the question awaiting an answer, borrowed until the answer or
 * close. Its grant generation is the provisioned one, and its number is
 * strictly greater than the last one answered. */
int sophia_policy_question(const struct sophia_policy *, const struct sophia_policy_question **);
/* Answers the current question once. generation and question are the values
 * the caller displayed, passed by value; unless both equal the current
 * question the call is refused locally with SOPHIA_9P_ARGUMENT and the
 * question stays outstanding, so a delayed decision cannot answer a
 * successor. At or past the deadline it fails with SOPHIA_POLICY_EXPIRED and
 * sends nothing. Only a full 24-byte Rwrite acknowledges the decision; then
 * sophia_policy_ready turns nonzero. */
int sophia_policy_answer(struct sophia_policy *, uint16_t decision, uint64_t generation,
                         uint64_t question, uint64_t now_ms);
/* Scrubs the question and stops the provider. The caller still closes the
 * connection. */
void sophia_policy_close(struct sophia_policy *);
#ifdef __cplusplus
}
#endif
#endif
