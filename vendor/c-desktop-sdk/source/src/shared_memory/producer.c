#include "producer.h"
#include "storage.h"
#include <string.h>
#include <unistd.h>

enum { EMPTY, CHANNEL, REQUEST, GRANTED, MAPPED, READY, REFUSED, STOPPED, RETURNING,
       RECEIPTS, KEPT, CLAIM, CLAIM_GRANTED };

static uint64_t little(uint64_t value)
{
    unsigned char bytes[8];
    for (unsigned i = 0; i < 8; ++i)
        bytes[i] = (unsigned char)(value >> (8 * i));
    memcpy(&value, bytes, sizeof value);
    return value;
}

static int epochs(const struct sm_px_producer *p, const uint64_t *v)
{
    const uint64_t *c = p->channel.value;
    return c[PX_CONNECTION] == v[PX_CONNECTION] && c[PX_GRANT] == v[PX_GRANT] &&
           c[PX_CHANNEL] == v[PX_CHANNEL];
}

static void identity(const struct sm_px_producer *p, uint64_t *v)
{
    v[PX_CONNECTION] = p->channel.value[PX_CONNECTION];
    v[PX_GRANT] = p->channel.value[PX_GRANT];
    v[PX_CHANNEL] = p->channel.value[PX_CHANNEL];
    v[PX_RING] = p->ring;
    v[PX_RING_GENERATION] = p->ring_generation;
}

static int settings(struct sm_px_producer *p, enum sm_px_version version, const void *data,
                    size_t n, unsigned char hello[40])
{
    struct sm_px_record c;
    if (!p || !hello || p->phase != EMPTY ||
        !sm_px_decode_version(version, PX_APP, PX_CHANNEL_FILE, data, n, &c) ||
        c.kind != PX_CHANNEL_SETTINGS)
        return SOPHIA_SM_INVALID;
    const uint64_t connection = little(c.value[PX_CONNECTION]),
                   channel = little(c.value[PX_CHANNEL]);
    memset(hello, 0, 40);
    hello[0] = 40;
    hello[4] = (unsigned char)version;
    hello[6] = 1;
    hello[8] = 3;
    memcpy(hello + 16, &connection, 8);
    memcpy(hello + 24, &channel, 8);
    p->version = version;
    p->channel = c;
    p->phase = CHANNEL;
    return SOPHIA_SM_OK;
}

int sm_px_settings(struct sm_px_producer *p, const void *data, size_t n, unsigned char hello[40])
{
    return settings(p, PX_V1, data, n, hello);
}

int sm_px_accept_stall_and_session_loss_v2(struct sm_px_producer *p, const void *data,
                                           size_t n, unsigned char hello[40])
{
    return settings(p, PX_V2, data, n, hello);
}

static uint64_t side(uint32_t logical, uint32_t scale)
{
    uint64_t n = ((uint64_t)logical * scale + 60) / 120;
    return n ? n : 1;
}

enum sizing { EXACT, GROWTH, MAXIMUM };

