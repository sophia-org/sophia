/* Draft revision 22 pixel loans: bytes, then scripted loans on two sources. */
#include "../r22/loans.c"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

enum { RECORDS = 99, RECORD_ACCEPTS = 29, STEPS = 353, CASES = 61, NAME_STEPS = 361, NAME_CASES = 18 };

static size_t hex(const char *s, uint8_t *b, size_t room)
{
    size_t n = 0;
    unsigned v;
    for (; sscanf(s, "%2x", &v) == 1; s += 2) {
        assert(n < room);
        b[n++] = (uint8_t)v;
    }
    assert(*s == '\n');
    return n;
}

/* ResourceStatus and ResourceReleased keep their codec, so their rows only show that
 * it reads what the two tests below send. */
static int decode(const char *record, const uint8_t *b, size_t n, struct sf_r22_loan *out,
                  uint64_t *binding)
{
    struct sf_r22_offer o;
    struct sf_r22_reply r;
    struct sophia_sf_record v;
    memset(&o, 0xa5, sizeof o);
    memset(&r, 0xa5, sizeof r);
    if (!strcmp(record, "SP1O")) {
        uint8_t again[SF_R22_OFFER_BYTES];
        size_t m = 77;
        struct sf_r22_offer before = o;
        if (sf_r22_offer_decode(b, n, &o)) {
            assert(!memcmp(&o, &before, sizeof o));
            return -1;
        }
        *out = o.loan;
        *binding = o.loan.row.binding_generation;
        assert(sf_r22_offer_encode(again, n - 1, &o, &m) == -4 && m == 77);
        assert(!sf_r22_offer_encode(again, n, &o, &m) && m == n && !memcmp(again, b, n));
        o.loan.row.binding_generation = 0;
        assert(sf_r22_offer_encode(again, n, &o, &m) == -1 && !memcmp(again, b, n));
        o.loan.row.binding_generation = *binding;
        o.loan.row.source = 1;
        assert(sf_r22_offer_encode(again, n, &o, &m) == -1);
        return 0;
    }
    if (!strncmp(record, "SP1", 3)) {
        struct sf_r22_reply before = r;
        if (sf_r22_reply_decode(b, n, &r)) {
            assert(!memcmp(&r, &before, sizeof r));
            return -1;
        }
        assert(r.release == !strcmp(record, "SP1R"));
        out->number = r.number;
        out->resource_id = r.resource_id;
        out->resource_generation = r.resource_generation;
        return 0;
    }
    if (sophia_sf_decode(b, n, &v))
        return -1;
    if (!strcmp(record, "ResourceStatus")) {
        assert(v.header.kind == SOPHIA_SF_RESOURCE_STATUS);
        out->number = v.value.resource_status.transaction;
        out->resource_id = v.value.resource_status.resource_id;
        out->resource_generation = v.value.resource_status.resource_generation;
    } else {
        assert(v.header.kind == SOPHIA_SF_RESOURCE_RELEASED);
        out->number = v.value.resource_released.transaction;
        out->resource_id = v.value.resource_released.resource_id;
        out->resource_generation = v.value.resource_released.resource_generation;
    }
    return 0;
}

static void records(void)
{
    static char line[1024];
    char name[64], record[24], result[8], f[4][24];
    FILE *in = fopen("src/tests/shell_r22_loan_records.tsv", "r");
    unsigned rows = 0, accepts = 0;
    int used;
    assert(in);
    while (fgets(line, sizeof line, in)) {
        uint8_t b[160];
        struct sf_r22_loan loan;
        uint64_t binding = 0;
        size_t n, i;
        int accept;
        if (*line == '#')
            continue;
        assert(sscanf(line, "%63s %23s %7s %23s %23s %23s %23s %n", name, record, result, f[0], f[1],
                      f[2], f[3], &used) == 7);
        n = hex(line + used, b, sizeof b);
        accept = !strcmp(result, "accept");
        assert(accept || !strcmp(result, "refuse"));
        rows++;
        accepts += accept;
        if (decode(record, b, n, &loan, &binding) != (accept ? 0 : -1)) {
            fprintf(stderr, "%s\n", name);
            abort();
        }
        if (!accept)
            continue;
        assert(binding == (*f[0] == '-' ? 0 : strtoull(f[0], NULL, 10)));
        assert(loan.number == strtoull(f[1], NULL, 10));
        assert(loan.resource_id == strtoull(f[2], NULL, 10));
        assert(loan.resource_generation == strtoull(f[3], NULL, 10));
        for (i = 0; i < n; i++)
            assert(decode(record, b, i, &loan, &binding) == -1);
    }
    fclose(in);
    assert(rows == RECORDS && accepts == RECORD_ACCEPTS);
}

