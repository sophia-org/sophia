#define _GNU_SOURCE
#include "sophia_portal_notification.h"
#include "open_fds.h"
#include <assert.h>
#include <errno.h>
#ifdef __APPLE__
#include <fcntl.h>
#endif
#include <poll.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

#define GRANT 41u
#define NUMBER 77u
#define START 500u
#define LONG (START + 60000u)

static void put(uint8_t *p, uint64_t v, unsigned n)
{
    unsigned i;
    for (i = 0; i < n; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}
static uint64_t get(const uint8_t *p, unsigned n)
{
    uint64_t v = 0;
    while (n--)
        v = v << 8 | p[n];
    return v;
}

/* ---- independent record writers ---- */
struct text {
    const char *summary, *body;
    int labels;
    const char *label[5];
};
static const struct text first = {"First", "", 2, {"Later", "Show"}};
static const struct text ready = {"Ready", "untrusted", 2, {"Later", "Show"}};
static size_t strings(uint8_t *b, const struct text *t)
{
    size_t at = 0;
    int i;
    const char *all[7];
    all[0] = t->summary;
    all[1] = t->body;
    for (i = 0; i < t->labels; i++)
        all[2 + i] = t->label[i];
    for (i = 0; i < 2 + t->labels; i++) {
        size_t n = strlen(all[i]);
        put(b + at, n, 2);
        memcpy(b + at + 2, all[i], n);
        at += 2 + n;
    }
    return at;
}
static size_t snn1(uint8_t *b, unsigned urgency, uint64_t generation, const struct text *t)
{
    memcpy(b, "SNN1", 4);
    put(b + 4, urgency, 2);
    put(b + 6, (unsigned)t->labels, 2);
    put(b + 8, GRANT, 8);
    put(b + 16, NUMBER, 8);
    put(b + 24, generation, 8);
    return 32 + strings(b + 32, t);
}
static size_t snr1(uint8_t *b, unsigned outcome, unsigned index, uint64_t grant, uint64_t number,
                   uint64_t generation)
{
    memcpy(b, "SNR1", 4);
    put(b + 4, outcome, 2);
    put(b + 6, index, 2);
    put(b + 8, grant, 8);
    put(b + 16, number, 8);
    put(b + 24, generation, 8);
    return 32;
}
struct display {
    unsigned urgency;
    uint64_t grant, ticket, generation, ns, remaining, reserved;
    const struct text *text;
};
static size_t snd1(uint8_t *b, const struct display *d)
{
    memcpy(b, "SND1", 4);
    put(b + 4, d->urgency, 2);
    put(b + 6, (unsigned)d->text->labels, 2);
    put(b + 8, d->grant, 8);
    put(b + 16, d->ticket, 8);
    put(b + 24, d->generation, 8);
    put(b + 32, d->ns, 8);
    put(b + 40, d->remaining, 4);
    put(b + 44, d->reserved, 4);
    return 48 + strings(b + 48, d->text);
}

/* ---- scripted owner ---- */
enum { HOLD = -1 };
struct step {
    unsigned type; /* 116 read, 118 write */
    int error;     /* Rlerror errno, HOLD for no reply, or 0 */
    uint32_t ack;  /* write: Rwrite count */
    size_t n;
    uint8_t data[1600]; /* read: reply bytes. write: the exact expected bytes */
};
static struct {
    const char *name;
    unsigned flags, iounit;
    int walk_error;
    int count;
    struct step steps[16];
} script;
static void reset(const char *name, unsigned flags)
{
    memset(&script, 0, sizeof script);
    script.name = name;
    script.flags = flags;
    script.iounit = 1536;
}
static struct step *step(unsigned type, int error)
{
    struct step *s = &script.steps[script.count++];
    assert(script.count <= 16);
    s->type = type;
    s->error = error;
    return s;
}
static void read_reply(const uint8_t *b, size_t n)
{
    struct step *s = step(116, 0);
    memcpy(s->data, b, n);
    s->n = n;
}
static void write_expect(const uint8_t *b, size_t n, uint32_t ack, int error)
{
    struct step *s = step(118, error);
    memcpy(s->data, b, n);
    s->n = n;
    s->ack = ack;
}
static int exact(int fd, void *p, size_t n)
{
    size_t used = 0;
    while (used < n) {
        ssize_t r = read(fd, (uint8_t *)p + used, n - used);
        if (r < 0 && errno == EINTR)
            continue;
        if (r <= 0)
            return 0;
        used += (size_t)r;
    }
    return 1;
}
static void reply(int fd, unsigned type, unsigned tag, const void *p, size_t n)
{
    static uint8_t b[4096];
    put(b, n + 7, 4);
    b[4] = (uint8_t)type;
    put(b + 5, tag, 2);
    memcpy(b + 7, p, n);
    assert(write(fd, b, n + 7) == (ssize_t)(n + 7));
}
static void error(int fd, unsigned tag, unsigned code)
{
    uint8_t r[4];
    put(r, code, 4);
    reply(fd, 7, tag, r, 4);
}
static void owner(int fd)
{
    uint8_t b[4096], r[2048];
    int at = 0, held = 0;
    while (exact(fd, b, 7)) {
        size_t n = (size_t)get(b, 4) - 7;
        unsigned type = b[4], tag = (unsigned)get(b + 5, 2);
        struct step *s;
        assert(n <= sizeof b - 7 && exact(fd, b + 7, n));
        memset(r, 0, 64);
        assert(!held);
        switch (type) {
        case 100:
            reply(fd, 101, tag, b + 7, n);
            continue;
        case 104:
            reply(fd, 105, tag, r, 13);
            continue;
        case 110:
            assert(get(b + 15, 2) == 1 && get(b + 17, 2) == strlen(script.name) &&
                   !memcmp(b + 19, script.name, strlen(script.name)));
            if (script.walk_error)
                error(fd, tag, (unsigned)script.walk_error);
            else
                r[0] = 1, reply(fd, 111, tag, r, 15);
            continue;
        case 12:
            assert(get(b + 11, 4) == script.flags);
            put(r + 13, script.iounit, 4);
            reply(fd, 13, tag, r, 17);
            continue;
        }
        /* Every read or write follows the script in order. */
        assert(at < script.count);
        s = &script.steps[at++];
        assert(type == s->type);
        if (type == 116) {
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == 1536);
        } else {
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == s->n && n == 16 + s->n &&
                   !memcmp(b + 23, s->data, s->n));
        }
        if (s->error == HOLD) {
            held = 1;
        } else if (s->error) {
            error(fd, tag, (unsigned)s->error);
        } else if (type == 116) {
            put(r, s->n, 4);
            memcpy(r + 4, s->data, s->n);
            reply(fd, 117, tag, r, s->n + 4);
        } else {
            put(r, s->ack, 4);
            reply(fd, 119, tag, r, 4);
        }
    }
    /* The client consumed exactly the scripted operations. */
    _exit(at == script.count ? 0 : 3);
}

