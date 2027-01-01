/* Draft SP2D rows against Outputs, OutputBindings and held grants. The answers
 * in the shared table are written from the draft, not by this code. */
#include "../r22/matching.c"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = 1024, COLUMNS = 11, ROWS = 78 };

static size_t unhex(const char *s, uint8_t *b)
{
    size_t n = 0;
    unsigned v;
    for (; *s; s += 2) {
        assert(n < ROOM && sscanf(s, "%2x", &v) == 1);
        b[n++] = (uint8_t)v;
    }
    return n;
}

static uint64_t number(char **s, char end)
{
    char *stop;
    uint64_t v = strtoull(*s, &stop, 10);
    assert(stop != *s && (*stop == end || (end == ',' && !*stop)));
    *s = stop + (*stop != 0);
    return v;
}

static const char *const pairs[] = {"same", "differs", "mismatch"};
static const char *const answers[] = {"mismatch", "newer", "stale", "retiring", "ungranted", "held"};

/* What the check says, in the words of the table. */
static void describe(int malformed, const struct sf_r22_known *k, const struct sf_r22_discovery *v,
                     const struct sf_r22_match *m, char got[5][256])
{
    uint32_t i;
    for (i = 0; i < 5; i++)
        got[i][0] = 0;
    strcpy(got[0], malformed ? "malformed" : m->foreign ? "foreign" : "ok");
    if (!malformed && !m->foreign) {
        strcpy(got[1], pairs[m->pair]);
        for (i = 0; i < v->count; i++)
            sprintf(got[2] + strlen(got[2]), "%s%s", i ? "," : "", answers[m->rows[i]]);
        for (i = 0; i < 32; i++) {
            if (m->absent >> i & 1)
                sprintf(got[3] + strlen(got[3]), "%s%" PRIu64, got[3][0] ? "," : "",
                        k->held[i].allocation_id);
            if (m->no_bar >> i & 1)
                sprintf(got[4] + strlen(got[4]), "%s%" PRIu64, got[4][0] ? "," : "",
                        k->bindings->rows[i].binding_generation);
        }
    }
    for (i = 0; i < 5; i++)
        if (!got[i][0])
            strcpy(got[i], "-");
}

static void row(char *line)
{
    struct sophia_sf_outputs outputs = {0};
    struct sf_r22_bindings bindings;
    struct sf_r22_target held[SF_R22_MAX_TARGETS] = {{0}};
    struct sf_r22_known k = {41, 42, 43, 0, 0, &outputs, &bindings, held, 0};
    struct sf_r22_discovery v = {0};
    struct sf_r22_match m, again;
    uint8_t b[ROOM];
    char got[5][256], *c[COLUMNS], *s;
    size_t n;
    int i, malformed;
    for (i = 0; i < COLUMNS; i++) {
        c[i] = line;
        line += strcspn(line, "\t\n");
        assert(*line == (i == COLUMNS - 1 ? '\n' : '\t'));
        *line++ = 0;
    }
    s = c[6];
    k.highest_binding = number(&s, ',');
    k.highest_allocation = number(&s, ',');
    assert(!*s);
    s = c[7];
    outputs.facts_generation = number(&s, ':');
    for (; *s && strcmp(s, "-"); outputs.output_count++) {
        assert(outputs.output_count < 16);
        outputs.outputs[outputs.output_count].output_id = number(&s, '.');
        outputs.outputs[outputs.output_count].output_generation = number(&s, ',');
    }
    n = unhex(c[8], b);
    assert(!sf_r22_bindings_decode(b, n, 3, &bindings));
    for (s = c[9]; *s && strcmp(s, "-"); k.held_count++) {
        struct sf_r22_target *h = &held[k.held_count];
        assert(k.held_count < SF_R22_MAX_TARGETS);
        h->allocation_id = number(&s, '.');
        h->allocation_generation = number(&s, '/');
        h->output_id = number(&s, '.');
        h->output_generation = number(&s, '/');
        h->width = number(&s, 'x');
        h->height = number(&s, '/');
        h->binding_generation = number(&s, '/');
        h->role = (uint32_t)number(&s, ',');
    }
    n = unhex(c[10], b);
    memset(&m, 0, sizeof(m));
    i = sf_r22_discovery_decode(b, n, 1, &v);
    assert(!i || i == -1);
    malformed = i;
    if (!malformed) {
        assert(!sf_r22_match(&k, &v, &m));
        for (n = 0; n < SF_R22_MAX_TARGETS; n++)
            held[n].source = 9;
        assert(!sf_r22_match(&k, &v, &again) && !memcmp(&m, &again, sizeof(m)));
    }
    describe(malformed, &k, &v, &m, got);
    for (i = 0; i < 5; i++)
        if (strcmp(got[i], c[1 + i])) {
            fprintf(stderr, "matching %s: column %d is %s, expected %s\n", c[0], 2 + i, got[i],
                    c[1 + i]);
            abort();
        }
}

static void arguments(void)
{
    struct sophia_sf_outputs outputs = {0};
    struct sf_r22_bindings bindings = {0};
    struct sf_r22_target held[1] = {{0}};
    struct sf_r22_discovery v = {0};
    struct sf_r22_match m;
    const struct sf_r22_known good = {0, 0, 0, 0, 0, &outputs, &bindings, held, 1};
    struct sf_r22_known k = good;
    assert(!sf_r22_match(&k, &v, &m) && m.absent == 1);
    assert(sf_r22_match(NULL, &v, &m) == -4 && sf_r22_match(&k, NULL, &m) == -4 &&
           sf_r22_match(&k, &v, NULL) == -4);
#define BAD(change)                                                                                \
    (k = good, change, assert(sf_r22_match(&k, &v, &m) == -4))
    BAD(k.outputs = NULL);
    BAD(k.bindings = NULL);
    BAD(k.held = NULL);
    BAD(k.held_count = SF_R22_MAX_TARGETS + 1);
    BAD(outputs.output_count = 17);
    outputs.output_count = 0;
    BAD(bindings.count = SF_R22_MAX_BINDINGS + 1);
    bindings.count = 0;
    BAD(v.count = SF_R22_MAX_TARGETS + 1);
}

int main(void)
{
    static char line[8192];
    unsigned rows = 0;
    FILE *f = fopen("src/tests/shell_r22_matching.tsv", "r");
    assert(f);
    while (fgets(line, sizeof(line), f))
        if (line[0] != '#' && line[0] != '\n') {
            row(line);
            rows++;
        }
    fclose(f);
    assert(rows == ROWS);
    arguments();
    printf("revision 22 matching: %u rows passed\n", rows);
    return 0;
}
