/* Draft revision 22 frame records: bytes, then one record against its
 * connection. */
#include "../r22/frame.c"
#include "../r22/bindings.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

enum { H = SOPHIA_SF_HEADER_BYTES, ROOM = SOPHIA_SFT_MAX_BYTES, ROWS = 187, ACCEPTS = 61 };

struct frame {
    struct sophia_sft_record r;
    uint64_t binding;
    struct sf_r20_target targets[SF_R20_MAX_TARGETS];
    size_t count;
};
static struct sf_r20_limits limits;

static int commit(const uint8_t *b, size_t n)
{
    return n >= 8 && sf_get(b + 6, 2) == SOPHIA_SFT_COMMIT;
}
static int decode(const uint8_t *b, size_t n, struct frame *f)
{
    return commit(b, n) ? sf_r22_commit_decode(b, n, &limits, &f->r, &f->binding, f->targets, &f->count)
                        : sf_r22_frame_decode(b, n, &f->r, &f->binding);
}
static int encode(uint8_t *b, size_t room, const struct frame *f, uint64_t binding, size_t *n)
{
    return f->r.header.kind == SOPHIA_SFT_COMMIT
               ? sf_r22_commit_encode(b, room, &limits, &f->r, binding, f->targets, f->count, n)
               : sf_r22_frame_encode(b, room, &f->r, binding, n);
}

/* The named row, or with a NULL name the one numbered `at`. 0 if there is none. */
static size_t row(const char *wanted, unsigned at, char *name, int *accept, uint64_t *output,
                  uint64_t *binding, uint8_t *b)
{
    static char line[2 * ROOM + 256];
    char result[8], og[24], bg[24];
    FILE *f = fopen("src/tests/shell_r22_frames.tsv", "r");
    unsigned v, i = 0;
    size_t n = 0;
    int used;
    const char *s;
    assert(f);
    while (fgets(line, sizeof line, f)) {
        assert(strchr(line, '\n'));
        if (*line == '#')
            continue;
        assert(sscanf(line, "%63s %*s %*s %7s %23s %23s %n", name, result, og, bg, &used) == 4);
        if (wanted ? strcmp(name, wanted) : i++ != at)
            continue;
        *accept = !strcmp(result, "accept");
        assert(*accept || (!strcmp(result, "refuse") && *og == '-' && *bg == '-'));
        *output = strtoull(og, NULL, 10);
        *binding = strtoull(bg, NULL, 10);
        for (s = line + used; sscanf(s, "%2x", &v) == 1; s += 2) {
            assert(n < ROOM);
            b[n++] = (uint8_t)v;
        }
        assert(*s == '\n');
        break;
    }
    fclose(f);
    return n;
}

static uint64_t output_generation(const struct sophia_sft_record *r)
{
    return r->header.kind == SOPHIA_SFT_COMMIT    ? r->value.commit.candidate.output_generation
           : r->header.kind == SOPHIA_SFT_OUTCOME ? r->value.outcome.candidate.output_generation
                                                  : r->value.stream.key.output_generation;
}

static void table(void)
{
    static uint8_t b[ROOM], again[ROOM];
    static struct frame f, before;
    char name[64];
    uint64_t og, binding;
    size_t n, m, i;
    unsigned at, accepted = 0;
    int accept;
    for (at = 0; (n = row(NULL, at, name, &accept, &og, &binding, b)); at++) {
        memset(&f, 0xa5, sizeof f);
        before = f;
        if (decode(b, n, &f) != (accept ? 0 : -1)) {
            fprintf(stderr, "%s\n", name);
            abort();
        }
        if (!accept) {
            assert(!memcmp(&f, &before, sizeof f));
            continue;
        }
        accepted++;
        assert(output_generation(&f.r) == og && f.binding == binding && !*slot(&f.r));
        memset(again, 0xa5, sizeof again);
        m = 77;
        assert(encode(again, n - 1, &f, binding, &m) == -4 && m == 77 && again[0] == 0xa5);
        /* A zero binding, and the facts generation left in its old place. */
        assert(encode(again, ROOM, &f, 0, &m) == -1 && m == 77 && again[0] == 0xa5);
        *slot(&f.r) = binding;
        assert(encode(again, ROOM, &f, binding, &m) == -1 && m == 77 && again[0] == 0xa5);
        *slot(&f.r) = 0;
        assert(!encode(again, n, &f, binding, &m) && m == n && !memcmp(again, b, n));
        assert(n == ROOM || again[n] == 0xa5);
        for (i = 0; i < n; i++)
            assert(decode(b, i, &before) == -1);
    }
    assert(at == ROWS && accepted == ACCEPTS);
}

static size_t load(const char *name, uint8_t *b, struct frame *f)
{
    char found[64];
    uint64_t og, binding;
    int accept;
    size_t n = row(name, 0, found, &accept, &og, &binding, b);
    assert(n && accept && !decode(b, n, f));
    return n;
}

