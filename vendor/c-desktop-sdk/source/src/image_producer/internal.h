#ifndef SOPHIA_IMAGE_PRODUCER_INTERNAL_H
#define SOPHIA_IMAGE_PRODUCER_INTERNAL_H
#include "../image_channel/internal.h"
#include "../sophia_image_producer.h"

/* Role adapters classify file failures before entering the producer.
 * The cause is NONE, ABSENT or DISCOVERY. */
int sophia_ip_internal_discover(struct sophia_ip *, const void *text, size_t text_bytes,
                                const void *limits, size_t limits_bytes, const void *formats,
                                size_t formats_bytes, enum sophia_ip_cause failure,
                                uint64_t pass, uint64_t now_ms);

/* Accepts now_ms if it does not go backwards. */
int ip_clock(struct sophia_ip *, uint64_t now_ms);
/* Closes the channel once with cause; later causes do not replace it, except
 * that a fatal cause replaces a clean one. Closes the socket. */
void ip_fail(struct sophia_ip *, enum sophia_ip_cause);
struct sophia_ip_slot *ip_slot(struct sophia_ip *, uint64_t offer);
void ip_free_slot(struct sophia_ip_slot *);
/* Marks passed deadlines; returns nonzero if anything changed. */
int ip_expire(struct sophia_ip *, uint64_t now_ms);
/* Linux: sends one whole SEQPACKET packet with fd (or -1) attached.
 * 1 sent, 0 EAGAIN, -1 failed (errno kept). Elsewhere always -1. */
int ip_send_packet(int sock, const uint8_t *, size_t, int fd);
#endif
