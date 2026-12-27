/* Only the producer writes the mapping. The fixture depends on it honoring
   each loan until release. This is not a storage adapter for applications. */
#include "t466.h"
#include "fill.h"

#include <stdbool.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

/* Not uint64_t: the constant below speaks of this type. */
typedef _Atomic unsigned long long generation_word;
_Static_assert(sizeof(generation_word) == 8, "eight byte generation");
/* A runtime question needs libatomic with GCC. */
_Static_assert(ATOMIC_LLONG_LOCK_FREE == 2, "lock-free generation");

struct loan {
    struct t466_offer offer;
    bool settled;
};

struct t466_producer {
    struct t466_layout layout;
    uint8_t *base;
    struct loan loans[T466_SLOTS];
    uint64_t serial;
    bool small, answered;
};

struct image {
    uint8_t *storage;
    struct t466_offer held;
};

struct t466_reader {
    struct t466_layout layout;
    const uint8_t *base;
    t466_notice notice;
    void *context;
    bool direct, supersede;
    struct t466_offer pending[T466_SLOTS];
    size_t waiting;
    struct t466_damage carry;
    struct image images[T466_IMAGES];
    uint64_t last_serial, latest[T466_SLOTS];
    bool busy[T466_SLOTS];
    struct t466_counts counts;
};

int t466_layout_init(struct t466_layout *out, uint32_t width, uint32_t height) {
    /* This fixed set bounds all products even on a 32-bit host. */
    if (!out || !((width == 1920 && height == 1080) ||
                  (width == 2560 && height == 1440) ||
                  (width == 3840 && height == 2160))) return T466_INVALID;
    size_t bytes = (size_t)width * height * 4;
    size_t stride = T466_HEADER + (bytes + T466_HEADER - 1) / T466_HEADER * T466_HEADER;
    *out = (struct t466_layout){width, height, bytes, stride, T466_SLOTS * stride};
    return T466_OK;
}

static bool fits(const struct t466_layout *l, const void *base, size_t length) {
    struct t466_layout wanted;
    const uint16_t little = 1;
    return l && base && *(const uint8_t *)&little == 1 &&
           (uintptr_t)base % _Alignof(generation_word) == 0 &&
           t466_layout_init(&wanted, l->width, l->height) == T466_OK &&
           l->image_bytes == wanted.image_bytes && l->slot_stride == wanted.slot_stride &&
           l->source_bytes == wanted.source_bytes && length >= wanted.source_bytes;
}

static bool same(const struct t466_offer *a, const struct t466_offer *b) {
    return a->serial && a->serial == b->serial && a->slot == b->slot &&
           a->generation == b->generation;
}

struct t466_producer *t466_producer_new(const struct t466_layout *l, void *mapping,
                                        size_t length, int workload) {
    if (!fits(l, mapping, length) || (workload != T466_FULL && workload != T466_SMALL))
        return NULL;
    struct t466_producer *p = calloc(1, sizeof *p);
    if (!p) return NULL;
    p->base = mapping;
    p->layout = *l;
    p->small = workload == T466_SMALL;
    for (unsigned i = 0; i < T466_SLOTS; ++i) {
        uint8_t *slot = p->base + i * l->slot_stride;
        atomic_init((generation_word *)(void *)slot, 0);
        if (p->small) fill_pixels(slot + T466_HEADER, l->image_bytes, 0);
    }
    return p;
}

void t466_producer_free(struct t466_producer *p) { free(p); }

static unsigned available(const struct t466_producer *p) {
    for (unsigned i = 0; i < T466_SLOTS; ++i)
        if (!p->loans[i].offer.serial) return i;
    return T466_SLOTS;
}

int t466_can_produce(const struct t466_producer *p) {
    return p && available(p) < T466_SLOTS;
}

