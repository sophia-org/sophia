#define _POSIX_C_SOURCE 200809L
#include "notification_internal.h"
#include <string.h>

static const char *const name = "notices-v1";

int sophia_notify_presenter_init(struct sophia_notify_presenter *p, struct sophia_9p_client *w,
                                 uint32_t root, uint64_t grant, uint64_t deadline_ms,
                                 uint64_t now_ms)
{
    int r;
    if (!p || !grant)
        return SOPHIA_9P_ARGUMENT;
    memset(p, 0, sizeof *p);
    if ((r = p9n_init(&p->link, w, root, deadline_ms, now_ms))) {
        p->link.stage = P9N_FINISHED;
        return r;
    }
    p->grant = grant;
    return p9n_drive(&p->link, name, 0, NULL);
}
int sophia_notify_presenter_ready(const struct sophia_notify_presenter *p)
{
    return p && !p->link.error && p->link.stage == P9N_READY;
}
int sophia_notify_presenter_idle(const struct sophia_notify_presenter *p)
{
    return sophia_notify_presenter_ready(p) && p->link.idle;
}
/* Removal scrubs the text. The ticket stays retired. */
static void withdraw(struct sophia_notify_presenter *p)
{
    p->shown = 0;
    memset(&p->notice, 0, sizeof p->notice);
    memset(p->shown_bytes, 0, sizeof p->shown_bytes);
    p->shown_length = 0;
}
int sophia_notify_presenter_poll(struct sophia_notify_presenter *p, uint64_t deadline_ms,
                                 uint64_t now_ms)
{
    int r;
    /* A read start whose lifetime would overflow is refused before I/O. */
    if (!sophia_notify_presenter_ready(p) || deadline_ms <= now_ms ||
        now_ms > UINT64_MAX - SOPHIA_NOTIFY_MAX_REMAINING_MS)
        return SOPHIA_9P_ARGUMENT;
    /* The lifetime counts from the start of this read. */
    p->started = now_ms;
    if ((r = p9n_start(&p->link, P9N_READ, NULL, 0, deadline_ms, now_ms)))
        withdraw(p);
    return r;
}
/* Bytes that must repeat exactly: magic through generation except the
 * grant, the namespace, the reserved word and the strings. */
static int same(const struct sophia_notify_presenter *p, const uint8_t *b, uint32_t n)
{
    return n == p->shown_length && !memcmp(b, p->shown_bytes, 40) &&
           !memcmp(b + 44, p->shown_bytes + 44, n - 44);
}
static int display(struct sophia_notify_presenter *p, const uint8_t *b, uint32_t n)
{
    struct sophia_notify_notice next;
    uint64_t ticket, remaining, deadline;
    uint16_t urgency, count;
    if (n < SOPHIA_NOTIFY_DISPLAY_HEADER_BYTES || n > SOPHIA_NOTIFY_READ_BYTES ||
        memcmp(b, "SND1", 4) || p9n_get(b + 8, 8) != p->grant)
        return SOPHIA_9P_INVALID;
    urgency = (uint16_t)p9n_get(b + 4, 2);
    count = (uint16_t)p9n_get(b + 6, 2);
    ticket = p9n_get(b + 16, 8);
    remaining = p9n_get(b + 40, 4);
    memset(&next, 0, sizeof next);
    if (urgency < SOPHIA_NOTIFY_LOW || urgency > SOPHIA_NOTIFY_CRITICAL ||
        count > SOPHIA_NOTIFY_MAX_LABELS || !ticket || ticket > SOPHIA_NOTIFY_MAX_TICKET ||
        !p9n_get(b + 24, 8) || !p9n_get(b + 32, 8) || !remaining ||
        remaining > SOPHIA_NOTIFY_MAX_REMAINING_MS || p9n_get(b + 44, 4) ||
        !p9n_strings(b, SOPHIA_NOTIFY_DISPLAY_HEADER_BYTES, n, count, &next.summary, &next.body,
                     next.labels))
        return SOPHIA_9P_INVALID;
    if (ticket < p->highest)
        return SOPHIA_9P_INVALID;
    deadline = p->started + remaining;
    if (ticket == p->highest) {
        if (!p->shown) {
            /* Removed or expired. A late reply cannot restore it. */
            return 0;
        }
        if (!same(p, b, n))
            return SOPHIA_9P_INVALID;
        if (deadline < p->notice.deadline_ms)
            p->notice.deadline_ms = deadline;
        return 0;
    }
    /* A new admission replaces whatever was shown. */
    withdraw(p);
    memcpy(p->shown_bytes, b, n);
    p->shown_length = n;
    p9n_strings(p->shown_bytes, SOPHIA_NOTIFY_DISPLAY_HEADER_BYTES, n, count, &next.summary,
                &next.body, next.labels);
    next.urgency = urgency;
    next.label_count = count;
    next.ticket = ticket;
    next.generation = p9n_get(b + 24, 8);
    next.source_namespace = p9n_get(b + 32, 8);
    next.deadline_ms = deadline;
    p->notice = next;
    p->highest = ticket;
    p->shown = 1;
    return 0;
}
int sophia_notify_presenter_dispatch(struct sophia_notify_presenter *p, size_t budget,
                                     uint64_t now_ms)
{
    struct sophia_9p_reply reply;
    int r, verdict = SOPHIA_9P_INVALID;
    if (!p || !p->link.wire)
        return SOPHIA_9P_ARGUMENT;
    r = p9n_step(&p->link, budget, now_ms, name, 0, &reply);
    /* Idle, expiry or loss removes the notice. */
    if (r < 0 || (p->link.idle && p->link.stage == P9N_READY))
        withdraw(p);
    if (r != 1)
        return r;
    if (reply.type == 117 && reply.data)
        verdict = display(p, reply.data, reply.count);
    if (verdict)
        withdraw(p);
    p->link.stage = P9N_READY;
    if ((r = p9n_finish(&p->link, &reply, verdict)))
        withdraw(p);
    return r;
}
int sophia_notify_presenter_notice(struct sophia_notify_presenter *p, uint64_t now_ms,
                                   const struct sophia_notify_notice **out)
{
    if (!p || !out)
        return 0;
    /* Every call advances the one clock. Reversal, or an operation past
     * its deadline, is terminal even with nothing shown. */
    if (p->link.error || p9n_tick(&p->link, now_ms)) {
        withdraw(p);
        return 0;
    }
    if (!p->shown)
        return 0;
    if (now_ms >= p->notice.deadline_ms) {
        withdraw(p);
        return 0;
    }
    *out = &p->notice;
    return 1;
}
uint64_t sophia_notify_target_id(const struct sophia_notify_notice *n, uint16_t index)
{
    if (!n || !n->ticket || n->ticket > SOPHIA_NOTIFY_MAX_TICKET ||
        !(index == SOPHIA_NOTIFY_DISMISS || (index >= 1 && index <= n->label_count)))
        return 0;
    return 8 * n->ticket + index;
}
int sophia_notify_presenter_wants_write(const struct sophia_notify_presenter *p)
{
    return p && !p->link.error && p->link.wire && sophia_9p_wants_write(p->link.wire);
}
void sophia_notify_presenter_close(struct sophia_notify_presenter *p)
{
    if (!p)
        return;
    p9n_close(&p->link);
    withdraw(p);
}
