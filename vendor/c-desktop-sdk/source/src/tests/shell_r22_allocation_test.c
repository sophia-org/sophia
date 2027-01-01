/* Draft revision 22 allocation records: bytes, then one request against its
 * connection. */
#include "../r22/allocation.c"
#include "../r22/bindings.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = SF_R22_RESULT_BYTES + 8 };

static size_t unhex(const char *s, uint8_t *b)
{
    size_t n = 0;
    unsigned v;
    for (; sscanf(s, "%2x", &v) == 1; s += 2) {
        assert(n < ROOM);
        b[n++] = (uint8_t)v;
    }
    assert(*s == '\n');
    return n;
}

/* This SDK's own rows, then those shared with the Rust SDK. */
#define OWN "src/tests/shell_r22_allocation_c.tsv"
#define SHARED "src/tests/shell_r22_allocations.tsv"

/* Finds one row, or with a NULL name the row numbered `at`. */
static size_t fixture(const char *file, const char *kind, const char *wanted, unsigned at, uint8_t *b, char *name,
                      int *request, int *accept)
{
    static char line[1024];
    char of[12], result[8];
    int used;
    unsigned row = 0;
    FILE *f = fopen(file, "r");
    assert(f);
    while (fgets(line, sizeof line, f)) {
        if (*line == '#')
            continue;
        assert(sscanf(line, "%63s %*s %11s %7s %n", name, of, result, &used) == 3);
        if (wanted ? strcmp(name, wanted) || strcmp(of, kind) : row++ != at)
            continue;
        fclose(f);
        *request = !strcmp(of, "request");
        *accept = !strcmp(result, "accept");
        assert((*request || !strcmp(of, "result")) && (*accept || !strcmp(result, "refuse")));
        return unhex(line + used, b);
    }
    fclose(f);
    return 0;
}

static void table(const char *file, unsigned rows, unsigned accepts)
{
    uint8_t b[ROOM], again[ROOM];
    char name[64];
    union { struct sf_r22_allocation_request q; struct sf_r22_allocation_result r; } v, before;
    unsigned at, accepted = 0;
    size_t n, m, i;
    int request, accept;
    for (at = 0; (n = fixture(file, NULL, NULL, at, b, name, &request, &accept)); at++) {
        memset(&v, 0xa5, sizeof v);
        before = v;
        if ((request ? sf_r22_request_decode(b, n, &v.q) : sf_r22_result_decode(b, n, &v.r)) !=
            (accept ? 0 : -1)) {
            fprintf(stderr, "%s %s\n", request ? "request" : "result", name);
            abort();
        }
        if (!accept) {
            assert(!memcmp(&v, &before, sizeof v));
            continue;
        }
        accepted++;
        memset(again, 0xa5, sizeof again);
        m = 77;
        assert((request ? sf_r22_request_encode(again, n - 1, &v.q, &m)
                        : sf_r22_result_encode(again, n - 1, &v.r, &m)) == -4);
        assert(m == 77 && again[0] == 0xa5);
        assert(!(request ? sf_r22_request_encode(again, n, &v.q, &m)
                         : sf_r22_result_encode(again, n, &v.r, &m)));
        /* The accepted invalidations carry geometry that means nothing. */
        assert(m == n && !memcmp(again, b, n) && again[n] == 0xa5);
        for (i = 0; i < n; i++)
            assert((request ? sf_r22_request_decode(b, i, &before.q)
                            : sf_r22_result_decode(b, i, &before.r)) == -1);
        /* Neither record changes size at an earlier revision. */
        {
            struct sophia_sf_record old;
            assert(sophia_sf_decode(b, n, &old));
            assert(sophia_sf_decode_revision(b, n, SOPHIA_SFT_REVISION, &old));
        }
        *(request ? &v.q.binding_generation : &v.r.binding_generation) = 0;
        m = 77;
        assert((request ? sf_r22_request_encode(again, n, &v.q, &m)
                        : sf_r22_result_encode(again, n, &v.r, &m)) == -1 && m == 77);
    }
    assert(at == rows && accepted == accepts);
}

