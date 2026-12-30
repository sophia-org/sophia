/* Version 1 (t444) and private application v2 (t469), see src/tests/pixel/README.md. The table describes only
 * bytes. Nothing here opens the image channel, creates a ring or maps it. */
#include "pixel.h"
#include <string.h>

#define SHELL_MAX 4194304u
#define APP_MAX 33177600u

size_t sm_px_layout(enum sm_px_role role, uint64_t slots, uint64_t capacity, size_t *extent)
{
    uint64_t stride, bytes;
    uint64_t limit = role == PX_APP ? APP_MAX : role == PX_SHELL ? SHELL_MAX : 0;
    if (slots < 2 || slots > 4 || !capacity || capacity > limit || capacity % 4)
        return 0;
    /* At most four slots of 33181696 bytes, even before narrowing. */
    const uint64_t header = SM_PX_HEADER_BYTES;
    stride = header + (capacity + header - 1) / header * header;
    bytes = slots * stride;
    if (bytes > SIZE_MAX)
        return 0;
    if (extent)
        *extent = (size_t)stride;
    return (size_t)bytes;
}

size_t sm_px_image_bytes(uint64_t capacity, uint64_t width, uint64_t height)
{
    if (!capacity || capacity > APP_MAX || capacity % 4 || !width || !height ||
        width > capacity / 4 / height)
        return 0;
    return (size_t)(width * height * 4);
}

int sm_px_generation(uint64_t previous, uint64_t offered)
{
    return offered > previous && !(offered & 1);
}

int sm_px_damage(const struct sm_px_record *offer, int first)
{
    const uint64_t *v;
    if (!offer || offer->kind != PX_FRAME_OFFER)
        return 0;
    v = offer->value;
    if (!v[PX_WIDTH] || !v[PX_HEIGHT] || v[PX_X] > v[PX_WIDTH] || v[PX_Y] > v[PX_HEIGHT] ||
        v[PX_DAMAGE_WIDTH] > v[PX_WIDTH] - v[PX_X] ||
        v[PX_DAMAGE_HEIGHT] > v[PX_HEIGHT] - v[PX_Y])
        return 0;
    return !first || (v[PX_DAMAGE_WIDTH] == v[PX_WIDTH] && v[PX_DAMAGE_HEIGHT] == v[PX_HEIGHT]);
}

/* One row per kind. Fields follow the 16-byte header. SAW1 has the serial
 * in its header. Z denotes a full reserved u64. Omitted tails are zero. */
