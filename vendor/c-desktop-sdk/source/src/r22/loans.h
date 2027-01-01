#ifndef SOPHIA_R22_LOANS_H
#define SOPHIA_R22_LOANS_H
/* Draft shell revision 22: the bar's pixel loans, one for each source. SP1O carries
 * the binding generation where the older record has its topology. The replies name
 * neither binding nor source, so they are matched by loan number. Pure state: no
 * I/O. pixels.h puts it on a session. Private like selection.h. */
#include "../sophia_shell_files.h"
#include "record.h"

enum {
    SF_R22_OFFER_BYTES = 128,
    SF_R22_REPLY_BYTES = 96, /* SP1Q and SP1R */
    SF_R22_MAX_SOURCES = 3,
    SF_R22_MAX_IDS = 4096 /* the most that Limits may grant */
};

struct sf_r22_rect {
    int32_t x, y;
    uint32_t width, height;
};
struct sf_r22_loan {
    uint64_t number, resource_id, resource_generation;
    /* What was offered, kept until the last reply. The source may be bound to
     * another output by then. */
    struct sf_r22_target row;
};
struct sf_r22_offer {
    uint64_t connection_epoch, content_epoch, channel;
    struct sf_r22_loan loan; /* row.source and row.role are 0: SP1O has neither */
    struct sf_r22_rect damage;
};
struct sf_r22_reply {
    uint64_t connection_epoch, content_epoch, channel;
    uint64_t sequence, number, resource_id, resource_generation;
    int release;                /* SP1R, otherwise SP1Q */
    struct sf_r22_rect area; /* SP1Q */
    uint64_t reason;            /* SP1R: 0 or 11 */
};
/* Each returns 0, -1 for a value the contract refuses, or -4 for a bad argument, and
 * writes its output only on success. They compare nothing with the connection. */
int sf_r22_offer_encode(void *dst, size_t capacity, const struct sf_r22_offer *, size_t *written);
int sf_r22_offer_decode(const void *src, size_t bytes, struct sf_r22_offer *);
int sf_r22_reply_decode(const void *src, size_t bytes, struct sf_r22_reply *);

enum sf_r22_loan_phase {
    SF_R22_LOAN_FREE,
    SF_R22_LOAN_OFFERED,
    SF_R22_LOAN_REQUESTED,
    SF_R22_LOAN_ACCEPTED,
    SF_R22_LOAN_CANCELLED,
    SF_R22_LOAN_RELEASED /* only its write reply is still to come */
};
struct sf_r22_picture {
    struct sf_r22_loan loan; /* of its last accepted offer; row.source owns the id for good */
    int live;                /* accepted, and ResourceReleased has not come */
    uint64_t retiring;       /* the transaction of our ResourceRetire, or 0: streams.h */
    uint64_t ticket;         /* of its submission */
};
/* SDK-owned fields. */
struct sf_r22_loans {
    uint64_t connection_epoch, content_epoch, channel;
    uint32_t sources, max_ids, max_live;
    /* How many ids one target may have, a target being a source with a role. 0 after init:
     * then bars only, and any number. Set it before the first offer. */
    uint32_t names;
    uint64_t last_number;
    uint32_t writing; /* the source whose SP1O has no reply yet, or 0 */
    struct {
        enum sf_r22_loan_phase phase;
        struct sf_r22_loan loan;
        /* The bar and the popout allocation last refused with ESTALE. */
        struct { uint64_t id, generation; } stale[SF_R22_POPOUT];
    } slots[SF_R22_MAX_SOURCES];
    struct sf_r22_picture pictures[SF_R22_MAX_IDS];
    uint32_t picture_count;
};
enum sf_r22_loan_written {
    SF_R22_WRITTEN_OK,
    SF_R22_WRITTEN_STALE, /* ESTALE: that allocation generation is not offered again */
    SF_R22_WRITTEN_REFUSED /* EINVAL or EAGAIN */
};
enum sf_r22_loan_change {
    SF_R22_LOAN_GOES_ON,
    SF_R22_LOAN_SETTLED, /* SP1R. The source can still await its write reply. */
    SF_R22_LOAN_RETURNED /* ResourceReleased */
};
struct sf_r22_loan_result {
    enum sf_r22_loan_change change;
    int accepted;            /* SETTLED: the picture may be shown on loan.row's binding */
    struct sf_r22_loan loan; /* as it was offered, not as the source is bound now */
};

/* The granted numbers, from Limits. Returns 0 or -4. Each id counts once, when it is
 * first accepted. Live pictures and open loans count together against max_live. */
int sf_r22_loans_init(struct sf_r22_loans *, uint64_t connection_epoch, uint64_t content_epoch,
                      uint64_t channel, uint32_t sources, uint32_t max_ids, uint32_t max_live);
/* May the source of row `at` be painted for this resource now? The record must be
 * judged and accepted as a whole. Returns 1 or 0. Ask before painting: a 0 can mean
 * that Session may still read the source. */
int sf_r22_loans_ready(const struct sf_r22_loans *, const struct sf_r22_record *, uint32_t at,
                       uint64_t id, uint64_t generation);
/* The name for the next picture of row `at`: the lowest id of its target with no live
 * picture, or a new one. Returns 1, or 0 if there is none now. A write without its reply
 * does not count against it. */
int sf_r22_loans_name(const struct sf_r22_loans *, const struct sf_r22_record *, uint32_t at,
                      uint64_t *id, uint64_t *generation);
/* Is a popout's picture live, or its loan open? Until not, no popout may be asked for. */
int sf_r22_loans_popout(const struct sf_r22_loans *);
/* Writes the SP1O to send, always for the whole image, and lends the source. Returns
 * 0, or -1 and changes nothing. One write at a time: the draft does not say that
 * two on the one fid keep their order. */
int sf_r22_loans_start(struct sf_r22_loans *, const struct sf_r22_record *, uint32_t at,
                       uint64_t id, uint64_t generation, uint8_t out[SF_R22_OFFER_BYTES]);
/* The two below return 0, or -1 and change nothing: then the connection must end.
 * After any other write error the connection must end too. */
int sf_r22_loans_written(struct sf_r22_loans *, uint64_t number, enum sf_r22_loan_written);
/* SP1Q, ResourceStatus, SP1R or ResourceReleased, with the next journal sequence. */
int sf_r22_loans_event(struct sf_r22_loans *, const void *src, size_t bytes, uint64_t sequence,
                       struct sf_r22_loan_result *);
#endif