int t466_produce(struct t466_producer *p, struct t466_offer *out) {
    if (!p || !out) return T466_INVALID;
    unsigned i = available(p);
    if (i == T466_SLOTS) return T466_AGAIN;
    struct loan *loan = &p->loans[i];
    if (loan->offer.generation > UINT64_MAX - 2 || p->serial == UINT64_MAX)
        return T466_INVALID;
    uint64_t serial = ++p->serial;
    uint64_t generation = loan->offer.generation + 2;
    uint8_t *slot = p->base + i * p->layout.slot_stride;
    generation_word *word = (generation_word *)(void *)slot;
    uint8_t *pixels = slot + T466_HEADER;
    struct t466_damage damage = {0, 0, p->layout.width, p->layout.height};
    atomic_store_explicit(word, generation - 1, memory_order_seq_cst);
    if (p->small) {
        for (size_t y = 0; y < 64; ++y)
            fill_pixels(pixels + y * p->layout.width * 4, 64 * 4, serial);
        if (p->answered) damage = (struct t466_damage){0, 0, 64, 64};
    } else {
        fill_pixels(pixels, p->layout.image_bytes, serial);
    }
    atomic_store_explicit(word, generation, memory_order_release);
    loan->offer = (struct t466_offer){serial, generation, i, damage};
    loan->settled = false;
    *out = loan->offer;
    return T466_OK;
}

int t466_notify(struct t466_producer *p, int kind, const struct t466_offer *o) {
    if (!p || !o || o->slot >= T466_SLOTS) return T466_INVALID;
    struct loan *loan = &p->loans[o->slot];
    if (!same(&loan->offer, o)) return T466_INVALID;
    if (kind == T466_RELEASED && loan->settled) {
        loan->offer.serial = 0; /* Retain the slot generation across reuse. */
    } else if (!loan->settled &&
               (kind == T466_ACCEPTED || kind == T466_REFUSED || kind == T466_SUPERSEDED)) {
        loan->settled = true;
        if (kind == T466_ACCEPTED) p->answered = true;
    } else {
        return T466_INVALID;
    }
    return T466_OK;
}

void t466_reader_free(struct t466_reader *r) {
    if (!r) return;
    for (unsigned j = 0; j < T466_IMAGES; ++j) free(r->images[j].storage);
    free(r);
}

struct t466_reader *t466_reader_new(const struct t466_layout *l, const void *mapping,
                                   size_t length, int path, int supersede,
                                   t466_notice notice, void *context) {
    if (!fits(l, mapping, length) || !notice || (path != T466_SNAPSHOT && path != T466_DIRECT) ||
        (supersede != 0 && supersede != 1)) return NULL;
    struct t466_reader *r = calloc(1, sizeof *r);
    if (!r) return NULL;
    r->layout = *l;
    r->base = mapping;
    r->direct = path == T466_DIRECT;
    r->supersede = supersede;
    r->notice = notice;
    r->context = context;
    if (!r->direct) {
        for (unsigned j = 0; j < T466_IMAGES; ++j) {
            volatile uint8_t *s = r->images[j].storage = malloc(l->image_bytes);
            if (!s) {
                t466_reader_free(r);
                return NULL;
            }
            /* Fault in storage once, outside the steady-state loop. */
            for (size_t offset = 0; offset < l->image_bytes; offset += 4096) s[offset] = 0;
            s[l->image_bytes - 1] = 0;
        }
    }
    return r;
}

static bool inside(const struct t466_layout *l, struct t466_damage d) {
    return d.x <= l->width && d.width <= l->width - d.x &&
           d.y <= l->height && d.height <= l->height - d.y;
}

static struct t466_damage cover(struct t466_damage a, struct t466_damage b) {
    if (!a.width || !a.height) return b;
    if (!b.width || !b.height) return a;
    uint32_t x = a.x < b.x ? a.x : b.x, y = a.y < b.y ? a.y : b.y;
    uint32_t right = a.x + a.width, bottom = a.y + a.height;
    if (right < b.x + b.width) right = b.x + b.width;
    if (bottom < b.y + b.height) bottom = b.y + b.height;
    return (struct t466_damage){x, y, right - x, bottom - y};
}

static void release(struct t466_reader *r, const struct t466_offer *o) {
    r->busy[o->slot] = false;
    --r->counts.live_slots;
    ++r->counts.released;
    r->notice(r->context, T466_RELEASED, o);
}

