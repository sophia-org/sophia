#include "storage.h"
#include <limits.h>
#include <stdlib.h>
#include <unistd.h>

#define HEADER 4096u
struct layout {
    size_t slots, capacity, stride;
    uint64_t epoch;
};
struct sophia_sm_ring {
    struct layout layout;
    struct sm_storage source;
    struct sophia_sm_offer active[SOPHIA_SM_MAX_SLOTS], fill;
    size_t next;
    int registered;
};
struct sophia_sm_reader {
    struct layout layout;
    struct sm_storage source;
    uint64_t seen[SOPHIA_SM_MAX_SLOTS];
};
struct sophia_sm_lease {
    size_t references, bytes;
    unsigned char data[];
};
struct sophia_sm_pool {
    size_t count, capacity;
    sophia_sm_lease *frames[SOPHIA_SM_MAX_SLOTS];
};

static int valid_size(size_t n, size_t capacity)
{
    return n && n <= capacity && n % 4 == 0;
}

size_t sophia_sm_source_size(size_t slots, size_t capacity)
{
    if (!slots || slots > SOPHIA_SM_MAX_SLOTS || !valid_size(capacity, SOPHIA_SM_MAX_BYTES))
        return 0;
    return slots * (HEADER + ((capacity + HEADER - 1) / HEADER) * HEADER);
}

static int valid_offer(struct layout layout, struct sophia_sm_offer o)
{
    return o.slot < layout.slots && valid_size(o.bytes, layout.capacity) &&
           o.generation && !(o.generation & 1);
}

int sophia_sm_ring_new(size_t slots, size_t capacity, uint64_t epoch, sophia_sm_ring **out)
{
    size_t len = sophia_sm_source_size(slots, capacity);
    sophia_sm_ring *ring;
    int status;
    if (!out || !len || !epoch)
        return SOPHIA_SM_INVALID;
    ring = calloc(1, sizeof(*ring));
    if (!ring)
        return SOPHIA_SM_SYSTEM;
    ring->layout = (struct layout){slots, capacity, len / slots, epoch};
    status = sophia_sm_storage_new(&ring->source, len, 1);
    if (status)
        free(ring);
    else
        *out = ring;
    return status;
}

void sophia_sm_ring_free(sophia_sm_ring *ring)
{
    if (ring)
        sophia_sm_storage_close(&ring->source);
    free(ring);
}

int sophia_sm_register(sophia_sm_ring *ring, sophia_sm_reader **out)
{
    sophia_sm_reader *reader;
    int status;
    if (!ring || !out)
        return SOPHIA_SM_INVALID;
    if (ring->registered || ring->fill.bytes)
        return SOPHIA_SM_BUSY;
    reader = calloc(1, sizeof(*reader));
    if (!reader)
        return SOPHIA_SM_SYSTEM;
    reader->layout = ring->layout;
    ring->registered = 1;
    status = sophia_sm_storage_view(&ring->source, &reader->source, 0);
    if (status)
        free(reader);
    else
        *out = reader;
    return status;
}

void sophia_sm_reader_free(sophia_sm_reader *reader)
{
    if (reader)
        sophia_sm_storage_close(&reader->source);
    free(reader);
}

#ifdef __linux__
int sophia_sm_reader_fd(const sophia_sm_reader *reader)
{
    return reader ? reader->source.fd : -1;
}

int sophia_sm_reader_import(int fd, size_t slots, size_t capacity, uint64_t epoch,
                            sophia_sm_reader **out)
{
    size_t len = sophia_sm_source_size(slots, capacity);
    sophia_sm_reader *reader;
    int status;
    if (!len || !epoch || !out) {
        close(fd);
        return SOPHIA_SM_INVALID;
    }
    reader = calloc(1, sizeof(*reader));
    if (!reader) {
        close(fd);
        return SOPHIA_SM_SYSTEM;
    }
    reader->layout = (struct layout){slots, capacity, len / slots, epoch};
    status = sophia_sm_storage_import(fd, len, 0, &reader->source);
    if (status)
        free(reader);
    else
        *out = reader;
    return status;
}
#elif defined(__APPLE__)
int sophia_sm_inherit_read_only(sophia_sm_reader *reader)
{
    return reader ? sophia_sm_storage_inherit(&reader->source) : SOPHIA_SM_INVALID;
}
#endif

int sophia_sm_acquire(sophia_sm_ring *ring, size_t bytes, unsigned char **data)
{
    size_t i, slot;
    uint64_t last;
    if (!ring || !data || !valid_size(bytes, ring->layout.capacity))
        return SOPHIA_SM_INVALID;
    if (ring->fill.bytes)
        return SOPHIA_SM_BUSY;
    for (i = 0; i < ring->layout.slots; ++i) {
        slot = (ring->next + i) % ring->layout.slots;
        if (ring->active[slot].bytes)
            continue;
        last = ring->active[slot].generation;
        if (last > UINT64_MAX - 2)
            return SOPHIA_SM_EXHAUSTED;
        ring->next = (slot + 1) % ring->layout.slots;
        ring->fill = (struct sophia_sm_offer){ring->layout.epoch, last + 2, slot, bytes};
        *data = ring->source.addr + slot * ring->layout.stride + HEADER;
        return SOPHIA_SM_OK;
    }
    return SOPHIA_SM_BUSY;
}

