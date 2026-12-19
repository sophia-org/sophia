#include "../sophia_portal_policy.h"
#include <errno.h>
#include <string.h>

enum { WALK = 1, OPEN, READY, READ, QUESTION, WRITE, CLOSED };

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
int sophia_policy_decode(const void *in, size_t length, struct sophia_policy_question *q)
{
    const uint8_t *b = in;
    if (!b || !q)
        return SOPHIA_9P_ARGUMENT;
    memset(q, 0, sizeof *q);
    if (length != SOPHIA_POLICY_QUESTION_BYTES || memcmp(b, "SPQ1", 4) || get(b + 6, 2))
        return SOPHIA_9P_INVALID;
    q->operation = (uint16_t)get(b + 4, 2);
    q->generation = get(b + 8, 8);
    q->question = get(b + 16, 8);
    q->source = get(b + 24, 8);
    q->destination = get(b + 32, 8);
    q->source_generation = get(b + 40, 8);
    q->declared_bytes = get(b + 48, 8);
    q->remaining_ms = get(b + 56, 8);
    if (q->operation >= 1 && q->operation <= 7 && q->generation && q->question && q->source &&
        q->destination && q->source != q->destination && q->source_generation &&
        q->remaining_ms >= 1 && q->remaining_ms <= SOPHIA_POLICY_MAX_REMAINING)
        return 0;
    memset(q, 0, sizeof *q);
    return SOPHIA_9P_INVALID;
}
int sophia_policy_encode(uint16_t decision, uint64_t generation, uint64_t question, void *out,
                         size_t capacity, size_t *length)
{
    uint8_t *b = out;
    if (!b || !length || capacity < SOPHIA_POLICY_ANSWER_BYTES ||
        (decision != SOPHIA_POLICY_DENY && decision != SOPHIA_POLICY_ALLOW_ONCE) ||
        !generation || !question)
        return SOPHIA_9P_ARGUMENT;
    memcpy(b, "SPA1", 4);
    put(b + 4, decision, 2);
    put(b + 6, 0, 2);
    put(b + 8, generation, 8);
    put(b + 16, question, 8);
    *length = SOPHIA_POLICY_ANSWER_BYTES;
    return 0;
}

static int drive(struct sophia_policy *s)
{
    static const char *name = "policy-v1";
    int r;
    switch (s->stage) {
    case WALK:
        r = sophia_9p_walk(s->wire, s->root, &name, 1, &s->pending, &s->fid);
        break;
    case OPEN:
        r = sophia_9p_lopen(s->wire, s->fid, 2, &s->pending);
        break;
    case READ:
        r = sophia_9p_read(s->wire, s->fid, 0, SOPHIA_POLICY_QUESTION_BYTES, &s->pending);
        break;
    case WRITE:
        r = sophia_9p_write(s->wire, s->fid, 0, s->out, sizeof s->out, &s->pending);
        break;
    default:
        return 0;
    }
    if (r)
        return r < 0 ? r : SOPHIA_9P_INVALID;
    s->active = 1;
    return 0;
}
/* Expiry is terminal: the latched error stops every later read, write and
 * service call. */
