#include "pixel.h"
#include "wire.h"
#include <errno.h>
#include <string.h>

int sophia_app_connect(int directory, const struct sophia_ns_discovery *names)
{
    const char *path = "roles/application";
    const struct sophia_ns_endpoint *e = names ? sophia_ns_find(names, path) : NULL;
    if (!e || e->protocol != SOPHIA_NS_9P2000L || e->version != 1 ||
        e->availability != SOPHIA_NS_AVAILABLE || strcmp(e->interface, "application")) {
        errno = EINVAL;
        return -1;
    }
    return sophia_ns_connect(directory, names, path);
}

int sophia_app_login(struct sophia_la_client *login, struct sophia_9p_client *role,
                     struct sophia_9p_client *relay, uint64_t now)
{
    return sophia_la_init(login, role, relay, "namespace-client", "application", now);
}

int sophia_app_init(struct sophia_app_client *a, struct sophia_9p_client *p, uint32_t root)
{
    if (!a || !p || p->terminal || p->msize < 256 || root == SOPHIA_9P_NOFID)
        return SOPHIA_9P_ARGUMENT;
    memset(a, 0, sizeof(*a));
#ifdef SOPHIA_APPLICATION_PULL
    a->pixel_version = 19;
#endif
    a->wire = p;
    a->root = root;
    return 0;
}

void sophia_app_cancel(struct sophia_app_client *a)
{
    if (a && a->wire) {
        sophia_9p_close(a->wire);
        memset(a, 0, sizeof(*a));
        a->terminal = SOPHIA_9P_CLOSED;
    }
}

static struct sophia_app_slot *find(struct sophia_app_client *a, int file, uint64_t window)
{
    if (a && a->wire && !a->terminal)
        for (unsigned i = 0; i < SOPHIA_APP_FILES; ++i)
            if ((int)a->files[i].file == file && a->files[i].window == window)
                return a->files + i;
    return NULL;
}

static int track(struct sophia_app_pending *p, int status, enum sophia_app_op op, uint32_t n)
{
    if (!status) {
        p->op = op;
        p->count = n;
    }
    return status;
}

int sophia_app_accept_stall_and_session_loss_v2(struct sophia_app_client *a)
{
    if (!a || !a->wire || a->terminal || a->pixel_version)
        return SOPHIA_9P_ARGUMENT;
    a->pixel_version = PX_V2;
    return 0;
}

static int can_submit(struct sophia_app_client *a)
{
    return a->pixel_version < PX_V2 || a->channel_ready;
}

int sophia_app_open(struct sophia_app_client *a, enum sophia_app_file file, uint64_t window)
{
    char hex[17] = {0};
    static const char *const leaf[] = {[SOPHIA_APP_MAIN] = "app-v1",
                                       [SOPHIA_APP_EVENTS] = "events",
                                       [SOPHIA_APP_KEYMAP] = "keymap",
                                       [SOPHIA_APP_LABEL] = "label",
#ifdef SOPHIA_APPLICATION_PULL
                                       [SOPHIA_APP_PIXEL_CHANNEL] = "pixel-channel-pull-v1",
                                       [SOPHIA_APP_PULL] = "pixel-pull-v1",
#else
                                       [SOPHIA_APP_PIXEL_CHANNEL] = "pixel-channel-v1",
#endif
                                       [SOPHIA_APP_PIXEL_RING] = "pixel-ring-v1",
                                       [SOPHIA_APP_FRAMES] = "frames"};
    struct sophia_app_slot *s = find(a, 0, 0);
    if (file < SOPHIA_APP_MAIN || (unsigned)file >= sizeof leaf / sizeof *leaf ||
        (window == 0) != (file == SOPHIA_APP_MAIN || file == SOPHIA_APP_KEYMAP ||
                          file == SOPHIA_APP_PIXEL_CHANNEL))
        return SOPHIA_9P_ARGUMENT;
    if (!s || find(a, file, window))
        return SOPHIA_9P_BUSY;
    const char *part = leaf[file];
#ifdef SOPHIA_APPLICATION_PULL
    if (file == SOPHIA_APP_PIXEL_RING || file == SOPHIA_APP_FRAMES ||
        (file == SOPHIA_APP_PIXEL_CHANNEL && a->channel_walked))
        return SOPHIA_9P_ARGUMENT;
    if (file == SOPHIA_APP_PULL) {
        struct sophia_app_slot *events = find(a, SOPHIA_APP_EVENTS, window);
        if (!can_submit(a) || !events || events->configure != 1 || events->ack || events->ended)
            return SOPHIA_9P_ARGUMENT;
    }
#else
    if (a->pixel_version == PX_V2) {
        if (file == SOPHIA_APP_PIXEL_CHANNEL) {
            if (a->channel_walked)
                return SOPHIA_9P_ARGUMENT;
            part = "pixel-channel-v2";
        }
        if ((file == SOPHIA_APP_PIXEL_RING || file == SOPHIA_APP_FRAMES) && !can_submit(a))
            return SOPHIA_9P_ARGUMENT;
        if (file == SOPHIA_APP_PIXEL_RING)
            part = "pixel-ring-v2";
    }
#endif
    const char *names[3] = {window ? "windows" : part, hex, part};
    if (window)
        app_name(hex, window);
    unsigned count = window ? 3 : 1;
    int r = sophia_9p_walk(a->wire, a->root, names, count, &s->other.handle, &s->fid);
    if (!r) {
        if (app_pixel_bytes(file) && !a->pixel_version)
            a->pixel_version = PX_V1;
        if (file == SOPHIA_APP_PIXEL_CHANNEL)
            a->channel_walked = 1;
        s->file = file;
        s->window = window;
    }
    return track(&s->other, r, SOPHIA_APP_WALK, count);
}