int t466_submit(struct t466_reader *r, const struct t466_offer *offer) {
    if (!r || !offer) return T466_INVALID;
    struct t466_offer next = *offer;
    uint32_t i = next.slot;
    if (i >= T466_SLOTS || !next.serial || next.serial <= r->last_serial ||
        !next.generation || (next.generation & 1) || next.generation <= r->latest[i] ||
        !inside(&r->layout, next.damage) ||
        (!r->counts.read && (next.damage.width != r->layout.width ||
                             next.damage.height != r->layout.height))) return T466_INVALID;
    if (r->busy[i] || r->waiting == T466_SLOTS) return T466_AGAIN;
    r->last_serial = next.serial;
    r->latest[i] = next.generation;
    r->busy[i] = true;
    ++r->counts.offers;
    if (++r->counts.live_slots > r->counts.peak_slots)
        r->counts.peak_slots = r->counts.live_slots;

    /* Keep the first unanswered frame at the head. Only a waiting tail
       can be superseded. Attach its damage to its successor, never its predecessor. */
    size_t protected = r->counts.read == 0 ? 1 : 0;
    if (r->supersede && r->waiting > protected) {
        struct t466_offer old = r->pending[--r->waiting];
        next.damage = cover(old.damage, next.damage);
        ++r->counts.superseded;
        r->notice(r->context, T466_SUPERSEDED, &old);
        release(r, &old);
    }
    r->pending[r->waiting++] = next;
    return T466_OK;
}

static struct t466_offer pop(struct t466_reader *r) {
    struct t466_offer o = r->pending[0];
    --r->waiting;
    memmove(r->pending, r->pending + 1, r->waiting * sizeof o);
    return o;
}

static void refuse(struct t466_reader *r, const struct t466_offer *o) {
    r->carry = cover(r->carry, o->damage);
    ++r->counts.refused;
    r->notice(r->context, T466_REFUSED, o);
    release(r, o);
}

int t466_acquire(struct t466_reader *r, struct t466_frame *out) {
    if (!r || !out) return T466_INVALID;
    if (!r->waiting || r->counts.readers == T466_IMAGES) return T466_AGAIN;
    struct image *image = &r->images[r->images[0].held.serial ? 1 : 0];
    struct t466_offer o = pop(r);
    const uint8_t *slot = r->base + o.slot * r->layout.slot_stride;
    const generation_word *g = (const generation_word *)(const void *)slot;
    if (atomic_load_explicit(g, memory_order_acquire) != o.generation) {
        refuse(r, &o);
        return T466_CHANGED;
    }
    const uint8_t *pixels = slot + T466_HEADER;
    size_t bytes = r->layout.image_bytes;
    if (!r->direct) {
        for (size_t pos = 0; pos < bytes; ) {
            size_t n = bytes - pos;
            if (n > 1048576) n = 1048576;
            memcpy(image->storage + pos, pixels + pos, n);
            pos += n;
        }
        r->counts.bytes_copied += bytes;
        atomic_thread_fence(memory_order_acquire);
        if (atomic_load_explicit(g, memory_order_relaxed) != o.generation) {
            refuse(r, &o);
            return T466_CHANGED;
        }
        pixels = image->storage;
    }
    o.damage = cover(r->carry, o.damage);
    r->carry = (struct t466_damage){0};
    image->held = o;
    ++r->counts.read;
    ++r->counts.readers;
    *out = (struct t466_frame){pixels, bytes, r->direct ? 0 : bytes, o};
    r->notice(r->context, T466_ACCEPTED, &o);
    if (!r->direct) release(r, &o);
    return T466_OK;
}

int t466_reader_done(struct t466_reader *r, const struct t466_offer *o) {
    if (!r || !o) return T466_INVALID;
    for (unsigned j = 0; j < T466_IMAGES; ++j) {
        struct t466_offer *held = &r->images[j].held;
        if (same(held, o)) {
            if (r->direct) release(r, held);
            held->serial = 0;
            --r->counts.readers;
            return T466_OK;
        }
    }
    return T466_INVALID;
}

void t466_cancel_pending(struct t466_reader *r) {
    if (!r) return;
    while (r->waiting) {
        struct t466_offer o = pop(r);
        refuse(r, &o);
    }
}

void t466_get_counts(const struct t466_reader *r, struct t466_counts *out) {
    *out = r->counts;
}