static int request_ring(enum sizing mode, struct sm_px_producer *p, const void *ready, size_t n,
                         struct sm_px_configure config, uint64_t request, uint32_t slots,
                         unsigned char out[96])
{
    struct sm_px_record r, q = {.kind = PX_REQUEST};
    if (!p || !out || p->phase != CHANNEL || !config.serial || !config.scale || !config.width ||
        !config.height || !sm_px_decode(PX_APP, PX_CHANNEL_FILE, ready, n, &r) ||
        r.kind != PX_CHANNEL_READY)
        return SOPHIA_SM_INVALID;
    const uint64_t *c = p->channel.value;
    if (r.value[PX_CHANNEL] != c[PX_CHANNEL] || r.value[PX_SERIAL] <= c[PX_SERIAL])
        return SOPHIA_SM_STALE;
    uint64_t w = side(config.width, config.scale), h = side(config.height, config.scale);
    size_t bytes = sm_px_image_bytes(c[PX_MAX_SLOT_BYTES], w, h);
    if (!bytes || w > c[PX_MAX_WIDTH] || h > c[PX_MAX_HEIGHT])
        return SOPHIA_SM_INVALID;
    if (mode == MAXIMUM) {
        bytes = c[PX_MAX_SLOT_BYTES];
    } else if (mode == GROWTH) {
        /* The checked application ceiling keeps the extent at or below 32 MiB.
         * Charge rounding belongs to Session, never to RingRequest. */
        size_t extent = 1u << 20;
        while (extent - SM_PX_HEADER_BYTES < bytes)
            extent *= 2;
        bytes = extent - SM_PX_HEADER_BYTES;
        if (bytes > c[PX_MAX_SLOT_BYTES])
            bytes = c[PX_MAX_SLOT_BYTES];
    }
    identity(p, q.value);
    q.value[PX_REQUEST_NUMBER] = request;
    q.value[PX_TARGET] = config.window;
    q.value[PX_SLOTS] = slots;
    q.value[PX_CAPACITY] = bytes;
    q.value[PX_FORMAT] = 1;
    if (sm_px_encode_version(p->version, PX_APP, PX_CONTROL, &q, out, 96) != 96)
        return SOPHIA_SM_INVALID;
    p->request = request;
    p->configure = config.serial;
    p->window = config.window;
    p->width = (uint32_t)w;
    p->height = (uint32_t)h;
    p->capacity = bytes;
    p->slots = slots < c[PX_MAX_SLOTS] ? slots : (uint32_t)c[PX_MAX_SLOTS];
    p->phase = REQUEST;
    return SOPHIA_SM_OK;
}

int sm_px_request(struct sm_px_producer *p, const void *ready, size_t n,
                  struct sm_px_configure config, uint64_t request, uint32_t slots,
                  unsigned char out[96])
{
    return request_ring(EXACT, p, ready, n, config, request, slots, out);
}

int sm_px_request_growth(struct sm_px_producer *p, const void *ready, size_t n,
                         struct sm_px_configure config, uint64_t request, uint32_t slots,
                         unsigned char out[96])
{
    return request_ring(GROWTH, p, ready, n, config, request, slots, out);
}

int sm_px_request_max(struct sm_px_producer *p, const void *ready, size_t n,
                      struct sm_px_configure config, uint64_t request, uint32_t slots,
                      unsigned char out[96])
{
    return request_ring(MAXIMUM, p, ready, n, config, request, slots, out);
}

int sm_px_retry_exact(struct sm_px_producer *p, const void *reply, size_t n,
                      uint64_t next, int *retry, unsigned char out[96])
{
    struct sm_px_record r, q = {.kind = PX_REQUEST};
    if (!p || p->phase != REQUEST || !retry || !out ||
        !sm_px_decode_version(p->version, PX_APP, PX_EVENT, reply, n, &r) ||
        r.kind != PX_REFUSED)
        return SOPHIA_SM_INVALID;
    const uint64_t *v = r.value;
    if (!epochs(p, v) || v[PX_REQUEST_NUMBER] != p->request || v[PX_RING] ||
        v[PX_SEQUENCE] <= p->sequence)
        return SOPHIA_SM_STALE;
    size_t exact = sm_px_image_bytes(p->capacity, p->width, p->height);
    if (!exact)
        return SOPHIA_SM_INVALID;
    if (v[PX_REASON] > 2 || (p->slots == 2 && exact == p->capacity)) {
        p->phase = REFUSED;
        p->sequence = v[PX_SEQUENCE];
        *retry = 0;
        return SOPHIA_SM_OK;
    }
    if (p->request == UINT64_MAX)
        return SOPHIA_SM_EXHAUSTED;
    if (next <= p->request)
        return SOPHIA_SM_STALE;
    identity(p, q.value);
    q.value[PX_REQUEST_NUMBER] = next;
    q.value[PX_TARGET] = p->window;
    q.value[PX_SLOTS] = 2;
    q.value[PX_CAPACITY] = exact;
    q.value[PX_FORMAT] = 1;
    if (sm_px_encode_version(p->version, PX_APP, PX_CONTROL, &q, out, 96) != 96)
        return SOPHIA_SM_INVALID;
    p->request = next;
    p->slots = 2;
    p->capacity = exact;
    p->sequence = v[PX_SEQUENCE];
    *retry = 1;
    return SOPHIA_SM_OK;
}


