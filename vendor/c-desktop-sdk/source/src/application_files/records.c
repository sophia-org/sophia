#include "sophia_application_files.h"
#include "wire.h"
#include <string.h>

static uint64_t parse_name(const uint8_t *s)
{
    uint64_t value = 0;
    for (unsigned i = 0; i < 16; ++i) {
        unsigned c = s[i];
        if (c >= '0' && c <= '9')
            c -= '0';
        else if (c >= 'a' && c <= 'f')
            c -= 'a' - 10;
        else
            return 0;
        value = (value << 4) | c;
    }
    return value;
}

static int input(const struct sophia_app_record *r, uint8_t *p)
{
    int key = r->input == SOPHIA_APP_KEY, button = r->input == SOPHIA_APP_BUTTON;
    if (r->input < 1 || r->input > 6 || r->down > 1 || r->repeat > 1 || r->modifiers > 255 ||
        (r->repeat && !(key && r->down)) ||
        (!key && !button && (r->code || r->modifiers || r->down)) ||
        (key && (!r->code || r->code > 767)) || (button && (r->code < 272 || r->code > 276)) ||
        ((key || r->input == SOPHIA_APP_LEAVE) && (r->x || r->y)))
        return 0;
    p[6] = r->repeat;
    p[7] = (uint8_t)r->modifiers;
    p[32] = 16;
    p[34] = r->input;
    p[35] = r->down;
    app_put(p + 36, r->code, 4);
    app_put(p + 40, (uint32_t)r->x, 4);
    app_put(p + 44, (uint32_t)r->y, 4);
    return 1;
}

static int event(const struct sophia_app_record *r, uint8_t *p)
{
    uint8_t *b = p + 32;
    int leased = r->kind != SOPHIA_APP_CONFIGURE && r->kind != SOPHIA_APP_END &&
                 r->kind != SOPHIA_APP_CLOSE_REQUESTED;
    if (leased != !!r->lease)
        return 0;
    app_put(p + 16, r->lease, 8);
    app_put(p + 24, r->time_us, 8);
    switch (r->kind) {
    case SOPHIA_APP_CONFIGURE:
        app_put(b, r->width, 4);
        app_put(b + 4, r->height, 4);
        app_put(b + 8, r->scale, 4);
        return r->width && r->height && r->scale;
    case SOPHIA_APP_FOCUS:
        app_put(b, r->keymap, 4);
        app_put(b + 4, r->modifiers, 4);
        app_put(b + 8, r->group, 4);
        return r->keymap && r->modifiers <= 255;
    case SOPHIA_APP_UNFOCUS:
    case SOPHIA_APP_END:
        app_put(b, r->cause, 4);
        return r->cause && r->cause <= (r->kind == SOPHIA_APP_END ? 4u : 3u);
    case SOPHIA_APP_CANCEL:
        app_put(b, r->scope, 4);
        app_put(b + 4, r->cause, 4);
        return r->scope && r->scope <= 2 && r->cause && r->cause <= 3;
    case SOPHIA_APP_INPUT:
        return input(r, p);
    case SOPHIA_APP_CLOSE_REQUESTED:
        return 1;
    case SOPHIA_APP_LAYOUT:
        app_put(b, r->group, 4);
        return 1;
    default:
        return 0;
    }
}

static int body(const struct sophia_app_record *r, uint8_t *p)
{
    char *name = (char *)p + 16;
    if (r->stream == SOPHIA_APP_REQUEST && r->kind == SOPHIA_APP_RETIRE) {
        app_name(name, r->window);
        return !r->serial && r->window;
    }
    if (!r->serial)
        return 0;
    switch (r->stream) {
    case SOPHIA_APP_REQUEST:
        app_put(p + 16, r->width, 4);
        app_put(p + 20, r->height, 4);
        return r->kind == SOPHIA_APP_CREATE;
    case SOPHIA_APP_ANSWER:
        if (r->kind == SOPHIA_APP_RETIRED) {
            app_name(name, r->window);
            app_put(p + 32, r->cause, 4);
            return r->window && r->cause && r->cause <= 4;
        }
        if (!r->request)
            return 0;
        app_put(p + 16, r->request, 8);
        if (r->kind == SOPHIA_APP_CREATED) {
            app_name(name + 8, r->window);
            return r->window != 0;
        }
        app_put(p + 24, r->cause, 4);
        return r->kind == SOPHIA_APP_REFUSED && r->cause && r->cause <= 5;
    case SOPHIA_APP_ACK:
        return r->kind == SOPHIA_APP_ACK_KIND;
    case SOPHIA_APP_EVENT:
        return event(r, p);
    default:
        return 0;
    }
}