struct shape {
    enum sm_px_family family;
    unsigned kind, size, count;
    unsigned field[17];
};
#define EPOCHS PX_CONNECTION, PX_GRANT, PX_CHANNEL
#define IDENTITY EPOCHS, PX_RING, PX_RING_GENERATION
#define GEOMETRY PX_SLOTS, PX_CAPACITY
#define OFFER PX_OFFER_ID, PX_SLOT, PX_SLOT_GENERATION, PX_RESOURCE, PX_RESOURCE_GENERATION
#define SOURCE PX_RING, PX_SLOT, PX_SLOT_GENERATION
#define TIMING PX_FRAME, PX_RESULT, PX_CAUSE, PX_TIME, PX_REFRESH
#define Z PX_FIELD_COUNT
static const struct shape shapes[] = {
    {PX_CONTROL, PX_REQUEST, 96, 10, {EPOCHS, PX_REQUEST_NUMBER, PX_TARGET, GEOMETRY,
                                     PX_FORMAT, PX_RETURNED_RING, PX_RETURNED_GENERATION}},
    {PX_CONTROL, PX_SHELL_OFFER, 152, 17, {IDENTITY, OFFER, PX_ALLOCATION,
        PX_ALLOCATION_GENERATION, PX_OUTPUT, PX_OUTPUT_GENERATION, PX_TOPOLOGY_GENERATION,
        PX_WIDTH, PX_HEIGHT}},
    {PX_CONTROL, PX_MAPPED, 56, 5, {IDENTITY}},
    {PX_CONTROL, PX_RETURN, 56, 5, {IDENTITY}},
    {PX_CONTROL, PX_DISCARD, 56, 5, {IDENTITY}},
    {PX_SOURCE, PX_RING_SOURCE, 72, 7, {IDENTITY, GEOMETRY}},
    {PX_EVENT, PX_GRANTED, 120, 13, {IDENTITY, PX_SEQUENCE, PX_REQUEST_NUMBER, GEOMETRY,
                                    PX_FORMAT, PX_GUARANTEES, Z, PX_REUSED}},
    {PX_EVENT, PX_READY, 120, 7, {IDENTITY, PX_SEQUENCE, PX_REQUEST_NUMBER}},
    {PX_EVENT, PX_REFUSED, 120, 12, {IDENTITY, PX_SEQUENCE, PX_REQUEST_NUMBER,
                                     Z, Z, Z, Z, PX_REASON}},
    {PX_EVENT, PX_SLOT_RELEASED, 120, 13, {IDENTITY, PX_SEQUENCE, OFFER, PX_REASON, PX_CHANGED}},
    {PX_EVENT, PX_CLOSED, 120, 12, {IDENTITY, PX_SEQUENCE, Z, Z, Z, Z, Z, PX_REASON}},
    {PX_FRAMES, PX_FRAME_OFFER, 80, 10, {PX_CONFIGURE, PX_WIDTH, PX_HEIGHT, PX_X, PX_Y,
                                         PX_DAMAGE_WIDTH, PX_DAMAGE_HEIGHT, SOURCE}},
    {PX_FRAMES, PX_OUTCOME, 80, 5, {TIMING}},
    {PX_FRAMES, PX_RELEASED, 80, 3, {SOURCE}},
    {PX_FRAMES, PX_PRESENTED, 80, 5, {TIMING}},
    {PX_APP_FILE, PX_CREATE_REFUSED, 48, 2, {PX_REQUEST_NUMBER, PX_CAUSE}},
    {PX_CHANNEL_FILE, PX_CHANNEL_SETTINGS, 160, 11, {EPOCHS, PX_MAX_SLOT_BYTES,
        PX_MAX_GRANT_BYTES, PX_MAX_WIDTH, PX_MAX_HEIGHT, PX_MAX_SLOTS,
        PX_HELLO_TIMEOUT_MS, PX_VALIDATION_TIMEOUT_MS, PX_ENDPOINT_LENGTH}},
    {PX_CHANNEL_FILE, PX_CHANNEL_READY, 160, 1, {PX_CHANNEL}},
    {PX_CHANNEL_FILE, PX_CHANNEL_CLOSED, 160, 2, {PX_CHANNEL, PX_REASON}}
};

static const struct shape *lookup(enum sm_px_role role, enum sm_px_family family, uint64_t kind)
{
    size_t i;
    if (role != PX_APP && role != PX_SHELL)
        return NULL;
    if (role == PX_SHELL && (family == PX_APP_FILE || family == PX_CHANNEL_FILE ||
                             family == PX_FRAMES ||
                             (family == PX_CONTROL && kind == PX_RETURN)))
        return NULL;
    if (role == PX_APP && ((family == PX_CONTROL && kind == PX_SHELL_OFFER) ||
                           (family == PX_EVENT && kind == PX_SLOT_RELEASED)))
        return NULL;
    for (i = 0; i < sizeof(shapes) / sizeof(shapes[0]); ++i)
        if (shapes[i].family == family && shapes[i].kind == kind)
            return &shapes[i];
    return NULL;
}