/* Every field at its own offset, so that two swapped fields cannot cancel out. */
static void fields(void)
{
    uint8_t b[SF_R22_OFFER_BYTES];
    size_t n;
    struct sf_r22_offer v = {
        1, 2, 3, {4, 5, 6, {7, 8, 9, 10, 64, 4, 11, 0, 0}}, {12, 1, 14, 2}};
    static const uint32_t last[8] = {64, 4, 256, 1, 12, 1, 14, 2};
    unsigned i;
    assert(!sf_r22_offer_encode(b, sizeof b, &v, &n));
    for (i = 0; i < 11; i++)
        assert(sf_get(b + 8 + 8 * i, 8) == i + 1);
    for (i = 0; i < 8; i++)
        assert(sf_get(b + 96 + 4 * i, 4) == last[i]);
    v.damage.x = 51;
    assert(sf_r22_offer_encode(b, sizeof b, &v, &n) == -1);
}

enum { EPOCH = 17, GRANT = 3, CHANNEL = 5 };

static size_t control(uint8_t *b, const char *magic, uint64_t sequence, uint64_t number,
                      uint64_t id, uint64_t generation)
{
    memset(b, 0, 96);
    memcpy(b, magic, 4);
    sf_put(b + 4, 96, 4);
    sf_put(b + 8, EPOCH, 8);
    sf_put(b + 16, GRANT, 8);
    sf_put(b + 24, CHANNEL, 8);
    sf_put(b + 32, sequence, 8);
    sf_put(b + 40, number, 8);
    sf_put(b + 48, id, 8);
    sf_put(b + 56, generation, 8);
    return 96;
}
static size_t request(uint8_t *b, uint64_t sequence, uint64_t number, uint64_t id, uint64_t gen,
                      const uint32_t area[4], uint64_t bytes)
{
    unsigned i;
    control(b, "SP1Q", sequence, number, id, gen);
    for (i = 0; i < 4; i++)
        sf_put(b + 64 + 4 * i, area[i], 4);
    sf_put(b + 80, bytes, 8);
    return 96;
}
static size_t release(uint8_t *b, uint64_t sequence, uint64_t number, uint64_t id, uint64_t gen,
                      uint64_t reason)
{
    control(b, "SP1R", sequence, number, id, gen);
    sf_put(b + 88, reason, 8);
    return 96;
}
static size_t envelope(uint8_t *b, size_t n, unsigned kind, uint64_t sequence, uint64_t number,
                       uint64_t id, uint64_t generation)
{
    memset(b, 0, n);
    sf_put(b, n, 4);
    sf_put(b + 4, 1, 2);
    sf_put(b + 6, kind, 2);
    sf_put(b + 8, EPOCH, 8);
    sf_put(b + 24, sequence, 8);
    sf_put(b + 32, number, 8);
    sf_put(b + 40, EPOCH, 8);
    sf_put(b + 48, GRANT, 8);
    sf_put(b + 56, id, 8);
    sf_put(b + 64, generation, 8);
    return n;
}
static size_t status(uint8_t *b, uint64_t sequence, uint64_t number, uint64_t id, uint64_t gen,
                     unsigned code, unsigned reason, uint64_t bytes)
{
    envelope(b, 88, 33, sequence, number, id, gen);
    sf_put(b + 72, code, 2);
    sf_put(b + 74, reason, 2);
    sf_put(b + 80, bytes, 8);
    return 88;
}
static size_t released(uint8_t *b, uint64_t sequence, uint64_t number, uint64_t id, uint64_t gen,
                       unsigned reason)
{
    envelope(b, 74, 34, sequence, number, id, gen);
    sf_put(b + 72, reason, 2);
    return 74;
}