/* ---- client side ---- */
struct run {
    struct sophia_9p_client wire;
    void *storage;
    int fd, before;
    uint32_t root;
    pid_t child;
};
static void wait_reply(struct sophia_9p_client *w, unsigned type)
{
    struct sophia_9p_reply r;
    do
        assert(sophia_9p_service(w, 65536) >= 0);
    while (sophia_9p_peek(w, &r) == SOPHIA_9P_AGAIN);
    assert(r.type == type && !sophia_9p_consume(w, r.handle));
}
static void begin(struct run *x)
{
    struct sophia_9p_handle h;
    size_t bytes = sophia_9p_storage_bytes(4096, 4);
    int pair[2];
    x->before = open_fds();
#ifdef __APPLE__
    /* This single-threaded fixture forks only after both descriptors are set. */
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    assert(!fcntl(pair[0], F_SETFD, FD_CLOEXEC));
    assert(!fcntl(pair[1], F_SETFD, FD_CLOEXEC));
#else
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, pair));
#endif
    x->child = fork();
    assert(x->child >= 0);
    if (!x->child) {
        close(pair[0]);
        owner(pair[1]);
    }
    close(pair[1]);
    x->fd = pair[0];
    x->storage = malloc(bytes);
    assert(x->storage && !sophia_9p_init(&x->wire, x->fd, 4096, 4, 4, x->storage, bytes));
    assert(!sophia_9p_version(&x->wire, &h));
    wait_reply(&x->wire, 101);
    assert(!sophia_9p_attach(&x->wire, "", "", &h, &x->root));
    wait_reply(&x->wire, 105);
}
static void end(struct run *x)
{
    int status;
    sophia_9p_close(&x->wire);
    close(x->fd);
    free(x->storage);
    assert(waitpid(x->child, &status, 0) == x->child && WIFEXITED(status) &&
           !WEXITSTATUS(status));
    assert(open_fds() == x->before);
}
/* Dispatches until ready or an error. */
static int settle_sender(struct sophia_notify_sender *s, struct run *x, uint64_t now)
{
    int i;
    for (i = 0; i < 400 && !sophia_notify_sender_ready(s); i++) {
        struct pollfd p = {x->fd, POLLIN, 0};
        int r = sophia_notify_sender_dispatch(s, 65536, now);
        if (r)
            return r;
        if (sophia_notify_sender_ready(s))
            break;
        if (sophia_notify_sender_wants_write(s))
            p.events |= POLLOUT;
        poll(&p, 1, 5);
    }
    {
        const struct sophia_notify_result *res;
        assert(sophia_notify_sender_ready(s) || sophia_notify_sender_result(s, &res));
    }
    return 0;
}
static int settle_presenter(struct sophia_notify_presenter *p, struct run *x, uint64_t now)
{
    int i;
    for (i = 0; i < 400 && !sophia_notify_presenter_ready(p); i++) {
        struct pollfd f = {x->fd, POLLIN, 0};
        int r = sophia_notify_presenter_dispatch(p, 65536, now);
        if (r)
            return r;
        if (sophia_notify_presenter_ready(p))
            break;
        if (sophia_notify_presenter_wants_write(p))
            f.events |= POLLOUT;
        poll(&f, 1, 5);
    }
    assert(sophia_notify_presenter_ready(p));
    return 0;
}
static struct sophia_notify_content content(const struct text *t, unsigned urgency)
{
    struct sophia_notify_content c;
    int i;
    memset(&c, 0, sizeof c);
    c.urgency = (uint16_t)urgency;
    c.label_count = (uint16_t)t->labels;
    c.summary.bytes = (const uint8_t *)t->summary;
    c.summary.length = (uint16_t)strlen(t->summary);
    c.body.bytes = (const uint8_t *)t->body;
    c.body.length = (uint16_t)strlen(t->body);
    for (i = 0; i < t->labels; i++) {
        c.labels[i].bytes = (const uint8_t *)t->label[i];
        c.labels[i].length = (uint16_t)strlen(t->label[i]);
    }
    return c;
}

