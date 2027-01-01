/* Whole SP2D records: which are accepted, and that only their held bars can be offered.
 * The answers in the shared table are written from the draft, not by this code. */
#include "../r22/record.c"
#include "../r22/loans.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = 1024, COLUMNS = 11, ROWS = 106, EPOCH = 41, GRANT = 42, CHANNEL = 43 };

static const char *const verdicts[] = {"unjudged", "accepted", "malformed", "foreign",
                                       "contradicts"};
static const char *const answers[] = {"mismatch", "newer",     "stale",
                                      "retiring", "ungranted", "held"};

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

/* Every row of the record is offered once, each on fresh loans. A refusal changes
 * nothing, so the next good offer still has number 1 and the same id. */
static void offers(const struct sf_r22_record *r, uint32_t sources)
{
    static struct sf_r22_loans l, before;
    struct sf_r22_record good = {0};
    uint8_t out[SF_R22_OFFER_BYTES], clean[SF_R22_OFFER_BYTES];
    uint32_t at;
    memset(clean, 0xa5, sizeof(clean));
    good.verdict = SF_R22_RECORD_ACCEPTED;
    good.sources = sources;
    good.discovery = (struct sf_r22_discovery){
        EPOCH, GRANT, CHANNEL, 1, {{21, 1, 5, 7, 64, 2, 1, 1, SF_R22_BAR}}};
    good.usable = 1;
    for (at = 0; at <= SF_R22_MAX_TARGETS; at++) {
        int bar = at < r->discovery.count && r->discovery.rows[at].role == SF_R22_BAR;
        int fit = bar && (r->usable >> at & 1);
        assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, sources, 8, 8));
        before = l;
        memcpy(out, clean, sizeof(out));
        assert(sf_r22_loans_ready(&l, r, at, 101, 1) == fit);
        assert(sf_r22_loans_start(&l, r, at, 101, 1, out) == (fit ? 0 : -1));
        if (fit) {
            assert(l.last_number == 1 && l.writing == r->discovery.rows[at].source);
            continue;
        }
        assert(!memcmp(&l, &before, sizeof(l)) && !memcmp(out, clean, sizeof(out)));
        assert(!sf_r22_loans_start(&l, &good, 0, 101, 1, out) && l.last_number == 1);
    }
}

static void row(char *line)
{
    struct sophia_sf_outputs outputs = {0};
    struct sf_r22_bindings bindings;
    struct sf_r22_target held[SF_R22_MAX_TARGETS] = {{0}};
    struct sf_r22_known k = {EPOCH, GRANT, CHANNEL, 0, 0, &outputs, &bindings, held, 0};
    struct sf_r22_record r;
    struct sf_r22_discovery v;
    struct sf_r22_match m;
    char rows[256] = "", usable[256] = "", *c[COLUMNS], *s;
    uint8_t b[ROOM];
    uint32_t i, sources;
    int overlay, status;
    size_t n;
    for (i = 0; i < COLUMNS; i++) {
        c[i] = line;
        line += strcspn(line, "\t\n");
        assert(*line == (i == COLUMNS - 1 ? '\n' : '\t'));
        *line++ = 0;
    }
    overlay = atoi(c[4]);
    sources = (uint32_t)atoi(c[5]);
    s = c[6];
    k.highest_binding = number(&s, ',');
    k.highest_allocation = number(&s, ',');
    s = c[7];
    outputs.facts_generation = number(&s, ':');
    for (; *s; outputs.output_count++) {
        assert(outputs.output_count < 16);
        outputs.outputs[outputs.output_count].output_id = number(&s, '.');
        outputs.outputs[outputs.output_count].output_generation = number(&s, ',');
    }
    n = unhex(c[8], b);
    assert(!sf_r22_bindings_decode(b, n, sources, &bindings));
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
    n = unhex(c[COLUMNS - 1], b);
    memset(&r, 0xa5, sizeof(r)); /* whatever the record before left */
    status = sf_r22_record_read(&r, b, n, overlay, sources);
    assert(status == (strcmp(c[1], "malformed") ? 0 : -1) && !r.usable);
    offers(&r, sources);
    status = sf_r22_record_judge(&r, &k);
    assert(status == (strcmp(c[1], "accepted") ? -1 : 0));
    offers(&r, sources);
    for (i = 0; r.verdict != SF_R22_RECORD_FOREIGN && i < r.discovery.count; i++)
        sprintf(rows + strlen(rows), "%s%s", i ? "," : "", answers[r.match.rows[i]]);
    for (i = 0; i < 32; i++)
        if (r.usable >> i & 1)
            sprintf(usable + strlen(usable), "%s%" PRIu64, *usable ? "," : "",
                    r.discovery.rows[i].allocation_id);
    if (strcmp(verdicts[r.verdict], c[1]) || strcmp(*rows ? rows : "-", c[2]) ||
        strcmp(*usable ? usable : "-", c[3])) {
        fprintf(stderr, "record %s: %s %s %s\n", c[0], verdicts[r.verdict], rows, usable);
        abort();
    }
    /* The matching itself still answers each row as it did. */
    if (!sf_r22_discovery_decode(b, n, overlay, &v)) {
        assert(!sf_r22_match(&k, &v, &m) && !memcmp(&m, &r.match, sizeof(m)));
    }
}

