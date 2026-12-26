#include "sophia_portal_policy.h"
#include <assert.h>
#include <errno.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

/* Independent record writer: the wire layout from the contract tables. */
struct q {
    unsigned op, reserved;
    uint64_t generation, question, source, destination, source_generation, bytes, remaining;
};
static void put(unsigned char *p, uint64_t v, unsigned n)
{
    unsigned i;
    for (i = 0; i < n; i++)
        p[i] = (unsigned char)(v >> (8 * i));
}
static uint64_t get(const unsigned char *p, unsigned n)
{
    uint64_t v = 0;
    while (n--)
        v = v << 8 | p[n];
    return v;
}
static void question(unsigned char *b, struct q q)
{
    memcpy(b, "SPQ1", 4);
    put(b + 4, q.op, 2);
    put(b + 6, q.reserved, 2);
    put(b + 8, q.generation, 8);
    put(b + 16, q.question, 8);
    put(b + 24, q.source, 8);
    put(b + 32, q.destination, 8);
    put(b + 40, q.source_generation, 8);
    put(b + 48, q.bytes, 8);
    put(b + 56, q.remaining, 8);
}
#define CLIP(n) {.op = 1, .generation = 9, .question = (n), .source = 41, .destination = 42, \
                 .source_generation = 7, .bytes = 5, .remaining = 1500}
