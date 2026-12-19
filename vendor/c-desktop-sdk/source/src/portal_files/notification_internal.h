#ifndef SOPHIA_NOTIFICATION_INTERNAL_H
#define SOPHIA_NOTIFICATION_INTERNAL_H
#include "sophia_portal_notification.h"
#include <stddef.h>

enum { P9N_WALK = 1, P9N_OPEN, P9N_READY, P9N_READ, P9N_WRITE, P9N_FINISHED };

uint64_t p9n_get(const uint8_t *, unsigned);
void p9n_put(uint8_t *, uint64_t, unsigned);
/* Strict UTF-8 without the contract's forbidden code points. */
int p9n_text(const uint8_t *, size_t);
/* Summary, body and count labels from at to exactly n. */
int p9n_strings(const uint8_t *, size_t at, size_t n, uint16_t count,
                struct sophia_notify_text *summary, struct sophia_notify_text *body,
                struct sophia_notify_text *labels);
/* Arguments and quiet wire, before any I/O. */
int p9n_init(struct sophia_notify_link *, struct sophia_9p_client *, uint32_t root,
             uint64_t deadline, uint64_t now);
int p9n_fail(struct sophia_notify_link *, int);
int p9n_tick(struct sophia_notify_link *, uint64_t now);
/* Starts a read or a write of out[0..length) under deadline. */
int p9n_start(struct sophia_notify_link *, int stage, const uint8_t *out, uint32_t length,
              uint64_t deadline, uint64_t now);
int p9n_drive(struct sophia_notify_link *, const char *name, int flags, const uint8_t *out);
/* Services the wire. 1 with a read or write reply for the caller to judge
 * and then pass to p9n_finish, 0 with nothing for it, or an error. Walk,
 * open and idle EAGAIN are handled here. */
int p9n_step(struct sophia_notify_link *, size_t budget, uint64_t now, const char *name,
             int flags, struct sophia_9p_reply *);
int p9n_finish(struct sophia_notify_link *, const struct sophia_9p_reply *, int verdict);
void p9n_close(struct sophia_notify_link *);
#endif