int sophia_app_clunk(struct sophia_app_client *a, enum sophia_app_file file, uint64_t window)
{
    struct sophia_app_slot *s = find(a, file, window);
    if (!s || !s->file)
        return SOPHIA_9P_ARGUMENT;
    if (s->other.op || s->read.op || (file == SOPHIA_APP_MAIN && a->outstanding))
        return SOPHIA_9P_BUSY;
    int r = sophia_9p_clunk(a->wire, s->fid, &s->other.handle);
    if (!r && file == SOPHIA_APP_PIXEL_CHANNEL)
        a->channel_ready = 0;
    return track(&s->other, r, SOPHIA_APP_CLUNK, 0);
}

static int write_file(struct sophia_app_client *a, struct sophia_app_slot *s, const uint8_t *data,
                      uint32_t n)
{
    if (!s || !s->opened || s->ended || n > s->iounit)
        return SOPHIA_9P_ARGUMENT;
    if (s->other.op)
        return SOPHIA_9P_BUSY;
    int r = sophia_9p_write(a->wire, s->fid, 0, data, n, &s->other.handle);
    return track(&s->other, r, SOPHIA_APP_WRITE, n);
}

static int send_record(struct sophia_app_client *a, struct sophia_app_slot *s,
                       struct sophia_app_record record)
{
    uint8_t b[48];
    if (sophia_app_encode(&record, b))
        return SOPHIA_9P_ARGUMENT;
    return write_file(a, s, b, sizeof(b));
}

int sophia_app_create(struct sophia_app_client *a, uint64_t request, uint32_t w, uint32_t h)
{
    if (!a || request <= a->last_create || !can_submit(a))
        return SOPHIA_9P_ARGUMENT;
    if (a->outstanding)
        return SOPHIA_9P_BUSY;
    struct sophia_app_record r = {.stream = SOPHIA_APP_REQUEST,
                                  .kind = SOPHIA_APP_CREATE,
                                  .serial = request,
                                  .width = w,
                                  .height = h};
    int result = send_record(a, find(a, SOPHIA_APP_MAIN, 0), r);
    if (!result) {
        if (!a->pixel_version)
            a->pixel_version = PX_V1;
        a->last_create = a->outstanding = request;
        find(a, SOPHIA_APP_MAIN, 0)->creating = 1;
    }
    return result;
}

int sophia_app_retire(struct sophia_app_client *a, uint64_t window)
{
    struct sophia_app_record r = {
        .stream = SOPHIA_APP_REQUEST, .kind = SOPHIA_APP_RETIRE, .window = window};
    return send_record(a, find(a, SOPHIA_APP_MAIN, 0), r);
}

int sophia_app_ack(struct sophia_app_client *a, uint64_t window, uint64_t serial)
{
    struct sophia_app_slot *s = find(a, SOPHIA_APP_EVENTS, window);
    if (!s || s->ack != serial)
        return SOPHIA_9P_ARGUMENT;
    struct sophia_app_record r = {
        .stream = SOPHIA_APP_ACK, .kind = SOPHIA_APP_ACK_KIND, .serial = serial};
    return send_record(a, s, r);
}

static int read_file(struct sophia_app_client *a, struct sophia_app_slot *s, enum sophia_app_op op,
                     uint64_t offset, uint32_t n)
{
    if (!s || !s->opened || s->ended)
        return SOPHIA_9P_ARGUMENT;
    if (s->read.op || s->ack || (s->other.op && s->other.op != SOPHIA_APP_WRITE))
        return SOPHIA_9P_BUSY;
    int r = sophia_9p_read(a->wire, s->fid, offset, n, &s->read.handle);
    return track(&s->read, r, op, n);
}

int sophia_app_read(struct sophia_app_client *a, uint64_t window)
{
    return read_file(a, find(a, window ? SOPHIA_APP_EVENTS : SOPHIA_APP_MAIN, window),
                     SOPHIA_APP_READ, 0, 48);
}