/* ---- sender ---- */
enum {
    S_ACTIVATED,
    S_DISMISSED,
    S_EXPIRED,
    S_REFUSED,
    S_MISSING,
    S_IOUNIT,
    S_SHORT_ACK,
    S_LONG_ACK,
    S_STALE_REPLACE,
    S_WRONG_GRANT,
    S_WRONG_NUMBER,
    S_OLD_GENERATION,
    S_INDEX_HIGH,
    S_INDEX_ZERO,
    S_DISMISS_INDEX,
    S_OUTCOME,
    S_RESULT_LONG,
    S_RESULT_MAGIC,
    S_READ_ERROR,
    S_READ_35,
    S_WRITE_DEADLINE,
    S_READ_DEADLINE,
    S_CLOCK,
    S_FAULTS
};
/* Content refusals checked locally, each with no I/O. */
static void refuse_content(struct sophia_notify_sender *s)
{
    static const char *const bad[] = {
        "\x01",         "\x1f",         "\x7f",         "\xc2\x80",     "\xc2\x9f",
        "\xc2\xad",     "\xd8\x80",     "\xd8\x85",     "\xd8\x9c",     "\xdb\x9d",
        "\xdc\x8f",     "\xe0\xa2\x90", "\xe0\xa2\x91", "\xe0\xa3\xa2", "\xe1\xa0\x8e",
        "\xe2\x80\x8b", "\xe2\x80\x8f", "\xe2\x80\xa8", "\xe2\x80\xae", "\xe2\x81\xa0",
        "\xe2\x81\xaf", "\xef\xbb\xbf", "\xef\xbf\xb9", "\xef\xbf\xbb", "\xf0\x91\x82\xbd",
        "\xf0\x91\x83\x8d", "\xf0\x93\x90\xb0", "\xf0\x93\x90\xbf", "\xf0\x9b\xb2\xa0",
        "\xf0\x9b\xb2\xa3", "\xf0\x9d\x85\xb3", "\xf0\x9d\x85\xba", "\xf3\xa0\x80\x81",
        "\xf3\xa0\x80\xa0", "\xf3\xa0\x81\xbf",
        /* Malformed UTF-8: overlong, surrogate, above U+10FFFF, truncated,
         * lone continuation, invalid lead. */
        "\xc0\x80", "\xe0\x80\x80", "\xe0\x81\x81", "\xf0\x80\x81\x81", "\xc1\x81", "\xed\xa0\x80", "\xf4\x90\x80\x80", "\xe2\x80",
        "\x80", "\xff", "\xf5\x80\x80\x80",
    };
    char text[1100];
    struct sophia_notify_content c = content(&first, 2);
    size_t i;
    int field;
    for (i = 0; i < sizeof bad / sizeof *bad; i++)
        for (field = 0; field < 3; field++) {
            struct sophia_notify_content k = c;
            struct sophia_notify_text t = {(const uint8_t *)bad[i], (uint16_t)strlen(bad[i])};
            if (field == 0)
                k.summary = t;
            else if (field == 1)
                k.body = t;
            else
                k.labels[1] = t;
            assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) ==
                   SOPHIA_9P_ARGUMENT);
        }
    {
        struct sophia_notify_content k = c;
        k.urgency = 0;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k.urgency = 4;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k = c;
        k.label_count = 5;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k = c;
        k.summary.length = 0;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        memset(text, 'a', sizeof text);
        k = c;
        k.summary.bytes = (const uint8_t *)text;
        k.summary.length = 129;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k = c;
        k.body.bytes = (const uint8_t *)text;
        k.body.length = 1025;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k = c;
        k.labels[0].length = 0;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k = c;
        k.labels[0].bytes = (const uint8_t *)text;
        k.labels[0].length = 65;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        k = c;
        k.body.bytes = NULL;
        k.body.length = 3;
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, &k, LONG, START) == SOPHIA_9P_ARGUMENT);
        assert(sophia_notify_publish(s, GRANT, NUMBER, 1, NULL, LONG, START) == SOPHIA_9P_ARGUMENT);
    }
}
/* The longest record fits one read count. Accepted characters next to
 * forbidden ranges survive encoding. */
