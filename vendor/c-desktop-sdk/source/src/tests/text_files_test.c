#include "sophia_text_files.h"
#include <assert.h>
#include <errno.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

#define CAFE "caf\xc3\xa9"
#define E_ACUTE "\xc3\xa9"
#define ETE "\xc3\xa9t\xc3\xa9"
#define CAFETE "caf\xc3\xa9t\xc3\xa9"
enum { ED = SOPHIA_TEXT_EDITOR, ME = SOPHIA_TEXT_METHOD };

/* Independent record writer: the wire layout from the contract table. */
struct w {
    unsigned kind, flags;
    uint64_t lease, event, revision, device;
    unsigned keycode, keysym, modifiers, code, cursor, anchor;
    const char *text, *context;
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
static size_t wire_record(unsigned char *b, struct w r)
{
    size_t n = r.text ? strlen(r.text) : 0, m = r.context ? strlen(r.context) : 0;
    memset(b, 0, 60);
    memcpy(b, "STX1", 4);
    put(b + 4, r.kind, 2);
    put(b + 6, r.flags, 2);
    put(b + 8, r.lease, 8);
    put(b + 16, r.event, 8);
    put(b + 24, r.revision, 8);
    put(b + 32, r.device, 8);
    put(b + 40, r.keycode, 4);
    put(b + 44, r.keysym, 4);
    put(b + 48, r.modifiers, 2);
    put(b + 50, r.code, 2);
    put(b + 52, r.cursor, 2);
    put(b + 54, r.anchor, 2);
    put(b + 56, n, 2);
    put(b + 58, m, 2);
    memcpy(b + 60, r.text ? r.text : "", n);
    memcpy(b + 60 + n, r.context ? r.context : "", m);
    return 60 + n + m;
}
static int dec(uint16_t role, uint16_t bound, struct w r)
{
    unsigned char b[1024];
    struct sophia_text_record out;
    return sophia_text_decode(role, bound, b, wire_record(b, r), &out);
}
static int enc(uint16_t role, uint16_t bound, struct w r)
{
    unsigned char b[1024], again[1024];
    struct sophia_text_record in;
    size_t n, k;
    int status;
    k = wire_record(again, r);
    /* Fill the typed record from the independent bytes without validation. */
    memset(&in, 0, sizeof in);
    in.kind = (uint16_t)r.kind;
    in.flags = (uint16_t)r.flags;
    in.lease = r.lease;
    in.event = r.event;
    in.revision = r.revision;
    in.device = r.device;
    in.keycode = r.keycode;
    in.keysym = r.keysym;
    in.modifiers = (uint16_t)r.modifiers;
    in.code = (uint16_t)r.code;
    in.cursor = (uint16_t)r.cursor;
    in.anchor = (uint16_t)r.anchor;
    in.text_bytes = (uint16_t)get(again + 56, 2);
    in.context_bytes = (uint16_t)get(again + 58, 2);
    memcpy(in.text, again + 60, in.text_bytes);
    memcpy(in.context, again + 60 + in.text_bytes, in.context_bytes);
    status = sophia_text_encode(role, bound, &in, b, sizeof b, &n);
    if (!status)
        assert(n == k && !memcmp(b, again, n));
    return status;
}
#define L .lease = 7, .event = 1, .revision = 1
static void codec(void)
{
    static const char *bad_utf8[] = {"\xc0\x80", "\xed\xa0\x80", "\xf4\x90\x80\x80", "\x80",
                                     "caf\xc3",  "\xe0\x80\xaf", "\xf8\x88\x80\x80\x80"};
    unsigned char b[1024];
    struct sophia_text_record r;
    size_t n, i;
    char big[600];
    /* Valid in each permitted direction. */
    assert(!enc(ED, 0, (struct w){.kind = 1, .flags = 1}) && !enc(ED, 0, (struct w){.kind = 1, .flags = 3}) &&
           !enc(ED, 0, (struct w){.kind = 1, .flags = 5}) && !enc(ED, 0, (struct w){.kind = 1, .flags = 7}) &&
           !enc(ME, 0, (struct w){.kind = 1, .flags = 5}));
    assert(!dec(ED, 5, (struct w){.kind = 2, .flags = 5, L}));
    assert(!dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .device = 1, .keycode = 30, .keysym = 0x65, .modifiers = 0x1f, .code = 1}));
    assert(!dec(ED, 7, (struct w){.kind = 3, .flags = 0, L, .device = 2, .keycode = 767, .code = 3}));
    assert(!dec(ED, 1, (struct w){.kind = 4, .flags = 8, L, .text = "x"}));
    assert(!dec(ED, 5, (struct w){.kind = 4, .flags = 24, L, .cursor = 5, .anchor = 3, .text = ETE}));
    assert(!dec(ED, 5, (struct w){.kind = 5, .flags = 0, L, .cursor = 2, .anchor = 0, .text = E_ACUTE}));
    assert(dec(ED, 1, (struct w){.kind = 5, .flags = 0, L, .cursor = 2, .anchor = 0, .text = E_ACUTE}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 5, .flags = 0, L, .text = E_ACUTE}) == SOPHIA_9P_INVALID);
    assert(!dec(ED, 3, (struct w){.kind = 6, .flags = 0, L}));
    assert(!dec(ED, 1, (struct w){.kind = 6, .flags = 0, L}));
    assert(!dec(ED, 1, (struct w){.kind = 7, .flags = 8, L, .modifiers = 1, .code = 4}));
    assert(!dec(ED, 1, (struct w){.kind = 7, .flags = 0, L, .code = 6}));
    assert(!dec(ED, 1, (struct w){.kind = 8, .flags = 0, L, .code = 7}) && !dec(ME, 5, (struct w){.kind = 8, .flags = 0, L, .code = 1}));
    assert(!enc(ED, 5, (struct w){.kind = 9, .flags = 0, L, .cursor = 5, .anchor = 3, .context = CAFE}));
    assert(!enc(ED, 1, (struct w){.kind = 9, .flags = 0, L}));
    assert(!dec(ME, 5, (struct w){.kind = 10, .flags = 8, L, .cursor = 5, .anchor = 3, .text = "e", .context = CAFE}));
    assert(!enc(ME, 5, (struct w){.kind = 4, .flags = 16, L, .cursor = 5, .anchor = 3, .text = ETE}));
    assert(!enc(ME, 5, (struct w){.kind = 4, .flags = 0, L, .text = "x"}));
    assert(!enc(ME, 5, (struct w){.kind = 5, .flags = 0, L, .cursor = 2, .anchor = 2, .text = E_ACUTE}));
    assert(!enc(ME, 5, (struct w){.kind = 6, .flags = 0, L}));
    /* Role and direction. */
    assert(enc(ED, 5, (struct w){.kind = 4, .flags = 0, L, .text = "x"}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 9, .flags = 0, L}) == SOPHIA_9P_ARGUMENT);
    assert(enc(3, 5, (struct w){.kind = 1, .flags = 5}) == SOPHIA_9P_ARGUMENT);
    assert(dec(ED, 5, (struct w){.kind = 10, .flags = 0, L, .text = "e"}) == SOPHIA_9P_INVALID);
    assert(dec(ME, 5, (struct w){.kind = 2, .flags = 5, L}) == SOPHIA_9P_INVALID);
    assert(dec(ME, 5, (struct w){.kind = 4, .flags = 0, L, .text = "x"}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 5, (struct w){.kind = 9, .flags = 0, L}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 5, (struct w){.kind = 1, .flags = 5}) == SOPHIA_9P_INVALID);
    /* Bind flags and identities. */
    assert(enc(ME, 0, (struct w){.kind = 1, .flags = 1}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 0, (struct w){.kind = 1, .flags = 7}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 0, (struct w){.kind = 1, .flags = 0}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 0, (struct w){.kind = 1, .flags = 4}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 0, (struct w){.kind = 1, .flags = 9}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 0, (struct w){.kind = 1, .flags = 1, .lease = 1}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 0, (struct w){.kind = 1, .flags = 1, .code = 1}) == SOPHIA_9P_ARGUMENT);
    /* Identities, flags and per-kind fields. */
    assert(dec(ED, 5, (struct w){.kind = 2, .flags = 5, .lease = 0, .event = 1, .revision = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 5, (struct w){.kind = 2, .flags = 5, .lease = 7, .event = 0, .revision = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 5, (struct w){.kind = 2, .flags = 5, .lease = 7, .event = 1, .revision = 0}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 5, (struct w){.kind = 2, .flags = 1, L}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 5, (struct w){.kind = 3, .flags = 0, L, .device = 1, .keycode = 30, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .keycode = 30, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .device = 1, .keycode = 768, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .device = 1, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .device = 1, .keycode = 30, .modifiers = 0x20, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .device = 1, .keycode = 30, .code = 4}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 0, L, .device = 1, .keycode = 30, .code = 1, .cursor = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 3, .flags = 8, L, .device = 1, .keycode = 30, .code = 2}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 4, .flags = 0, L, .keysym = 0x65, .text = "x"}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 4, .flags = 0, L}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 3, (struct w){.kind = 4, .flags = 16, L, .cursor = 1, .text = "x"}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 4, .flags = 0, L, .cursor = 1, .text = "x"}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 4, .flags = 32, L, .text = "x"}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 4, .flags = 0, L, .device = 1, .text = "x"}) == SOPHIA_9P_INVALID);
    assert(enc(ME, 5, (struct w){.kind = 4, .flags = 8, L, .text = "x"}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 5, .flags = 8, L, .text = "x"}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 5, .flags = 0, L, .cursor = 1, .text = E_ACUTE}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 5, .flags = 0, L, .cursor = 3, .text = E_ACUTE}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 5, .flags = 0, L, .text = ""}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 6, .flags = 0, L, .text = "x"}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ME, 5, (struct w){.kind = 4, .flags = 16, L, .text = "x", .context = "c"}) == SOPHIA_9P_ARGUMENT);
    assert(dec(ED, 1, (struct w){.kind = 7, .flags = 0, L, .modifiers = 1, .code = 5}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 7, .flags = 0, L, .modifiers = 2, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 7, .flags = 0, L, .code = 7}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 7, .flags = 16, L, .code = 1}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 8, .flags = 0, L, .code = 0}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 8, .flags = 0, L, .code = 8}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 8, .flags = 8, L, .code = 2}) == SOPHIA_9P_INVALID);
    assert(enc(ED, 1, (struct w){.kind = 9, .flags = 0, L, .context = CAFE}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 5, (struct w){.kind = 9, .flags = 0, L, .cursor = 1}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 5, (struct w){.kind = 9, .flags = 0, L, .cursor = 4, .context = CAFE}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 5, (struct w){.kind = 9, .flags = 0, L, .anchor = 6, .context = CAFE}) == SOPHIA_9P_ARGUMENT);
    assert(enc(ED, 5, (struct w){.kind = 9, .flags = 0, L, .text = "x"}) == SOPHIA_9P_ARGUMENT);
    assert(dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .context = CAFE}) == SOPHIA_9P_INVALID);
    assert(dec(ME, 5, (struct w){.kind = 10, .flags = 16, L, .text = "e"}) == SOPHIA_9P_INVALID);
    assert(dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .cursor = 4, .text = "e", .context = CAFE}) ==
           SOPHIA_9P_INVALID);
    /* UTF-8 in text and context, and NUL. */
    for (i = 0; i < sizeof bad_utf8 / sizeof bad_utf8[0]; i++) {
        assert(dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = bad_utf8[i]}) == SOPHIA_9P_INVALID);
        assert(dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = "e", .context = bad_utf8[i]}) ==
               SOPHIA_9P_INVALID);
        assert(enc(ME, 5, (struct w){.kind = 4, .flags = 0, L, .text = bad_utf8[i]}) == SOPHIA_9P_ARGUMENT);
    }
    assert(!dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = "\xf0\x9f\x98\x80\xef\xbf\xbf"}));
    n = wire_record(b, (struct w){.kind = 5, .flags = 0, L, .text = "ab"});
    b[61] = 0;
    assert(sophia_text_decode(ED, 5, b, n, &r) == SOPHIA_9P_INVALID);
    /* The supplied bound must be a legal negotiated mask for the role. */
    {
        static const uint16_t editor_bad[] = {0, 2, 4, 6, 8, 9, 13, 16, 0xffff};
        static const uint16_t method_bad[] = {0, 1, 3, 4, 7, 13, 0xffff};
        for (i = 0; i < sizeof editor_bad / sizeof *editor_bad; i++) {
            assert(dec(ED, editor_bad[i], (struct w){.kind = 2, .flags = editor_bad[i], L}) == SOPHIA_9P_INVALID);
            assert(dec(ED, editor_bad[i], (struct w){.kind = 6, .flags = 0, L}) == SOPHIA_9P_INVALID);
            assert(dec(ED, editor_bad[i], (struct w){.kind = 8, .flags = 0, L, .code = 1}) == SOPHIA_9P_INVALID);
            assert(enc(ED, editor_bad[i], (struct w){.kind = 9, .flags = 0, L}) == SOPHIA_9P_ARGUMENT);
        }
        for (i = 0; i < sizeof method_bad / sizeof *method_bad; i++) {
            assert(dec(ME, method_bad[i], (struct w){.kind = 10, .flags = 0, L, .text = "e"}) == SOPHIA_9P_INVALID);
            assert(dec(ME, method_bad[i], (struct w){.kind = 8, .flags = 0, L, .code = 1}) == SOPHIA_9P_INVALID);
            assert(enc(ME, method_bad[i], (struct w){.kind = 6, .flags = 0, L}) == SOPHIA_9P_ARGUMENT);
            assert(enc(ME, method_bad[i], (struct w){.kind = 4, .flags = 0, L, .text = "x"}) == SOPHIA_9P_ARGUMENT);
        }
        /* Bind still checks its own flags, whatever bound is passed. */
        assert(!enc(ED, 0, (struct w){.kind = 1, .flags = 7}) && !enc(ME, 9, (struct w){.kind = 1, .flags = 5}));
    }
    /* Bounds, truncation, tails, magic and unknown kinds. */
    memset(big, 'a', sizeof big);
    big[256] = 0;
    assert(!dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = big}));
    big[256] = 'a';
    big[257] = 0;
    assert(dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = big}) == SOPHIA_9P_INVALID);
    big[257] = 'a';
    big[512] = 0;
    assert(!dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = "e", .context = big}));
    big[512] = 'a';
    big[513] = 0;
    assert(dec(ME, 5, (struct w){.kind = 10, .flags = 0, L, .text = "e", .context = big}) == SOPHIA_9P_INVALID);
    n = wire_record(b, (struct w){.kind = 2, .flags = 5, L});
    assert(sophia_text_decode(ED, 5, b, n - 1, &r) == SOPHIA_9P_INVALID);
    assert(sophia_text_decode(ED, 5, b, n + 1, &r) == SOPHIA_9P_INVALID);
    n = wire_record(b, (struct w){.kind = 5, .flags = 0, L, .text = "ab"});
    assert(sophia_text_decode(ED, 5, b, n, &r) == 0);
    assert(sophia_text_decode(ED, 5, b, n - 1, &r) == SOPHIA_9P_INVALID);
    b[0] = 's';
    assert(sophia_text_decode(ED, 5, b, n, &r) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 0, .flags = 0, L}) == SOPHIA_9P_INVALID);
    assert(dec(ED, 1, (struct w){.kind = 11, .flags = 0, L}) == SOPHIA_9P_INVALID);
    memset(&r, 0, sizeof r);
    r.kind = SOPHIA_TEXT_ACK;
    r.lease = r.event = r.revision = 1;
    assert(!sophia_text_encode(ED, 5, &r, b, 60, &n) && n == 60);
    assert(sophia_text_encode(ED, 5, &r, b, 59, &n) == SOPHIA_9P_ARGUMENT);
}

