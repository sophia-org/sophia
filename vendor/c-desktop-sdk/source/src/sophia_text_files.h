#ifndef SOPHIA_TEXT_FILES_H
#define SOPHIA_TEXT_FILES_H
#include "sophia_9p_client.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Native text files, trial revision 1 (t111). The editor walks `text-v1`, the
 * input method walks `compose-v1`, each on its own authenticated, attached
 * connection for one focus lease. */
#define SOPHIA_TEXT_HEADER_BYTES 60u
#define SOPHIA_TEXT_MAX_TEXT 256u
#define SOPHIA_TEXT_MAX_CONTEXT 512u
#define SOPHIA_TEXT_MAX_RECORD 828u
#define SOPHIA_TEXT_MIN_MSIZE 1024u
/* A remote Rlerror; its errno is in remote_error (EINVAL, EACCES, EBUSY or
 * ESTALE in this contract). */
#define SOPHIA_TEXT_REMOTE (-16)
enum sophia_text_role { SOPHIA_TEXT_EDITOR = 1, SOPHIA_TEXT_METHOD = 2 };
enum sophia_text_kind {
    SOPHIA_TEXT_BIND = 1,
    SOPHIA_TEXT_FOCUS = 2,
    SOPHIA_TEXT_KEY = 3,
    SOPHIA_TEXT_COMMIT = 4,
    SOPHIA_TEXT_PREEDIT = 5,
    SOPHIA_TEXT_CANCEL = 6,
    SOPHIA_TEXT_EDIT = 7,
    SOPHIA_TEXT_END = 8,
    SOPHIA_TEXT_ACK = 9,
    SOPHIA_TEXT_COMPOSE = 10
};
#define SOPHIA_TEXT_FLAG_TEXT 1u
#define SOPHIA_TEXT_FLAG_KEYS 2u
#define SOPHIA_TEXT_FLAG_COMPOSE 4u
#define SOPHIA_TEXT_FLAG_REPEAT 8u
#define SOPHIA_TEXT_FLAG_REPLACE 16u
/* text and context are byte strings of text_bytes and context_bytes, not
 * NUL-terminated. Offsets are bytes. */
struct sophia_text_record {
    uint16_t kind, flags;
    uint64_t lease, event, revision, device;
    uint32_t keycode, keysym;
    uint16_t modifiers, code, cursor, anchor, text_bytes, context_bytes;
    uint8_t text[SOPHIA_TEXT_MAX_TEXT], context[SOPHIA_TEXT_MAX_CONTEXT];
};
/* Exact codec for one role. encode accepts only what that role may write
 * (editor Bind and Ack, method Bind, Commit, Preedit, Cancel) and decode only
 * what it may read (editor Focus, Key, Commit, Preedit, Cancel, Edit, End,
 * method Compose, End). bound is the role's confirmed Bind flags; for Bind
 * itself the record's flags are checked against the role. Every field,
 * flag, UTF-8 string and offset is checked. encode refuses with
 * SOPHIA_9P_ARGUMENT, decode with SOPHIA_9P_INVALID. */
int sophia_text_encode(uint16_t role, uint16_t bound, const struct sophia_text_record *,
                       void *out, size_t capacity, size_t *length);
int sophia_text_decode(uint16_t role, uint16_t bound, const void *in, size_t length,
                       struct sophia_text_record *);

/* Caller-driven client. Private state; it must not move. It owns the wire's
 * reply queue: start it with no other request outstanding and issue none
 * while it runs. It never replays, retries or allocates. After End, a remote
 * error or any failure the caller cancels composition, releases held keys,
 * discards its state and closes the connection. Text is never logged. */
struct sophia_text {
    struct sophia_9p_client *wire;
    struct sophia_9p_handle pending;
    struct sophia_text_record event;
    uint64_t lease, last_event, revision;
    uint32_t root, fid, remote_error;
    uint16_t role, flags, snapshot_bytes;
    uint8_t snapshot[SOPHIA_TEXT_MAX_CONTEXT];
    uint8_t out[SOPHIA_TEXT_MAX_RECORD];
    size_t out_bytes;
    unsigned stage, active;
    int error;
};
/* Walks the role's file from the attached root, opens it read/write and
 * writes Bind with flags (editor 1, 3, 5 or 7, method 5). */
int sophia_text_init(struct sophia_text *, struct sophia_9p_client *, uint32_t root,
                     uint16_t role, uint16_t flags);
/* One service step. Returns 0 or a latched terminal error. */
int sophia_text_dispatch(struct sophia_text *, size_t budget);
int sophia_text_wants_write(const struct sophia_text *);
/* Nonzero with the current owner record: one awaiting an answer, or End.
 * The record is borrowed until the next answer or close. */
int sophia_text_event(const struct sophia_text *, const struct sophia_text_record **);
/* Editor receipt for the current event. The caller has applied the event and
 * supplies its new context, cursor and anchor (context only with bit 2). A
 * replacement Commit is checked against the last acknowledged context. */
int sophia_text_ack(struct sophia_text *, const void *context, uint16_t context_bytes,
                    uint16_t cursor, uint16_t anchor);
/* Method answer to the current Compose: Commit, Preedit or Cancel. A
 * replacement range must fit that Compose's context. */
int sophia_text_answer(struct sophia_text *, uint16_t kind, uint16_t flags, const void *text,
                       uint16_t text_bytes, uint16_t cursor, uint16_t anchor);
/* Scrubs retained text and context and stops the client. The caller still
 * closes the connection. */
void sophia_text_close(struct sophia_text *);
#ifdef __cplusplus
}
#endif
#endif
