#ifndef SOPHIA_PORTAL_CLIPBOARD_H
#define SOPHIA_PORTAL_CLIPBOARD_H
#include "sophia_portal_startup.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Trial t359 recipient profile. Opening `clipboard-v2` registers this
 * connection as the clipboard reader until its fid is clunked. */
#define SOPHIA_PCV_PROFILE                                                     \
  "clipboard-v2 max=1048576 range=16384 outstanding=1\n"
#define SOPHIA_PCV_MAX_BYTES 1048576u
#define SOPHIA_PCV_RANGE_BYTES 16384u
/* Private state; the opening is borrowed until finish. Neither may move.
 * Errors use sophia_ps_error. A remote error after a successful walk first
 * clunks every fid this object holds, discards partial bytes and only then
 * becomes terminal; other errors are terminal at once and the caller closes
 * the role fd. No replay, retry or allocation. */
struct sophia_pcv {
  struct sophia_po *opening;
  struct sophia_9p_handle pending;
  unsigned char profile[sizeof SOPHIA_PCV_PROFILE];
  unsigned char *bytes;
  size_t used, capacity, profile_used;
  uint32_t reader, transfer, iounit, sent, remote_error;
  unsigned stage, active;
  uint64_t now, deadline;
  int error, wire_error, failure;
};
/* Walks, opens and checks the exact profile; then waits open and idle. A
 * host without the trial answers the walk with ENOENT. The deadline bounds
 * the whole reader, including idle time and the fetch. */
int sophia_pcv_init(struct sophia_pcv *, struct sophia_po *, uint64_t now,
                    uint64_t deadline);
/* Open, profile checked and no fetch started. */
int sophia_pcv_open(const struct sophia_pcv *);
/* Caller-driven: read `transfer-v2` once into storage of at least 1 MiB, in
 * reads of at most 16 KiB with one outstanding, then EOF, then clunk both
 * fids. Storage is scratch until the result. A later deadline is clamped to
 * the init deadline; at or past it, fetch fails terminally. */
int sophia_pcv_fetch(struct sophia_pcv *, void *storage, size_t capacity,
                     uint64_t now, uint64_t deadline);
int sophia_pcv_dispatch(struct sophia_pcv *, uint64_t now, size_t budget);
int sophia_pcv_wants_write(const struct sophia_pcv *);
/* Scratch progress, not a result. */
size_t sophia_pcv_received(const struct sophia_pcv *);
int sophia_pcv_result(const struct sophia_pcv *, const void **bytes,
                      size_t *length);
/* Restores the opening after a result and returns the borrowed slice. */
int sophia_pcv_finish(struct sophia_pcv *, const void **bytes, size_t *length);
void sophia_pcv_close(struct sophia_pcv *);
#ifdef __cplusplus
}
#endif
#endif