/* Scripted owner. Each step is a record it serves on Tread or expects on
 * Twrite. A fault replaces one step's handling. */
struct step {
    int out; /* 1: owner serves it; 0: peer writes it */
    struct w r;
};
enum {
    F_NONE,
    F_STALE_REVISION,
    F_SECOND_FOCUS,
    F_LEASE,
    F_RANGE,
    F_SHORT_WRITE,
    F_ESTALE,
    F_TAIL,
    F_IOUNIT,
    F_FIRST_NOT_FOCUS,
    F_EVENT_ORDER,
    F_END_EVENT,
    F_END_REVISION,
    F_END_LEASE,
    F_END_INTERRUPTS,
    F_INITIAL_END,
    FAULTS
};
static const struct step editor_script[] = {
    {0, {.kind = 1, .flags = 5}},
    {1, {.kind = 2, .flags = 5, .lease = 7, .event = 1, .revision = 1}},
    {0, {.kind = 9, .flags = 0, .lease = 7, .event = 1, .revision = 1, .cursor = 5, .anchor = 3, .context = CAFE}},
    {1, {.kind = 5, .flags = 0, .lease = 7, .event = 2, .revision = 2, .cursor = 2, .anchor = 2, .text = E_ACUTE}},
    {0, {.kind = 9, .flags = 0, .lease = 7, .event = 2, .revision = 2, .cursor = 5, .anchor = 3, .context = CAFE}},
    {1, {.kind = 4, .flags = 16, .lease = 7, .event = 3, .revision = 3, .cursor = 5, .anchor = 3, .text = ETE}},
    {0, {.kind = 9, .flags = 0, .lease = 7, .event = 3, .revision = 3, .cursor = 8, .anchor = 8, .context = CAFETE}},
    {1, {.kind = 8, .flags = 0, .lease = 7, .event = 4, .revision = 4, .code = 2}},
};
static const struct step method_script[] = {
    {0, {.kind = 1, .flags = 5}},
    {1, {.kind = 10, .flags = 0, .lease = 9, .event = 2, .revision = 2, .cursor = 5, .anchor = 3, .text = "e", .context = CAFE}},
    {0, {.kind = 5, .flags = 0, .lease = 9, .event = 2, .revision = 2, .cursor = 2, .anchor = 2, .text = E_ACUTE}},
    {1, {.kind = 10, .flags = 0, .lease = 9, .event = 4, .revision = 3, .cursor = 5, .anchor = 3, .text = "t", .context = CAFE}},
    {0, {.kind = 4, .flags = 16, .lease = 9, .event = 4, .revision = 3, .cursor = 5, .anchor = 3, .text = ETE}},
    {1, {.kind = 8, .flags = 0, .lease = 9, .event = 5, .revision = 4, .code = 2}},
};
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
    unsigned char b[2048];
    assert(n + 7 <= sizeof b);
    put(b, n + 7, 4);
    b[4] = (unsigned char)type;
    put(b + 5, tag, 2);
    memcpy(b + 7, p, n);
    assert(write(fd, b, n + 7) == (ssize_t)(n + 7));
}
static void owner(int fd, int method, unsigned fault)
{
    const struct step *script = method ? method_script : editor_script;
    size_t steps = method ? sizeof method_script / sizeof *method_script
                          : sizeof editor_script / sizeof *editor_script;
    unsigned char b[2048], r[2048], want[1024];
    size_t at = 0, served = 0;
    while (exact(fd, b, 7)) {
        size_t n = (size_t)get(b, 4) - 7, k;
        unsigned type = b[4], tag = (unsigned)get(b + 5, 2);
        struct w s;
        assert(n <= sizeof b - 7 && exact(fd, b + 7, n));
        memset(r, 0, 32);
        switch (type) {
        case 100:
            assert(get(b + 7, 4) == 8192);
            reply(fd, 101, tag, b + 7, n);
            break;
        case 104:
            reply(fd, 105, tag, r, 13);
            break;
        case 110:
            assert(get(b + 15, 2) == 1 && get(b + 17, 2) == (method ? 10 : 7) &&
                   !memcmp(b + 19, method ? "compose-v1" : "text-v1", method ? 10 : 7));
            r[0] = 1;
            reply(fd, 111, tag, r, 15);
            break;
        case 12:
            assert(get(b + 11, 4) == 2);
            put(r + 13, fault == F_IOUNIT ? 827 : 828, 4);
            reply(fd, 13, tag, r, 17);
            break;
        case 118:
            assert(at < steps && !script[at].out && get(b + 11, 8) == 0);
            k = wire_record(want, script[at].r);
            assert(get(b + 19, 4) == k && n == 16 + k && !memcmp(b + 23, want, k));
            put(r, fault == F_SHORT_WRITE && at == 2 ? k - 1 : k, 4);
            reply(fd, 119, tag, r, 4);
            at++;
            break;
        case 116:
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == 828);
            assert(at < steps && script[at].out);
            if (fault == F_ESTALE && served == 1) {
                put(r, ESTALE, 4);
                reply(fd, 7, tag, r, 4);
                at = steps;
                break;
            }
            s = script[at].r;
            if (fault == F_STALE_REVISION && served == 1)
                s.revision = 3;
            if (fault == F_SECOND_FOCUS && served == 1)
                s = (struct w){.kind = 2, .flags = 5, .lease = 7, .event = 2, .revision = 2};
            if (fault == F_LEASE && served == 1)
                s.lease = 8;
            if (fault == F_RANGE && served == 2)
                s.anchor = 4;
            if (fault == F_FIRST_NOT_FOCUS && served == 0)
                s = (struct w){.kind = 6, .flags = 0, .lease = 7, .event = 1, .revision = 1};
            if (fault == F_EVENT_ORDER && served == 1)
                s.event = 1;
            if (fault == F_END_EVENT && served == 3)
                s.event = 3;
            if (fault == F_END_REVISION && served == 3)
                s.revision = 2;
            if (fault == F_END_LEASE && served == 3)
                s.lease = 8;
            if (fault == F_END_INTERRUPTS && served == 3)
                s.revision = 3, s.event = 9;
            if (fault == F_INITIAL_END && served == 0)
                s = (struct w){.kind = 8, .lease = 7, .event = 1, .revision = 1, .code = 3};
            k = wire_record(r + 4, s);
            if (fault == F_TAIL && served == 1)
                r[4 + k++] = 0;
            put(r, k, 4);
            reply(fd, 117, tag, r, k + 4);
            at++;
            served++;
            break;
        default:
            assert(0);
        }
    }
    assert(fault != F_NONE || at == steps);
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
/* Runs to the next event or terminal state. */
static const struct sophia_text_record *next(struct sophia_text *t)
{
    const struct sophia_text_record *e;
    while (!sophia_text_event(t, &e)) {
        if (sophia_text_dispatch(t, 65536))
            return NULL;
        sched_yield();
    }
    return e;
}
static int matches(const struct sophia_text_record *e, struct w x)
{
    unsigned char a[1024], b[1024];
    size_t n, k = wire_record(b, x);
    struct sophia_text_record copy = *e;
    n = 60 + copy.text_bytes + copy.context_bytes;
    memset(a, 0, 60);
    memcpy(a, "STX1", 4);
    put(a + 4, copy.kind, 2);
    put(a + 6, copy.flags, 2);
    put(a + 8, copy.lease, 8);
    put(a + 16, copy.event, 8);
    put(a + 24, copy.revision, 8);
    put(a + 32, copy.device, 8);
    put(a + 40, copy.keycode, 4);
    put(a + 44, copy.keysym, 4);
    put(a + 48, copy.modifiers, 2);
    put(a + 50, copy.code, 2);
    put(a + 52, copy.cursor, 2);
    put(a + 54, copy.anchor, 2);
    put(a + 56, copy.text_bytes, 2);
    put(a + 58, copy.context_bytes, 2);
    memcpy(a + 60, copy.text, copy.text_bytes);
    memcpy(a + 60 + copy.text_bytes, copy.context, copy.context_bytes);
    return n == k && !memcmp(a, b, n);
}
static void session(int method, unsigned fault)
{
    struct sophia_9p_client wire;
    struct sophia_9p_handle h;
    struct sophia_text t;
    const struct sophia_text_record *e;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    uint32_t root;
    int pair[2], status, expect;
    pid_t child;
    assert(storage && !socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    child = fork();
    assert(child >= 0);
    if (!child) {
        close(pair[0]);
        owner(pair[1], method, fault);
    }
    close(pair[1]);
    assert(!sophia_9p_init(&wire, pair[0], 8192, 4, 4, storage, bytes));
    assert(!sophia_9p_version(&wire, &h));
    wait_reply(&wire, 101);
    assert(!sophia_9p_attach(&wire, "", "", &h, &root));
    wait_reply(&wire, 105);
    assert(sophia_text_init(&t, &wire, root, method ? ME : ED, method ? 1 : 4) ==
           SOPHIA_9P_ARGUMENT);
    assert(!sophia_text_init(&t, &wire, root, method ? ME : ED, 5));
    expect = fault == F_ESTALE ? SOPHIA_TEXT_REMOTE : SOPHIA_9P_INVALID;
    if (!method) {
        assert(sophia_text_answer(&t, 4, 0, "x", 1, 0, 0) == SOPHIA_9P_ARGUMENT);
        e = next(&t);
        if (fault == F_INITIAL_END) {
            assert(e && e->kind == SOPHIA_TEXT_END && e->code == 3 && !t.error);
            assert(sophia_text_ack(&t, NULL, 0, 0, 0) == SOPHIA_9P_ARGUMENT);
            goto done;
        }
        if (fault == F_IOUNIT || fault == F_FIRST_NOT_FOCUS) {
            assert(!e && t.error == expect);
            goto done;
        }
        assert(e && matches(e, editor_script[1].r));
        /* An Ack offset inside a character is refused locally. */
        assert(sophia_text_ack(&t, CAFE, 5, 4, 3) == SOPHIA_9P_ARGUMENT);
        assert(sophia_text_ack(&t, CAFE, 5, 5, 3) == 0);
        assert(sophia_text_ack(&t, CAFE, 5, 5, 3) == SOPHIA_9P_ARGUMENT);
        e = next(&t);
        if (fault == F_STALE_REVISION || fault == F_SECOND_FOCUS || fault == F_LEASE ||
            fault == F_SHORT_WRITE || fault == F_ESTALE || fault == F_TAIL ||
            fault == F_EVENT_ORDER) {
            assert(!e && t.error == expect && !sophia_text_event(&t, &e));
            assert(fault != F_ESTALE || t.remote_error == ESTALE);
            assert(sophia_text_ack(&t, CAFE, 5, 5, 3) == SOPHIA_9P_ARGUMENT);
            goto done;
        }
        assert(e && matches(e, editor_script[3].r));
        assert(!sophia_text_ack(&t, CAFE, 5, 5, 3));
        e = next(&t);
        if (fault == F_RANGE) {
            assert(!e && t.error == SOPHIA_9P_INVALID);
            goto done;
        }
        assert(e && matches(e, editor_script[5].r));
        assert(!sophia_text_ack(&t, CAFETE, 8, 8, 8));
        e = next(&t);
        if (fault == F_END_EVENT || fault == F_END_REVISION || fault == F_END_LEASE) {
            assert(!e && t.error == SOPHIA_9P_INVALID);
            goto done;
        }
        if (fault == F_END_INTERRUPTS)
            assert(e && e->kind == SOPHIA_TEXT_END && e->revision == 3 && e->event == 9);
        else
            assert(e && matches(e, editor_script[7].r));
    } else {
        assert(sophia_text_ack(&t, NULL, 0, 0, 0) == SOPHIA_9P_ARGUMENT);
        e = next(&t);
        assert(e && matches(e, method_script[1].r));
        assert(sophia_text_answer(&t, SOPHIA_TEXT_ACK, 0, NULL, 0, 0, 0) == SOPHIA_9P_ARGUMENT);
        assert(sophia_text_answer(&t, SOPHIA_TEXT_PREEDIT, 8, E_ACUTE, 2, 2, 2) ==
               SOPHIA_9P_ARGUMENT);
        assert(!sophia_text_answer(&t, SOPHIA_TEXT_PREEDIT, 0, E_ACUTE, 2, 2, 2));
        e = next(&t);
        assert(e && matches(e, method_script[3].r));
        /* The replacement must fit the Compose context at boundaries. */
        assert(sophia_text_answer(&t, SOPHIA_TEXT_COMMIT, 16, ETE, 5, 6, 3) ==
               SOPHIA_9P_ARGUMENT);
        assert(sophia_text_answer(&t, SOPHIA_TEXT_COMMIT, 16, ETE, 5, 4, 3) ==
               SOPHIA_9P_ARGUMENT);
        assert(!sophia_text_answer(&t, SOPHIA_TEXT_COMMIT, 16, ETE, 5, 5, 3));
        e = next(&t);
        assert(e && matches(e, method_script[5].r));
    }
    /* End is terminal: no answer, no further reads. */
    assert(!sophia_text_dispatch(&t, 65536) && sophia_text_event(&t, &e) && e->kind == 8);
    assert(sophia_text_ack(&t, NULL, 0, 0, 0) == SOPHIA_9P_ARGUMENT &&
           sophia_text_answer(&t, 6, 0, NULL, 0, 0, 0) == SOPHIA_9P_ARGUMENT);
done:
    sophia_text_close(&t);
    assert(!sophia_text_event(&t, &e) && t.snapshot_bytes == 0);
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
    session(1, F_NONE);
    for (fault = F_NONE; fault < FAULTS; fault++)
        session(0, fault);
    puts("text_files_test: ok");
    return 0;
}