static int valid_frame(unsigned kind, const uint64_t *v)
{
    uint64_t cause = v[PX_CAUSE], result = v[PX_RESULT];
    switch (kind) {
    case PX_FRAME_OFFER:
        return v[PX_CONFIGURE] && v[PX_WIDTH] && v[PX_HEIGHT] && v[PX_RING] &&
               v[PX_SLOT] < 4 && sm_px_generation(0, v[PX_SLOT_GENERATION]);
    case PX_RELEASED:
        return v[PX_RING] && v[PX_SLOT] < 4 && sm_px_generation(0, v[PX_SLOT_GENERATION]);
    case PX_OUTCOME:
        return v[PX_FRAME] && !v[PX_TIME] && !v[PX_REFRESH] &&
               (((result == 2 || result == 4) && !cause) ||
                (result == 3 && cause >= 1 && cause <= 5));
    case PX_PRESENTED:
        return v[PX_FRAME] && ((result == 1 && !cause) ||
               (result == 2 && cause >= 1 && cause <= 3 && !v[PX_TIME] && !v[PX_REFRESH]));
    }
    return 0;
}

static int valid_offer(const uint64_t *v)
{
    return v[PX_OFFER_ID] && v[PX_SLOT] < 4 && sm_px_generation(0, v[PX_SLOT_GENERATION]) &&
           v[PX_RESOURCE] && v[PX_RESOURCE_GENERATION];
}

static int settings(const struct shape *s)
{
    return s->family == PX_CHANNEL_FILE && s->kind == PX_CHANNEL_SETTINGS;
}

static int endpoint_valid(const unsigned char *name, uint64_t length)
{
    size_t i;
    if (length > 64 || (length == 1 && name[0] == '.') ||
        (length == 2 && name[0] == '.' && name[1] == '.'))
        return 0;
    for (i = 0; i < length; ++i) {
        unsigned char b = name[i];
        if (!((b >= 'a' && b <= 'z') || (b >= 'A' && b <= 'Z') ||
              (b >= '0' && b <= '9') || b == '_' || b == '-' || b == '.'))
            return 0;
    }
    for (; i < 64; ++i)
        if (name[i])
            return 0;
    return 1;
}