static void longest(void)
{
    struct run x;
    struct sophia_notify_sender s;
    static char summary[129], body[1025], label[4][65];
    static const char *const near = "\xc2\xa0\xe2\x80\x90\xf0\x9f\x98\x80\xef\xbf\xbc\xd8\x86";
    struct text t;
    uint8_t want[1600];
    size_t n;
    int i;
    memset(summary, 's', 128);
    memcpy(summary, near, strlen(near));
    memset(body, 'b', 1024);
    for (i = 0; i < 4; i++)
        memset(label[i], 'l', 64);
    t.summary = summary;
    t.body = body;
    t.labels = 4;
    for (i = 0; i < 4; i++)
        t.label[i] = label[i];
    reset("notify-v1", 2);
    n = snn1(want, 3, 1, &t);
    assert(n == 32 + 2 + 128 + 2 + 1024 + 4 * 66 && n <= 1536);
    write_expect(want, n, (uint32_t)n, 0);
    begin(&x);
    assert(!sophia_notify_sender_init(&s, &x.wire, x.root, GRANT, LONG, START));
    assert(!settle_sender(&s, &x, START));
    {
        struct sophia_notify_content c = content(&t, 3);
        assert(!sophia_notify_publish(&s, GRANT, NUMBER, 1, &c, LONG, START));
    }
    assert(!settle_sender(&s, &x, START));
    sophia_notify_sender_close(&s);
    end(&x);
}
static int expected_sender(int f)
{
    switch (f) {
    case S_ACTIVATED:
    case S_DISMISSED:
    case S_EXPIRED:
    case S_REFUSED:
        return 0;
    case S_MISSING:
    case S_STALE_REPLACE:
    case S_READ_ERROR:
    case S_READ_35:
        return SOPHIA_NOTIFY_REMOTE;
    case S_WRITE_DEADLINE:
    case S_READ_DEADLINE:
        return SOPHIA_NOTIFY_EXPIRED;
    case S_CLOCK:
        return SOPHIA_NOTIFY_CLOCK;
    default:
        return SOPHIA_9P_INVALID;
    }
}
static void sender(int f)
{
    struct run x;
    struct sophia_notify_sender s;
    const struct sophia_notify_result *res;
    struct sophia_notify_content one = content(&first, 2), two = content(&ready, 2);
    uint8_t b[1600];
    size_t n;
    uint64_t number, generation;
    int rc = 0, want = expected_sender(f);
    unsigned outcome = 1, index = 2;
    reset("notify-v1", 2);
    if (f == S_MISSING)
        script.walk_error = 2;
    if (f == S_IOUNIT)
        script.iounit = 1535;
    int opens = f != S_MISSING && f != S_IOUNIT;
    int replaces = opens && f != S_SHORT_ACK && f != S_LONG_ACK && f != S_WRITE_DEADLINE;
    int results = replaces && f != S_STALE_REPLACE && f != S_CLOCK;
    if (opens) {
        n = snn1(b, 2, 1, &first);
        write_expect(b, n,
                     f == S_SHORT_ACK ? (uint32_t)n - 1
                                      : f == S_LONG_ACK ? (uint32_t)n + 1 : (uint32_t)n,
                     f == S_WRITE_DEADLINE ? HOLD : 0);
    }
    if (replaces) {
        step(116, 11);
        n = snn1(b, 2, 2, &ready);
        if (f != S_CLOCK)
            write_expect(b, n, (uint32_t)n, f == S_STALE_REPLACE ? 116 : 0);
    }
    if (results) {
        step(116, 11);
        if (f == S_READ_ERROR || f == S_READ_35) {
            step(116, f == S_READ_35 ? 35 : 5);
        } else if (f == S_READ_DEADLINE) {
            step(116, HOLD);
        } else {
            n = snr1(b, 1, 2, f == S_WRONG_GRANT ? GRANT + 1 : GRANT,
                     f == S_WRONG_NUMBER ? NUMBER + 1 : NUMBER, f == S_OLD_GENERATION ? 1 : 2);
            if (f == S_INDEX_HIGH)
                put(b + 6, 3, 2);
            if (f == S_INDEX_ZERO)
                put(b + 6, 0, 2);
            if (f == S_DISMISS_INDEX)
                put(b + 4, 2, 2);
            if (f == S_OUTCOME)
                put(b + 4, 5, 2), put(b + 6, 0, 2);
            if (f == S_RESULT_MAGIC)
                b[3] = '2';
            if (f == S_RESULT_LONG)
                b[n++] = 0;
            read_reply(b, n);
        }
    }
    if (f <= S_REFUSED) {
        /* Passing outcomes 1 to 4. */
        outcome = (unsigned)f + 1;
        index = outcome == 1 ? 2 : 0;
        snr1(script.steps[script.count - 1].data, outcome, index, GRANT, NUMBER, 2);
    }
    begin(&x);
    /* Init refusals perform no I/O. */
    assert(sophia_notify_sender_init(&s, &x.wire, x.root, 0, LONG, START) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_sender_init(&s, &x.wire, x.root, GRANT, START, START) ==
           SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_sender_init(&s, &x.wire, x.root + 1, GRANT, LONG, START) ==
           SOPHIA_9P_ARGUMENT);
    {
        struct sophia_9p_client small = x.wire;
        small.msize = 4095;
        assert(sophia_notify_sender_init(&s, &small, x.root, GRANT, LONG, START) ==
               SOPHIA_9P_ARGUMENT);
        small = x.wire;
        small.ring = (struct sophia_9p_ring *)&small;
        assert(sophia_notify_sender_init(&s, &small, x.root, GRANT, LONG, START) ==
               SOPHIA_9P_ARGUMENT);
    }
    assert(!sophia_notify_sender_init(&s, &x.wire, x.root, GRANT, LONG, START));
    /* Nothing may start before the open completes. */
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 1, &one, LONG, START) == SOPHIA_9P_ARGUMENT);
    if ((rc = settle_sender(&s, &x, START)))
        goto check;
    assert(sophia_notify_sender_ready(&s) && !sophia_notify_sender_idle(&s));
    /* Nothing to poll before a publication; identity refusals. */
    assert(sophia_notify_sender_poll(&s, LONG, START) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT + 1, NUMBER, 1, &one, LONG, START) ==
           SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, 0, 1, &one, LONG, START) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 2, &one, LONG, START) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 0, &one, LONG, START) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 1, &one, START, START) == SOPHIA_9P_ARGUMENT);
    if (f == S_ACTIVATED)
        refuse_content(&s);
    assert(!sophia_notify_published(&s, &number, &generation));
    assert(!sophia_notify_publish(&s, GRANT, NUMBER, 1, &one, START + 1000, START));
    /* One operation at a time. */
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 2, &two, LONG, START) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_sender_poll(&s, LONG, START) == SOPHIA_9P_ARGUMENT);
    if (f == S_WRITE_DEADLINE) {
        assert(!sophia_notify_sender_dispatch(&s, 65536, START + 999));
        rc = sophia_notify_sender_dispatch(&s, 65536, START + 1000);
        goto check;
    }
    if ((rc = settle_sender(&s, &x, START + 10)))
        goto check;
    assert(sophia_notify_published(&s, &number, &generation) && number == NUMBER &&
           generation == 1);
    /* Replacement identity: same grant and number, exactly one more. */
    assert(sophia_notify_publish(&s, GRANT, NUMBER + 1, 2, &two, LONG, 600) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 1, &two, LONG, 600) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 3, &two, LONG, 600) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT + 1, NUMBER, 2, &two, LONG, 600) == SOPHIA_9P_ARGUMENT);
    /* Idle poll, then replace. */
    assert(!sophia_notify_sender_poll(&s, LONG, 600));
    if ((rc = settle_sender(&s, &x, 600)))
        goto check;
    assert(sophia_notify_sender_idle(&s));
    if (f == S_CLOCK) {
        rc = sophia_notify_publish(&s, GRANT, NUMBER, 2, &two, LONG, 599);
        goto check;
    }
    assert(!sophia_notify_publish(&s, GRANT, NUMBER, 2, &two, LONG, 700));
    if ((rc = settle_sender(&s, &x, 700)))
        goto check;
    assert(sophia_notify_published(&s, &number, &generation) && generation == 2);
    assert(!sophia_notify_sender_poll(&s, LONG, 800));
    if ((rc = settle_sender(&s, &x, 800)))
        goto check;
    assert(sophia_notify_sender_idle(&s));
    assert(!sophia_notify_sender_poll(&s, 900 + 500, 900));
    if (f == S_READ_DEADLINE) {
        assert(!sophia_notify_sender_dispatch(&s, 65536, 1399));
        rc = sophia_notify_sender_dispatch(&s, 65536, 1400);
        goto check;
    }
    if ((rc = settle_sender(&s, &x, 900)))
        goto check;
    assert(sophia_notify_sender_result(&s, &res));
    assert(res->outcome == outcome && res->index == index && res->grant == GRANT &&
           res->number == NUMBER && res->generation == 2);
    /* One terminal result: no more publications or polls. */
    assert(!sophia_notify_sender_ready(&s));
    assert(sophia_notify_sender_poll(&s, LONG, 1000) == SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_publish(&s, GRANT, NUMBER, 3, &two, LONG, 1000) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_notify_sender_dispatch(&s, 65536, 1000));
