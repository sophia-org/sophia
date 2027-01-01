#ifndef SOPHIA_R22_PIXELS_H
#define SOPHIA_R22_PIXELS_H
/* The pixels of an OUTPUT_BAR=1 session: one loan for each source, over the fid that the
 * session reads SP2D on, and one frame stream for each binding,
 * and the input for what is shown. Private like session.h. */
#include "input.h"
#include "loans.h"
#include "session.h"
#include "streams.h"

/* SDK-owned fields. Large, so the caller keeps it, at one address, until the session has
 * ended. */
struct sf_r22_pixels {
    struct sophia_ss *session;
    struct sf_r22_loans loans;
    struct sf_r22_streams streams;
    struct sf_r22_input input;
    uint8_t *source[SF_R22_MAX_SOURCES];
    struct sf_r22_target filling[SF_R22_MAX_SOURCES]; /* allocation_id 0: not lent to the caller */
    struct sophia_sf_operation op;
    /* Why Session did not take the last offer, 0 if it did: ESTALE 116, EINVAL 22 or
     * EAGAIN 11. Nothing is tried again by itself, and EINVAL would come again. */
    uint32_t refused;
    uint8_t out[SF_R22_OFFER_BYTES], waiting;
};

/* Once, on a ready session before its first request, with every source in order, each of 4 MiB. Another number of
 * sources than Limits says ends the session. Without this, an event of a loan ends it. */
int sf_r22_pixels_attach(struct sophia_ss *, struct sf_r22_pixels *, uint8_t *const *sources,
                         uint32_t count);
/* The source to paint the whole image of this held allocation in, width * 4 bytes to a row,
 * or NULL: SP2D has no usable row for it, the source is lent, its two names both have a live
 * picture, or Session called this generation stale. A popout uses the source of its bar.
 * Sources are independent. Files and events to read hold nothing here. */
uint8_t *sf_r22_pixels_fill(struct sf_r22_pixels *, uint64_t allocation_id);
/* Gives the source back unpainted. */
void sf_r22_pixels_abort(struct sf_r22_pixels *, uint64_t allocation_id);
/* Lends what was painted, and picks its name. Do not write to the source until fill gives it
 * again. BUSY: another offer has no reply yet, and the painting is kept. AGAIN: the
 * allocation has changed or ended, so the painting is dropped. */
int sf_r22_pixels_offer(struct sf_r22_pixels *, uint64_t allocation_id);
/* The newest accepted picture of this allocation at its present generation, or NULL. */
const struct sf_r22_picture *sf_r22_pixels_picture(const struct sf_r22_pixels *,
                                                   uint64_t allocation_id);

/* The records of streams.h, each with its rules. Each returns 0 and a ticket, BUSY if not
 * now, or ARGUMENT. Open and commit go out at once or are BUSY, like a request. Close and
 * retire may wait in the queue. Files to read and events to take hold none of them.
 *
 * Session answers with the frame events, which the caller takes too: in each of them
 * facts_generation is the binding generation. An idle stream is closed by Session. Open
 * another when there is something to show. */
int sf_r22_pixels_open(struct sf_r22_pixels *, uint64_t binding_generation, uint64_t *ticket);
int sf_r22_pixels_close(struct sf_r22_pixels *, uint64_t binding_generation, uint64_t *ticket);
int sf_r22_pixels_commit(struct sf_r22_pixels *, const struct sf_r22_scene *, uint64_t *ticket);
/* A picture that will not be shown. Until it is back, it holds its name, and a popout's
 * holds the next popout. */
int sf_r22_pixels_retire(struct sf_r22_pixels *, uint64_t resource_id, uint64_t *ticket);
/* What the binding shows, its credit and its last presentation epoch, or NULL. */
const struct sf_r22_stream *sf_r22_pixels_stream(const struct sf_r22_pixels *,
                                                 uint64_t binding_generation);

/* Input. sophia_ss_event gives an Action whole, and it has been judged by the rules of
 * input.h. Both acks wait for nothing but room in the queue, so call them before painting.
 * Nothing overtakes in the queue, and an open or a commit is BUSY until they have gone. If
 * Session refuses one, the session ends. AGAIN: nothing to answer, or it was cancelled.
 *
 * Answers a held Action: disposition 1 consumed, 2 stale. */
int sf_r22_pixels_answer(struct sf_r22_pixels *, uint64_t event_id, uint16_t disposition,
                         uint64_t *ticket);
/* After that answer, if it was 1: asks for the action of the indicator that was clicked. See
 * sf_r22_input_activate. AGAIN: no such Action. IndicatorActivationOutcome tells how it went. */
int sf_r22_pixels_activate(struct sf_r22_pixels *, uint64_t event_id,
                           uint64_t snapshot_generation, uint64_t *ticket);
/* A PointerAck for every pointer record of one kind so far. Call until AGAIN. */
int sf_r22_pixels_ack(struct sf_r22_pixels *, uint64_t *ticket);
/* The current event if it is a pointer record, else NULL. */
const struct sf_r20_pointer *sf_r22_pixels_pointer(const struct sf_r22_pixels *);
#endif