int sm_px_reconfigure(struct sm_px_producer *p, struct sm_px_configure config)
{
    if (!p || p->phase != READY)
        return SOPHIA_SM_INVALID;
    if (config.window != p->window || config.serial <= p->configure ||
        config.serial <= p->configure_floor)
        return SOPHIA_SM_STALE;
    if (!config.width || !config.height || !config.scale)
        return SOPHIA_SM_INVALID;
    uint64_t w = side(config.width, config.scale), h = side(config.height, config.scale);
    const uint64_t *c = p->channel.value;
    if (w > c[PX_MAX_WIDTH] || h > c[PX_MAX_HEIGHT] || !sm_px_image_bytes(p->capacity, w, h))
        return SOPHIA_SM_INVALID;
    p->width = (uint32_t)w;
    p->height = (uint32_t)h;
    p->configure = config.serial;
    p->patch_slot_plus_one = 0;
    return SOPHIA_SM_OK;
}

int sm_px_resume_answered(struct sm_px_producer *p)
{
    if (!p || p->phase != READY || !p->answered)
        return SOPHIA_SM_STALE;
    for (unsigned i = 0; i < p->slots; ++i)
        if (p->slot[i].frame)
            return SOPHIA_SM_BUSY;
    if (p->configure != p->answered) {
        p->configure_floor = p->configure;
        p->configure = p->answered;
        p->width = p->answered_width;
        p->height = p->answered_height;
        p->patch_slot_plus_one = 0;
    }
    return SOPHIA_SM_OK;
}

int sm_px_bind(struct sm_px_producer *p, const void *grant, size_t gn, const void *source,
               size_t sn)
{
    struct sm_px_record g, s;
    if (!p || p->phase != REQUEST ||
        !sm_px_decode_version(p->version, PX_APP, PX_EVENT, grant, gn, &g) ||
        g.kind != PX_GRANTED ||
        !sm_px_decode_version(p->version, PX_APP, PX_SOURCE, source, sn, &s) ||
        s.kind != PX_RING_SOURCE)
        return SOPHIA_SM_INVALID;
    const uint64_t *v = g.value, *b = s.value;
    if (p->version == PX_V2 &&
        !sm_px_meets_minimum(v[PX_GUARANTEES], SM_PX_COOPERATIVE_MINIMUM))
        return SOPHIA_SM_INVALID;
    if (!epochs(p, v) || !epochs(p, b) || v[PX_REQUEST_NUMBER] != p->request ||
        v[PX_SEQUENCE] <= p->sequence || v[PX_REUSED] ||
        v[PX_SLOTS] != p->slots || v[PX_CAPACITY] != p->capacity || v[PX_FORMAT] != 1 ||
        b[PX_SLOTS] != p->slots || b[PX_CAPACITY] != p->capacity || v[PX_RING] != b[PX_RING] ||
        v[PX_RING_GENERATION] != b[PX_RING_GENERATION])
        return SOPHIA_SM_STALE;
    p->source_bytes = sm_px_layout(PX_APP, p->slots, p->capacity, &p->extent);
    if (!p->source_bytes)
        return SOPHIA_SM_INVALID;
    p->guarantees = v[PX_GUARANTEES];
    p->ring = v[PX_RING];
    p->ring_generation = v[PX_RING_GENERATION];
    p->sequence = v[PX_SEQUENCE];
    p->phase = GRANTED;
    return SOPHIA_SM_OK;
}

int sm_px_mapped(struct sm_px_producer *p, size_t bytes, unsigned char out[56])
{
    if (!p || !out || p->phase != GRANTED || bytes != p->source_bytes)
        return SOPHIA_SM_INVALID;
    struct sm_px_record r = {.kind = PX_MAPPED};
    identity(p, r.value);
    if (sm_px_encode_version(p->version, PX_APP, PX_CONTROL, &r, out, 56) != 56)
        return SOPHIA_SM_INVALID;
    p->phase = MAPPED;
    return SOPHIA_SM_OK;
}