static void state(const struct sf_r22_loans *l, uint32_t source, char *out, size_t room)
{
    static const char *const phases[] = {"", "offered", "requested", "accepted", "cancelled",
                                         "released"};
    const struct sf_r22_loan *loan = &l->slots[source - 1].loan;
    unsigned phase = l->slots[source - 1].phase;
    uint64_t last = 0;
    int n = phase == SF_R22_LOAN_FREE
                ? snprintf(out, room, "free")
                : snprintf(out, room, "%" PRIu64 "/%" PRIu64 "/%s%s", loan->number,
                           loan->row.binding_generation, phases[phase],
                           l->writing == source ? "+w" : "");
    for (;;) {
        const struct sf_r22_loan *next = NULL;
        uint32_t i;
        for (i = 0; i < l->picture_count; i++) {
            const struct sf_r22_picture *p = &l->pictures[i];
            if (p->live && p->loan.row.source == source && p->loan.resource_id > last &&
                (!next || p->loan.resource_id < next->resource_id))
                next = &p->loan;
        }
        assert(n > 0 && (size_t)n < room);
        if (!next)
            break;
        last = next->resource_id;
        n += snprintf(out + n, room - (size_t)n, " live %" PRIu64 ".%" PRIu64 "/%" PRIu64, last,
                      next->resource_generation, next->row.binding_generation);
    }
}

static enum sf_r22_row match_of(const char *s)
{
    static const char *const names[] = {"mismatch", "newer", "stale", "retiring", "ungranted", "held"};
    unsigned i;
    for (i = 0; strcmp(names[i], s); i++)
        assert(i < 5);
    return (enum sf_r22_row)i;
}

/* A record of this one row, as sf_r22_record_judge leaves it. shell_r22_record_test.c
 * shows how a record gets there. */
static const struct sf_r22_record *judged(const struct sf_r22_target *row, enum sf_r22_row match,
                                          uint32_t sources)
{
    static struct sf_r22_record r;
    memset(&r, 0, sizeof r);
    r.verdict = match == SF_R22_ROW_MISMATCH ? SF_R22_RECORD_CONTRADICTS : SF_R22_RECORD_ACCEPTED;
    r.sources = sources;
    r.discovery = (struct sf_r22_discovery){EPOCH, GRANT, CHANNEL, 1, {*row}};
    r.match.rows[0] = match;
    r.usable = match == SF_R22_ROW_HELD;
    return &r;
}

/* With l->names the SDK picks the resource, and the arguments do not have it. */
static void start(struct sf_r22_loans *l, const char *args, char *result, size_t room)
{
    char role[16], match[16];
    uint64_t v[10];
    uint8_t out[SF_R22_OFFER_BYTES], clean[SF_R22_OFFER_BYTES];
    uint32_t source;
    struct sf_r22_target row;
    const struct sf_r22_record *r;
    int named = 1;
    assert(sscanf(args,
                  "%" SCNu32 " %15s %15s %" SCNu64 " %" SCNu64 ".%" SCNu64 " %" SCNu64 ".%" SCNu64
                  " %" SCNu64 "x%" SCNu64 " %" SCNu64 ".%" SCNu64,
                  &source, role, match, &v[0], &v[1], &v[2], &v[3], &v[4], &v[5], &v[6], &v[7],
                  &v[8]) == (l->names ? 10 : 12));
    row = (struct sf_r22_target){v[1], v[2], v[3], v[4], v[5], v[6], v[0], source,
                                 !strcmp(role, "bar")      ? SF_R22_BAR
                                 : !strcmp(role, "popout") ? SF_R22_POPOUT
                                                           : SF_R22_OVERLAY};
    memset(out, 0xa5, sizeof out);
    memcpy(clean, out, sizeof out);
    r = judged(&row, match_of(match), l->sources);
    if (l->names) {
        named = sf_r22_loans_name(l, r, 0, &v[7], &v[8]);
        assert(l->writing || named == sf_r22_loans_ready(l, r, 0, v[7], v[8]));
    }
    if (!named || sf_r22_loans_start(l, r, 0, v[7], v[8], out)) {
        assert(!memcmp(out, clean, sizeof out));
        snprintf(result, room, "refused");
        return;
    }
    /* What is sent names the binding that was read, and the whole image. */
    assert(!memcmp(out, "SP1O", 4) && sf_get(out + 32, 8) == l->last_number);
    assert(sf_get(out + 8, 8) == EPOCH && sf_get(out + 16, 8) == GRANT && sf_get(out + 24, 8) == CHANNEL);
    assert(sf_get(out + 40, 8) == v[7] && sf_get(out + 48, 8) == v[8]);
    assert(sf_get(out + 56, 8) == v[1] && sf_get(out + 64, 8) == v[2]);
    assert(sf_get(out + 72, 8) == v[3] && sf_get(out + 80, 8) == v[4] && sf_get(out + 88, 8) == v[0]);
    assert(!sf_get(out + 112, 8) && sf_get(out + 120, 4) == v[5] && sf_get(out + 124, 4) == v[6]);
    if (l->names)
        snprintf(result, room, "%" PRIu64 " %" PRIu64 ".%" PRIu64, sf_get(out + 32, 8), v[7], v[8]);
    else
        snprintf(result, room, "%" PRIu64, sf_get(out + 32, 8));
}

