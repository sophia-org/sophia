#ifndef SOPHIA_R22_CLIENT_H
#define SOPHIA_R22_CLIENT_H
/* Draft shell revision 22: what a bar client knows from Outputs, OutputBindings, its
 * grants and SP2D together, and what it may ask for. It takes the bytes that were read.
 * It does no I/O. Only the trial session of session.h calls it. Private like selection.h.
 *
 * A proven contradiction ends it for good. The caller then sends nothing more and closes
 * the connection. It does not paint or offer again a source whose loan had not ended. */
#include "allocation.h"
#include "record.h"
#include "selection.h"

enum { SF_R22_READ_OUTPUTS = 1, SF_R22_READ_BINDINGS = 2 }; /* also names the two files */

struct sf_r22_feed {
    uint64_t announced, announced_qid; /* the facts and qid of the last announcement */
    uint64_t read_qid;
    uint64_t at_open;  /* `announced` when the open file was opened */
    int open, newer_since_open;
    int have, newer; /* newer: announced, and not the file that was read */
};
/* SDK-owned fields. */
struct sf_r22_client {
    uint64_t connection_epoch, content_epoch, channel;
    uint32_t sources, most_allocations, most_on_output;
    int popouts, overlay, ended, have_record;
    struct sf_r22_feed feeds[2];
    struct sophia_sf_outputs outputs;
    struct sf_r22_bindings bindings;
    uint64_t highest_binding, highest_allocation;
    /* The newest binding that any read showed on each source. With the last file this is
     * all that is kept, so the identity of an older retired binding is forgotten. */
    struct sf_r22_binding seen[3];
    struct sf_r22_target held[SF_R22_MAX_TARGETS];
    uint32_t held_count;
    struct sf_r22_record record;
};

/* `channel` is 0 while the pixel channel is not known. Every SP2D record is then foreign
 * and ends the client. Limits are the decoded ones, and `extensions` the selected ones. An
 * overlay needs both CONTENT_OVERLAY and max_overlays 1. Returns 0, or -4 for a bad
 * argument. */
int sf_r22_client_init(struct sf_r22_client *, uint64_t connection_epoch, uint64_t content_epoch,
                       uint64_t channel, const struct sf_r22_limits *, uint64_t extensions);

/* Each of these returns 0, -1 if the client has ended, then or before, or -4 for a bad
 * argument, which changes nothing. Call them in the order of the journal and the reads.
 *
 * An ObjectPublished event, envelope included. Other objects change nothing. */
int sf_r22_client_announced(struct sf_r22_client *, const void *src, size_t bytes);
/* The open of one of the two files is being requested. Tell it then and not at the answer,
 * because an announcement can cross it. Only one can be open of each. A file that was opened
 * before a newer announcement is still valid when its read finishes. */
int sf_r22_client_opened(struct sf_r22_client *, int file);
/* The whole open file, with the qid that it was opened at. */
int sf_r22_client_read(struct sf_r22_client *, int file, const void *src, size_t bytes,
                       uint64_t qid);
/* What a read of pixel-pull-v1 returned. */
int sf_r22_client_discovery(struct sf_r22_client *, const void *src, size_t bytes);
/* An AllocationResult, envelope included. It names no role, so the caller gives that of
 * its request. The role is used only for a grant. A grant beyond what may be held at once
 * ends the client, and so does an end that names another generation than the held one. */
int sf_r22_client_result(struct sf_r22_client *, const void *src, size_t bytes, uint32_t role);

/* Ends it for a contradiction that another part found. Returns -1. */
int sf_r22_client_end(struct sf_r22_client *);

/* The files to read, or to read again, before anything new may be asked for: 0, or
 * SF_R22_READ_ values. It has no time limit. 0 also after the end. */
int sf_r22_client_to_read(const struct sf_r22_client *);
/* May a bar be requested on this binding? 1 or 0. The caller knows whether it has asked
 * already and has no answer. */
int sf_r22_client_may_ask(const struct sf_r22_client *, uint64_t binding_generation);
/* May a change of this held allocation be requested? 1 or 0. A release may be requested
 * until the end, and no function asks. */
int sf_r22_client_may_change(const struct sf_r22_client *, uint64_t allocation_id);
/* The last SP2D record, judged against all that is known now, for sf_r22_loans_start.
 * Offers on its usable rows go on while files are to be read. NULL before the first one
 * and after the end. Take it again after each call above. */
const struct sf_r22_record *sf_r22_client_record(const struct sf_r22_client *);
#endif
