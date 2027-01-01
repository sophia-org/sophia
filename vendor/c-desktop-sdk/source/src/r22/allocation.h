#ifndef SOPHIA_R22_ALLOCATION_H
#define SOPHIA_R22_ALLOCATION_H
/* Draft shell revision 22: AllocationRequest and AllocationResult with the
 * generation of their binding. Codecs and checks only: the session of session.h
 * neither submits the one nor accepts the other. Private like selection.h. */
#include "../sophia_shell_files.h"

#define SF_R22_REQUEST_BYTES (SOPHIA_SF_HEADER_BYTES + 144u)
#define SF_R22_RESULT_BYTES (SOPHIA_SF_HEADER_BYTES + 176u)

struct sf_r22_allocation_request {
    struct sophia_sf_header header;
    struct sophia_sf_allocation_request base;
    uint64_t binding_generation; /* of the named output's bar */
};
struct sf_r22_allocation_result {
    struct sophia_sf_header header;
    struct sophia_sf_allocation_result base;
    uint64_t binding_generation;
};

/* The whole record, envelope included. Each returns 0, -1 for a value the
 * contract refuses, or -4 for a bad argument, and writes its output only on
 * success. They compare nothing with the connection: a foreign grant or a
 * generation that was never issued decodes, and Session judges it. The
 * request's opening_event_id is always 0, because no client can offer
 * NAMED_OPENINGS. */
int sf_r22_request_encode(void *dst, size_t capacity, const struct sf_r22_allocation_request *,
                          size_t *written);
int sf_r22_request_decode(const void *src, size_t bytes, struct sf_r22_allocation_request *);
int sf_r22_result_encode(void *dst, size_t capacity, const struct sf_r22_allocation_result *,
                         size_t *written);
int sf_r22_result_decode(const void *src, size_t bytes, struct sf_r22_allocation_result *);

#endif