static int expire(struct sophia_policy *s)
{
    memset(&s->current, 0, sizeof s->current);
    memset(s->out, 0, sizeof s->out);
    return s->error = SOPHIA_POLICY_EXPIRED;
}
static int accept(struct sophia_policy *s, const struct sophia_9p_reply *r, uint64_t now)
{
    struct sophia_policy_question *q = &s->current;
    if (r->type == 7) {
        /* EAGAIN on a read is the idle answer; everything else is terminal. */
        if (s->stage == READ && r->error == EAGAIN) {
            s->idle = 1;
            s->stage = READY;
            return 0;
        }
        s->remote_error = r->error;
        return SOPHIA_POLICY_REMOTE;
    }
    switch (s->stage) {
    case WALK:
        if (r->type != 111 || r->count != 1 || r->qid.type)
            return SOPHIA_9P_INVALID;
        s->stage = OPEN;
        return 0;
    case OPEN:
        if (r->type != 13 || r->qid.type ||
            (r->iounit && r->iounit < SOPHIA_POLICY_MIN_IOUNIT))
            return SOPHIA_9P_INVALID;
        s->stage = READY;
        return 0;
    case READ:
        /* The provisioned grant only; question numbers only rise, so a stale or
         * already answered question is refused rather than answered again. */
        if (r->type != 117 || !r->data || sophia_policy_decode(r->data, r->count, q) ||
            q->generation != s->generation || q->question <= s->answered) {
            memset(q, 0, sizeof *q);
            return SOPHIA_9P_INVALID;
        }
        /* Counted from the poll, so a delayed reply can only shorten it. */
        s->deadline = q->deadline_ms = s->read_at + q->remaining_ms;
        if (now >= s->deadline)
            return SOPHIA_POLICY_EXPIRED;
        s->stage = QUESTION;
        return 0;
    case WRITE:
        /* Only a full Rwrite acknowledges; an uncertain write is never replayed. */
        if (r->type != 119 || r->count != SOPHIA_POLICY_ANSWER_BYTES)
            return SOPHIA_9P_INVALID;
        s->deadline = 0;
        s->stage = READY;
        return 0;
    default:
        return SOPHIA_9P_INVALID;
    }
}
int sophia_policy_init(struct sophia_policy *s, struct sophia_9p_client *w, uint32_t root,
                       uint64_t generation, uint64_t now_ms)
{
    size_t i;
    if (!s || !w || w->terminal || w->msize < SOPHIA_POLICY_MIN_MSIZE ||
        root == SOPHIA_9P_NOFID || !generation)
        return SOPHIA_9P_ARGUMENT;
    for (i = 0; i < 2u * w->capacity; i++)
        if (w->slots[i].state)
            return SOPHIA_9P_ARGUMENT;
    memset(s, 0, sizeof *s);
    s->wire = w;
    s->root = root;
    s->fid = SOPHIA_9P_NOFID;
    s->generation = generation;
    s->clock = now_ms;
    s->stage = WALK;
    return s->error = drive(s);
}
int sophia_policy_dispatch(struct sophia_policy *s, size_t budget, uint64_t now_ms)
{
    struct sophia_9p_reply reply;
    int r;
    if (!s)
        return SOPHIA_9P_ARGUMENT;
    if (s->error)
        return s->error;
    if (now_ms < s->clock)
        return SOPHIA_9P_ARGUMENT;
    s->clock = now_ms;
    /* Before any I/O: an unanswered, queued or unacknowledged answer expires. */
    if ((s->stage == QUESTION || s->stage == WRITE) && now_ms >= s->deadline)
        return expire(s);
    if (!s->active)
        return 0;
    r = sophia_9p_service(s->wire, budget);
    if (r < 0)
        return s->error = r;
    r = sophia_9p_peek(s->wire, &reply);
    if (r == SOPHIA_9P_AGAIN)
        return 0;
    if (r)
        return s->error = r;
    if (reply.handle.slot != s->pending.slot || reply.handle.serial != s->pending.serial)
        return s->error = SOPHIA_9P_INVALID;
    r = accept(s, &reply, now_ms);
    s->active = 0;
    if (sophia_9p_consume(s->wire, reply.handle) && !r)
        r = SOPHIA_9P_INVALID;
    if (r == SOPHIA_POLICY_EXPIRED)
        return expire(s);
    if (r) {
        memset(&s->current, 0, sizeof s->current);
        return s->error = r;
    }
    return s->error = drive(s);
}
int sophia_policy_wants_write(const struct sophia_policy *s)
{
    return s && !s->error && s->wire && sophia_9p_wants_write(s->wire);
}
int sophia_policy_ready(const struct sophia_policy *s)
{
    return s && !s->error && s->stage == READY;
}
int sophia_policy_idle(const struct sophia_policy *s)
{
    return sophia_policy_ready(s) && s->idle;
}
int sophia_policy_poll(struct sophia_policy *s, uint64_t now_ms)
{
    if (!sophia_policy_ready(s) || now_ms < s->clock)
        return SOPHIA_9P_ARGUMENT;
    s->idle = 0;
    s->clock = s->read_at = now_ms;
    s->stage = READ;
    return s->error = drive(s);
}
int sophia_policy_question(const struct sophia_policy *s,
                           const struct sophia_policy_question **q)
{
    if (!s || !q || s->error || s->stage != QUESTION)
        return 0;
    *q = &s->current;
    return 1;
}
int sophia_policy_answer(struct sophia_policy *s, uint16_t decision, uint64_t generation,
                         uint64_t question, uint64_t now_ms)
{
    size_t length;
    /* A decision for any other question, earlier or later, leaves this one
     * outstanding. */
    if (!s || s->error || s->stage != QUESTION || now_ms < s->clock ||
        generation != s->current.generation || question != s->current.question ||
        sophia_policy_encode(decision, generation, question, s->out, sizeof s->out, &length))
        return SOPHIA_9P_ARGUMENT;
    s->clock = now_ms;
    if (now_ms >= s->deadline)
        return expire(s);
    /* The decision is spent once sent, acknowledged or not. */
    s->answered = s->current.question;
    memset(&s->current, 0, sizeof s->current);
    s->stage = WRITE;
    return s->error = drive(s);
}
void sophia_policy_close(struct sophia_policy *s)
{
    if (!s)
        return;
    memset(&s->current, 0, sizeof s->current);
    memset(s->out, 0, sizeof s->out);
    s->stage = CLOSED;
    if (!s->error)
        s->error = SOPHIA_9P_CLOSED;
}
