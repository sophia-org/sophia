#include "pixel.h"
#include "wire.h"
#include <string.h>

static int matches(const struct sophia_app_pending *p, struct sophia_9p_handle h)
{
    return p->op && p->handle.slot == h.slot && p->handle.serial == h.serial;
}

static int record(struct sophia_app_client *a, struct sophia_app_slot *s,
                  const struct sophia_9p_reply *reply, struct sophia_app_record *r)
{
    enum sophia_app_stream stream = s->window ? SOPHIA_APP_EVENT : SOPHIA_APP_ANSWER;
    if (sophia_app_decode(stream, reply->data, reply->count, r) || r->serial <= s->serial)
        return SOPHIA_9P_INVALID;
    if (stream == SOPHIA_APP_EVENT) {
#ifdef SOPHIA_APPLICATION_PULL
        if (r->kind == SOPHIA_APP_CONFIGURE) {
            s->configure = r->serial;
            s->width = r->width;
            s->height = r->height;
            s->scale = r->scale;
        }
#endif
        if (sophia_app_needs_ack(r))
            s->ack = r->serial;
        if (r->kind == SOPHIA_APP_END)
            s->ended = 1;
    } else if (r->kind != SOPHIA_APP_RETIRED) {
        if (r->request != a->outstanding)
            return SOPHIA_9P_INVALID;
        a->outstanding = 0;
    }
    s->serial = r->serial;
    return 0;
}

static int pixel(struct sophia_app_client *a, struct sophia_app_slot *s,
                 const struct sophia_9p_reply *reply, struct sophia_app_result *out)
{
    enum sm_px_family family = s->file == SOPHIA_APP_PIXEL_CHANNEL ? PX_CHANNEL_FILE
                               : s->file == SOPHIA_APP_PIXEL_RING  ? PX_EVENT
                                                                   : PX_FRAMES;
    struct sm_px_record r;
#ifdef SOPHIA_APPLICATION_PULL
    if (s->file == SOPHIA_APP_PULL) {
        if (reply->count != 88 && reply->count != 96)
            return SOPHIA_9P_INVALID;
        out->bytes = reply->count;
        memcpy(out->data, reply->data, reply->count);
        return 0;
    }
    /* The application channel file retains its SAW1 layout. */
    if (family != PX_CHANNEL_FILE || !sm_px_decode(PX_APP, family, reply->data, reply->count, &r))
        return SOPHIA_9P_INVALID;
#else
    if (!sm_px_decode_version(a->pixel_version, PX_APP, family, reply->data, reply->count, &r) ||
        (family == PX_FRAMES && r.kind == PX_FRAME_OFFER))
        return SOPHIA_9P_INVALID;
#endif
    uint64_t serial = r.value[family == PX_EVENT ? PX_SEQUENCE : PX_SERIAL];
    if (serial <= s->serial)
        return SOPHIA_9P_INVALID;
    if (family == PX_CHANNEL_FILE) {
        if (serial <= a->channel_serial || (r.kind == PX_CHANNEL_SETTINGS) != !s->serial ||
            (r.kind == PX_CHANNEL_READY && a->channel_ready))
            return SOPHIA_9P_INVALID;
        if (r.kind == PX_CHANNEL_SETTINGS)
            a->channel_generation = r.value[PX_CHANNEL];
        else if (r.value[PX_CHANNEL] != a->channel_generation)
            return SOPHIA_9P_INVALID;
        a->channel_serial = serial;
        a->channel_ready = r.kind == PX_CHANNEL_READY;
        s->ended = r.kind == PX_CHANNEL_CLOSED;
    }
    s->serial = serial;
    out->bytes = reply->count;
    memcpy(out->data, reply->data, reply->count);
    return 0;
}