static int dec(struct q q)
{
    unsigned char b[64];
    struct sophia_policy_question out;
    question(b, q);
    return sophia_policy_decode(b, 64, &out);
}
static void codec(void)
{
    unsigned char b[80], a[24];
    struct sophia_policy_question out;
    struct q q = CLIP(3);
    size_t n;
    unsigned op;
    question(b, q);
    assert(!sophia_policy_decode(b, 64, &out));
    assert(out.operation == 1 && out.generation == 9 && out.question == 3 && out.source == 41 &&
           out.destination == 42 && out.source_generation == 7 && out.declared_bytes == 5 &&
           out.remaining_ms == 1500 && !out.deadline_ms);
    for (op = 1; op <= 7; op++)
        assert(!dec((struct q){.op = op, .generation = 1, .question = 1, .source = 1,
                               .destination = 2, .source_generation = 1, .remaining = 1}));
    q.remaining = 30000, q.bytes = 0;
    assert(!dec(q));
    /* Length, magic, values and reserved bytes. */
    assert(sophia_policy_decode(b, 63, &out) == SOPHIA_9P_INVALID);
    assert(sophia_policy_decode(b, 65, &out) == SOPHIA_9P_INVALID && !out.question);
    b[3] = '2';
    assert(sophia_policy_decode(b, 64, &out) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.op = 0;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q.op = 8;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.reserved = 1;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.remaining = 0;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q.remaining = 30001;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.destination = 41;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.generation = 0;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(0);
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.source = 0;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.destination = 0;
    assert(dec(q) == SOPHIA_9P_INVALID);
    q = (struct q)CLIP(3), q.source_generation = 0;
    assert(dec(q) == SOPHIA_9P_INVALID);
    /* Answers. */
    assert(!sophia_policy_encode(SOPHIA_POLICY_ALLOW_ONCE, 9, 3, a, sizeof a, &n) && n == 24);
    assert(!memcmp(a, "SPA1", 4) && get(a + 4, 2) == 2 && !get(a + 6, 2) && get(a + 8, 8) == 9 &&
           get(a + 16, 8) == 3);
    assert(!sophia_policy_encode(SOPHIA_POLICY_DENY, 9, 3, a, sizeof a, &n) && get(a + 4, 2) == 1);
    assert(sophia_policy_encode(3, 9, 3, a, sizeof a, &n) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_encode(0, 9, 3, a, sizeof a, &n) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_encode(1, 0, 3, a, sizeof a, &n) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_encode(1, 9, 0, a, sizeof a, &n) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_encode(1, 9, 3, a, 23, &n) == SOPHIA_9P_ARGUMENT);
}

enum {
    F_NONE,
    F_MISSING,
    F_BUSY,
    F_READ_35,
    F_IOUNIT,
    F_SHORT_ACK,
    F_ESTALE,
    F_REPEAT,
    F_LOWER,
    F_FOREIGN,
    F_BAD,
    F_TAIL,
    F_EXPIRED,
    F_FIRST_FOREIGN,
    F_LATE_READ,
    F_THINKING,
    F_QUEUED,
    F_ACK_LATE,
    FAULTS
};
/* Owner reads in order: idle, then three questions. Gaps in numbering are legal. */
static const struct q served_questions[] = {CLIP(3), CLIP(4), CLIP(9)};
static const unsigned decisions[] = {SOPHIA_POLICY_DENY, SOPHIA_POLICY_ALLOW_ONCE,
                                     SOPHIA_POLICY_ALLOW_ONCE};
static int exact(int fd, void *p, size_t n)
{
    size_t used = 0;
    while (used < n) {
        ssize_t r = read(fd, (unsigned char *)p + used, n - used);
        if (r < 0 && errno == EINTR)
            continue;
        if (!r)
            return 0;
        assert(r > 0);
        used += (size_t)r;
    }
    return 1;
}
static void reply(int fd, unsigned type, unsigned tag, const void *p, size_t n)
{
    unsigned char b[512];
    assert(n + 7 <= sizeof b);
    put(b, n + 7, 4);
    b[4] = (unsigned char)type;
    put(b + 5, tag, 2);
    memcpy(b + 7, p, n);
    assert(write(fd, b, n + 7) == (ssize_t)(n + 7));
}
static void error(int fd, unsigned tag, unsigned code)
{
    unsigned char r[4];
    put(r, code, 4);
    reply(fd, 7, tag, r, 4);
}
static void owner(int fd, unsigned fault)
{
    unsigned char b[512], r[128], want[24];
    size_t reads = 0, writes = 0, k, n;
    while (exact(fd, b, 7)) {
        unsigned type = b[4], tag = (unsigned)get(b + 5, 2);
        struct q q;
        n = (size_t)get(b, 4) - 7;
        assert(n <= sizeof b - 7 && exact(fd, b + 7, n));
        memset(r, 0, sizeof r);
        switch (type) {
        case 100:
            assert(get(b + 7, 4) == 8192);
            reply(fd, 101, tag, b + 7, n);
            break;
        case 104:
            reply(fd, 105, tag, r, 13);
            break;
        case 110:
            assert(get(b + 15, 2) == 1 && get(b + 17, 2) == 9 && !memcmp(b + 19, "policy-v1", 9));
            if (fault == F_MISSING) {
                error(fd, tag, 2);
                break;
            }
            r[0] = 1;
            reply(fd, 111, tag, r, 15);
            break;
        case 12:
            assert(get(b + 11, 4) == 2);
            if (fault == F_BUSY) {
                error(fd, tag, 11);
                break;
            }
            put(r + 13, fault == F_IOUNIT ? 63 : 64, 4);
            reply(fd, 13, tag, r, 17);
            break;
        case 116:
            /* One read at a time, never while a question awaits its answer. */
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == 64 && reads == writes + (reads > 0));
            if (!reads++) {
                error(fd, tag, fault == F_READ_35 ? 35 : 11);
                break;
            }
            assert(reads - 2 < 3);
            q = served_questions[reads - 2];
            if (reads == 3 && fault == F_REPEAT)
                q = served_questions[0];
            if (reads == 3 && fault == F_LOWER)
                q.question = 2;
            if (reads == 3 && fault == F_FOREIGN)
                q.generation = 10;
            if (reads == 2 && fault == F_FIRST_FOREIGN)
                q.generation = 10;
            if (reads == 3 && fault == F_BAD)
                q.source = q.destination;
            question(r + 4, q);
            k = 64;
            if (reads == 3 && fault == F_TAIL)
                r[4 + k++] = 0;
            put(r, k, 4);
            reply(fd, 117, tag, r, k + 4);
            break;
        case 118:
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == 24 && n == 16 + 24);
            /* An expired question is never answered. */
            assert(writes < 3 && fault != F_EXPIRED && fault != F_LATE_READ &&
                   fault != F_THINKING && fault != F_QUEUED);
            assert(!sophia_policy_encode(decisions[writes], 9,
                                         served_questions[writes].question, want, 24, &k));
            assert(!memcmp(b + 23, want, 24));
            writes++;
            if (fault == F_ACK_LATE)
                break;
            if (fault == F_ESTALE) {
                error(fd, tag, 116);
                break;
            }
            put(r, fault == F_SHORT_ACK ? 23 : 24, 4);
            reply(fd, 119, tag, r, 4);
            break;
        default:
            assert(0);
        }
    }
    assert(fault != F_NONE || writes == 3);
    close(fd);
    _exit(0);
}
static void wait_reply(struct sophia_9p_client *w, unsigned type)
{
    struct sophia_9p_reply r;
    do
        assert(sophia_9p_service(w, 65536) >= 0);
    while (sophia_9p_peek(w, &r) == SOPHIA_9P_AGAIN);
    assert(r.type == type && !sophia_9p_consume(w, r.handle));
}
/* Drives until ready, a question or a terminal error. */
static int settle(struct sophia_policy *p, uint64_t now)
{
    const struct sophia_policy_question *q;
    while (!sophia_policy_ready(p) && !sophia_policy_question(p, &q)) {
        int r = sophia_policy_dispatch(p, 65536, now);
        if (r)
            return r;
        sched_yield();
    }
    return 0;
}
static const struct sophia_policy_question *ask(struct sophia_policy *p, uint64_t now, int *r)
{
    const struct sophia_policy_question *q;
    assert(!sophia_policy_poll(p, now));
    assert(sophia_policy_poll(p, now) == SOPHIA_9P_ARGUMENT);
    *r = settle(p, now);
    if (*r || !sophia_policy_question(p, &q))
        return NULL;
    return q;
}
/* A stale, foreign, future or malformed decision is refused locally and the
 * displayed question stays outstanding. */
