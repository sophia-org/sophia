#ifndef SOPHIA_T466_H
#define SOPHIA_T466_H

/* Private fixture. One cooperating producer, one window, one fixed size.
   The runner owns the mapping, dispatch, time, counters and all presentation. */
#include <stddef.h>
#include <stdint.h>

enum { T466_SLOTS = 3, T466_HEADER = 4096, T466_IMAGES = 2 };
enum { T466_SNAPSHOT = 0, T466_DIRECT = 1 };
enum { T466_FULL = 0, T466_SMALL = 1 };
enum { T466_ACCEPTED = 1, T466_SUPERSEDED = 2, T466_RELEASED = 3, T466_REFUSED = 4 };
enum { T466_OK = 0, T466_AGAIN = 1, T466_INVALID = 2, T466_CHANGED = 3 };

struct t466_layout {
    uint32_t width, height;
    size_t image_bytes, slot_stride, source_bytes;
};

struct t466_damage { uint32_t x, y, width, height; };
struct t466_offer {
    uint64_t serial, generation;
    uint32_t slot;
    struct t466_damage damage;
};
struct t466_frame {
    const uint8_t *pixels;
    size_t length, copied;
    struct t466_offer offer;
};
struct t466_counts {
    uint64_t offers, read, superseded, refused, released, bytes_copied;
    uint64_t peak_slots, live_slots, readers;
};
struct t466_producer;
struct t466_reader;

/* source_bytes is the wire length. Round only the mapping for host pages.
   Call once on each side with the same dimensions. */
int t466_layout_init(struct t466_layout *out, uint32_t width, uint32_t height);

/* Caller initializes one fresh writable mapping from the producer side before
   offering frames. SMALL pre-fills all three slots with the reference shade 0.
   Both fills use the serial as their shade. Damage is full until acceptance.
   The first serial is 1. With no free slot, produce returns T466_AGAIN
   without changing state or output. */
struct t466_producer *t466_producer_new(const struct t466_layout *, void *mapping,
                                         size_t length, int workload);
int t466_can_produce(const struct t466_producer *); /* 1 if a slot is free, else 0 */
int t466_produce(struct t466_producer *, struct t466_offer *out);
int t466_notify(struct t466_producer *, int kind, const struct t466_offer *);
void t466_producer_free(struct t466_producer *);

/* Callbacks are synchronous, ordered and non-reentrant. Copy identity fields
   before returning. The runner transports them to t466_notify in this order. */
typedef void (*t466_notice)(void *context, int kind, const struct t466_offer *);
struct t466_reader *t466_reader_new(const struct t466_layout *, const void *mapping,
                                     size_t length, int path, int supersede,
                                     t466_notice notice, void *context);
int t466_submit(struct t466_reader *, const struct t466_offer *);
/* OK borrows the returned pixels through reader_done. AGAIN means no
   pending offer or both readers busy. CHANGED settles one refused offer. */
int t466_acquire(struct t466_reader *, struct t466_frame *out);
int t466_reader_done(struct t466_reader *, const struct t466_offer *);
/* Refuse unread offers at shutdown. Complete held readers separately. */
void t466_cancel_pending(struct t466_reader *);
void t466_get_counts(const struct t466_reader *, struct t466_counts *out);
void t466_reader_free(struct t466_reader *);

#endif
