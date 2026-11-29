#ifndef SOPHIA_9P_RING_H
#define SOPHIA_9P_RING_H
#include <stddef.h>
#include <stdint.h>
/* Private, caller-owned state of the optional negotiated local byte transport. */
struct sophia_9p_ring {
    void *writer;
    const void *reader;
    uint64_t tail, head;
    size_t start, end;
    uint8_t snapshot[4096];
};
#endif