void sm_px_drop(struct sm_px_producer *p)
{
    if (!p)
        return;
    if (p->mapping) {
        struct sm_storage map = {p->mapping, p->source_bytes, p->source_bytes, -1};
        sophia_sm_storage_close(&map);
    }
    memset(p, 0, sizeof *p);
}

int sm_px_bind_fd(struct sm_px_producer *p, const void *grant, size_t gn, const void *source,
                  size_t sn, int fd, unsigned char out[56])
{
    if (fd < 0)
        return SOPHIA_SM_INVALID;
    int rc = out ? sm_px_bind(p, grant, gn, source, sn) : SOPHIA_SM_INVALID;
    if (rc) {
        close(fd);
        return rc;
    }
#ifdef __linux__
    rc = sophia_sm_storage_session_writer(fd, p->source_bytes, &p->mapping);
#else
    rc = SOPHIA_SM_UNSUPPORTED;
#endif
    if (close(fd) && !rc)
        rc = SOPHIA_SM_SYSTEM;
    if (!rc)
        rc = sm_px_mapped(p, p->source_bytes, out);
    if (rc)
        sm_px_drop(p);
    return rc;
}

static int ready(struct sm_px_producer *p, const void *data, size_t n, unsigned expected)
{
    struct sm_px_record r;
    if (!p || p->phase != expected ||
        !sm_px_decode_version(p->version, PX_APP, PX_EVENT, data, n, &r) ||
        r.kind != PX_READY)
        return SOPHIA_SM_INVALID;
    const uint64_t *v = r.value;
    if (!epochs(p, v) || v[PX_RING] != p->ring || v[PX_RING_GENERATION] != p->ring_generation ||
        v[PX_REQUEST_NUMBER] != p->request || v[PX_SEQUENCE] <= p->sequence)
        return SOPHIA_SM_STALE;
    p->sequence = v[PX_SEQUENCE];
    p->phase = READY;
    return SOPHIA_SM_OK;
}

int sm_px_ready(struct sm_px_producer *p, const void *data, size_t n)
{
    return ready(p, data, n, MAPPED);
}

int sm_px_not_admitted(struct sm_px_producer *p, uint32_t slot, uint64_t frame)
{
    if (!p || p->phase != READY || slot >= p->slots)
        return SOPHIA_SM_INVALID;
    if (!frame || p->slot[slot].frame != frame || p->last_frame != frame || p->slot[slot].result)
        return SOPHIA_SM_STALE;
    p->slot[slot].frame = 0;
    return SOPHIA_SM_OK;
}

int sm_px_free(const struct sm_px_producer *p, uint32_t slot)
{
    return p && p->phase == READY && slot < p->slots && !p->slot[slot].frame;
}

uint64_t sm_px_patch_base(const struct sm_px_producer *p, uint32_t slot)
{
    return sm_px_free(p, slot) && p->patch_slot_plus_one == slot + 1 ? p->last_frame : 0;
}