static struct sf_r22_allocation_request request(const char *name)
{
    struct sf_r22_allocation_request v;
    uint8_t b[ROOM];
    char found[64];
    int is, accept;
    size_t n = fixture(OWN, "request", name, 0, b, found, &is, &accept);
    assert(n && !sf_r22_request_decode(b, n, &v));
    return v;
}
static struct sf_r22_allocation_result result(const char *name)
{
    struct sf_r22_allocation_result v;
    uint8_t b[ROOM];
    char found[64];
    int is, accept;
    size_t n = fixture(OWN, "result", name, 0, b, found, &is, &accept);
    assert(n && !sf_r22_result_decode(b, n, &v));
    return v;
}

/* Values named by hand, so that two swapped fields cannot cancel out. */
static void fields(void)
{
    struct sf_r22_allocation_request q = request("popout");
    struct sf_r22_allocation_result r = result("granted");
    assert(q.header.epoch == 17 && q.header.submission == 5 && q.base.output_id == 0x21 &&
           q.base.output_generation == 0x22 && q.base.allocation_request_id == 0x31 &&
           q.base.parent_id == 0x51 && q.base.parent_generation == 0x52 &&
           q.base.parent_presentation_epoch == 0x53 && q.base.desired_width == 340 &&
           q.binding_generation == 0x41);
    assert(r.header.sequence == 9 && r.base.allocation_id == 0x61 &&
           r.base.allocation_generation == 0x62 && r.base.scale_generation == 0x71 &&
           r.base.logical_y == -7 && r.base.pixel_width == 3840 && r.base.margin_left == 4 &&
           r.binding_generation == 0x41);
    assert(sf_r22_request_encode(NULL, 999, &q, &(size_t){0}) == -4);
    assert(sf_r22_request_decode(NULL, 176, &q) == -4 && sf_r22_result_decode(NULL, 208, &r) == -4);
}

/* How this test reads the draft's table. Session judges a request, not a client,
 * so the SDK has no such function. `issued` is the highest generation issued.
 * Returns 0 if only the ordinary rules are left, the reason of a status 2
 * result, FOREIGN for another grant, which ends the connection today, or -4 if
 * Outputs and bindings do not agree. */
enum { FOREIGN = -2, STALE = 1, BUDGET = 2, MALFORMED = 3, OUTPUT_LOST = 7 };
static int request_judge(const struct sf_r22_allocation_request *q,
                         const struct sophia_sf_outputs *outputs,
                         const struct sf_r22_bindings *bindings, uint64_t issued)
{
    const struct sf_r22_binding *bound = NULL;
    uint32_t i;
    int present = 0;
    if (outputs->facts_generation != bindings->facts_generation ||
        outputs->grant_connection_epoch != bindings->connection_epoch ||
        outputs->grant_content_epoch != bindings->content_epoch)
        return -4;
    if (q->header.epoch != bindings->connection_epoch ||
        q->base.grant_connection_epoch != bindings->connection_epoch ||
        q->base.grant_content_epoch != bindings->content_epoch)
        return FOREIGN;
    /* The draft's order. The first line that applies decides. */
    if (!q->binding_generation || q->binding_generation > issued)
        return MALFORMED;
    for (i = 0; i < bindings->count; i++)
        if (bindings->rows[i].state == SF_R22_BOUND &&
            bindings->rows[i].binding_generation == q->binding_generation)
            bound = &bindings->rows[i];
    if (!bound)
        return STALE;
    for (i = 0; i < outputs->output_count; i++)
        present |= outputs->outputs[i].output_id == q->base.output_id;
    if (!present)
        return OUTPUT_LOST;
    for (i = 0; i < bindings->count; i++)
        if (bindings->rows[i].output_id == q->base.output_id &&
            bindings->rows[i].state == SF_R22_NONE)
            return BUDGET;
    return bound->output_id == q->base.output_id &&
                   bound->output_generation == q->base.output_generation
               ? 0
               : STALE;
}

