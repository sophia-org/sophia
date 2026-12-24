#ifndef SOPHIA_BROKER_SESSION_H
#define SOPHIA_BROKER_SESSION_H
#include "sophia_broker_journal.h"
#include "sophia_broker_phase.h"
#include "sophia_broker_startup.h"
#include "sophia_broker_transaction.h"
#ifdef __cplusplus
extern "C" {
#endif
#define SOPHIA_BR_WIRE 9
#define SOPHIA_BR_REFUSED 10
/* This wire is too small for a status read, and always will be: see
 * sophia_br_request_status. The session is unchanged and stays usable. */
#define SOPHIA_BR_NO_CAPACITY 11
/* The server's view of this connection when it opened `status` (Sophia t257).
 * The journal counts are occupancy then, never the room left. */
struct sophia_br_status {
  uint64_t epoch;
  uint16_t revision;
  uint32_t journal_records, journal_bytes;
  uint8_t available; /* Zero: an older server without the file. */
};
/* Fixed immovable caller storage, exclusive borrowed wire. Keep the admission
 * authority channel alive; close the role fd on terminal error. */
struct sophia_br {
  struct sophia_9p_client *wire;
  struct sophia_bf_limits limits;
  struct sophia_bj journal;
  struct sophia_bt transaction;
  struct sophia_bp ordering;
  struct sophia_bf_request request;
  char label[128];
  unsigned has_request;
  uint64_t request_due;
  struct sophia_9p_handle boot_tag, read_tag, ack_tag, transaction_tag;
  uint32_t root, events, ack, events_iounit, remote_error;
  uint64_t now, deadline, observed, negotiated, refused, refusal_due,
      last_submission;
  unsigned boot, boot_active, read_active, ack_active, transaction_active,
      releasing, established;
  int error, wire_error;
  /* The optional status read: a lane, fid and request slot of its own. */
  struct sophia_9p_handle status_tag;
  unsigned status_active, status_stage, status_ready;
  uint32_t status_fid, status_iounit;
  size_t status_used;
  unsigned char status_bytes[160];
  struct sophia_br_status status;
};
/* Takes exclusive use from a ready opening on success. */
int sophia_br_init(struct sophia_br *, struct sophia_bo *, uint16_t, uint16_t,
                   uint64_t);
int sophia_br_dispatch(struct sophia_br *, uint64_t now, size_t budget);
int sophia_br_ready(const struct sophia_br *);
int sophia_br_transaction_ready(const struct sophia_br *);
/* Pure query: a retryable submit refusal is waiting for caller retry. */
int sophia_br_retry_ready(const struct sophia_br *);
/* Returned label borrows session storage until response receipt or failure.
 * Journal consumption does not invalidate the retained request. */
int sophia_br_request(const struct sophia_br *, struct sophia_bf_request *);
int sophia_br_respond(struct sophia_br *, uint64_t request,
                      const struct sophia_bf_row *, size_t, uint64_t now);
int sophia_br_event(const struct sophia_br *, struct sophia_bf_event *);
int sophia_br_consume(struct sophia_br *, uint64_t now);
int sophia_br_acknowledge(struct sophia_br *, uint64_t now);
int sophia_br_retry(struct sophia_br *, uint64_t now);
/* Optional status line on an established session. request queues one read on
 * the session's own wire and moves neither the event nor the acknowledgement
 * cursor.
 *
 * It needs a request slot and a fid of its own, beyond the three slots and
 * five fids the event, acknowledgement and transaction lanes can fill: a wire
 * with fewer than 4 requests or 6 fids gets SOPHIA_BR_NO_CAPACITY, before
 * anything is issued, established or not. That answer is permanent for the
 * wire and changes nothing; ordinary traffic continues at the old minimum.
 *
 * request returns SOPHIA_BS_BUSY while a read is in flight or a result is
 * untaken, and SOPHIA_BS_INVALID before the session is established. take
 * returns SOPHIA_BS_BUSY while the read is in flight and SOPHIA_BS_INVALID
 * when nothing was requested; it hands each result out once.
 *
 * Only ENOENT from walk means an older server (available == 0). Any other
 * refusal ends the session as SOPHIA_BS_REMOTE; a malformed line, or one that
 * disagrees with the epoch, the negotiated revision or the journal limits,
 * ends it as SOPHIA_BS_PROTOCOL, during dispatch, taken or not. There is no
 * deadline: bound the wait yourself and close the session if it expires. */
int sophia_br_request_status(struct sophia_br *, uint64_t now);
int sophia_br_take_status(struct sophia_br *, struct sophia_br_status *);
int sophia_br_deadline(const struct sophia_br *, uint64_t *);
int sophia_br_wants_write(const struct sophia_br *);
void sophia_br_close(struct sophia_br *);
#ifdef __cplusplus
}
#endif
#endif