static int valid(enum sm_px_version version, enum sm_px_role role,
                 const struct shape *s, const struct sm_px_record *r)
{
    const uint64_t *v = r->value;
    int format = v[PX_FORMAT] == 1 || v[PX_FORMAT] == 2;
    if (!endpoint_valid(r->endpoint, settings(s) ? v[PX_ENDPOINT_LENGTH] : 0))
        return 0;
    if (s->family == PX_CHANNEL_FILE) {
        if (!v[PX_SERIAL] || !v[PX_CHANNEL])
            return 0;
        if (s->kind == PX_CHANNEL_READY)
            return 1;
        if (s->kind == PX_CHANNEL_CLOSED)
            return v[PX_REASON] >= PX_PEER_DISCONNECT && v[PX_REASON] <= PX_GRANT_REVOKED;
        return v[PX_CONNECTION] && v[PX_GRANT] && v[PX_MAX_GRANT_BYTES] &&
               sm_px_layout(role, v[PX_MAX_SLOTS], v[PX_MAX_SLOT_BYTES], NULL) &&
               v[PX_MAX_WIDTH] && v[PX_MAX_HEIGHT] && v[PX_HELLO_TIMEOUT_MS] &&
               v[PX_VALIDATION_TIMEOUT_MS] && v[PX_ENDPOINT_LENGTH];
    }
    if (s->family == PX_FRAMES)
        return v[PX_SERIAL] && valid_frame(s->kind, v);
    if (s->family == PX_APP_FILE)
        return v[PX_SERIAL] && v[PX_REQUEST_NUMBER] && v[PX_CAUSE] >= 1 && v[PX_CAUSE] <= 5;

    if (!v[PX_CONNECTION] || !v[PX_GRANT] || !v[PX_CHANNEL])
        return 0;
    if (s->family == PX_CONTROL && s->kind == PX_REQUEST)
        return v[PX_REQUEST_NUMBER] && (role == PX_APP) == !!v[PX_TARGET] &&
               sm_px_layout(role, v[PX_SLOTS], v[PX_CAPACITY], NULL) && format &&
               !!v[PX_RETURNED_RING] == !!v[PX_RETURNED_GENERATION] &&
               (role == PX_APP ? v[PX_RETURNED_RING] <= UINT32_MAX : !v[PX_RETURNED_RING]);

    if (role == PX_APP && v[PX_RING] > UINT32_MAX)
        return 0;
    if (s->family == PX_EVENT && s->kind == PX_REFUSED)
        return !!v[PX_RING] == !!v[PX_RING_GENERATION] && v[PX_SEQUENCE] &&
               v[PX_REQUEST_NUMBER] && v[PX_REASON] >= 1 && v[PX_REASON] <= 5;
    if (!v[PX_RING] || !v[PX_RING_GENERATION])
        return 0;
    if (s->family == PX_SOURCE)
        return sm_px_layout(role, v[PX_SLOTS], v[PX_CAPACITY], NULL) != 0;
    if (s->family == PX_CONTROL)
        return s->kind != PX_SHELL_OFFER ||
               (valid_offer(v) && v[PX_ALLOCATION] && v[PX_ALLOCATION_GENERATION] &&
                v[PX_OUTPUT] && v[PX_OUTPUT_GENERATION] && v[PX_TOPOLOGY_GENERATION] &&
                v[PX_WIDTH] && v[PX_WIDTH] <= UINT32_MAX &&
                v[PX_HEIGHT] && v[PX_HEIGHT] <= UINT32_MAX);
    if (!v[PX_SEQUENCE])
        return 0;
    switch (s->kind) {
    case PX_GRANTED:
        return v[PX_REQUEST_NUMBER] && sm_px_layout(role, v[PX_SLOTS], v[PX_CAPACITY], NULL) &&
               format && v[PX_GUARANTEES] <= 31 &&
               (version == PX_V2 || (v[PX_GUARANTEES] & 15) == 15) &&
               v[PX_REUSED] <= 1 && (role == PX_APP || !v[PX_REUSED]);
    case PX_READY:
        return v[PX_REQUEST_NUMBER] != 0;
    case PX_SLOT_RELEASED:
        return valid_offer(v) && v[PX_REASON] <= UINT16_MAX && v[PX_CHANGED] <= 1 &&
               (!v[PX_CHANGED] || v[PX_REASON]);
    case PX_CLOSED:
        return v[PX_REASON] >= (role == PX_APP ? 1u : 2u) && v[PX_REASON] <= 5;
    }
    return 0;
}

static int saw(enum sm_px_family family)
{
    return family == PX_FRAMES || family == PX_APP_FILE || family == PX_CHANNEL_FILE;
}

static int carrier(enum sm_px_version version, enum sm_px_role role)
{
    return version == PX_V1 || (version == PX_V2 && role == PX_APP);
}

static const char *magic(enum sm_px_version version, enum sm_px_family family)
{
    switch (family) {
    case PX_CONTROL: return version == PX_V2 ? "PXC2" : "PXC1";
    case PX_SOURCE: return version == PX_V2 ? "PXF2" : "PXF1";
    case PX_EVENT: return version == PX_V2 ? "PXE2" : "PXE1";
    default: return "SAW1";
    }
}

static unsigned width(enum sm_px_family family, unsigned field)
{
    if (!saw(family))
        return 8;
    switch (field) {
    case PX_CONNECTION: case PX_GRANT: case PX_CHANNEL:
    case PX_MAX_SLOT_BYTES: case PX_MAX_GRANT_BYTES:
    case PX_CONFIGURE: case PX_SLOT_GENERATION: case PX_FRAME:
    case PX_TIME: case PX_REFRESH: case PX_REQUEST_NUMBER:
        return 8;
    default:
        return 4;
    }
}

static uint64_t get(const unsigned char *p, unsigned n)
{
    uint64_t x = 0;
    unsigned i;
    for (i = 0; i < n; ++i)
        x |= (uint64_t)p[i] << (8 * i);
    return x;
}