int sophia_app_read_pixel(struct sophia_app_client *a, enum sophia_app_file file, uint64_t window)
{
    uint32_t bytes = app_pixel_bytes(file);
#ifdef SOPHIA_APPLICATION_PULL
    if (file == SOPHIA_APP_PULL)
        bytes = 96;
#endif
    if (!bytes)
        return SOPHIA_9P_ARGUMENT;
    return read_file(a, find(a, file, window), SOPHIA_APP_READ, 0, bytes);
}

int sophia_app_write_pixel(struct sophia_app_client *a, enum sophia_app_file file, uint64_t window,
                           const void *record, size_t bytes)
{
    struct sm_px_record r;
    if (!a || !can_submit(a))
        return SOPHIA_9P_ARGUMENT;
#ifdef SOPHIA_APPLICATION_PULL
    if (file == SOPHIA_APP_PULL) {
        const uint8_t *b = record;
        struct sophia_app_slot *events = find(a, SOPHIA_APP_EVENTS, window);
        if (!events || events->ended || events->ack || !events->configure ||
            !b || bytes != 128 || memcmp(b, "SP1O", 4) || app_get(b + 4, 4) != bytes ||
            app_get(b + 24, 8) != a->channel_generation || app_get(b + 56, 8) != window ||
            app_get(b + 88, 8) != events->configure)
            return SOPHIA_9P_ARGUMENT;
        return write_file(a, find(a, file, window), b, 128);
    }
#endif
    if (file == SOPHIA_APP_PIXEL_RING) {
        if (!sm_px_decode_version(a->pixel_version, PX_APP, PX_CONTROL, record, bytes, &r) ||
            (r.kind == PX_REQUEST && r.value[PX_TARGET] != window))
            return SOPHIA_9P_ARGUMENT;
    } else if (file != SOPHIA_APP_FRAMES || !sm_px_decode(PX_APP, PX_FRAMES, record, bytes, &r) ||
               r.kind != PX_FRAME_OFFER)
        return SOPHIA_9P_ARGUMENT;
    return write_file(a, find(a, file, window), record, (uint32_t)bytes);
}

int sophia_app_pin(struct sophia_app_client *a)
{
    return read_file(a, find(a, SOPHIA_APP_KEYMAP, 0), SOPHIA_APP_PIN, 0, 16);
}

int sophia_app_chunk(struct sophia_app_client *a, uint32_t generation, uint32_t index)
{
    struct sophia_app_slot *s = find(a, SOPHIA_APP_KEYMAP, 0);
    if (!s || !generation || s->generation != generation || index >= s->length)
        return SOPHIA_9P_ARGUMENT;
    uint32_t n = s->length - index;
    if (n > SOPHIA_APP_CHUNK_BYTES)
        n = SOPHIA_APP_CHUNK_BYTES;
    if (n > s->iounit)
        n = s->iounit;
    return read_file(a, s, SOPHIA_APP_CHUNK, ((uint64_t)generation << 32) | index, n);
}

/* As in text_files, with the additional label control exclusions. */
static int utf8(const uint8_t *s, size_t n)
{
    size_t i = 0, j, k;
    uint32_t v;
    while (i < n) {
        uint8_t c = s[i];
        if (c < 32 || c == 127)
            return 0;
        if (c < 0x80) {
            i++;
            continue;
        }
        if (c >= 0xc2 && c <= 0xdf)
            k = 1, v = c & 0x1fu;
        else if (c >= 0xe0 && c <= 0xef)
            k = 2, v = c & 0x0fu;
        else if (c >= 0xf0 && c <= 0xf4)
            k = 3, v = c & 0x07u;
        else
            return 0;
        if (n - i <= k)
            return 0;
        for (j = 1; j <= k; j++) {
            if ((s[i + j] & 0xc0) != 0x80)
                return 0;
            v = v << 6 | (s[i + j] & 0x3fu);
        }
        if (v <= 0x9f || (k == 2 && (v < 0x800 || (v >= 0xd800 && v <= 0xdfff))) ||
            (k == 3 && (v < 0x10000 || v > 0x10ffff)))
            return 0;
        i += k + 1;
    }
    return 1;
}

static size_t bounded(const char *s, size_t max)
{
    size_t n = 0;
    while (n <= max && s[n])
        ++n;
    return n;
}

int sophia_app_label(struct sophia_app_client *a, uint64_t window, const char *class_name,
                     const char *title)
{
    uint8_t data[193] = {0};
    if (!class_name || !title)
        return SOPHIA_9P_ARGUMENT;
    size_t m = bounded(class_name, 64), n = bounded(title, 128);
    if (m > 64 || n > 128 || !utf8((const uint8_t *)class_name, m) ||
        !utf8((const uint8_t *)title, n))
        return SOPHIA_9P_ARGUMENT;
    memcpy(data, class_name, m);
    data[m] = '\n';
    memcpy(data + m + 1, title, n);
    return write_file(a, find(a, SOPHIA_APP_LABEL, window), data, m || n ? m + n + 1 : 0);
}