static void step(struct sf_r22_loans *l, const char *action, const char *args, uint64_t *sequence,
                 char *result, size_t room)
{
    static struct sf_r22_loans before;
    struct sf_r22_loan_result r, clean;
    uint8_t b[96];
    uint64_t number, id, gen, bytes;
    uint32_t area[4];
    unsigned code, reason;
    size_t n;
    char word[16];
    before = *l;
    if (!strcmp(action, "limits")) {
        uint32_t ids, live;
        assert(sscanf(args, "%" SCNu32 " %" SCNu32, &ids, &live) == 2);
        assert(!sf_r22_loans_init(l, EPOCH, GRANT, CHANNEL, 2, ids, live));
        l->names = before.names;
        snprintf(result, room, "ok");
        return;
    }
    if (!strcmp(action, l->names ? "offer" : "start")) {
        start(l, args, result, room);
        if (!strcmp(result, "refused"))
            assert(!memcmp(l, &before, sizeof before));
        return;
    }
    if (!strcmp(action, "written")) {
        enum sf_r22_loan_written reply;
        assert(sscanf(args, "%" SCNu64 " %15s", &number, word) == 2);
        reply = !strcmp(word, "ok")      ? SF_R22_WRITTEN_OK
                : !strcmp(word, "stale") ? SF_R22_WRITTEN_STALE
                                         : SF_R22_WRITTEN_REFUSED;
        if (sf_r22_loans_written(l, number, reply)) {
            assert(!memcmp(l, &before, sizeof before));
            snprintf(result, room, "fault");
        } else
            snprintf(result, room, reply == SF_R22_WRITTEN_OK ? "ok" : "freed");
        return;
    }
    if (!strcmp(action, "request")) {
        assert(sscanf(args, "%" SCNu64 " %" SCNu64 ".%" SCNu64 " %" SCNu32 ",%" SCNu32 ",%" SCNu32
                      ",%" SCNu32 " %" SCNu64, &number, &id, &gen, &area[0], &area[1], &area[2],
                      &area[3], &bytes) == 8);
        n = request(b, *sequence, number, id, gen, area, bytes);
    } else if (!strcmp(action, "status")) {
        assert(sscanf(args, "%" SCNu64 " %" SCNu64 ".%" SCNu64 " %u/%u %" SCNu64, &number, &id, &gen,
                      &code, &reason, &bytes) == 6);
        n = status(b, *sequence, number, id, gen, code, reason, bytes);
    } else if (!strcmp(action, "release")) {
        assert(sscanf(args, "%" SCNu64 " %" SCNu64 ".%" SCNu64 " %u", &number, &id, &gen, &reason) == 4);
        n = release(b, *sequence, number, id, gen, reason);
    } else {
        assert(!strcmp(action, "released"));
        assert(sscanf(args, "%" SCNu64 ".%" SCNu64 " %u", &id, &gen, &reason) == 3);
        n = released(b, *sequence, 1, id, gen, reason);
    }
    memset(&r, 0xa5, sizeof r);
    clean = r;
    /* The right bytes at the wrong place in the journal. */
    assert(sf_r22_loans_event(l, b, n, *sequence + 1, &r) == -1);
    assert(!memcmp(l, &before, sizeof before) && !memcmp(&r, &clean, sizeof r));
    if (sf_r22_loans_event(l, b, n, *sequence, &r)) {
        assert(!memcmp(l, &before, sizeof before) && !memcmp(&r, &clean, sizeof r));
        snprintf(result, room, "fault");
        return;
    }
    ++*sequence;
    assert(r.loan.resource_id == id && r.loan.resource_generation == gen);
    if (r.change == SF_R22_LOAN_SETTLED)
        snprintf(result, room, "settled %" PRIu64 " %s", r.loan.row.binding_generation,
                 r.accepted ? "accepted" : "cancelled");
    else if (r.change == SF_R22_LOAN_RETURNED)
        snprintf(result, room, "released %" PRIu64, r.loan.row.binding_generation);
    else
        snprintf(result, room, "ok");
}