static int draw(struct sm_px_producer *p, uint32_t slot, uint64_t frame, struct sm_px_view view,
                const struct sm_px_rect *damage, sm_px_fill fill, void *context,
                unsigned char offer[80])
{
    if (!p || !fill || !offer || p->phase != READY || slot >= p->slots || frame <= p->last_frame ||
        !view.word || (uintptr_t)view.word % 8 || !view.pixels || view.offset != p->extent * slot ||
        view.length != p->capacity)
        return SOPHIA_SM_INVALID;
    if (!sm_px_free(p, slot))
        return SOPHIA_SM_BUSY;
    struct sm_px_slot *s = &p->slot[slot];
    if (s->generation > UINT64_MAX - 2)
        return SOPHIA_SM_EXHAUSTED;
    if (!__atomic_always_lock_free(8, 0))
        return SOPHIA_SM_UNSUPPORTED;
    struct sm_px_record r = {.kind = PX_FRAME_OFFER};
    r.value[PX_SERIAL] = frame;
    r.value[PX_CONFIGURE] = p->configure;
    r.value[PX_WIDTH] = r.value[PX_DAMAGE_WIDTH] = p->width;
    r.value[PX_HEIGHT] = r.value[PX_DAMAGE_HEIGHT] = p->height;
    if (damage) {
        r.value[PX_X] = damage->x;
        r.value[PX_Y] = damage->y;
        r.value[PX_DAMAGE_WIDTH] = damage->width;
        r.value[PX_DAMAGE_HEIGHT] = damage->height;
        if (!sm_px_damage(&r, p->configure != p->answered))
            return SOPHIA_SM_INVALID;
    }
    r.value[PX_RING] = p->ring;
    r.value[PX_SLOT] = slot;
    r.value[PX_SLOT_GENERATION] = s->generation + 2;
    unsigned char bytes[80];
    if (sm_px_encode(PX_APP, PX_FRAMES, &r, bytes, 80) != 80)
        return SOPHIA_SM_INVALID;
    p->started = 1;
    p->patch_slot_plus_one = 0;
    s->generation += 2;
    __atomic_store_n(view.word, little(s->generation - 1), __ATOMIC_RELAXED);
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
    if (!fill(context, view.pixels, (size_t)p->width * p->height * 4))
        return SOPHIA_SM_CHANGED;
    __atomic_store_n(view.word, little(s->generation), __ATOMIC_RELEASE);
    s->configure = p->configure;
    s->width = p->width;
    s->height = p->height;
    s->frame = p->last_frame = frame;
    memcpy(offer, bytes, 80);
    return SOPHIA_SM_OK;
}

int sm_px_draw(struct sm_px_producer *p, uint32_t slot, uint64_t frame, struct sm_px_view view,
               sm_px_fill fill, void *context, unsigned char offer[80])
{
    if (p && p->mapping)
        return SOPHIA_SM_INVALID;
    return draw(p, slot, frame, view, NULL, fill, context, offer);
}

int sm_px_draw_with_damage(struct sm_px_producer *p, uint32_t slot, uint64_t frame,
                           struct sm_px_view view, struct sm_px_rect damage, sm_px_fill fill,
                           void *context, unsigned char offer[80])
{
    if (p && p->mapping)
        return SOPHIA_SM_INVALID;
    return draw(p, slot, frame, view, &damage, fill, context, offer);
}

static int draw_mapped(struct sm_px_producer *p, uint32_t slot, uint64_t frame,
                       const struct sm_px_rect *damage, sm_px_fill fill, void *context,
                       unsigned char offer[80])
{
    if (!p || !p->mapping || p->phase != READY || slot >= p->slots)
        return SOPHIA_SM_INVALID;
    size_t at = slot * p->extent;
    unsigned char *header = p->mapping + at;
    struct sm_px_view view = {at, (uint64_t *)(void *)header, header + SM_PX_HEADER_BYTES, p->capacity};
    return draw(p, slot, frame, view, damage, fill, context, offer);
}

int sm_px_draw_mapped(struct sm_px_producer *p, uint32_t slot, uint64_t frame, sm_px_fill fill,
                      void *context, unsigned char offer[80])
{
    return draw_mapped(p, slot, frame, NULL, fill, context, offer);
}

int sm_px_draw_mapped_with_damage(struct sm_px_producer *p, uint32_t slot, uint64_t frame,
                                  struct sm_px_rect damage, sm_px_fill fill, void *context,
                                  unsigned char offer[80])
{
    return draw_mapped(p, slot, frame, &damage, fill, context, offer);
}

