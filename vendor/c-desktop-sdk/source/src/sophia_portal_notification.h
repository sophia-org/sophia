#ifndef SOPHIA_PORTAL_NOTIFICATION_H
#define SOPHIA_PORTAL_NOTIFICATION_H
#include "sophia_9p_client.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Notification files, trial revision 1 (t363). A sender posts one notice on
 * notify-v1 and may replace it while live. A presenter reads the oldest
 * live notice for its edge from the read-only notices-v1. Each runs on its
 * own authenticated portal client connection and grant, with no ring.
 * Session alone settles an action, from its own activation and the edge's
 * acknowledgement. Neither file selects one. */
#define SOPHIA_NOTIFY_HEADER_BYTES 32u
#define SOPHIA_NOTIFY_DISPLAY_HEADER_BYTES 48u
#define SOPHIA_NOTIFY_RESULT_BYTES 32u
#define SOPHIA_NOTIFY_READ_BYTES 1536u
#define SOPHIA_NOTIFY_MIN_MSIZE 4096u
#define SOPHIA_NOTIFY_MAX_SUMMARY 128u
#define SOPHIA_NOTIFY_MAX_BODY 1024u
#define SOPHIA_NOTIFY_MAX_LABELS 4u
#define SOPHIA_NOTIFY_MAX_LABEL 64u
#define SOPHIA_NOTIFY_MAX_REMAINING_MS 10000u
#define SOPHIA_NOTIFY_MAX_TICKET ((UINT64_C(1) << 61) - 1)
/* Target index 5 dismisses. 1 to the label count choose an action. */
#define SOPHIA_NOTIFY_DISMISS 5u
/* A remote Rlerror other than idle EAGAIN on a read. Its errno is in
 * remote_error. ENOENT at the walk means unavailable. ESTALE on a
 * replacement means the notice already reached a terminal result. */
#define SOPHIA_NOTIFY_REMOTE (-16)
/* The caller's deadline for the operation in flight passed. */
#define SOPHIA_NOTIFY_EXPIRED (-17)
/* The caller's monotonic clock went backwards. */
#define SOPHIA_NOTIFY_CLOCK (-18)
enum sophia_notify_urgency { SOPHIA_NOTIFY_LOW = 1, SOPHIA_NOTIFY_NORMAL, SOPHIA_NOTIFY_CRITICAL };
enum sophia_notify_outcome {
    SOPHIA_NOTIFY_ACTIVATED = 1,
    SOPHIA_NOTIFY_DISMISSED,
    SOPHIA_NOTIFY_EXPIRED_OR_RETIRED,
    SOPHIA_NOTIFY_REFUSED
};
/* One string, borrowed and not NUL-terminated. */
struct sophia_notify_text {
    const uint8_t *bytes;
    uint16_t length;
};
/* What the sender writes. Strings are UTF-8 without the forbidden code
 * points: summary 1 to 128 bytes, body 0 to 1024, each label 1 to 64. */
struct sophia_notify_content {
    uint16_t urgency, label_count;
    struct sophia_notify_text summary, body, labels[SOPHIA_NOTIFY_MAX_LABELS];
};
/* The single terminal result for the current publication. */
struct sophia_notify_result {
    uint16_t outcome, index;
    uint64_t grant, number, generation;
};

/* The one dedicated file, shared by both ends. Private. */
struct sophia_notify_link {
    struct sophia_9p_client *wire;
    struct sophia_9p_handle pending;
    uint64_t deadline, clock;
    uint32_t root, fid, remote_error, length;
    int stage, active, idle, error;
};
/* Sender. Private state; it must not move. It owns the wire's reply queue:
 * start it with no other request outstanding and issue none while it runs.
 * One operation is in flight at a time, each bounded by the deadline given
 * when it starts. Clock reversal, a short write, a malformed record, a
 * remote error other than idle EAGAIN or an expired operation is terminal;
 * it never retries a write or replays a result. */
struct sophia_notify_sender {
    struct sophia_notify_link link;
    struct sophia_notify_result result;
    uint64_t grant, number, generation, next_generation;
    uint16_t labels, next_labels;
    int published, done;
    uint8_t out[SOPHIA_NOTIFY_READ_BYTES];
};
/* The wire must be a live, versioned SOCK_STREAM connection with no ring,
 * switch barrier, partial receive or outstanding request, exactly root as
 * its only fid, room for one more and msize at least 4096. grant is the
 * issuer's generation for this connection. Walks notify-v1 and opens it
 * with flags 2 under deadline_ms. A refusal returns SOPHIA_9P_ARGUMENT
 * before any I/O. */
int sophia_notify_sender_init(struct sophia_notify_sender *, struct sophia_9p_client *,
                              uint32_t root, uint64_t grant, uint64_t deadline_ms,
                              uint64_t now_ms);