static int accept_reply(struct sophia_app_client *a, struct sophia_app_slot *s,
                        const struct sophia_9p_reply *r, struct sophia_app_result *out)
{
    struct sophia_app_pending *p = matches(&s->read, r->handle) ? &s->read : &s->other;
    const uint32_t count = p->count;
    out->op = p->op;
    out->file = s->file;
    out->window = s->window;
    p->op = 0;
    if (r->type == 7) {
        out->remote_error = r->error;
        if (out->op == SOPHIA_APP_WALK || out->op == SOPHIA_APP_CLUNK)
            memset(s, 0, sizeof(*s));
        if (out->op == SOPHIA_APP_WRITE && s->creating) {
            if (!a->outstanding)
                return SOPHIA_9P_INVALID;
            a->outstanding = 0;
            s->creating = 0;
        }
        if (out->op == SOPHIA_APP_PIN || out->op == SOPHIA_APP_CHUNK)
            s->generation = 0;
        return SOPHIA_9P_REMOTE;
    }
    switch (out->op) {
    case SOPHIA_APP_WALK:
        if (r->type != 111 || !r->count || r->count > count)
            return SOPHIA_9P_INVALID;
        for (uint32_t i = 0; i < r->count; ++i) {
            uint8_t expected = i + 1 == count ? 0 : 0x80;
            if (r->data[i * 13] != expected)
                return SOPHIA_9P_INVALID;
        }
        if (r->count < count) {
            /* A window can retire during the walk. The 9P client already
             * released the provisional fid. Nothing to open or clunk. */
            out->op = SOPHIA_APP_PARTIAL_WALK;
            out->walked = r->count;
            memset(s, 0, sizeof(*s));
        }
        break;
    case SOPHIA_APP_OPEN:
        if (r->type != 13 || r->qid.type)
            return SOPHIA_9P_INVALID;
        s->iounit = a->wire->msize - 24;
        if (r->iounit && r->iounit < s->iounit)
            s->iounit = r->iounit;
        if (s->iounit < app_pixel_bytes(s->file) ||
            s->iounit < (s->file == SOPHIA_APP_KEYMAP  ? 16u
                         : s->file == SOPHIA_APP_LABEL ? 1u
                                                       : 48u))
            return SOPHIA_9P_INVALID;
        s->opened = 1;
        break;
    case SOPHIA_APP_WRITE:
        if (r->type != 119 || r->count != count)
            return SOPHIA_9P_INVALID;
        s->ack = 0;
        s->creating = 0;
        break;
    case SOPHIA_APP_READ:
        if (r->type != 117)
            return SOPHIA_9P_INVALID;
        if (app_pixel_bytes(s->file))
            return pixel(a, s, r, out);
        return record(a, s, r, &out->record);
    case SOPHIA_APP_PIN:
        if (r->type != 117 || r->count != 16 || !app_get(r->data, 4) ||
            app_get(r->data + 4, 4) != 1 || app_get(r->data + 12, 4))
            return SOPHIA_9P_INVALID;
        out->generation = s->generation = app_get(r->data, 4);
        out->length = s->length = app_get(r->data + 8, 4);
        break;
    case SOPHIA_APP_CHUNK:
        if (r->type != 117 || !r->count || r->count > count)
            return SOPHIA_9P_INVALID;
        out->generation = s->generation;
        out->bytes = r->count;
        memcpy(out->data, r->data, r->count);
        break;
    case SOPHIA_APP_CLUNK:
        if (r->type != 121)
            return SOPHIA_9P_INVALID;
        memset(s, 0, sizeof(*s));
        break;
    default:
        return SOPHIA_9P_INVALID;
    }
    return 0;
}

int sophia_app_next(struct sophia_app_client *a, struct sophia_app_result *out)
{
    if (!a || !out)
        return SOPHIA_9P_ARGUMENT;
    if (a->terminal)
        return a->terminal;
    if (!a->wire)
        return SOPHIA_9P_ARGUMENT;
    /* At most one internal walk completion per slot before returning. */
    for (;;) {
        struct sophia_9p_reply reply;
        int r = sophia_9p_peek(a->wire, &reply);
        if (r)
            return r;
        struct sophia_app_slot *s = a->files;
        while (s < a->files + SOPHIA_APP_FILES && !matches(&s->read, reply.handle) &&
               !matches(&s->other, reply.handle))
            ++s;
        if (s == a->files + SOPHIA_APP_FILES)
            return a->terminal = SOPHIA_9P_INVALID;
        memset(out, 0, sizeof(*out));
        r = accept_reply(a, s, &reply, out);
        if (sophia_9p_consume(a->wire, reply.handle) || r == SOPHIA_9P_INVALID)
            return a->terminal = SOPHIA_9P_INVALID;
        if (r || out->op != SOPHIA_APP_WALK)
            return r;
        uint32_t flags = (s->file == SOPHIA_APP_KEYMAP || s->file == SOPHIA_APP_PIXEL_CHANNEL) ? 0
                         : s->file == SOPHIA_APP_LABEL                                         ? 1
                                                                                               : 2;
        r = sophia_9p_lopen(a->wire, s->fid, flags, &s->other.handle);
        if (r)
            return a->terminal = r < 0 ? r : SOPHIA_9P_INVALID;
        s->other.op = SOPHIA_APP_OPEN;
    }
}