check:
    if (rc != want)
        fprintf(stderr, "sender fault=%d rc=%d want=%d remote=%u\n", f, rc, want,
                s.link.remote_error);
    assert(rc == want);
    if (f == S_MISSING)
        assert(s.link.remote_error == 2);
    if (f == S_STALE_REPLACE)
        assert(s.link.remote_error == 116);
    if (f == S_READ_35)
        assert(s.link.remote_error == 35);
    if (rc < 0) {
        static const uint8_t zero[SOPHIA_NOTIFY_READ_BYTES];
        assert(!memcmp(s.out, zero, sizeof zero));
        /* Terminal: nothing further, no result exposed. */
        assert(!sophia_notify_sender_result(&s, &res) && !sophia_notify_sender_ready(&s) &&
               sophia_notify_sender_dispatch(&s, 65536, LONG) == rc &&
               sophia_notify_sender_poll(&s, LONG + 1, LONG) == SOPHIA_9P_ARGUMENT);
    }
    sophia_notify_sender_close(&s);
    end(&x);
}

/* ---- presenter ---- */
enum {
    P_PASS,
    P_MAX_TICKET,
    P_MISSING,
    P_IOUNIT,
    P_LOWER,
    P_CHANGED_TEXT,
    P_CHANGED_GENERATION,
    P_CHANGED_NAMESPACE,
    P_CHANGED_URGENCY,
    P_CHANGED_RESERVED_TAIL,
    P_GRANT,
    P_TICKET_ZERO,
    P_TICKET_HIGH,
    P_GENERATION_ZERO,
    P_NAMESPACE_ZERO,
    P_REMAINING_ZERO,
    P_REMAINING_HIGH,
    P_RESERVED,
    P_URGENCY,
    P_LABELS,
    P_FORBIDDEN,
    P_TAIL,
    P_MAGIC,
    P_SHORT,
    P_READ_ERROR,
    P_DEADLINE,
    P_CLOCK,
    P_NOTICE_CLOCK,
    P_NOTICE_DEADLINE,
    P_POLL_CLOCK,
    P_FAULTS
};
static const struct text bidi = {"Re\xe2\x80\xae" "ady", "untrusted", 2, {"Later", "Show"}};
static const struct text other = {"Other", "", 0, {0}};
static struct display base(void)
{
    struct display d = {2, GRANT, 5, 2, 42, 3000, 0, &ready};
    return d;
}
static void show(const struct display *d)
{
    uint8_t b[1600];
    read_reply(b, snd1(b, d));
}
static void check_notice(const struct sophia_notify_notice *n, const struct display *d)
{
    assert(n->ticket == d->ticket && n->generation == d->generation &&
           n->source_namespace == d->ns && n->urgency == d->urgency &&
           n->label_count == d->text->labels);
    assert(n->summary.length == strlen(d->text->summary) &&
           !memcmp(n->summary.bytes, d->text->summary, n->summary.length));
    assert(n->body.length == strlen(d->text->body) &&
           (!n->body.length || !memcmp(n->body.bytes, d->text->body, n->body.length)));
    assert(n->labels[0].length == 5 && !memcmp(n->labels[0].bytes, "Later", 5));
    assert(n->labels[1].length == 4 && !memcmp(n->labels[1].bytes, "Show", 4));
}
static int expected_presenter(int f)
{
    switch (f) {
    case P_PASS:
    case P_MAX_TICKET:
        return 0;
    case P_MISSING:
    case P_READ_ERROR:
        return SOPHIA_NOTIFY_REMOTE;
    case P_DEADLINE:
    case P_NOTICE_DEADLINE:
        return SOPHIA_NOTIFY_EXPIRED;
    case P_CLOCK:
    case P_NOTICE_CLOCK:
    case P_POLL_CLOCK:
        return SOPHIA_NOTIFY_CLOCK;
    default:
        return SOPHIA_9P_INVALID;
    }
}
static void presenter(int f)
{
    struct run x;
    struct sophia_notify_presenter p;
    const struct sophia_notify_notice *n;
    struct display d = base(), e;
    uint8_t b[1600];
    size_t k;
    int rc = 0, want = expected_presenter(f), faulty = f >= P_GRANT && f <= P_SHORT;
    reset("notices-v1", 0);
    if (f == P_MISSING)
        script.walk_error = 2;
    if (f == P_IOUNIT)
        script.iounit = 1535;
    if (f == P_MAX_TICKET)
        d.ticket = SOPHIA_NOTIFY_MAX_TICKET, d.remaining = 10000;
    if (f != P_MISSING && f != P_IOUNIT) {
        step(116, 11);
        /* The first display, or a fault in it. */
        e = d;
        if (f == P_GRANT)
            e.grant = GRANT + 1;
        if (f == P_TICKET_ZERO)
            e.ticket = 0;
        if (f == P_TICKET_HIGH)
            e.ticket = SOPHIA_NOTIFY_MAX_TICKET + 1;
        if (f == P_GENERATION_ZERO)
            e.generation = 0;
        if (f == P_NAMESPACE_ZERO)
            e.ns = 0;
        if (f == P_REMAINING_ZERO)
            e.remaining = 0;
        if (f == P_REMAINING_HIGH)
            e.remaining = 10001;
        if (f == P_RESERVED)
            e.reserved = 1;
        if (f == P_URGENCY)
            e.urgency = 4;
        if (f == P_FORBIDDEN)
            e.text = &bidi;
        k = snd1(b, &e);
        if (f == P_LABELS)
            put(b + 6, 5, 2);
        if (f == P_TAIL)
            b[k++] = 0;
        if (f == P_MAGIC)
            b[3] = '2';
        if (f == P_SHORT)
            k = 47;
        read_reply(b, k);
    }
    if (f == P_READ_ERROR)
        step(116, 5);
    if (f == P_DEADLINE || f == P_NOTICE_DEADLINE)
        step(116, HOLD);
    if (f == P_PASS || f == P_MAX_TICKET || (f >= P_LOWER && f <= P_CHANGED_RESERVED_TAIL)) {
        /* A repeat with more remaining, then one with less. */
        e = d;
        e.remaining = 5000;
        if (f == P_LOWER)
            e.ticket = d.ticket - 1;
        if (f == P_CHANGED_TEXT)
            e.text = &first;
        if (f == P_CHANGED_GENERATION)
            e.generation = 3;
        if (f == P_CHANGED_NAMESPACE)
            e.ns = 43;
        if (f == P_CHANGED_URGENCY)
            e.urgency = 3;
        k = snd1(b, &e);
        if (f == P_CHANGED_RESERVED_TAIL)
            b[k++] = 'x';
        read_reply(b, k);
    }
    if (f == P_PASS) {
        e = d;
        e.remaining = 1000;
        show(&e);
        show(&e); /* late repeat after expiry */
        e.ticket = 6, e.text = &other, e.ns = 44, e.remaining = 10000;
        show(&e);
        step(116, 11);
        show(&e); /* repeat of a ticket removed by idle */
    }
    begin(&x);
    /* Init refusals perform no I/O. */
    assert(sophia_notify_presenter_init(&p, &x.wire, x.root, 0, LONG, START) ==
           SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_presenter_init(&p, &x.wire, x.root, GRANT, START, START) ==
           SOPHIA_9P_ARGUMENT);
    {
        struct sophia_9p_client small = x.wire;
        small.msize = 4095;
        assert(sophia_notify_presenter_init(&p, &small, x.root, GRANT, LONG, START) ==
               SOPHIA_9P_ARGUMENT);
        small = x.wire;
        small.rx_used = 1;
        assert(sophia_notify_presenter_init(&p, &small, x.root, GRANT, LONG, START) ==
               SOPHIA_9P_ARGUMENT);
    }
    assert(!sophia_notify_presenter_init(&p, &x.wire, x.root, GRANT, LONG, START));
    assert(sophia_notify_presenter_poll(&p, LONG, START) == SOPHIA_9P_ARGUMENT);
    if ((rc = settle_presenter(&p, &x, START)))
        goto check;
    /* Idle: nothing shown. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 600));
    assert(sophia_notify_presenter_poll(&p, LONG, 600) == SOPHIA_9P_ARGUMENT);
    if ((rc = settle_presenter(&p, &x, 600)))
        goto check;
    assert(sophia_notify_presenter_idle(&p) && !sophia_notify_presenter_notice(&p, 600, &n));
    /* The display. Its lifetime counts from the read start, 1000. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 1000));
    rc = settle_presenter(&p, &x, 1100);
    if (rc || faulty)
        goto check;
    if (f == P_NOTICE_CLOCK) {
        /* notice() owns the clock too: 2000 then 1500 is terminal, even
         * though the wire last saw 1100. */
        assert(sophia_notify_presenter_notice(&p, 2000, &n));
        assert(!sophia_notify_presenter_notice(&p, 1500, &n));
        assert(!sophia_notify_presenter_notice(&p, 2000, &n));
        rc = sophia_notify_presenter_dispatch(&p, 65536, 2000);
        goto check;
    }
    if (f == P_POLL_CLOCK) {
        /* A poll that cannot start is terminal and removes the notice. */
        assert(sophia_notify_presenter_notice(&p, 1100, &n));
        rc = sophia_notify_presenter_poll(&p, LONG, 1050);
        goto check;
    }
    if (f == P_NOTICE_DEADLINE) {
        /* Stepping over a read's deadline through notice() alone ends it. */
        assert(!sophia_notify_presenter_poll(&p, 1500, 1200));
        while (sophia_notify_presenter_wants_write(&p))
            assert(!sophia_notify_presenter_dispatch(&p, 65536, 1200));
        assert(sophia_notify_presenter_notice(&p, 1499, &n));
        assert(!sophia_notify_presenter_notice(&p, 1500, &n));
        rc = sophia_notify_presenter_dispatch(&p, 65536, 1500);
        goto check;
    }
    if (f == P_READ_ERROR || f == P_DEADLINE || f == P_CLOCK) {
        assert(sophia_notify_presenter_notice(&p, 1100, &n));
        if (f == P_CLOCK) {
            /* Clock reversal is terminal and removes the notice. */
            assert(!sophia_notify_presenter_notice(&p, 1099, &n));
            rc = sophia_notify_presenter_dispatch(&p, 65536, 1200);
            goto check;
        }
        assert(!sophia_notify_presenter_poll(&p, 1500, 1200));
        if (f == P_DEADLINE) {
            assert(!sophia_notify_presenter_dispatch(&p, 65536, 1499));
            rc = sophia_notify_presenter_dispatch(&p, 65536, 1500);
        } else {
            rc = settle_presenter(&p, &x, 1200);
        }
        goto check;
    }
    assert(sophia_notify_presenter_notice(&p, 1100, &n) && !sophia_notify_presenter_idle(&p));
    check_notice(n, &d);
    assert(n->deadline_ms == 1000 + d.remaining);
    /* Discrete targets: 8 * ticket + index, dismissal 5. */
    assert(sophia_notify_target_id(n, 1) == 8 * d.ticket + 1 &&
           sophia_notify_target_id(n, 2) == 8 * d.ticket + 2 &&
           sophia_notify_target_id(n, 5) == 8 * d.ticket + 5 && !sophia_notify_target_id(n, 0) &&
           !sophia_notify_target_id(n, 3) && !sophia_notify_target_id(n, 4) &&
           !sophia_notify_target_id(n, 6));
    if (f == P_MAX_TICKET) {
        assert(sophia_notify_target_id(n, 5) == UINT64_C(0xFFFFFFFFFFFFFFFD));
        assert(n->deadline_ms == 11000);
        /* A repeat read at 1200 with 5000 left shortens it to 6200. */
        assert(!sophia_notify_presenter_poll(&p, LONG, 1200));
        assert(!settle_presenter(&p, &x, 1200));
        assert(sophia_notify_presenter_notice(&p, 1200, &n) && n->deadline_ms == 6200);
        assert(sophia_notify_presenter_notice(&p, 6199, &n));
        assert(!sophia_notify_presenter_notice(&p, 6200, &n));
        goto check;
    }
    /* A repeat at 2000 with 5000 left cannot extend 4000. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 2000));
    if ((rc = settle_presenter(&p, &x, 2000)))
        goto check;
    assert(sophia_notify_presenter_notice(&p, 2000, &n) && n->deadline_ms == 4000);
    /* One at 2500 with 1000 left shortens it to 3500. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 2500));
    assert(!settle_presenter(&p, &x, 2500));
    assert(sophia_notify_presenter_notice(&p, 3499, &n) && n->deadline_ms == 3500);
    assert(!sophia_notify_presenter_notice(&p, 3500, &n));
    assert(!sophia_notify_presenter_notice(&p, 3501, &n));
    /* A late repeat after expiry cannot restore it. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 3600));
    assert(!settle_presenter(&p, &x, 3600));
    assert(!sophia_notify_presenter_notice(&p, 3600, &n));
    /* A new ticket shows. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 3700));
    assert(!settle_presenter(&p, &x, 3700));
    assert(sophia_notify_presenter_notice(&p, 3700, &n) && n->ticket == 6 &&
           n->label_count == 0 && n->source_namespace == 44 && n->deadline_ms == 13700 &&
           !n->body.length && sophia_notify_target_id(n, 5) == 53 &&
           !sophia_notify_target_id(n, 1));
    /* Idle removes it. Its repeat cannot restore it. */
    assert(!sophia_notify_presenter_poll(&p, LONG, 3800));
    assert(!settle_presenter(&p, &x, 3800));
    assert(sophia_notify_presenter_idle(&p) && !sophia_notify_presenter_notice(&p, 3800, &n));
    assert(!sophia_notify_presenter_poll(&p, LONG, 3900));
    assert(!settle_presenter(&p, &x, 3900));
    assert(!sophia_notify_presenter_notice(&p, 3900, &n));
    /* A read start whose lifetime would overflow is refused before I/O. */
    assert(sophia_notify_presenter_poll(&p, UINT64_MAX, UINT64_MAX - 9999) ==
           SOPHIA_9P_ARGUMENT);
    assert(sophia_notify_presenter_ready(&p));