/* Offsets named by hand, so that two swapped fields cannot cancel out. */
static void fields(void)
{
    static const struct { const char *kind; size_t output, binding; } t[] = {
        {"open", 32, 56}, {"close", 32, 56}, {"opened", 32, 56}, {"closed", 32, 56},
        {"commit", 48, 56}, {"outcome", 40, 100}};
    static uint8_t a[ROOM], b[ROOM];
    static struct frame f, g;
    char name[32];
    size_t i, k, n, m = 77;
    for (i = 0; i < sizeof t / sizeof *t; i++) {
        snprintf(name, sizeof name, "%s-7-11", t[i].kind);
        n = load(name, a, &f);
        assert(sf_get(a + H + t[i].output, 8) == 7 && sf_get(a + H + t[i].binding, 8) == 11);
        /* The same source on the same output, bound again: nothing but the
         * binding tells the new record from the old one. */
        snprintf(name, sizeof name, "%s-rebound", t[i].kind);
        assert(load(name, b, &g) == n && !memcmp(&f.r, &g.r, sizeof f.r));
        assert(f.binding == 11 && g.binding == 12);
        for (k = 0; k < n; k++)
            assert((a[k] != b[k]) == (k == H + t[i].binding));
    }
    load("commit-full", a, &f);
    assert(f.count == 128 && f.targets[127].target.target_id == 0x180 &&
           f.r.value.commit.retire.resource_id == 0x91 &&
           f.r.value.commit.candidate.surfaces[1].allocation_id == 0x33);
    n = load("outcome-7-11", a, &f);
    assert(f.r.value.outcome.stream_id == 0x41 && f.r.value.outcome.credit_expires_msec == 0x71);
    /* Each codec takes its own kinds. */
    assert(sf_r22_commit_decode(a, n, &limits, &g.r, &g.binding, g.targets, &g.count) == -1);
    assert(sf_r22_commit_encode(b, ROOM, &limits, &f.r, 11, NULL, 0, &m) == -1);
    n = load("commit-7-11", a, &f);
    assert(sf_r22_frame_decode(a, n, &g.r, &g.binding) == -1);
    assert(sf_r22_frame_encode(b, ROOM, &f.r, 11, &m) == -1);
    memset(&g.r, 0, sizeof g.r);
    g.r.header = (struct sophia_sf_header){.kind = SOPHIA_SFT_REFUSED, .epoch = 17, .sequence = 9};
    g.r.value.refused = (struct sophia_sft_refused){5, 17, 3, 0x21, 7, 0x41, 0, SOPHIA_SFT_OPEN, 3};
    assert(!sophia_sft_encode(a, ROOM, SOPHIA_SFT_REVISION, &g.r, &n));
    assert(sf_r22_frame_encode(b, ROOM, &g.r, 11, &m) == -1);
    assert(sf_r22_frame_decode(a, n, &f.r, &f.binding) == -1 && m == 77);
    /* More targets than were granted is not a malformed record. */
    n = load("commit-target", a, &f);
    limits.base.max_candidate_targets = 0;
    assert(decode(a, n, &g) == SF_R20_OVER_LIMITS);
    assert(encode(b, ROOM, &f, 11, &m) == SF_R20_OVER_LIMITS && m == 77);
    limits.base.max_candidate_targets = 128;
    assert(sf_r22_frame_decode(NULL, 104, &g.r, &g.binding) == -4);
    assert(sf_r22_frame_decode(a, n, &g.r, NULL) == -4);
    assert(sf_r22_frame_encode(b, ROOM, NULL, 11, &m) == -4);
    assert(sf_r22_commit_encode(b, ROOM, &limits, NULL, 11, NULL, 0, &m) == -4);
    assert(sf_r22_commit_decode(a, n, &limits, &g.r, NULL, g.targets, &g.count) == -4);
}

/* How this test reads the draft. Session judges a request, not a client, so the
 * SDK has no such function. `issued` is the highest generation issued. Returns
 * the reason of a FrameRefused, or 0 if the ordinary rules are left. The draft
 * gives a Bound generation on another output no reason, so that is not asked. */
static int judge(uint64_t binding, const struct sf_r22_bindings *b, uint64_t issued)
{
    uint32_t i;
    if (binding > issued)
        return 3;
    for (i = 0; i < b->count; i++)
        if (b->rows[i].state == SF_R22_BOUND && b->rows[i].binding_generation == binding)
            return 0;
    return 1;
}

/* Source 1 left output 0x21 at binding 2 and is bound there again at 5. B still
 * retires at 4, and the highest generation issued is 5. */
static void owner(void)
{
    static const struct sf_r22_bindings bindings = {
        2, 17, 3, 8, 4, 2, {{0x21, 7, 5, SF_R22_BOUND, 0, 1}, {0x22, 1, 4, SF_R22_RETIRING, 0, 2}}};
    static const char *const kinds[] = {"open", "close", "commit"};
    static uint8_t b[ROOM];
    static struct frame f;
    char name[32];
    size_t i, n;
    for (i = 0; i < 3; i++) {
        snprintf(name, sizeof name, "%s-unissued", kinds[i]);
        load(name, b, &f);
        assert(judge(f.binding, &bindings, 5) == 3);
        snprintf(name, sizeof name, "%s-retired", kinds[i]);
        load(name, b, &f);
        assert(judge(f.binding, &bindings, 5) == 1);
        assert(!encode(b, ROOM, &f, 4, &n) && !decode(b, n, &f) && judge(f.binding, &bindings, 5) == 1);
        assert(!encode(b, ROOM, &f, 5, &n) && !decode(b, n, &f) && !judge(f.binding, &bindings, 5));
    }
}

int main(void)
{
    limits.base.max_candidate_targets = 128;
    table();
    fields();
    owner();
    puts("revision 22 frames: bytes, separation and judgement passed");
    return 0;
}
