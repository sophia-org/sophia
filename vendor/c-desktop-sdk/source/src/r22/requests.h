#ifndef SOPHIA_R22_REQUESTS_H
#define SOPHIA_R22_REQUESTS_H
/* Draft shell revision 22: the AllocationRequests that have no answer yet, and which
 * AllocationResult may follow. Pure state beside the client of client.h. Private like
 * selection.h. */
#include "client.h"

enum { SF_R22_MAX_REQUESTS = 8 }; /* the most that Limits may grant */

/* SDK-owned fields. */
struct sf_r22_requests {
    uint64_t last_id, max_bytes;
    uint32_t most, count, max_width, max_height, max_popout, max_margin;
    struct sf_r22_allocation_request open[SF_R22_MAX_REQUESTS];
    uint64_t tickets[SF_R22_MAX_REQUESTS]; /* for the session */
};

/* Takes the decoded Limits. Returns 0 or -4. */
int sf_r22_requests_init(struct sf_r22_requests *, const struct sf_r22_limits *);
/* Writes the next request, with submission 0, and keeps it until its answer. In `want` the
 * caller gives transaction, operation, role, edge, margins, desired size and, for a popout,
 * anchor and parent_presentation_epoch. It names one thing: `binding_generation` for a new
 * bar, parent_id for a new popout, and prior_id for a change or a release. A release needs
 * no more than transaction, operation and prior_id. Everything else is filled in here.
 *
 * Returns 0, -1 if it may not be asked now, or -4 for an argument that no state can make
 * valid. Neither uses up a request id. One popout may be held or asked for on the whole
 * connection. An allocation with a child, or with an unanswered request, can be neither
 * changed nor released. A release asks nothing of the files or the binding. */
int sf_r22_requests_make(struct sf_r22_requests *, const struct sf_r22_client *,
                         const struct sophia_sf_allocation_request *want,
                         uint64_t binding_generation, uint8_t out[SF_R22_REQUEST_BYTES]);
/* The submit of this request was refused, so it gets no result. */
void sf_r22_requests_refused(struct sf_r22_requests *, uint64_t request_id);
/* An AllocationResult, envelope included, for both states. Returns 0, or -1 if it does not
 * answer what was asked or if sf_r22_client_result says so. Then the client has ended. */
int sf_r22_requests_result(struct sf_r22_requests *, struct sf_r22_client *, const void *src,
                           size_t bytes);
#endif