check:
    if (rc != want)
        fprintf(stderr, "presenter fault=%d rc=%d want=%d remote=%u\n", f, rc, want,
                p.link.remote_error);
    assert(rc == want);
    if (f == P_MISSING)
        assert(p.link.remote_error == 2);
    if (rc < 0) {
        /* Terminal: nothing shown and every text byte scrubbed. */
        static const uint8_t zero[SOPHIA_NOTIFY_READ_BYTES];
        /* Checked before any notice() call, which would scrub on its own. */
        assert(!p.shown && !p.shown_length && !memcmp(p.shown_bytes, zero, sizeof zero) &&
               !p.notice.summary.bytes && !p.notice.ticket);
        assert(!sophia_notify_presenter_notice(&p, LONG, &n) &&
               !sophia_notify_presenter_ready(&p) &&
               sophia_notify_presenter_poll(&p, LONG + 1, LONG) == SOPHIA_9P_ARGUMENT);
    }
    sophia_notify_presenter_close(&p);
    assert(!sophia_notify_presenter_notice(&p, 1100, &n));
    end(&x);
}
int main(void)
{
    int f, runs = 0;
    alarm(15);
    for (f = 0; f < S_FAULTS; f++, runs++)
        sender(f);
    longest();
    runs++;
    for (f = 0; f < P_FAULTS; f++, runs++)
        presenter(f);
    printf("portal_notification_test: %d scenarios ok\n", runs);
    return 0;
}
