#ifndef SOPHIA_R22_STREAMS_H
#define SOPHIA_R22_STREAMS_H
/* Draft shell revision 22: one frame stream for each binding, and what it shows. Pure state
 * beside client.h and loans.h. Private like selection.h.
 *
 * Stream ids, candidate generations and transactions are three series of the connection.
 * Each number is used once, also if what it named is refused. What is shown belongs to the
 * binding: a new stream of the same binding goes on from the last picture of the old one. */
#include "../sophia_shell_frame_stream.h"
#include "client.h"
#include "loans.h"

enum sf_r22_change {
    SF_R22_CHANGE_NONE,   /* other input targets only */
    SF_R22_CHANGE_BAR,    /* to the newest accepted picture of the bar */
    SF_R22_CHANGE_POPOUT, /* to the newest one of its popout */
    SF_R22_CHANGE_LEAVE   /* the popout goes */
};
/* What the caller gives for a commit. */
struct sf_r22_scene {
    uint64_t binding_generation;
    enum sf_r22_change change;
    uint32_t reservation_extent; /* of the bar, at most what was granted */
    const struct sf_r20_target *targets; /* surface 0 is the bar, and 1 the popout */
    size_t count;
};
struct sf_r22_name {
    uint64_t id, generation; /* 0: nothing */
};
/* SDK-owned fields. */
struct sf_r22_stream {
    struct sophia_ss_frame_stream frame; /* facts_generation holds the binding */
    uint64_t binding_generation;
    struct sf_r22_name shown[2], next[2]; /* the bar and the popout. next: in flight */
    uint64_t retire;                      /* the transaction that retires the replaced one */
    uint64_t presentation_epoch;          /* of the last presented commit */
    uint64_t ticket, close_ticket;        /* for the session */
};
struct sf_r22_streams {
    struct sf_r20_limits limits;
    uint64_t last_stream, last_candidate, last_transaction;
    struct sf_r22_stream of[SF_R22_MAX_SOURCES]; /* by source */
    struct sophia_sf_allocation_result sites[SF_R22_MAX_TARGETS]; /* the last grants */
};

void sf_r22_streams_init(struct sf_r22_streams *, const struct sf_r22_limits *);
/* A grant that the client has taken. */
void sf_r22_streams_granted(struct sf_r22_streams *, const struct sf_r22_client *,
                            const struct sophia_sf_allocation_result *);
/* The four below write one record with submission 0. Each returns 0, -1 if it may not be
 * sent now, or -4 for an argument that no state can make valid. Neither uses a number. The
 * targets and the reservation of a commit are judged last: they depend on what is shown.
 *
 * Open needs a held bar on a Bound binding, and the last stream on its source
 * drained. If that was of another binding, its pictures must be back too. */
int sf_r22_streams_open(struct sf_r22_streams *, const struct sf_r22_client *, uint64_t binding,
                        void *out, size_t room, size_t *written);
/* Stops new commits. The one in flight still gets its answer. */
int sf_r22_streams_close(struct sf_r22_streams *, uint64_t binding, void *out, size_t room,
                         size_t *written);
/* Changes one picture at most, and retires the one it replaces. A stream's first commit on
 * a binding that shows nothing is the bar alone. */
int sf_r22_streams_commit(struct sf_r22_streams *, struct sf_r22_loans *,
                          const struct sf_r22_client *, const struct sf_r22_scene *, void *out,
                          size_t room, size_t *written);
/* Gives back a picture that is neither shown nor in flight. It cannot be shown after. */
int sf_r22_streams_retire(struct sf_r22_streams *, struct sf_r22_loans *, uint64_t resource_id,
                          void *out, size_t room, size_t *written);

/* The submit of this record was refused, so no event answers it. */
int sf_r22_streams_refused(struct sf_r22_streams *, struct sf_r22_loans *, uint16_t kind,
                           uint64_t transaction);
/* A frame event, decoded at SOPHIA_SFT_REVISION. Returns 0, or -1 if it answers nothing that
 * is open: then the connection must end. */
int sf_r22_streams_event(struct sf_r22_streams *, struct sf_r22_loans *,
                         const struct sophia_sf_record *);
/* Session has returned this picture. */
void sf_r22_streams_returned(struct sf_r22_streams *, const struct sf_r22_loan *);

/* NULL if no stream was opened on this binding. */
const struct sf_r22_stream *sf_r22_streams_find(const struct sf_r22_streams *, uint64_t binding);
/* Does the binding show a popout's picture, or may it soon? Until not, its bar may not
 * change, because the commit after it replaces one picture only. */
int sf_r22_streams_popout(const struct sf_r22_streams *, uint64_t binding);
#endif