/* A is bound at 3, B at 6, C waits, D retires at 5 and has left Outputs, E
 * retires at 4 and is back. Generations 1 and 2 are long retired. */
enum { A = 10, B, C, D, E, ABSENT };
static const struct sophia_sf_outputs outputs = {
    .transaction = 1, .grant_connection_epoch = 17, .grant_content_epoch = 3,
    .facts_generation = 8, .output_count = 4,
    .outputs = {{.output_id = C, .output_generation = 1}, {.output_id = A, .output_generation = 2},
                {.output_id = B, .output_generation = 1}, {.output_id = E, .output_generation = 7}}};
static const struct sf_r22_bindings bindings = {
    2, 17, 3, 8, 4, 5,
    {{D, 1, 5, SF_R22_RETIRING, 0, 3}, {A, 2, 3, SF_R22_BOUND, 0, 1}, {B, 1, 6, SF_R22_BOUND, 0, 2},
     {C, 1, 0, SF_R22_NONE, 2, 0}, {E, 6, 4, SF_R22_RETIRING, 0, 1}}};

static void judge(void)
{
    static const struct { const char *golden; uint64_t output, generation, binding; int expected; } t[] = {
        {"request-current", A, 2, 3, 0},
        {"request-current", B, 1, 6, 0},
        {"request-unissued-binding", A, 2, 9, MALFORMED},
        {"generation-above-issued", A, 2, 7, MALFORMED},
        {"line 1 before the output", ABSENT, 1, 7, MALFORMED},
        {"request-stale-binding", A, 2, 2, STALE},
        {"request-retiring-binding", E, 6, 4, STALE},
        {"returned while retiring", E, 7, 4, STALE},
        {"request-old-binding-output-absent", D, 1, 5, STALE},
        {"line 2 before None", C, 1, 1, STALE},
        {"request-absent-output", ABSENT, 1, 3, OUTPUT_LOST},
        {"line 3, a retiring row is not Outputs", D, 1, 3, OUTPUT_LOST},
        {"request-unbound-output", C, 1, 3, BUDGET},
        {"line 4 before the output generation", C, 9, 3, BUDGET},
        {"request-other-binding", B, 1, 3, STALE},
        {"another output, retiring", E, 7, 3, STALE},
        {"old output generation", A, 1, 3, STALE},
    };
    struct sf_r22_allocation_request q = request("bar");
    struct sophia_sf_outputs o = outputs;
    struct sf_r22_bindings b = bindings;
    size_t i;
    for (i = 0; i < sizeof t / sizeof *t; i++) {
        q.base.output_id = t[i].output;
        q.base.output_generation = t[i].generation;
        q.binding_generation = t[i].binding;
        if (request_judge(&q, &outputs, &bindings, 6) != t[i].expected) {
            fprintf(stderr, "judge: %s\n", t[i].golden);
            abort();
        }
    }
    /* The grant comes first, even with a generation that was never issued. */
    for (i = 0; i < 3; i++) {
        q = request("bar");
        q.binding_generation = 99;
        *(i == 0 ? &q.header.epoch : i == 1 ? &q.base.grant_connection_epoch
                                            : &q.base.grant_content_epoch) = 77;
        assert(request_judge(&q, &outputs, &bindings, 6) == FOREIGN);
    }
    /* Outputs and bindings that do not agree judge nothing. */
    o.facts_generation = 7;
    assert(request_judge(&q, &o, &bindings, 6) == -4);
    b.content_epoch = 4;
    assert(request_judge(&q, &outputs, &b, 6) == -4);
    b = bindings;
    b.connection_epoch = 18;
    assert(request_judge(&q, &outputs, &b, 6) == -4);
}

int main(void)
{
    table(OWN, 145, 24);
    table(SHARED, 114, 24);
    fields();
    judge();
    puts("revision 22 allocation: bytes and judgement passed");
    return 0;
}
