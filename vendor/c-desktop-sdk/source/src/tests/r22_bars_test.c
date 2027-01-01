/* The fixed trial against a scripted Session: what it draws, answers and prints. */
#define _GNU_SOURCE
#define main session_main
#include "r22_session_test.c"
#undef main
#include "../../examples/bars/bars.h"
#include <inttypes.h>
#include <stdlib.h>

static struct bars bars;
static uint64_t fnv(const uint8_t *b, size_t n)
{
    uint64_t h = UINT64_C(0xcbf29ce484222325);
    while (n--)
        h = (h ^ *b++) * UINT64_C(0x100000001b3);
    return h;
}
/* Compares a picture with its row of the shared table. */
static void same_picture(const uint8_t *b, unsigned source, int is_popout, unsigned tone, unsigned w,
                         unsigned h)
{
    char line[256], what[16];
    unsigned s, t, x, y;
    uint64_t sum;
    FILE *f = fopen("src/tests/shell_r22_bars.tsv", "r");
    assert(f);
    while (fgets(line, sizeof line, f))
        if (sscanf(line, "%15s %u %u %u %u %" SCNx64, what, &s, &t, &x, &y, &sum) == 6 &&
            (*what == 'p') == is_popout && s == source && t == tone && x == w && y == h) {
            assert(fnv(b, (size_t)w * h * 4) == sum);
            fclose(f);
            return;
        }
    assert(!"the picture has no row");
}

#ifndef BARS_PARTS /* r22_change_test.c takes the parts only */
static struct {
    unsigned submits, writes, acks, offers, requests, releases;
    uint64_t allocation, event;
    int hold;    /* keep source 1 after SP1Q */
    int end;     /* Session ends a popout itself: 1 when it is off the screen, 2 as a release comes */
    uint8_t held[128], offer[16][128], opened[3][512];
    unsigned tone[3], frames[3];
    uint64_t candidate[3], popout;
} host;

static void ended(struct rig *r)
{
    uint8_t q[512] = {0};
    peer_put(q + 8, PEER_EPOCH, 8);
    memcpy(q + 32, host.opened[0] + 32, 24);
    memcpy(q + 56, host.opened[0] + 56, 16);
    peer_put(q + 32 + 136, 1, 8);
    answer(r, q, 4, 8, host.popout, 1);
}

/* One SP1O. */
static void offered(struct rig *r, const uint8_t *o)
{
    const uint64_t alloc = peer_get(o + 56, 8);
    const unsigned w = (unsigned)peer_get(o + 120, 4), h = (unsigned)peer_get(o + 124, 4);
    const int is_popout = host.popout && alloc == host.popout;
    const unsigned source = is_popout || alloc == 0x61 ? 1 : 2;
    same_picture(memory[source - 1], source, is_popout, is_popout ? 0 : host.tone[source - 1]++ % 4, w,
                 h);
    host.offers++;
    memcpy(host.offer[peer_get(o + 40, 8)], o, 128);
    control(r, o, Q);
    if (host.hold && source == 1) {
        memcpy(host.held, o, 128);
        return;
    }
    picture(r, o, 2);
    control(r, o, R);
}
static void unhold(struct rig *r)
{
    host.hold = 0;
    picture(r, host.held, 2);
    control(r, host.held, R);
}

static void submitted(struct rig *r, const uint8_t *q)
{
    const unsigned kind = (unsigned)peer_get(q + 6, 2), n = (unsigned)peer_get(q, 4);
    unsigned b;
    switch (kind) {
    case SOPHIA_SF_ALLOCATION_REQUEST:
        if (peer_get(q + 80, 2) == 3) {
            host.releases++;
            if (host.end == 2)
                ended(r);
            answer(r, q, host.end == 2 ? 2 : 3, host.end == 2 ? 8 : 0, host.end == 2 ? 0 : host.popout,
                   host.end != 2);
            return;
        }
        b = (unsigned)peer_get(q + 82, 2);
        host.requests++;
        host.allocation = host.allocation ? host.allocation + 1 : 0x61;
        if (b == 2) {
            host.popout = host.allocation;
            assert(peer_get(q + 128, 8) == 0 && peer_get(q + 136, 4) == 1920 &&
                   peer_get(q + 140, 4) == 24);
            assert(peer_get(q + 144, 4) == 200 && peer_get(q + 148, 4) == 120);
        }
        show(r, b == 2 ? 2 : (unsigned)host.allocation - 0x61, q, host.allocation,
             (unsigned)peer_get(q + 32 + 136, 8), b);
        answer(r, q, 1, 0, host.allocation, 1);
        return;
    case SOPHIA_SFT_OPEN:
        b = (unsigned)peer_get(q + 88, 8) - 1;
        memcpy(host.opened[b], q, 512);
        stream(r, SOPHIA_SFT_OPENED, q);
        return;
    case SOPHIA_SFT_COMMIT:
        b = (unsigned)peer_get(q + 88, 8) - 1;
        host.frames[b]++;
        host.candidate[b] = peer_get(q + 64, 8);
        assert(peer_get(q + 32 + 16 + 64 + 4, 2) == 2); /* targets, in every scene */
        outcome(r, q, 1);
        outcome(r, q, 2);
        if (peer_get(q + 44, 2) & 2)
            picture(r, host.offer[peer_get(q + n - 16, 8)], 0);
        /* The stream is not used again in time. */
        stream(r, SOPHIA_SFT_CLOSED, host.opened[b]);
        if (host.end == 1 && host.popout && bars.popout.closing && b == 0) {
            ended(r);
            host.popout = 0;
        }
        return;
    case SOPHIA_SF_ACTION_ACK:
        host.acks++;
        assert(peer_get(q + 32 + 104, 8) == host.event && peer_get(q + 32 + 112, 2) == 1);
        return;
    default:
        fprintf(stderr, "kind %u\n", kind);
        assert(!"a record that this trial does not need");
    }
}