static size_t put(uint8_t *b, const struct sf_r22_target *rows, uint32_t count)
{
    uint32_t i, j;
    memset(b, 0, ROOM);
    memcpy(b, "SP2D", 4);
    b[4] = (uint8_t)(40 + 64 * count);
    b[8] = EPOCH;
    b[16] = GRANT;
    b[24] = CHANNEL;
    b[32] = (uint8_t)count;
    for (i = 0; i < count; i++) {
        const uint64_t v[] = {rows[i].allocation_id, rows[i].allocation_generation,
                              rows[i].output_id, rows[i].output_generation,
                              rows[i].width, rows[i].height, rows[i].binding_generation};
        for (j = 0; j < 7; j++)
            b[40 + 64 * i + 8 * j] = (uint8_t)v[j];
        b[40 + 64 * i + 56] = (uint8_t)rows[i].source;
        b[40 + 64 * i + 60] = (uint8_t)rows[i].role;
    }
    return 40 + 64 * (size_t)count;
}

/* One record judged again as the client reads more, and one that never comes back. */
static void again(void)
{
    struct sophia_sf_outputs outputs = {.facts_generation = 9, .output_count = 2};
    struct sf_r22_bindings bindings = {.facts_generation = 9, .count = 2};
    const struct sf_r22_target a = {21, 1, 5, 7, 64, 2, 1, 1, SF_R22_BAR};
    const struct sf_r22_target b = {22, 1, 6, 7, 32, 4, 2, 2, SF_R22_BAR};
    const struct sf_r22_target c = {23, 1, 7, 1, 16, 4, 3, 2, SF_R22_BAR};
    struct sf_r22_target held[2] = {a, b}, rows[2] = {a, b};
    struct sf_r22_known k = {EPOCH, GRANT, CHANNEL, 2, 22, &outputs, &bindings, held, 2};
    struct sf_r22_record r, kept;
    uint8_t bytes[ROOM];
    static struct sf_r22_loans l;
    uint8_t out[SF_R22_OFFER_BYTES];
    bindings.rows[0] = (struct sf_r22_binding){5, 7, 1, SF_R22_BOUND, 0, 1};
    bindings.rows[1] = (struct sf_r22_binding){6, 7, 2, SF_R22_BOUND, 0, 2};
    assert(!sf_r22_record_read(&r, bytes, put(bytes, rows, 2), 0, 2) && !r.usable);
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 3);
    bindings.rows[1].state = SF_R22_RETIRING;
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 1 && r.match.rows[1] == SF_R22_ROW_RETIRING);
    k.held_count = 1;
    bindings.rows[1] = (struct sf_r22_binding){7, 1, 3, SF_R22_BOUND, 0, 2};
    k.highest_binding = 3;
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 1 && r.match.rows[1] == SF_R22_ROW_STALE);
    /* A record that is ahead: newer, then ungranted, then held. */
    bindings.rows[1] = (struct sf_r22_binding){6, 7, 2, SF_R22_RETIRING, 0, 2};
    k.highest_binding = 2;
    rows[1] = c;
    assert(!sf_r22_record_read(&r, bytes, put(bytes, rows, 2), 0, 2));
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 1 && r.match.rows[1] == SF_R22_ROW_NEWER);
    bindings.rows[1] = (struct sf_r22_binding){7, 1, 3, SF_R22_BOUND, 0, 2};
    k.highest_binding = 3;
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 1 &&
           r.match.rows[1] == SF_R22_ROW_UNGRANTED);
    held[1] = c;
    k.held_count = 2;
    k.highest_allocation = 23;
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 3);
    /* A bad argument, and a record of another connection than the loans. */
    k.outputs = NULL;
    assert(sf_r22_record_judge(&r, &k) == -4 && !r.usable && r.verdict == SF_R22_RECORD_UNJUDGED);
    k.outputs = &outputs;
    assert(sf_r22_record_judge(&r, NULL) == -4 && sf_r22_record_judge(NULL, &k) == -4);
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 3);
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL + 1, 2, 8, 8));
    assert(!sf_r22_loans_ready(&l, &r, 0, 101, 1));
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT + 1, CHANNEL, 2, 8, 8));
    assert(!sf_r22_loans_ready(&l, &r, 0, 101, 1));
    assert(!sf_r22_loans_init(&l, EPOCH + 1, GRANT, CHANNEL, 2, 8, 8));
    assert(!sf_r22_loans_ready(&l, &r, 0, 101, 1));
    /* Row 32 is not row 0. */
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 2, 8, 8));
    assert(!sf_r22_loans_ready(&l, &r, 32, 101, 1));
    /* Judged with another max_bar_sources than that of the loans. */
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 3, 8, 8));
    assert(!sf_r22_loans_ready(&l, &r, 0, 101, 1));
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 2, 8, 8));
    assert(sf_r22_loans_ready(&l, &r, 0, 101, 1) && !sf_r22_loans_ready(NULL, &r, 0, 101, 1) &&
           !sf_r22_loans_ready(&l, NULL, 0, 101, 1));
    /* B's size contradicts its grant. Neither B's end nor its retirement helps. */
    rows[1].width = 17;
    assert(!sf_r22_record_read(&r, bytes, put(bytes, rows, 2), 0, 2));
    assert(sf_r22_record_judge(&r, &k) == -1 && !r.usable &&
           r.verdict == SF_R22_RECORD_CONTRADICTS);
    assert(r.match.rows[0] == SF_R22_ROW_HELD && r.match.rows[1] == SF_R22_ROW_MISMATCH);
    kept = r;
    k.held_count = 1;
    bindings.count = 1;
    assert(sf_r22_record_judge(&r, &k) == -1 && !memcmp(&r, &kept, sizeof(r)));
    assert(sf_r22_loans_start(&l, &r, 0, 101, 1, out) == -1 && !l.last_number);
    /* Only another read does. A read that fails leaves nothing of the good record. */
    assert(!sf_r22_record_read(&r, bytes, put(bytes, rows, 1), 0, 2));
    assert(!sf_r22_record_judge(&r, &k) && r.usable == 1);
    assert(sf_r22_record_read(&r, bytes, 103, 0, 2) == -1 && !r.usable && !r.discovery.count);
    assert(sf_r22_record_judge(&r, &k) == -1 && r.verdict == SF_R22_RECORD_MALFORMED);
    assert(sf_r22_loans_start(&l, &r, 0, 101, 1, out) == -1 && !l.last_number);
    assert(sf_r22_record_read(NULL, bytes, 104, 0, 2) == -4);
    assert(sf_r22_record_read(&r, bytes, 104, 0, 0) == -4 &&
           sf_r22_record_read(&r, bytes, 104, 0, 4) == -4);
    assert(sf_r22_record_read(&r, NULL, 104, 0, 2) == -4 &&
           sf_r22_record_judge(&r, &k) == -4 && !r.usable);
}

int main(void)
{
    static char line[8192];
    unsigned rows = 0;
    FILE *f = fopen("src/tests/shell_r22_records.tsv", "r");
    assert(f);
    while (fgets(line, sizeof(line), f))
        if (line[0] != '#') {
            row(line);
            rows++;
        }
    fclose(f);
    assert(rows == ROWS);
    again();
    printf("revision 22 records: %u rows passed\n", rows);
    return 0;
}
