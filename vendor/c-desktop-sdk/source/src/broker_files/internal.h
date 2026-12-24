#ifndef SOPHIA_BROKER_INTERNAL_H
#define SOPHIA_BROKER_INTERNAL_H
#include <stddef.h>
int sophia_bf_utf8(const unsigned char *, size_t);
struct sophia_bf_limits;
struct sophia_br_status;
/* Zero and a filled status for the one acceptable line; nonzero otherwise. */
int sophia_br_status_parse(const unsigned char *, size_t, uint64_t epoch,
                           const struct sophia_bf_limits *,
                           struct sophia_br_status *);
#endif