static void run(struct rig *r)
{
    unsigned i;
    for (i = 0; i < 120; i++) {
        rig_step(r);
        if (sophia_ss_state(&r->s) != SOPHIA_SS_READY)
            return;
        assert(!bars_step(&bars));
        while (host.writes < r->p.ring_writes) {
            uint8_t o[128];
            memcpy(o, r->p.ring_bytes[host.writes++], 128);
            offered(r, o);
        }
        if (host.submits != r->p.submits) {
            uint8_t q[512];
            memcpy(q, r->p.staged, 512);
            assert(r->p.submits == host.submits + 1);
            host.submits = r->p.submits;
            submitted(r, q);
        }
    }
}

/* A press on a bar, or outside the popout of that bar. */
static void press(struct rig *r, unsigned binding, unsigned target)
{
    uint8_t b[152] = {0};
    px.session = &r->s;
    place(b, binding, host.candidate[binding - 1], target);
    if (!target) {
        peer_put(b + 96, host.popout, 8);
        peer_put(b + 120, 0, 8);
    }
    peer_put(b + 136, ++host.event, 8);
    peer_put(b + 144, target ? 1 : 2, 2);
    tell(r, SOPHIA_SF_ACTION, b, sizeof b);
}

static void trial(uint64_t mask, int end)
{
    char lines[1024] = {0};
    struct rig r;
    FILE *log = tmpfile();
    const int old = dup(2);
    unsigned frames;
    memset(&host, 0, sizeof host);
    host.end = end;
    extensions = mask;
    open_ready(&r);
    assert(log && old >= 0 && !bars_start(&bars, &r.s, sources, 3));
    program = 1;
    fflush(stderr);
    if (!getenv("SHOW"))
        dup2(fileno(log), 2);
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-outputs-5");
    say(&r, "say-bindings-2");
    host.submits = r.p.submits;
    run(&r);
    assert(host.requests == 2 && host.frames[0] == 1 && host.frames[1] == 1);
    press(&r, 1, 1);
    run(&r);
    assert(host.frames[0] == 2 && host.frames[1] == 1 && host.offers == 3);
    /* Source 1 stays lent while the other bar repaints twice. */
    host.hold = 1;
    press(&r, 1, 1);
    run(&r);
    press(&r, 2, 1);
    run(&r);
    press(&r, 2, 1);
    run(&r);
    assert(host.frames[0] == 2 && host.frames[1] == 3 && host.tone[1] == 3);
    unhold(&r);
    run(&r);
    assert(host.frames[0] == 3 && host.tone[0] == 3);
    /* The popout opens, and a press outside closes it: the bar alone, and no new picture. */
    press(&r, 1, 2);
    run(&r);
    assert(host.requests == 3 && host.frames[0] == 4);
    frames = host.offers;
    press(&r, 1, 0);
    run(&r);
    assert(host.frames[0] == 5 && host.offers == frames && !bars.popout.allocation);
    assert(host.releases == (end != 1));
    fflush(stderr);
    dup2(old, 2);
    close(old);
    rewind(log);
    assert(fread(lines, 1, sizeof lines - 1, log) > 0);
    fclose(log);
    if (strcmp(lines, "r22 ready 1 1 1\nr22 ready 2 2 2\nr22 action 1 1\nr22 action 1 1\n"
                      "r22 action 2 1\nr22 action 2 1\nr22 action 1 2\nr22 popout 1\nr22 dismiss 1\n")) {
        fprintf(stderr, "%s", lines);
        assert(!"other lines");
    }
    /* Session closes the connection. */
    close(r.p.fd);
    r.p.fd = -1;
    rig_step(&r);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_CLOSED);
    program = 0;
    extensions = 0;
}

int main(void)
{
    int end;
    load();
    for (end = 0; end < 3; end++) {
        trial(0, end);
        trial(SF_R20_POINTER, end);
    }
    puts("revision 22 bars: both masks, three ends of a popout passed");
    return 0;
}
#endif