void sophia_sm_cancel(sophia_sm_ring *ring)
{
    if (ring)
        ring->fill.bytes = 0;
}

int sophia_sm_publish(sophia_sm_ring *ring, struct sophia_sm_offer *out)
{
    size_t offset, i;
    if (!ring || !out || !ring->fill.bytes)
        return SOPHIA_SM_INVALID;
    offset = ring->fill.slot * ring->layout.stride;
    for (i = 0; i < 8; ++i)
        ring->source.addr[offset + i] = (unsigned char)(ring->fill.generation >> (8 * i));
    *out = ring->active[ring->fill.slot] = ring->fill;
    ring->fill.bytes = 0;
    return SOPHIA_SM_OK;
}

int sophia_sm_release(sophia_sm_ring *ring, struct sophia_sm_offer o)
{
    struct sophia_sm_offer *held;
    if (!ring || !valid_offer(ring->layout, o))
        return SOPHIA_SM_INVALID;
    held = &ring->active[o.slot];
    if (held->bytes != o.bytes || held->epoch != o.epoch || held->generation != o.generation)
        return SOPHIA_SM_STALE;
    held->bytes = 0;
    return SOPHIA_SM_OK;
}

int sophia_sm_pool_new(size_t count, size_t capacity, sophia_sm_pool **out)
{
    sophia_sm_pool *pool;
    if (!out || !sophia_sm_source_size(count, capacity))
        return SOPHIA_SM_INVALID;
    pool = calloc(1, sizeof(*pool));
    if (!pool)
        return SOPHIA_SM_SYSTEM;
    pool->capacity = capacity;
    while (pool->count < count) {
        sophia_sm_lease *frame = malloc(sizeof(*frame) + capacity);
        if (!frame) {
            sophia_sm_pool_free(pool);
            return SOPHIA_SM_SYSTEM;
        }
        frame->references = 1;
        pool->frames[pool->count++] = frame;
    }
    *out = pool;
    return SOPHIA_SM_OK;
}

void sophia_sm_pool_free(sophia_sm_pool *pool)
{
    if (pool)
        while (pool->count)
            sophia_sm_drop(pool->frames[--pool->count]);
    free(pool);
}

int sophia_sm_retain(sophia_sm_lease *lease)
{
    if (!lease)
        return SOPHIA_SM_INVALID;
    if (lease->references == SIZE_MAX)
        return SOPHIA_SM_EXHAUSTED;
    ++lease->references;
    return SOPHIA_SM_OK;
}

void sophia_sm_drop(sophia_sm_lease *lease)
{
    if (lease && !--lease->references)
        free(lease);
}

const unsigned char *sophia_sm_bytes(const sophia_sm_lease *lease, size_t *bytes)
{
    if (!lease || !bytes)
        return NULL;
    *bytes = lease->bytes;
    return lease->data;
}

static int check_generation(const struct sm_storage *source, size_t offset, uint64_t generation)
{
    size_t i;
    unsigned char bytes[8];
    int status = sophia_sm_storage_copy(source, offset, bytes, sizeof(bytes));
    if (status)
        return status;
    for (i = 0; i < sizeof(bytes); ++i)
        if (bytes[i] != (unsigned char)(generation >> (8 * i)))
            return SOPHIA_SM_CHANGED;
    return SOPHIA_SM_OK;
}

int sophia_sm_capture(sophia_sm_reader *reader, struct sophia_sm_offer o,
                      sophia_sm_pool *pool, sophia_sm_lease **out)
{
    size_t i, offset;
    sophia_sm_lease *lease;
    int status;
    if (!reader || !out || !pool || !valid_offer(reader->layout, o))
        return SOPHIA_SM_INVALID;
    if (o.epoch != reader->layout.epoch || o.generation <= reader->seen[o.slot])
        return SOPHIA_SM_STALE;
    if (o.bytes > pool->capacity)
        return SOPHIA_SM_INVALID;
    for (i = 0; i < pool->count; ++i)
        if (pool->frames[i]->references == 1)
            break;
    if (i == pool->count)
        return SOPHIA_SM_BUSY;
    lease = pool->frames[i];
    offset = reader->layout.stride * o.slot;
    reader->seen[o.slot] = o.generation;
    status = check_generation(&reader->source, offset, o.generation);
    if (!status)
        status = sophia_sm_storage_copy(&reader->source, offset + HEADER, lease->data, o.bytes);
    if (!status)
        status = check_generation(&reader->source, offset, o.generation);
    if (status)
        return status;
    lease->bytes = o.bytes;
    ++lease->references;
    *out = lease;
    return SOPHIA_SM_OK;
}