static void cases(const char *path, uint32_t names, unsigned want_steps, unsigned want_cases)
{
    static char line[1024];
    static struct sf_r22_loans l;
    char last[64] = "";
    FILE *in = fopen(path, "r");
    unsigned steps = 0, count = 0, at = 0;
    uint64_t sequence = 1;
    int faulted = 0;
    assert(in);
    while (fgets(line, sizeof line, in)) {
        char *f[8], *s = line, result[64], got[2][160];
        unsigned i;
        if (*line == '#')
            continue;
        for (i = 0; i < (names ? 8 : 7); i++) {
            f[i] = s;
            s += strcspn(s, "\t\n");
            assert(*s == (i == (names ? 7 : 6) ? '\n' : '\t'));
            *s++ = 0;
        }
        if (strcmp(last, f[0])) {
            assert(strlen(f[0]) < sizeof last);
            strcpy(last, f[0]);
            assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 2, 64, 64));
            l.names = names;
            count++;
            at = faulted = 0;
            sequence = 9;
        }
        steps++;
        /* A fault ends its case, because it ends the connection. */
        assert(strtoul(f[1], NULL, 10) == ++at && !faulted);
        step(&l, f[2], f[3], &sequence, result, sizeof result);
        faulted = !strcmp(result, "fault");
        state(&l, 1, got[0], sizeof got[0]);
        state(&l, 2, got[1], sizeof got[1]);
        if (strcmp(result, f[4]) || strcmp(got[0], f[5]) || strcmp(got[1], f[6]) ||
            (names && strcmp(sf_r22_loans_popout(&l) ? "popout" : "-", f[7]))) {
            fprintf(stderr, "%s %s: %s | %s | %s\n", f[0], f[1], result, got[0], got[1]);
            abort();
        }
    }
    fclose(in);
    if (steps != want_steps || count != want_cases)
        fprintf(stderr, "%s: %u steps in %u cases\n", path, steps, count);
    assert(steps == want_steps && count == want_cases);
}

/* Each event is right but for one identity of the connection. */
static void foreign(void)
{
    static const struct { int record; size_t at; } t[] = {
        {0, 8}, {0, 16}, {0, 24}, {1, 8}, {1, 40}, {1, 48}, {1, 16}, {1, 76},
        {2, 8}, {2, 16}, {2, 24}, {3, 8}, {3, 16}, {3, 40}, {3, 48}};
    const struct sf_r22_target row = {21, 1, 5, 7, 64, 2, 11, 1, SF_R22_BAR};
    const uint32_t area[4] = {0, 0, 64, 2};
    static struct sf_r22_loans l, before;
    struct sf_r22_loan_result r;
    uint8_t out[SF_R22_OFFER_BYTES], b[4][96];
    size_t n[4];
    unsigned i, j;
    n[0] = request(b[0], 9, 1, 101, 1, area, 512);
    n[1] = status(b[1], 10, 1, 101, 1, 2, 0, 512);
    n[2] = release(b[2], 11, 1, 101, 1, 0);
    n[3] = released(b[3], 12, 1, 101, 1, 0);
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 1, 1, 1));
    assert(!sf_r22_loans_start(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 1, out));
    for (i = 0; i < 4; i++) {
        before = l;
        for (j = 0; j < sizeof t / sizeof *t; j++) {
            if (t[j].record != (int)i)
                continue;
            b[i][t[j].at]++;
            assert(sf_r22_loans_event(&l, b[i], n[i], 9 + i, &r) == -1);
            b[i][t[j].at]--;
            assert(!memcmp(&l, &before, sizeof l));
        }
        assert(!sf_r22_loans_event(&l, b[i], n[i], 9 + i, &r));
    }
}