int sm_px_receipt(struct sm_px_producer *p, const void *data, size_t n, struct sm_px_record *out)
{
    struct sm_px_record r;
    if (!p || !out || (p->phase != READY && p->phase != STOPPED &&
                        p->phase != RETURNING && p->phase != RECEIPTS) ||
        !sm_px_decode(PX_APP, PX_FRAMES, data, n, &r))
        return SOPHIA_SM_INVALID;
    const uint64_t *v = r.value;
    if (v[PX_SERIAL] <= p->last_serial)
        return SOPHIA_SM_STALE;
    unsigned i = 0;
    if (r.kind == PX_OUTCOME) {
        while (i < p->slots && p->slot[i].frame != v[PX_FRAME])
            i++;
        if (i == p->slots || p->slot[i].result)
            return SOPHIA_SM_STALE;
        p->slot[i].result = v[PX_RESULT];
        if (v[PX_RESULT] == 4) {
            p->answered = p->slot[i].configure;
            p->answered_width = p->slot[i].width;
            p->answered_height = p->slot[i].height;
        }
    } else if (r.kind == PX_RELEASED) {
        if (v[PX_RING] != p->ring || v[PX_SLOT] >= p->slots)
            return SOPHIA_SM_STALE;
        struct sm_px_slot *s = &p->slot[v[PX_SLOT]];
        if (!s->result || !s->frame || s->generation != v[PX_SLOT_GENERATION])
            return SOPHIA_SM_STALE;
        if (s->result == 4) {
            while (i < p->slots + 2 && p->pending[i])
                i++;
            if (i == p->slots + 2)
                return SOPHIA_SM_BUSY;
            p->pending[i] = s->frame;
            if (s->configure == p->configure && s->frame == p->last_frame) {
                p->patch_slot_plus_one = (unsigned)v[PX_SLOT] + 1;
                for (unsigned j = 0; j < p->slots; ++j)
                    if (&p->slot[j] != s && p->slot[j].frame)
                        p->patch_slot_plus_one = 0;
            }
        }
        s->frame = 0;
        s->result = 0;
    } else if (r.kind == PX_PRESENTED) {
        while (i < p->slots + 2 && p->pending[i] != v[PX_FRAME])
            i++;
        if (i == p->slots + 2)
            return SOPHIA_SM_STALE;
        p->pending[i] = 0;
    } else
        return SOPHIA_SM_STALE;
    p->last_serial = v[PX_SERIAL];
    *out = r;
    return SOPHIA_SM_OK;
}

/* Two ring identities share the frame stream, never a slot namespace. */
static int pair(const struct sm_px_producer *a, const struct sm_px_producer *b)
{
    return a && b && a->window == b->window && a->version == b->version &&
           epochs(a, b->channel.value) && a->request < b->request && a->ring != b->ring &&
           a->ring_generation != b->ring_generation;
}

int sm_px_replace(struct sm_px_producer *a, struct sm_px_producer *b)
{
    /* A reused source may carry an older floor for this same window. */
    if (!pair(a, b) || a->phase != READY || b->phase != READY || b->started ||
        b->last_frame > a->last_frame || b->last_serial > a->last_serial ||
        b->sequence <= a->sequence)
        return SOPHIA_SM_STALE;
    a->phase = STOPPED;
    a->sequence = b->sequence;
    b->started = 1;
    b->last_frame = a->last_frame;
    b->last_serial = a->last_serial;
    return SOPHIA_SM_OK;
}

int sm_px_receipt_pair(struct sm_px_producer *a, struct sm_px_producer *b,
                       const void *data, size_t n, struct sm_px_record *out)
{
    if (!pair(a, b) || a->last_serial != b->last_serial ||
        (a->phase != STOPPED && a->phase != RETURNING && a->phase != RECEIPTS))
        return SOPHIA_SM_STALE;
    /* The two frame ranges are disjoint. A rejected lookup never spends
     * the shared serial. A full presentation queue is a real error. */
    int rc = sm_px_receipt(b, data, n, out);
    if (rc == SOPHIA_SM_STALE)
        rc = sm_px_receipt(a, data, n, out);
    if (!rc)
        a->last_serial = b->last_serial = out->value[PX_SERIAL];
    return rc;
}