static void put(unsigned char *p, unsigned n, uint64_t x)
{
    unsigned i;
    for (i = 0; i < n; ++i)
        p[i] = (unsigned char)(x >> (8 * i));
}

int sm_px_decode_version(enum sm_px_version version, enum sm_px_role role,
                         enum sm_px_family family, const void *data, size_t len,
                         struct sm_px_record *out)
{
    const unsigned char *p = data;
    struct sm_px_record record = {0};
    const struct shape *s;
    size_t i, at = 16;
    if (!carrier(version, role) || !p || !out || len < 16 || len > PX_MAX_BYTES)
        return 0;
    if (saw(family)) {
        if (memcmp(p, "SAW1", 4) || get(p + 6, 2))
            return 0;
        record.kind = get(p + 4, 2);
        record.value[PX_SERIAL] = get(p + 8, 8);
    } else {
        if (get(p, 4) != len || memcmp(p + 4, magic(version, family), 4))
            return 0;
        record.kind = get(p + 8, 8);
    }
    s = lookup(role, family, record.kind);
    if (!s || s->size != len)
        return 0;
    for (i = 0; i < s->count; ++i) {
        unsigned f = s->field[i], n = width(family, f);
        uint64_t x;
        if (at + n > len)
            return 0;
        x = get(p + at, n);
        if (f != Z)
            record.value[f] = x;
        else if (x)
            return 0;
        at += n;
    }
    if (settings(s)) {
        if (at + sizeof(record.endpoint) > len)
            return 0;
        memcpy(record.endpoint, p + at, sizeof(record.endpoint));
        at += sizeof(record.endpoint);
    }
    for (; at < len; ++at)
        if (p[at])
            return 0;
    if (!valid(version, role, s, &record))
        return 0;
    *out = record;
    return 1;
}

size_t sm_px_encode_version(enum sm_px_version version, enum sm_px_role role,
                            enum sm_px_family family, const struct sm_px_record *record,
                            void *out, size_t room)
{
    unsigned char p[PX_MAX_BYTES] = {0};
    unsigned char used[PX_FIELD_COUNT] = {0};
    const struct shape *s;
    size_t i, at = 16;
    if (!carrier(version, role) || !record || !out)
        return 0;
    s = lookup(role, family, record->kind);
    if (!s || s->size > room || !valid(version, role, s, record))
        return 0;
    if (saw(family)) {
        memcpy(p, "SAW1", 4);
        put(p + 4, 2, record->kind);
        put(p + 8, 8, record->value[PX_SERIAL]);
        used[PX_SERIAL] = 1;
    } else {
        put(p, 4, s->size);
        memcpy(p + 4, magic(version, family), 4);
        put(p + 8, 8, record->kind);
    }
    for (i = 0; i < s->count; ++i) {
        unsigned f = s->field[i], n = width(family, f);
        if (at + n > s->size)
            return 0;
        if (f != Z) {
            if (n == 4 && record->value[f] > UINT32_MAX)
                return 0;
            put(p + at, n, record->value[f]);
            used[f] = 1;
        }
        at += n;
    }
    for (i = 0; i < PX_FIELD_COUNT; ++i)
        if (!used[i] && record->value[i])
            return 0;
    if (settings(s)) {
        if (at + sizeof(record->endpoint) > s->size)
            return 0;
        memcpy(p + at, record->endpoint, sizeof(record->endpoint));
    }
    memcpy(out, p, s->size);
    return s->size;
}

int sm_px_decode(enum sm_px_role role, enum sm_px_family family, const void *data,
                 size_t len, struct sm_px_record *out)
{
    return sm_px_decode_version(PX_V1, role, family, data, len, out);
}

size_t sm_px_encode(enum sm_px_role role, enum sm_px_family family,
                    const struct sm_px_record *record, void *out, size_t room)
{
    return sm_px_encode_version(PX_V1, role, family, record, out, room);
}
