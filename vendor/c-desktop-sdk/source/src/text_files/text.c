#include "../sophia_text_files.h"
#include <string.h>

enum { WALK = 1, OPEN, BIND, READ, EVENT, WRITE, ENDED, CLOSED };

static uint64_t get(const uint8_t *p, unsigned n)
{
    uint64_t v = 0;
    while (n--)
        v = v << 8 | p[n];
    return v;
}
static void put(uint8_t *p, uint64_t v, unsigned n)
{
    unsigned i;
    for (i = 0; i < n; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}
/* Well-formed UTF-8: no NUL, overlong form, surrogate or value past U+10FFFF. */
static int utf8(const uint8_t *s, size_t n)
{
    size_t i = 0, j, k;
    uint32_t v;
    while (i < n) {
        uint8_t c = s[i];
        if (!c)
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
        if ((k == 2 && (v < 0x800 || (v >= 0xd800 && v <= 0xdfff))) ||
            (k == 3 && (v < 0x10000 || v > 0x10ffff)))
            return 0;
        i += k + 1;
    }
    return 1;
}
/* Both offsets inside valid UTF-8 s and on character boundaries. */
static int range(const uint8_t *s, size_t n, uint16_t cursor, uint16_t anchor)
{
    return cursor <= n && anchor <= n && (cursor == n || (s[cursor] & 0xc0) != 0x80) &&
           (anchor == n || (s[anchor] & 0xc0) != 0x80);
}
/* in: owner to role. Returns nonzero when r is exactly valid. */
static int valid(uint16_t role, uint16_t bound, int in, const struct sophia_text_record *r)
{
    uint16_t k = r->kind, f = r->flags;
    int editor = role == SOPHIA_TEXT_EDITOR, at_rest = !r->cursor && !r->anchor;
    if ((!editor && role != SOPHIA_TEXT_METHOD) || r->text_bytes > SOPHIA_TEXT_MAX_TEXT ||
        r->context_bytes > SOPHIA_TEXT_MAX_CONTEXT || !utf8(r->text, r->text_bytes) ||
        !utf8(r->context, r->context_bytes))
        return 0;
    if (k == SOPHIA_TEXT_BIND)
        return !in && !r->lease && !r->event && !r->revision && !r->device && !r->keycode &&
               !r->keysym && !r->modifiers && !r->code && at_rest && !r->text_bytes &&
               !r->context_bytes && (editor ? f == 1 || f == 3 || f == 5 || f == 7 : f == 5);
    /* Every other frame needs a legal negotiated mask for the role. */
    if (editor ? bound != 1 && bound != 3 && bound != 5 && bound != 7 : bound != 5)
        return 0;
    if (!r->lease || !r->event || !r->revision)
        return 0;
    if (k != SOPHIA_TEXT_KEY && (r->device || r->keycode || r->keysym))
        return 0;
    if (k != SOPHIA_TEXT_KEY && k != SOPHIA_TEXT_EDIT && r->modifiers)
        return 0;
    if (k != SOPHIA_TEXT_KEY && k != SOPHIA_TEXT_EDIT && k != SOPHIA_TEXT_END && r->code)
        return 0;
    if (k != SOPHIA_TEXT_COMMIT && k != SOPHIA_TEXT_PREEDIT && k != SOPHIA_TEXT_COMPOSE &&
        r->text_bytes)
        return 0;
    if (k != SOPHIA_TEXT_ACK && k != SOPHIA_TEXT_COMPOSE && r->context_bytes)
        return 0;
    switch (k) {
    case SOPHIA_TEXT_FOCUS:
        return in && editor && f == bound && at_rest;
    case SOPHIA_TEXT_KEY:
        return in && editor && (bound & SOPHIA_TEXT_FLAG_KEYS) && !f && r->device &&
               r->keycode >= 1 && r->keycode <= 767 && !(r->modifiers & ~0x1fu) &&
               r->code >= 1 && r->code <= 3 && at_rest;
    case SOPHIA_TEXT_COMMIT:
        /* The owner alone sets repeat; only a method grant allows replacement.
         * The range is checked against the exact context by the client. */
        return in == editor && r->text_bytes &&
               !(f & ~(in ? 24u : (unsigned)SOPHIA_TEXT_FLAG_REPLACE)) &&
               (f & SOPHIA_TEXT_FLAG_REPLACE
                    ? (bound & SOPHIA_TEXT_FLAG_COMPOSE) && r->cursor <= SOPHIA_TEXT_MAX_CONTEXT &&
                          r->anchor <= SOPHIA_TEXT_MAX_CONTEXT
                    : at_rest);
    case SOPHIA_TEXT_PREEDIT:
        /* Composition reaches an editor only with bit 2; Cancel stays for Escape. */
        return in == editor && r->text_bytes && !f && (bound & SOPHIA_TEXT_FLAG_COMPOSE) &&
               range(r->text, r->text_bytes, r->cursor, r->anchor);
    case SOPHIA_TEXT_CANCEL:
        return in == editor && !f && at_rest;
    case SOPHIA_TEXT_EDIT:
        return in && editor && !(f & ~(unsigned)SOPHIA_TEXT_FLAG_REPEAT) && r->code >= 1 &&
               r->code <= 6 && !(r->modifiers & ~1u) && (!r->modifiers || r->code <= 4) &&
               at_rest;
    case SOPHIA_TEXT_END:
        return in && !f && r->code >= 1 && r->code <= 7 && at_rest;
    case SOPHIA_TEXT_ACK:
        return !in && editor && !f &&
               (r->context_bytes ? (bound & SOPHIA_TEXT_FLAG_COMPOSE) &&
                                       range(r->context, r->context_bytes, r->cursor, r->anchor)
                                 : at_rest);
    case SOPHIA_TEXT_COMPOSE:
        return in && !editor && r->text_bytes && !(f & ~(unsigned)SOPHIA_TEXT_FLAG_REPEAT) &&
               range(r->context, r->context_bytes, r->cursor, r->anchor);
    default:
        return 0;
    }
}
int sophia_text_encode(uint16_t role, uint16_t bound, const struct sophia_text_record *r,
                       void *out, size_t capacity, size_t *length)
{
    uint8_t *b = out;
    size_t total;
    if (!r || !b || !length || !valid(role, bound, 0, r))
        return SOPHIA_9P_ARGUMENT;
    total = SOPHIA_TEXT_HEADER_BYTES + r->text_bytes + r->context_bytes;
    if (capacity < total)
        return SOPHIA_9P_ARGUMENT;
    memcpy(b, "STX1", 4);
    put(b + 4, r->kind, 2);
    put(b + 6, r->flags, 2);
    put(b + 8, r->lease, 8);
    put(b + 16, r->event, 8);
    put(b + 24, r->revision, 8);
    put(b + 32, r->device, 8);
    put(b + 40, r->keycode, 4);
    put(b + 44, r->keysym, 4);
    put(b + 48, r->modifiers, 2);
    put(b + 50, r->code, 2);
    put(b + 52, r->cursor, 2);
    put(b + 54, r->anchor, 2);
    put(b + 56, r->text_bytes, 2);
    put(b + 58, r->context_bytes, 2);
    memcpy(b + 60, r->text, r->text_bytes);
    memcpy(b + 60 + r->text_bytes, r->context, r->context_bytes);
    *length = total;
    return 0;
}
int sophia_text_decode(uint16_t role, uint16_t bound, const void *in, size_t length,
                       struct sophia_text_record *r)
{
    const uint8_t *b = in;
    if (!b || !r)
        return SOPHIA_9P_ARGUMENT;
    memset(r, 0, sizeof *r);
    if (length < SOPHIA_TEXT_HEADER_BYTES || memcmp(b, "STX1", 4))
        return SOPHIA_9P_INVALID;
    r->kind = (uint16_t)get(b + 4, 2);
    r->flags = (uint16_t)get(b + 6, 2);
    r->lease = get(b + 8, 8);
    r->event = get(b + 16, 8);
    r->revision = get(b + 24, 8);
    r->device = get(b + 32, 8);
    r->keycode = (uint32_t)get(b + 40, 4);
    r->keysym = (uint32_t)get(b + 44, 4);
    r->modifiers = (uint16_t)get(b + 48, 2);
    r->code = (uint16_t)get(b + 50, 2);
    r->cursor = (uint16_t)get(b + 52, 2);
    r->anchor = (uint16_t)get(b + 54, 2);
    r->text_bytes = (uint16_t)get(b + 56, 2);
    r->context_bytes = (uint16_t)get(b + 58, 2);
    if (r->text_bytes > SOPHIA_TEXT_MAX_TEXT || r->context_bytes > SOPHIA_TEXT_MAX_CONTEXT ||
        length != SOPHIA_TEXT_HEADER_BYTES + (size_t)r->text_bytes + r->context_bytes) {
        memset(r, 0, sizeof *r);
        return SOPHIA_9P_INVALID;
    }
    memcpy(r->text, b + 60, r->text_bytes);
    memcpy(r->context, b + 60 + r->text_bytes, r->context_bytes);
    if (valid(role, bound, 1, r))
        return 0;
    memset(r, 0, sizeof *r);
    return SOPHIA_9P_INVALID;
}

static int drive(struct sophia_text *s)
{
    const char *name = s->role == SOPHIA_TEXT_EDITOR ? "text-v1" : "compose-v1";
    int r;
    switch (s->stage) {
    case WALK:
        r = sophia_9p_walk(s->wire, s->root, &name, 1, &s->pending, &s->fid);
        break;
    case OPEN:
        r = sophia_9p_lopen(s->wire, s->fid, 2, &s->pending);
        break;
    case BIND:
    case WRITE:
        r = sophia_9p_write_secret(s->wire, s->fid, 0, s->out, s->out_bytes, &s->pending);
        memset(s->out, 0, sizeof s->out);
        break;
    case READ:
        r = sophia_9p_read(s->wire, s->fid, 0, SOPHIA_TEXT_MAX_RECORD, &s->pending);
        break;
    default:
        return 0;
    }
    if (r)
        return r < 0 ? r : SOPHIA_9P_INVALID;
    s->active = 1;
    return 0;
}
/* Lease, event and revision order for one received record. */
static int ordered(struct sophia_text *s, const struct sophia_text_record *e)
{
    if (s->lease && e->lease != s->lease)
        return 0;
    /* End may interrupt an unacknowledged event; an initial End is allowed. */
    if (e->kind == SOPHIA_TEXT_END)
        return !s->lease || (e->event > s->last_event && e->revision >= s->revision);
    if (e->event <= s->last_event)
        return 0;
    if (s->role == SOPHIA_TEXT_METHOD)
        return e->revision > s->revision;
    /* Focus comes first and once; each Ack advances revision by one. */
    return (e->kind == SOPHIA_TEXT_FOCUS) == !s->lease && e->revision == s->revision + 1 &&
           (e->kind != SOPHIA_TEXT_COMMIT || !(e->flags & SOPHIA_TEXT_FLAG_REPLACE) ||
            range(s->snapshot, s->snapshot_bytes, e->cursor, e->anchor));
}
static int accept(struct sophia_text *s, const struct sophia_9p_reply *r)
{
    if (r->type == 7) {
        s->remote_error = r->error;
        return SOPHIA_TEXT_REMOTE;
    }
    switch (s->stage) {
    case WALK:
        if (r->type != 111 || r->count != 1 || r->qid.type)
            return SOPHIA_9P_INVALID;
        s->stage = OPEN;
        return 0;
    case OPEN:
        if (r->type != 13 || r->qid.type || (r->iounit && r->iounit < SOPHIA_TEXT_MAX_RECORD))
            return SOPHIA_9P_INVALID;
        s->stage = BIND;
        return 0;
    case BIND:
    case WRITE:
        /* A write the peer cannot account for ends the connection. */
        if (r->type != 119 || r->count != s->out_bytes)
            return SOPHIA_9P_INVALID;
        s->stage = READ;
        return 0;
    case READ:
        if (r->type != 117 || !r->count || !r->data ||
            sophia_text_decode(s->role, s->flags, r->data, r->count, &s->event) ||
            !ordered(s, &s->event))
            return SOPHIA_9P_INVALID;
        if (s->event.kind == SOPHIA_TEXT_END) {
            s->stage = ENDED;
            return 0;
        }
        s->lease = s->event.lease;
        s->last_event = s->event.event;
        if (s->role == SOPHIA_TEXT_METHOD)
            s->revision = s->event.revision;
        s->stage = EVENT;
        return 0;
    default:
        return SOPHIA_9P_INVALID;
    }
}
int sophia_text_init(struct sophia_text *s, struct sophia_9p_client *w, uint32_t root,
                     uint16_t role, uint16_t flags)
{
    struct sophia_text_record bind;
    size_t i;
    if (!s || !w || w->terminal || w->msize < SOPHIA_TEXT_MIN_MSIZE || root == SOPHIA_9P_NOFID)
        return SOPHIA_9P_ARGUMENT;
    for (i = 0; i < 2u * w->capacity; i++)
        if (w->slots[i].state)
            return SOPHIA_9P_ARGUMENT;
    memset(s, 0, sizeof *s);
    memset(&bind, 0, sizeof bind);
    bind.kind = SOPHIA_TEXT_BIND;
    bind.flags = flags;
    if (sophia_text_encode(role, flags, &bind, s->out, sizeof s->out, &s->out_bytes))
        return SOPHIA_9P_ARGUMENT;
    s->wire = w;
    s->root = root;
    s->fid = SOPHIA_9P_NOFID;
    s->role = role;
    s->flags = flags;
    s->stage = WALK;
    return s->error = drive(s);
}
int sophia_text_dispatch(struct sophia_text *s, size_t budget)
{
    struct sophia_9p_reply reply;
    int r;
    if (!s)
        return SOPHIA_9P_ARGUMENT;
    if (s->error || s->stage == EVENT || s->stage == ENDED)
        return s->error;
    r = sophia_9p_service(s->wire, budget);
    if (r < 0)
        return s->error = r;
    r = sophia_9p_peek(s->wire, &reply);
    if (r == SOPHIA_9P_AGAIN)
        return 0;
    if (r)
        return s->error = r;
    if (!s->active || reply.handle.slot != s->pending.slot ||
        reply.handle.serial != s->pending.serial)
        return s->error = SOPHIA_9P_INVALID;
    r = accept(s, &reply);
    s->active = 0;
    if (sophia_9p_consume(s->wire, reply.handle) && !r)
        r = SOPHIA_9P_INVALID;
    if (r)
        return s->error = r;
    return s->error = drive(s);
}
int sophia_text_wants_write(const struct sophia_text *s)
{
    return s && !s->error && s->wire && sophia_9p_wants_write(s->wire);
}
int sophia_text_event(const struct sophia_text *s, const struct sophia_text_record **e)
{
    if (!s || !e || s->error || (s->stage != EVENT && s->stage != ENDED))
        return 0;
    *e = &s->event;
    return 1;
}
static int answer(struct sophia_text *s, struct sophia_text_record *a)
{
    a->lease = s->event.lease;
    a->event = s->event.event;
    a->revision = s->event.revision;
    if (sophia_text_encode(s->role, s->flags, a, s->out, sizeof s->out, &s->out_bytes))
        return SOPHIA_9P_ARGUMENT;
    if (s->role == SOPHIA_TEXT_EDITOR) {
        /* The acknowledged context bounds the next replacement Commit. */
        memcpy(s->snapshot, a->context, sizeof s->snapshot);
        s->snapshot_bytes = a->context_bytes;
        s->revision = a->revision;
    }
    memset(&s->event, 0, sizeof s->event);
    s->stage = WRITE;
    return s->error = drive(s);
}
int sophia_text_ack(struct sophia_text *s, const void *context, uint16_t context_bytes,
                    uint16_t cursor, uint16_t anchor)
{
    struct sophia_text_record a;
    int r;
    if (!s || s->error || s->role != SOPHIA_TEXT_EDITOR || s->stage != EVENT ||
        (context_bytes && !context) || context_bytes > SOPHIA_TEXT_MAX_CONTEXT)
        return SOPHIA_9P_ARGUMENT;
    memset(&a, 0, sizeof a);
    a.kind = SOPHIA_TEXT_ACK;
    a.cursor = cursor;
    a.anchor = anchor;
    a.context_bytes = context_bytes;
    if (context_bytes)
        memcpy(a.context, context, context_bytes);
    r = answer(s, &a);
    memset(&a, 0, sizeof a);
    return r;
}
int sophia_text_answer(struct sophia_text *s, uint16_t kind, uint16_t flags, const void *text,
                       uint16_t text_bytes, uint16_t cursor, uint16_t anchor)
{
    struct sophia_text_record a;
    int r;
    if (!s || s->error || s->role != SOPHIA_TEXT_METHOD || s->stage != EVENT ||
        (text_bytes && !text) || text_bytes > SOPHIA_TEXT_MAX_TEXT ||
        (kind == SOPHIA_TEXT_COMMIT && (flags & SOPHIA_TEXT_FLAG_REPLACE) &&
         !range(s->event.context, s->event.context_bytes, cursor, anchor)))
        return SOPHIA_9P_ARGUMENT;
    memset(&a, 0, sizeof a);
    a.kind = kind;
    a.flags = flags;
    a.cursor = cursor;
    a.anchor = anchor;
    a.text_bytes = text_bytes;
    if (text_bytes)
        memcpy(a.text, text, text_bytes);
    r = answer(s, &a);
    memset(&a, 0, sizeof a);
    return r;
}
void sophia_text_close(struct sophia_text *s)
{
    if (!s)
        return;
    memset(&s->event, 0, sizeof s->event);
    memset(s->snapshot, 0, sizeof s->snapshot);
    memset(s->out, 0, sizeof s->out);
    s->snapshot_bytes = 0;
    s->stage = CLOSED;
    if (!s->error)
        s->error = SOPHIA_9P_CLOSED;
}
