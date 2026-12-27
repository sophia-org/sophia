#include "producer.h"
#include "storage.h"
#include <string.h>
#include <unistd.h>

enum { EMPTY, CHANNEL, REQUEST, GRANTED, MAPPED, READY };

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

static int request_ring(int maximum, struct sm_px_producer *p, const void *ready, size_t n,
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
    if (maximum)
        bytes = c[PX_MAX_SLOT_BYTES];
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
    return request_ring(0, p, ready, n, config, request, slots, out);
}

int sm_px_request_max(struct sm_px_producer *p, const void *ready, size_t n,
                      struct sm_px_configure config, uint64_t request, uint32_t slots,
                      unsigned char out[96])
{
    return request_ring(1, p, ready, n, config, request, slots, out);
}

int sm_px_reconfigure(struct sm_px_producer *p, struct sm_px_configure config)
{
    if (!p || p->phase != READY)
        return SOPHIA_SM_INVALID;
    if (config.window != p->window || config.serial <= p->configure)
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
    if (!epochs(p, v) || !epochs(p, b) || v[PX_REQUEST_NUMBER] != p->request || v[PX_REUSED] ||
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

int sm_px_ready(struct sm_px_producer *p, const void *data, size_t n)
{
    struct sm_px_record r;
    if (!p || p->phase != MAPPED ||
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

static int draw(struct sm_px_producer *p, uint32_t slot, uint64_t frame, struct sm_px_view view,
               sm_px_fill fill, void *context, unsigned char offer[80])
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
    r.value[PX_RING] = p->ring;
    r.value[PX_SLOT] = slot;
    r.value[PX_SLOT_GENERATION] = s->generation + 2;
    unsigned char bytes[80];
    if (sm_px_encode(PX_APP, PX_FRAMES, &r, bytes, 80) != 80)
        return SOPHIA_SM_INVALID;
    s->generation += 2;
    __atomic_store_n(view.word, little(s->generation - 1), __ATOMIC_RELAXED);
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
    if (!fill(context, view.pixels, (size_t)p->width * p->height * 4))
        return SOPHIA_SM_CHANGED;
    __atomic_store_n(view.word, little(s->generation), __ATOMIC_RELEASE);
    s->frame = p->last_frame = frame;
    memcpy(offer, bytes, 80);
    return SOPHIA_SM_OK;
}

int sm_px_draw(struct sm_px_producer *p, uint32_t slot, uint64_t frame, struct sm_px_view view,
               sm_px_fill fill, void *context, unsigned char offer[80])
{
    if (p && p->mapping)
        return SOPHIA_SM_INVALID;
    return draw(p, slot, frame, view, fill, context, offer);
}

int sm_px_draw_mapped(struct sm_px_producer *p, uint32_t slot, uint64_t frame, sm_px_fill fill,
                      void *context, unsigned char offer[80])
{
    if (!p || !p->mapping || p->phase != READY || slot >= p->slots)
        return SOPHIA_SM_INVALID;
    size_t at = slot * p->extent;
    unsigned char *header = p->mapping + at;
    struct sm_px_view view = {at, (uint64_t *)(void *)header, header + 4096, p->capacity};
    return draw(p, slot, frame, view, fill, context, offer);
}

int sm_px_receipt(struct sm_px_producer *p, const void *data, size_t n, struct sm_px_record *out)
{
    struct sm_px_record r;
    if (!p || !out || p->phase != READY || !sm_px_decode(PX_APP, PX_FRAMES, data, n, &r))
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