/* Writes one SNN1. grant, number and generation are by value. The first
 * publication uses generation 1 with a nonzero number. A replacement
 * repeats the acknowledged grant and number with exactly one more
 * generation. A wrong identity, bad content, an operation in flight or a
 * terminal sender is refused with SOPHIA_9P_ARGUMENT and changes nothing.
 * Only an Rwrite of the full length acknowledges submission. */
int sophia_notify_publish(struct sophia_notify_sender *, uint64_t grant, uint64_t number,
                          uint64_t generation, const struct sophia_notify_content *,
                          uint64_t deadline_ms, uint64_t now_ms);
/* Reads for the result once a publication is acknowledged. EAGAIN means
 * idle and the caller may poll again. */
int sophia_notify_sender_poll(struct sophia_notify_sender *, uint64_t deadline_ms,
                              uint64_t now_ms);
/* Nonzero when a publish or poll may start. */
int sophia_notify_sender_ready(const struct sophia_notify_sender *);
int sophia_notify_sender_idle(const struct sophia_notify_sender *);
/* Nonzero with the acknowledged publication's identity. */
int sophia_notify_published(const struct sophia_notify_sender *, uint64_t *number,
                            uint64_t *generation);
/* The one terminal result, matched against the current publication. After
 * it the sender neither publishes nor polls. */
int sophia_notify_sender_result(const struct sophia_notify_sender *,
                                const struct sophia_notify_result **);

/* A notice as shown. Strings borrow the presenter and are scrubbed when
 * the notice is removed: by the next poll or dispatch that replaces or
 * withdraws it, by a notice call at or past its deadline, by any terminal
 * error or by close. deadline_ms is local: the earliest read start plus
 * remaining. */
struct sophia_notify_notice {
    uint16_t urgency, label_count;
    uint64_t ticket, generation, source_namespace, deadline_ms;
    struct sophia_notify_text summary, body, labels[SOPHIA_NOTIFY_MAX_LABELS];
};
/* Presenter. Same ownership, deadline and terminal rules as the sender.
 * It only reads. Writing would never select an action. The client sees the
 * connection only while a read is in flight: the caller must monitor the fd
 * for hangup and errors even when no operation is in flight, and on loss
 * close the presenter at once so nothing stays displayed. Every call that
 * takes now_ms advances one clock, so a reversal between any two calls is
 * terminal. */
struct sophia_notify_presenter {
    struct sophia_notify_link link;
    struct sophia_notify_notice notice;
    uint64_t grant, started, highest;
    uint32_t shown_length;
    int shown;
    uint8_t shown_bytes[SOPHIA_NOTIFY_READ_BYTES];
};
/* As the sender, but walks notices-v1 and opens it with flags 0. */
int sophia_notify_presenter_init(struct sophia_notify_presenter *, struct sophia_9p_client *,
                                 uint32_t root, uint64_t grant, uint64_t deadline_ms,
                                 uint64_t now_ms);
/* Reads once. The read's start is now_ms, which must leave room for the
 * longest lifetime without overflow. A terminal failure to start removes
 * the notice. Idle EAGAIN removes the notice.
 * A new higher ticket replaces it. A repeat of the shown ticket must be
 * identical apart from remaining and can only shorten the deadline. A lower
 * ticket is malformed. A repeat of a removed ticket is ignored. */
int sophia_notify_presenter_poll(struct sophia_notify_presenter *, uint64_t deadline_ms,
                                 uint64_t now_ms);
int sophia_notify_presenter_ready(const struct sophia_notify_presenter *);
int sophia_notify_presenter_idle(const struct sophia_notify_presenter *);
/* Nonzero with the notice to show at now_ms. A notice at or past its
 * deadline is removed here and never returned again. Clock reversal or a
 * read past its own deadline is terminal here too and removes the notice. */
int sophia_notify_presenter_notice(struct sophia_notify_presenter *, uint64_t now_ms,
                                   const struct sophia_notify_notice **);
/* The edge's discrete target ID for index 1 to label_count, or 5 to
 * dismiss: 8 * ticket + index, with action kind 1, target generation the
 * presenter grant and action ID the index. Zero if invalid. */
uint64_t sophia_notify_target_id(const struct sophia_notify_notice *, uint16_t index);

/* Both: drive at most one reply. 0 or a negative terminal error. */
int sophia_notify_sender_dispatch(struct sophia_notify_sender *, size_t budget, uint64_t now_ms);
int sophia_notify_presenter_dispatch(struct sophia_notify_presenter *, size_t budget,
                                     uint64_t now_ms);
int sophia_notify_sender_wants_write(const struct sophia_notify_sender *);
int sophia_notify_presenter_wants_write(const struct sophia_notify_presenter *);
void sophia_notify_sender_close(struct sophia_notify_sender *);
void sophia_notify_presenter_close(struct sophia_notify_presenter *);
#ifdef __cplusplus
}
#endif
#endif