static void refused(struct sophia_policy *p, uint64_t stale, uint64_t now)
{
    const struct sophia_policy_question *q;
    uint64_t g, n;
    assert(sophia_policy_question(p, &q));
    g = q->generation, n = q->question;
    if (stale)
        assert(sophia_policy_answer(p, SOPHIA_POLICY_ALLOW_ONCE, g, stale, now) ==
               SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_answer(p, SOPHIA_POLICY_ALLOW_ONCE, g, n - 1, now) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_answer(p, SOPHIA_POLICY_ALLOW_ONCE, g, n + 1, now) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_answer(p, SOPHIA_POLICY_ALLOW_ONCE, g + 1, n, now) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_answer(p, SOPHIA_POLICY_ALLOW_ONCE, 0, n, now) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_answer(p, 3, g, n, now) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_answer(p, SOPHIA_POLICY_ALLOW_ONCE, g, n, p->clock - 1) ==
           SOPHIA_9P_ARGUMENT);
    assert(!p->error && sophia_policy_question(p, &q) && q->generation == g && q->question == n);
}
static void session(unsigned fault)
{
    struct sophia_9p_client wire;
    struct sophia_9p_handle h;
    struct sophia_policy p;
    const struct sophia_policy_question *q;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    uint32_t root;
    int pair[2], status, r;
    pid_t child;
    assert(storage && !socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    child = fork();
    assert(child >= 0);
    if (!child) {
        close(pair[0]);
        owner(pair[1], fault);
    }
    close(pair[1]);
    assert(!sophia_9p_init(&wire, pair[0], 8192, 4, 4, storage, bytes));
    assert(!sophia_9p_version(&wire, &h));
    wait_reply(&wire, 101);
    assert(!sophia_9p_attach(&wire, "", "", &h, &root));
    wait_reply(&wire, 105);
    assert(sophia_policy_init(&p, &wire, SOPHIA_9P_NOFID, 9, 900) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_init(&p, &wire, root, 0, 900) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_policy_init(&p, &wire, root, 9, 900));
    assert(sophia_policy_poll(&p, 1000) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_dispatch(&p, 65536, 899) == SOPHIA_9P_ARGUMENT && !p.error);
    r = settle(&p, 900);
    if (fault == F_MISSING || fault == F_BUSY) {
        assert(r == SOPHIA_POLICY_REMOTE && p.remote_error == (fault == F_MISSING ? 2u : 11u));
        goto done;
    }
    if (fault == F_IOUNIT) {
        assert(r == SOPHIA_9P_INVALID);
        goto done;
    }
    assert(!r && sophia_policy_ready(&p) && !sophia_policy_idle(&p));
    assert(sophia_policy_answer(&p, SOPHIA_POLICY_DENY, 9, 3, 1000) == SOPHIA_9P_ARGUMENT);
    /* Wire 35 stays a refusal even where the local EAGAIN is 35. */
    if (fault == F_READ_35) {
        assert(!sophia_policy_poll(&p, 1000));
        assert(settle(&p, 1000) == SOPHIA_POLICY_REMOTE && p.remote_error == 35);
        assert(!sophia_policy_idle(&p));
        goto done;
    }
    /* Idle: EAGAIN is not an error, and nothing is read until the next poll. */
    assert(!sophia_policy_poll(&p, 1000) && !settle(&p, 1000) && sophia_policy_idle(&p));
    assert(!sophia_policy_dispatch(&p, 65536, 1000) && sophia_policy_idle(&p));
    assert(sophia_policy_poll(&p, 999) == SOPHIA_9P_ARGUMENT);
    if (fault == F_LATE_READ) {
        /* The reply is decoded at the deadline counted from the poll. */
        assert(!sophia_policy_poll(&p, 1000));
        assert(settle(&p, 2500) == SOPHIA_POLICY_EXPIRED && !p.current.question);
        goto expired;
    }
    q = ask(&p, 1000, &r);
    if (fault == F_FIRST_FOREIGN) {
        assert(!q && r == SOPHIA_9P_INVALID && !p.current.question);
        goto done;
    }
    assert(q && q->operation == 1 && q->generation == 9 && q->question == 3 &&
           q->source == 41 && q->destination == 42 && q->source_generation == 7 &&
           q->declared_bytes == 5 && q->remaining_ms == 1500 && q->deadline_ms == 2500);
    refused(&p, 0, 1100);
    if (fault == F_EXPIRED) {
        assert(sophia_policy_answer(&p, SOPHIA_POLICY_DENY, 9, 3, 2500) ==
               SOPHIA_POLICY_EXPIRED);
        goto expired;
    }
    if (fault == F_THINKING) {
        assert(!sophia_policy_dispatch(&p, 65536, 2499) && sophia_policy_question(&p, &q));
        assert(sophia_policy_dispatch(&p, 65536, 2500) == SOPHIA_POLICY_EXPIRED);
        goto expired;
    }
    if (fault == F_QUEUED) {
        /* Accepted in time but still queued at the deadline: never sent. */
        assert(!sophia_policy_answer(&p, SOPHIA_POLICY_DENY, 9, 3, 2499));
        assert(sophia_9p_wants_write(&wire));
        assert(sophia_policy_dispatch(&p, 65536, 2500) == SOPHIA_POLICY_EXPIRED);
        goto expired;
    }
    assert(!sophia_policy_answer(&p, SOPHIA_POLICY_DENY, 9, 3, 1100));
    assert(sophia_policy_answer(&p, SOPHIA_POLICY_DENY, 9, 3, 1100) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_policy_question(&p, &q));
    if (fault == F_ACK_LATE) {
        /* Sent, then the acknowledgement never comes. */
        while (sophia_9p_wants_write(&wire))
            assert(!sophia_policy_dispatch(&p, 65536, 1100));
        assert(!sophia_policy_dispatch(&p, 65536, 2499) && !sophia_policy_ready(&p));
        assert(sophia_policy_dispatch(&p, 65536, 2500) == SOPHIA_POLICY_EXPIRED);
        goto expired;
    }
    r = settle(&p, 1100);
    if (fault == F_SHORT_ACK || fault == F_ESTALE) {
        assert(r == (fault == F_ESTALE ? SOPHIA_POLICY_REMOTE : SOPHIA_9P_INVALID));
        assert(fault != F_ESTALE || p.remote_error == 116);
        assert(sophia_policy_poll(&p, 1200) == SOPHIA_9P_ARGUMENT);
        goto done;
    }
    assert(!r && sophia_policy_ready(&p) && !sophia_policy_idle(&p));
    q = ask(&p, 1200, &r);
    if (fault == F_REPEAT || fault == F_LOWER || fault == F_FOREIGN || fault == F_BAD ||
        fault == F_TAIL) {
        assert(!q && r == SOPHIA_9P_INVALID && !p.current.question);
        goto done;
    }
    assert(q && q->question == 4 && q->deadline_ms == 2700);
    /* A delayed decision for question 3 cannot answer its successor. */
    refused(&p, 3, 1300);
    assert(!sophia_policy_answer(&p, SOPHIA_POLICY_ALLOW_ONCE, 9, 4, 1300) && !settle(&p, 1300));
    q = ask(&p, 1400, &r);
    assert(q && q->question == 9 && q->deadline_ms == 2900);
    refused(&p, 4, 1400);
    /* One millisecond before the local deadline is still in time. */
    assert(!sophia_policy_answer(&p, SOPHIA_POLICY_ALLOW_ONCE, 9, 9, 2899) &&
           !settle(&p, 2899));
    assert(sophia_policy_ready(&p) && !p.deadline);
    /* No deadline applies while ready. */
    assert(!sophia_policy_dispatch(&p, 65536, 9000) && sophia_policy_ready(&p));
    goto done;
expired:
    /* Terminal and silent: no question, no poll, no answer, no I/O. */
    assert(p.error == SOPHIA_POLICY_EXPIRED && !p.current.question &&
           !sophia_policy_question(&p, &q) && !sophia_policy_ready(&p));
    assert(sophia_policy_poll(&p, 3000) == SOPHIA_9P_ARGUMENT &&
           sophia_policy_answer(&p, SOPHIA_POLICY_DENY, 9, 3, 3000) == SOPHIA_9P_ARGUMENT);
    assert(sophia_policy_dispatch(&p, 65536, 3000) == SOPHIA_POLICY_EXPIRED);
done:
    sophia_policy_close(&p);
    assert(!sophia_policy_question(&p, &q) && !sophia_policy_ready(&p) && !p.current.question);
    assert(sophia_policy_poll(&p, 5000) == SOPHIA_9P_ARGUMENT);
    sophia_9p_close(&wire);
    close(pair[0]);
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status));
    free(storage);
}
int main(void)
{
    unsigned fault;
    alarm(20);
    codec();
    for (fault = F_NONE; fault < FAULTS; fault++)
        session(fault);
    puts("portal_policy_test: ok");
    return 0;
}