int sophia_app_encode(const struct sophia_app_record *r, uint8_t out[48])
{
    uint8_t p[48] = {'S', 'A', 'W', '1'};
    if (!r || !out || !body(r, p))
        return SOPHIA_9P_INVALID;
    app_put(p + 4, r->kind, 2);
    app_put(p + 8, r->serial, 8);
    memcpy(out, p, sizeof(p));
    return 0;
}

static int32_t coord(uint32_t v)
{
    return v <= INT32_MAX ? (int32_t)v : -1 - (int32_t)(UINT32_MAX - v);
}

static void parse_event(struct sophia_app_record *r, const uint8_t *p)
{
    uint32_t a = app_get(p + 32, 4), b = app_get(p + 36, 4), c = app_get(p + 40, 4);
    r->lease = app_get(p + 16, 8);
    r->time_us = app_get(p + 24, 8);
    switch (r->kind) {
    case SOPHIA_APP_CONFIGURE:
        r->width = a;
        r->height = b;
        r->scale = c;
        break;
    case SOPHIA_APP_FOCUS:
        r->keymap = a;
        r->modifiers = b;
        r->group = c;
        break;
    case SOPHIA_APP_LAYOUT:
        r->group = a;
        break;
    case SOPHIA_APP_END:
    case SOPHIA_APP_UNFOCUS:
        r->cause = a;
        break;
    case SOPHIA_APP_CANCEL:
        r->scope = a;
        r->cause = b;
        break;
    case SOPHIA_APP_INPUT:
        r->repeat = p[6];
        r->modifiers = p[7];
        r->input = p[34];
        r->down = p[35];
        r->code = b;
        r->x = coord(c);
        r->y = coord(app_get(p + 44, 4));
        break;
    }
}

int sophia_app_decode(enum sophia_app_stream stream, const void *data, size_t n,
                      struct sophia_app_record *out)
{
    const uint8_t *p = data;
    struct sophia_app_record r = {0};
    uint8_t check[48];
    if (!p || n != sizeof(check) || !out)
        return SOPHIA_9P_INVALID;
    r.stream = stream;
    r.kind = app_get(p + 4, 2);
    r.serial = app_get(p + 8, 8);
    if (stream == SOPHIA_APP_REQUEST && r.kind == SOPHIA_APP_CREATE) {
        r.width = app_get(p + 16, 4);
        r.height = app_get(p + 20, 4);
    } else if (stream == SOPHIA_APP_ANSWER && r.kind != SOPHIA_APP_RETIRED) {
        r.request = app_get(p + 16, 8);
        if (r.kind == SOPHIA_APP_CREATED)
            r.window = parse_name(p + 24);
        else
            r.cause = app_get(p + 24, 4);
    } else if (stream == SOPHIA_APP_REQUEST || stream == SOPHIA_APP_ANSWER) {
        r.window = parse_name(p + 16);
        if (stream == SOPHIA_APP_ANSWER)
            r.cause = app_get(p + 32, 4);
    } else if (stream == SOPHIA_APP_EVENT)
        parse_event(&r, p);
    /* Encoding supplies all constants and zeros every reserved byte. */
    if (sophia_app_encode(&r, check) || memcmp(check, p, n))
        return SOPHIA_9P_INVALID;
    *out = r;
    return 0;
}

int sophia_app_needs_ack(const struct sophia_app_record *r)
{
    return r && r->stream == SOPHIA_APP_EVENT && r->kind != SOPHIA_APP_END &&
           !(r->kind == SOPHIA_APP_INPUT &&
             (r->input == SOPHIA_APP_MOTION || r->input == SOPHIA_APP_SCROLL));
}
