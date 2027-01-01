/* Draft OutputBindings against bytes written from the layout, not by this codec. */
#include "../r22/bindings.c"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { MAX = SF_R22_BINDINGS_BYTES, ROOM = MAX + 64 };

static size_t unhex(const char *s, uint8_t *b)
{
    size_t n = 0;
    unsigned v;
    for (; sscanf(s, "%2x", &v) == 1; s += 2) {
        assert(n < ROOM);
        b[n++] = (uint8_t)v;
    }
    assert(*s == '\n' || !*s);
    return n;
}

/* Finds one row of the table. */
static size_t fixture(const char *wanted, uint8_t *b, unsigned *sources, int *accept, unsigned at)
{
    static char line[4096];
    char name[64], golden[64], result[16];
    unsigned row = 0;
    int used;
    FILE *f = fopen("src/tests/shell_r22_bindings.tsv", "r");
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        if (line[0] == '#')
            continue;
        assert(sscanf(line, "%63s %63s %u %15s %n", name, golden, sources, result, &used) == 4);
        if (wanted ? strcmp(name, wanted) : row++ != at)
            continue;
        fclose(f);
        *accept = !strcmp(result, "accept");
        assert(*accept || !strcmp(result, "refuse"));
        return unhex(line + used, b);
    }
    fclose(f);
    return 0;
}

static void table(void)
{
    uint8_t b[ROOM], again[MAX];
    struct sf_r22_bindings v, before;
    unsigned at, sources, accepted = 0;
    size_t n, m, i;
    int accept;
    for (at = 0; (n = fixture(NULL, b, &sources, &accept, at)); at++) {
        memset(&v, 0xa5, sizeof(v));
        before = v;
        if (sf_r22_bindings_decode(b, n, sources, &v) != (accept ? 0 : -1)) {
            fprintf(stderr, "bindings row %u\n", at);
            abort();
        }
        if (!accept) {
            assert(!memcmp(&v, &before, sizeof(v)));
            continue;
        }
        accepted++;
        memset(again, 0xa5, sizeof(again));
        m = 77;
        assert(sf_r22_bindings_encode(again, n - 1, sources, &v, &m) == -4);
        assert(m == 77 && again[0] == 0xa5);
        assert(!sf_r22_bindings_encode(again, n, sources, &v, &m) && m == n);
        assert(!memcmp(again, b, n));
        for (i = 0; i < n; i++)
            assert(sf_r22_bindings_decode(b, i, sources, &before) == -1);
    }
    assert(at == 56 && accepted == 12);
}

/* Values named by hand, so that two swapped fields cannot cancel out. */
static void fields(void)
{
    struct sf_r22_bindings v, out;
    uint8_t want[ROOM], got[MAX];
    unsigned sources;
    size_t n, m;
    int accept;
    memset(&v, 0, sizeof(v));
    v.transaction = 0x1102;
    v.connection_epoch = 7;
    v.content_epoch = 0x2203;
    v.facts_generation = 0x3304;
    v.bindings_revision = 0x4405;
    v.count = 4;
    v.rows[0] = (struct sf_r22_binding){0xa1, 1, 1, SF_R22_RETIRING, 0, 1};
    v.rows[1] = (struct sf_r22_binding){0xb2, 4, 2, SF_R22_BOUND, 0, 2};
    v.rows[2] = (struct sf_r22_binding){0xd4, 1, 3, SF_R22_BOUND, 0, 3};
    v.rows[3] = (struct sf_r22_binding){0xc3, 6, 0, SF_R22_NONE, 4, 0};
    n = fixture("none-settling", want, &sources, &accept, 0);
    assert(n == 240 && accept && sources == 3);
    assert(!sf_r22_bindings_encode(got, sizeof(got), sources, &v, &m) && m == n);
    assert(!memcmp(got, want, n));
    assert(!sf_r22_bindings_decode(want, n, sources, &out) && !memcmp(&out, &v, sizeof(v)));
}

/* The encoder refuses what the decoder does, where the struct can hold it. */
static void refusals(void)
{
    struct sf_r22_bindings good, v;
    uint8_t b[ROOM], dst[MAX];
    unsigned sources, i;
    size_t n, m = 77;
    int accept;
    n = fixture("none-settling", b, &sources, &accept, 0);
    assert(!sf_r22_bindings_decode(b, n, 3, &good));
    memset(dst, 0xa5, sizeof(dst));
#define REFUSED(change)                                                                            \
    do {                                                                                           \
        v = good;                                                                                  \
        change;                                                                                    \
        assert(sf_r22_bindings_encode(dst, sizeof(dst), 3, &v, &m) == -1);                         \
        assert(m == 77 && dst[0] == 0xa5);                                                         \
    } while (0)
    REFUSED(v.transaction = 0);
    REFUSED(v.connection_epoch = 0);
    REFUSED(v.content_epoch = 0);
    REFUSED(v.facts_generation = 0);
    REFUSED(v.bindings_revision = 0);
    REFUSED(v.count = 20);
    REFUSED(v.count = UINT32_MAX);
    REFUSED(v.rows[0].output_id = 0);
    REFUSED(v.rows[0].output_generation = 0);
    REFUSED(v.rows[0].state = 0);
    REFUSED(v.rows[0].state = 4);
    REFUSED(v.rows[0].reason = 1);
    REFUSED(v.rows[0].binding_generation = 0);
    REFUSED(v.rows[0].source = 0);
    REFUSED(v.rows[2].source = 4);
    REFUSED(v.rows[3].reason = 0);
    REFUSED(v.rows[3].reason = 6);
    REFUSED(v.rows[3].source = 1);
    REFUSED(v.rows[3].binding_generation = 9);
    REFUSED(v.rows[1].output_id = v.rows[3].output_id);
    REFUSED(v.rows[1].source = v.rows[0].source);
    REFUSED(v.rows[1].binding_generation = v.rows[2].binding_generation);
#undef REFUSED
    v = good;
    v.count = 17;
    for (i = 0; i < 17; i++)
        v.rows[i] = (struct sf_r22_binding){i + 1, 1, 0, SF_R22_NONE, 2, 0};
    assert(sf_r22_bindings_encode(dst, sizeof(dst), 3, &v, &m) == -1);
    assert(sf_r22_bindings_encode(dst, sizeof(dst), 2, &good, &m) == -1); /* source 3 */
    assert(sf_r22_bindings_decode(b, n, 2, &v) == -1);
    for (i = 0; i < 5; i += 4) {
        assert(sf_r22_bindings_encode(dst, sizeof(dst), i, &good, &m) == -4);
        assert(sf_r22_bindings_decode(b, n, i, &v) == -4);
    }
    assert(sf_r22_bindings_encode(NULL, sizeof(dst), 3, &good, &m) == -4);
    assert(sf_r22_bindings_encode(dst, sizeof(dst), 3, NULL, &m) == -4);
    assert(sf_r22_bindings_encode(dst, sizeof(dst), 3, &good, NULL) == -4);
    assert(sf_r22_bindings_decode(NULL, n, 3, &v) == -4);
    assert(sf_r22_bindings_decode(b, n, 3, NULL) == -4);
}

int main(void)
{
    table();
    fields();
    refusals();
    return 0;
}
