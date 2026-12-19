#define _POSIX_C_SOURCE 200809L
#include "notification_internal.h"
#include <string.h>

static const char *const name = "notify-v1";

int sophia_notify_sender_init(struct sophia_notify_sender *s, struct sophia_9p_client *w,
                              uint32_t root, uint64_t grant, uint64_t deadline_ms,
                              uint64_t now_ms)
{
    int r;
    if (!s || !grant)
        return SOPHIA_9P_ARGUMENT;
    memset(s, 0, sizeof *s);
    if ((r = p9n_init(&s->link, w, root, deadline_ms, now_ms))) {
        s->link.stage = P9N_FINISHED;
        return r;
    }
    s->grant = grant;
    return p9n_drive(&s->link, name, 2, NULL);
}
int sophia_notify_sender_ready(const struct sophia_notify_sender *s)
{
    return s && !s->link.error && !s->done && s->link.stage == P9N_READY;
}
int sophia_notify_sender_idle(const struct sophia_notify_sender *s)
{
    return sophia_notify_sender_ready(s) && s->link.idle;
}
/* Encodes one SNN1 into out. Zero if the content breaks the contract. */
static uint32_t encode(uint8_t *out, uint64_t grant, uint64_t number, uint64_t generation,
                       const struct sophia_notify_content *c)
{
    const struct sophia_notify_text *strings[2 + SOPHIA_NOTIFY_MAX_LABELS];
    static const uint16_t min[] = {1, 0, 1, 1, 1, 1};
    static const uint16_t max[] = {SOPHIA_NOTIFY_MAX_SUMMARY, SOPHIA_NOTIFY_MAX_BODY,
                                   SOPHIA_NOTIFY_MAX_LABEL,   SOPHIA_NOTIFY_MAX_LABEL,
                                   SOPHIA_NOTIFY_MAX_LABEL,   SOPHIA_NOTIFY_MAX_LABEL};
    uint32_t at = SOPHIA_NOTIFY_HEADER_BYTES;
    unsigned i;
    if (!c || c->urgency < SOPHIA_NOTIFY_LOW || c->urgency > SOPHIA_NOTIFY_CRITICAL ||
        c->label_count > SOPHIA_NOTIFY_MAX_LABELS)
        return 0;
    strings[0] = &c->summary;
    strings[1] = &c->body;
    for (i = 0; i < c->label_count; i++)
        strings[2 + i] = c->labels + i;
    for (i = 0; i < 2u + c->label_count; i++) {
        const struct sophia_notify_text *t = strings[i];
        if (t->length < min[i] || t->length > max[i] || (t->length && !t->bytes) ||
            (t->length && !p9n_text(t->bytes, t->length)))
            return 0;
        p9n_put(out + at, t->length, 2);
        if (t->length)
            memcpy(out + at + 2, t->bytes, t->length);
        at += 2u + t->length;
    }
    memcpy(out, "SNN1", 4);
    p9n_put(out + 4, c->urgency, 2);
    p9n_put(out + 6, c->label_count, 2);
    p9n_put(out + 8, grant, 8);
    p9n_put(out + 16, number, 8);
    p9n_put(out + 24, generation, 8);
    return at;
}
int sophia_notify_publish(struct sophia_notify_sender *s, uint64_t grant, uint64_t number,
                          uint64_t generation, const struct sophia_notify_content *c,
                          uint64_t deadline_ms, uint64_t now_ms)
{
    uint8_t staged[SOPHIA_NOTIFY_READ_BYTES];
    uint32_t length;
    int r;
    if (!sophia_notify_sender_ready(s) || grant != s->grant || !number || deadline_ms <= now_ms)
        return SOPHIA_9P_ARGUMENT;
    /* The first is generation 1. A replacement adds exactly one, never wraps. */
    if (s->published ? number != s->number || generation != s->generation + 1 || !generation
                     : generation != 1)
        return SOPHIA_9P_ARGUMENT;
    if (!(length = encode(staged, grant, number, generation, c))) {
        memset(staged, 0, sizeof staged);
        return SOPHIA_9P_ARGUMENT;
    }
    memcpy(s->out, staged, length);
    memset(staged, 0, sizeof staged);
    s->number = number;
    s->next_generation = generation;
    s->next_labels = c->label_count;
    if ((r = p9n_start(&s->link, P9N_WRITE, s->out, length, deadline_ms, now_ms)))
        memset(s->out, 0, sizeof s->out);
    return r;
}
int sophia_notify_sender_poll(struct sophia_notify_sender *s, uint64_t deadline_ms,
                              uint64_t now_ms)
{
    if (!sophia_notify_sender_ready(s) || !s->published || deadline_ms <= now_ms)
        return SOPHIA_9P_ARGUMENT;
    return p9n_start(&s->link, P9N_READ, NULL, 0, deadline_ms, now_ms);
}
static int result(struct sophia_notify_sender *s, const uint8_t *b, uint32_t n)
{
    uint16_t outcome, index;
    if (n != SOPHIA_NOTIFY_RESULT_BYTES || memcmp(b, "SNR1", 4) || p9n_get(b + 8, 8) != s->grant ||
        p9n_get(b + 16, 8) != s->number || p9n_get(b + 24, 8) != s->generation)
        return SOPHIA_9P_INVALID;
    outcome = (uint16_t)p9n_get(b + 4, 2);
    index = (uint16_t)p9n_get(b + 6, 2);
    if (outcome < SOPHIA_NOTIFY_ACTIVATED || outcome > SOPHIA_NOTIFY_REFUSED ||
        (outcome == SOPHIA_NOTIFY_ACTIVATED ? !index || index > s->labels : index != 0))
        return SOPHIA_9P_INVALID;
    s->result.outcome = outcome;
    s->result.index = index;
    s->result.grant = s->grant;
    s->result.number = s->number;
    s->result.generation = s->generation;
    s->done = 1;
    return 0;
}
int sophia_notify_sender_dispatch(struct sophia_notify_sender *s, size_t budget, uint64_t now_ms)
{
    struct sophia_9p_reply reply;
    int r, verdict = SOPHIA_9P_INVALID;
    if (!s || !s->link.wire)
        return SOPHIA_9P_ARGUMENT;
    if ((r = p9n_step(&s->link, budget, now_ms, name, 2, &reply)) != 1) {
        /* A terminal error leaves no staged text behind. */
        if (r < 0)
            memset(s->out, 0, sizeof s->out);
        return r;
    }
    if (s->link.stage == P9N_WRITE) {
        /* Only the full length acknowledges. Then it is the current one. */
        if (reply.type == 119 && reply.count == s->link.length) {
            s->generation = s->next_generation;
            s->labels = s->next_labels;
            s->published = 1;
            verdict = 0;
        }
        memset(s->out, 0, s->link.length);
    } else if (reply.type == 117 && reply.data) {
        verdict = result(s, reply.data, reply.count);
    }
    s->link.stage = s->done ? P9N_FINISHED : P9N_READY;
    return p9n_finish(&s->link, &reply, verdict);
}
int sophia_notify_published(const struct sophia_notify_sender *s, uint64_t *number,
                            uint64_t *generation)
{
    if (!s || !s->published || s->link.error)
        return 0;
    if (number)
        *number = s->number;
    if (generation)
        *generation = s->generation;
    return 1;
}
int sophia_notify_sender_result(const struct sophia_notify_sender *s,
                                const struct sophia_notify_result **out)
{
    if (!s || !out || !s->done || s->link.error)
        return 0;
    *out = &s->result;
    return 1;
}
int sophia_notify_sender_wants_write(const struct sophia_notify_sender *s)
{
    return s && !s->link.error && s->link.wire && sophia_9p_wants_write(s->link.wire);
}
void sophia_notify_sender_close(struct sophia_notify_sender *s)
{
    if (!s)
        return;
    p9n_close(&s->link);
    memset(s->out, 0, sizeof s->out);
}
