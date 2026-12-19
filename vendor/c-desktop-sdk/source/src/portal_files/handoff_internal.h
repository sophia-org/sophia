#ifndef SOPHIA_HANDOFF_INTERNAL_H
#define SOPHIA_HANDOFF_INTERNAL_H
#include "../sophia_portal_handoff.h"

/* Linux descriptor channel: zero, or nonzero when the platform can pair,
 * verify and seal. */
int p9_handoff_files_supported(void);
/* Stream and side have the same live peer process. */
int p9_handoff_same_peer(int stream, int side);
/* A sealed regular file of 0 to 65536 bytes. */
int p9_handoff_sealed(int fd, uint64_t *bytes);
/* 1 sent, 0 would block, negative on failure. */
int p9_handoff_send(int side, const uint8_t packet[40], int fd);
/* 1 with one 40-byte packet and exactly one descriptor in *fd, 0 when
 * nothing waits, negative on refusal (every received descriptor closed) or
 * loss of the peer. */
int p9_handoff_receive(int side, uint8_t packet[40], int *fd);
#endif