int sm_px_begin_return(struct sm_px_producer *p, unsigned char out[56])
{
    if (!p || !out || (p->phase != READY && p->phase != STOPPED))
        return SOPHIA_SM_INVALID;
    struct sm_px_record r = {.kind = PX_RETURN};
    identity(p, r.value);
    if (sm_px_encode_version(p->version, PX_APP, PX_CONTROL, &r, out, 56) != 56)
        return SOPHIA_SM_INVALID;
    p->phase = RETURNING;
    return SOPHIA_SM_OK;
}

void sm_px_drop_kept(struct sm_px_kept *k)
{
    if (k) {
        sm_px_drop(&k->source);
        sm_px_drop(&k->claim);
    }
}

int sm_px_finish_return(struct sm_px_producer *p, const void *closed, size_t n,
                        struct sm_px_kept *k)
{
    struct sm_px_record r;
    if (!p || !k || p->phase != RETURNING || k->source.phase || k->claim.phase ||
        !sm_px_decode_version(p->version, PX_APP, PX_EVENT, closed, n, &r) ||
        r.kind != PX_CLOSED)
        return SOPHIA_SM_INVALID;
    const uint64_t *v = r.value;
    if (!epochs(p, v) || v[PX_RING] != p->ring || v[PX_RING_GENERATION] != p->ring_generation ||
        v[PX_SEQUENCE] <= p->sequence || v[PX_REASON] != 1)
        return SOPHIA_SM_STALE;
    p->phase = RECEIPTS;
    p->sequence = v[PX_SEQUENCE];
    k->source = *p;
    k->source.phase = KEPT;
    p->mapping = NULL;
    return SOPHIA_SM_OK;
}

int sm_px_claim(struct sm_px_kept *k, const struct sm_px_producer *live,
                struct sm_px_configure config, uint64_t request, size_t wanted,
                unsigned char out[96])
{
    if (!k || !live || !out || k->source.phase != KEPT || !live->phase ||
        !config.serial || !config.scale || !config.width || !config.height)
        return SOPHIA_SM_INVALID;
    if (k->claim.phase)
        return SOPHIA_SM_BUSY;
    const struct sm_px_producer *s = &k->source;
    const uint64_t *c = live->channel.value;
    if (live->version != s->version || !epochs(s, c) ||
        (config.window == s->window && request <= s->request))
        return SOPHIA_SM_STALE;
    uint64_t w = side(config.width, config.scale), h = side(config.height, config.scale);
    if (s->capacity > c[PX_MAX_SLOT_BYTES] || wanted > s->capacity ||
        s->slots > c[PX_MAX_SLOTS] || w > c[PX_MAX_WIDTH] || h > c[PX_MAX_HEIGHT] ||
        !sm_px_image_bytes(wanted, w, h))
        return SOPHIA_SM_INVALID;
    for (unsigned i = 0; i < s->slots; ++i)
        if (s->slot[i].generation > UINT64_MAX - 2)
            return SOPHIA_SM_EXHAUSTED;
    struct sm_px_record r = {.kind = PX_REQUEST};
    r.value[PX_CONNECTION] = c[PX_CONNECTION];
    r.value[PX_GRANT] = c[PX_GRANT];
    r.value[PX_CHANNEL] = c[PX_CHANNEL];
    r.value[PX_REQUEST_NUMBER] = request;
    r.value[PX_TARGET] = config.window;
    r.value[PX_SLOTS] = s->slots;
    r.value[PX_CAPACITY] = wanted;
    r.value[PX_FORMAT] = 1;
    r.value[PX_RETURNED_RING] = s->ring;
    r.value[PX_RETURNED_GENERATION] = s->ring_generation;
    if (sm_px_encode_version(s->version, PX_APP, PX_CONTROL, &r, out, 96) != 96)
        return SOPHIA_SM_INVALID;
    struct sm_px_producer *p = &k->claim;
    p->phase = CLAIM;
    p->version = s->version;
    p->channel = live->channel;
    p->window = config.window;
    p->request = request;
    p->configure = config.serial;
    p->width = (uint32_t)w;
    p->height = (uint32_t)h;
    p->slots = s->slots;
    p->capacity = s->capacity;
    p->extent = s->extent;
    p->source_bytes = s->source_bytes;
    if (s->window == config.window) {
        p->sequence = s->sequence;
        p->last_frame = s->last_frame;
        p->last_serial = s->last_serial;
    }
    for (unsigned i = 0; i < s->slots; ++i)
        p->slot[i].generation = s->slot[i].generation;
    return SOPHIA_SM_OK;
}