static void limits(void)
{
    static struct sf_r22_loans l;
    struct sf_r22_target row = {21, 1, 5, 7, 64, 2, 11, 3, SF_R22_BAR};
    const uint32_t area[4] = {0, 0, 64, 2};
    struct sf_r22_loan_result r;
    uint8_t out[SF_R22_OFFER_BYTES], b[96];
    uint64_t seq = 9, id;
    assert(sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 0, 8, 8) == -4);
    assert(sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 4, 8, 8) == -4);
    assert(sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 3, 1, 2) == -4);
    assert(sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 3, 4097, 2) == -4);
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 3, 4096, 2));
    /* Two live pictures at most, from three ids. */
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 3, 3, 2));
    for (id = 101; id < 103; id++) {
        assert(!sf_r22_loans_start(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, id, 1, out));
        assert(!sf_r22_loans_written(&l, l.last_number, SF_R22_WRITTEN_OK));
        assert(!sf_r22_loans_event(&l, b, request(b, seq, l.last_number, id, 1, area, 512), seq, &r));
        seq++;
        assert(!sf_r22_loans_event(&l, b, status(b, seq, l.last_number, id, 1, 2, 0, 512), seq, &r));
        seq++;
        assert(!sf_r22_loans_event(&l, b, release(b, seq, l.last_number, id, 1, 0), seq, &r));
        seq++;
    }
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 103, 1));
    assert(!sf_r22_loans_event(&l, b, released(b, seq, 1, 101, 1, 0), seq, &r));
    seq++;
    assert(sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 103, 1));
    /* An open loan counts as well, here on another source. */
    row.source = 2;
    row.binding_generation = 12;
    assert(!sf_r22_loans_start(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 103, 1, out));
    assert(!sf_r22_loans_written(&l, l.last_number, SF_R22_WRITTEN_OK));
    row.source = 3;
    row.binding_generation = 11;
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    assert(!sf_r22_loans_event(&l, b, released(b, seq, 2, 102, 1, 0), seq, &r));
    assert(sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    /* A fourth id is too many, and so is a fourth source. */
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 104, 1));
    row.source = 4;
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    row.source = 0;
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    row.source = 3;
    /* More than 4 MiB, and numbers at their end. */
    row.width = 1024;
    row.height = 1025;
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    row.height = 1024;
    assert(sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    l.last_number = UINT64_MAX;
    assert(!sf_r22_loans_ready(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2));
    l.last_number = UINT64_MAX - 1;
    assert(!sf_r22_loans_start(&l, judged(&row, SF_R22_ROW_HELD, l.sources), 0, 101, 2, out));
    assert(sf_get(out + 32, 8) == UINT64_MAX);
}

/* An id at the end of its generations is passed over, and keeps its place. */
static void last_generation(void)
{
    static struct sf_r22_loans l;
    const struct sf_r22_target row = {21, 1, 5, 7, 64, 2, 11, 1, SF_R22_BAR};
    uint64_t id, generation;
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 1, 8, 8));
    l.names = 2;
    l.picture_count = 1;
    l.pictures[0].loan = (struct sf_r22_loan){1, 1, UINT64_MAX, row};
    assert(sf_r22_loans_name(&l, judged(&row, SF_R22_ROW_HELD, 1), 0, &id, &generation));
    assert(id == 2 && generation == 1);
    l.picture_count = 2;
    l.pictures[1].loan = (struct sf_r22_loan){2, 2, UINT64_MAX - 1, row};
    assert(sf_r22_loans_name(&l, judged(&row, SF_R22_ROW_HELD, 1), 0, &id, &generation));
    assert(id == 2 && generation == UINT64_MAX);
    l.pictures[1].loan.resource_generation = UINT64_MAX;
    assert(!sf_r22_loans_name(&l, judged(&row, SF_R22_ROW_HELD, 1), 0, &id, &generation));
}

int main(void)
{
    records();
    fields();
    cases("src/tests/shell_r22_loans.tsv", 0, STEPS, CASES);
    cases("src/tests/shell_r22_names.tsv", 2, NAME_STEPS, NAME_CASES);
    last_generation();
    foreign();
    limits();
    puts("shell revision 22 draft pixel loan vectors pass");
    return 0;
}
