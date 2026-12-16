#ifndef SOPHIA_9P_RING_INTERNAL_H
#define SOPHIA_9P_RING_INTERNAL_H
#include "../sophia_9p_ring.h"
#include <sys/types.h>
#if defined(__linux__) && __SIZEOF_POINTER__ == 8 && __GCC_ATOMIC_LLONG_LOCK_FREE == 2
#define SOPHIA_CONTROL_RING 1
#else
#define SOPHIA_CONTROL_RING 0
#endif
int p9_ring_create(struct sophia_9p_ring *);
int p9_ring_connect(struct sophia_9p_ring *, int fd);
int p9_ring_ready(int, const uint8_t *, size_t, int, struct sophia_9p_ring *);
void p9_ring_close(struct sophia_9p_ring *);
int p9_ring_wait(const struct sophia_9p_ring *, int writing);
int p9_ring_hint(struct sophia_9p_ring *, int bell);
ssize_t p9_ring_send(struct sophia_9p_ring *, int bell, const void *, size_t);
ssize_t p9_ring_recv(struct sophia_9p_ring *, int bell, void *, size_t);
#endif