int sm_px_discard_kept(const struct sm_px_kept *k, unsigned char out[56])
{
    if (!k || !out || k->source.phase != KEPT)
        return SOPHIA_SM_INVALID;
    if (k->claim.phase && k->claim.phase != CLAIM_GRANTED)
        return SOPHIA_SM_BUSY;
    const struct sm_px_producer *p = k->claim.phase ? &k->claim : &k->source;
    struct sm_px_record r = {.kind = PX_DISCARD};
    identity(p, r.value);
    return sm_px_encode_version(p->version, PX_APP, PX_CONTROL, &r, out, 56) == 56
               ? SOPHIA_SM_OK : SOPHIA_SM_INVALID;
}

int sm_px_claim_granted(struct sm_px_kept *k, const void *data, size_t n)
{
    struct sm_px_record r;
    if (!k || k->claim.phase != CLAIM ||
        !sm_px_decode_version(k->source.version, PX_APP, PX_EVENT, data, n, &r) ||
        r.kind != PX_GRANTED)
        return SOPHIA_SM_INVALID;
    struct sm_px_producer *p = &k->claim;
    const uint64_t *v = r.value;
    if (!epochs(p, v) || !v[PX_REUSED] || v[PX_REQUEST_NUMBER] != p->request ||
        v[PX_RING] == k->source.ring || v[PX_RING_GENERATION] == k->source.ring_generation ||
        v[PX_SEQUENCE] <= p->sequence || v[PX_FORMAT] != 1 || v[PX_SLOTS] != p->slots ||
        v[PX_CAPACITY] != p->capacity ||
        (p->version == PX_V2 && !sm_px_meets_minimum(v[PX_GUARANTEES], SM_PX_COOPERATIVE_MINIMUM)))
        return SOPHIA_SM_STALE;
    p->ring = v[PX_RING];
    p->ring_generation = v[PX_RING_GENERATION];
    p->sequence = v[PX_SEQUENCE];
    p->guarantees = v[PX_GUARANTEES];
    p->phase = CLAIM_GRANTED;
    return SOPHIA_SM_OK;
}

int sm_px_claim_refused(struct sm_px_kept *k, const void *data, size_t n, int *returned)
{
    struct sm_px_record r;
    if (!k || !returned || (k->claim.phase != CLAIM && k->claim.phase != CLAIM_GRANTED) ||
        !sm_px_decode_version(k->source.version, PX_APP, PX_EVENT, data, n, &r) ||
        r.kind != PX_REFUSED)
        return SOPHIA_SM_INVALID;
    struct sm_px_producer *p = &k->claim;
    const uint64_t *v = r.value;
    if (!epochs(p, v) || v[PX_REQUEST_NUMBER] != p->request || v[PX_SEQUENCE] <= p->sequence ||
        v[PX_RING] != p->ring || v[PX_RING_GENERATION] != p->ring_generation)
        return SOPHIA_SM_STALE;
    *returned = v[PX_REASON] == 3 || (p->phase == CLAIM && v[PX_REASON] < 3);
    if (*returned)
        sm_px_drop(p);
    else
        sm_px_drop_kept(k);
    return SOPHIA_SM_OK;
}

int sm_px_claim_ready(struct sm_px_kept *k, const void *data, size_t n,
                      struct sm_px_producer *next)
{
    if (!k || !next || next->phase != EMPTY || k->claim.phase != CLAIM_GRANTED)
        return SOPHIA_SM_INVALID;
    int rc = ready(&k->claim, data, n, CLAIM_GRANTED);
    if (rc)
        return rc;
    *next = k->claim;
    next->mapping = k->source.mapping;
    k->source.mapping = NULL;
    sm_px_drop_kept(k);
    return SOPHIA_SM_OK;
}
