/* The joined client state, from real bytes. Both tables are shared with the Rust SDK and
 * were written from the draft and its rulings, not by this code. */
#include "../r22/client.c"
#include "../r22/loans.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = 1024, EPOCH = 41, GRANT = 42, CHANNEL = 43, OUTPUTS = SF_R22_READ_OUTPUTS,
       BINDINGS = SF_R22_READ_BINDINGS };

static unsigned wrong, replaced;

/* The numbers of the first host, unless a case names others. */
static struct sf_r22_limits granted(uint32_t sources, int overlays)
{
    struct sf_r22_limits v = {.max_bar_sources = (uint16_t)sources};
    v.base.base.max_allocations_total = 16;
    v.base.base.max_allocations_per_output = 4;
    v.base.base.max_popouts_per_output = 3;
    v.base.max_overlays = (uint32_t)overlays;
    return v;
}

static int start(struct sf_r22_client *c, uint32_t sources, int overlay)
{
    const struct sf_r22_limits v = granted(sources, overlay);
    return sf_r22_client_init(c, EPOCH, GRANT, CHANNEL, &v, overlay ? SF_R20_OVERLAY : 0);
}

static size_t unhex(const char *s, uint8_t *b)
{
    size_t n = 0;
    unsigned v;
    for (; *s && *s != '-'; s += 2) {
        assert(n < ROOM && sscanf(s, "%2x", &v) == 1);
        b[n++] = (uint8_t)v;
    }
    return n;
}

static uint64_t number(char **s)
{
    char *stop;
    uint64_t v = strtoull(*s, &stop, 10);
    assert(stop != *s);
    *s = stop + (*stop != 0);
    return v;
}

static size_t outputs_bytes(uint8_t *b, uint64_t facts, const uint64_t (*rows)[2], uint32_t count)
{
    struct sophia_sf_record r = {0};
    struct sophia_sf_outputs *v = &r.value.outputs;
    size_t n;
    uint32_t i;
    r.header.kind = SOPHIA_SF_OUTPUTS;
    r.header.epoch = v->grant_connection_epoch = EPOCH;
    v->transaction = 1;
    v->grant_content_epoch = GRANT;
    v->facts_generation = facts;
    v->output_count = count;
    for (i = 0; i < count; i++)
        v->outputs[i] = (struct sophia_sf_content_output_facts_entry){
            .output_id = rows[i][0], .output_generation = rows[i][1], .local_width = 64,
            .local_height = 64, .scale_numerator = 1, .scale_denominator = 1,
            .scale_generation = 1};
    assert(!sophia_sf_encode(b, ROOM, &r, &n));
    return n;
}

static size_t bindings_bytes(uint8_t *b, uint64_t facts, uint64_t revision, uint16_t state)
{
    struct sf_r22_bindings v = {1, EPOCH, GRANT, facts, revision, 1, {{1, 3, 1, 0, 0, 1}}};
    size_t n;
    v.rows[0].state = state;
    assert(!sf_r22_bindings_encode(b, ROOM, 3, &v, &n));
    return n;
}

static int announce(struct sf_r22_client *c, unsigned kind, uint64_t facts, uint64_t qid)
{
    uint8_t b[SOPHIA_SF_HEADER_BYTES + 24] = {0};
    sf_put(b, sizeof(b), 4);
    sf_put(b + 4, 1, 2);
    sf_put(b + 6, SOPHIA_SF_OBJECT_PUBLISHED, 2);
    sf_put(b + 8, EPOCH, 8);
    sf_put(b + 24, 1, 8);
    sf_put(b + 32, kind, 2);
    sf_put(b + 40, facts, 8);
    sf_put(b + 48, qid, 8);
    return sf_r22_client_announced(c, b, sizeof(b));
}

static size_t result_bytes(uint8_t *b, unsigned status, const struct sf_r22_target *t)
{
    struct sf_r22_allocation_result r = {0};
    size_t n;
    r.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    r.header.epoch = EPOCH;
    r.header.sequence = 1;
    r.binding_generation = t->binding_generation;
    r.base = (struct sophia_sf_allocation_result){
        .transaction = 1, .grant_connection_epoch = EPOCH, .grant_content_epoch = GRANT,
        .allocation_request_id = status == 4 ? 0 : 1, .status = (uint16_t)status,
        .reason = status == 1 ? 0 : 1, .output_id = t->output_id,
        .output_generation = t->output_generation, .allocation_id = t->allocation_id,
        .allocation_generation = t->allocation_generation};
    if (status == 1) {
        r.base.scale_generation = r.base.scale_numerator = r.base.scale_denominator = 1;
        r.base.logical_width = r.base.pixel_width = (uint32_t)t->width;
        r.base.logical_height = r.base.pixel_height = (uint32_t)t->height;
    }
    assert(!sf_r22_result_encode(b, ROOM, &r, &n));
    return n;
}

static int grant(struct sf_r22_client *c, const struct sf_r22_target *t)
{
    uint8_t b[ROOM];
    return sf_r22_client_result(c, b, result_bytes(b, 1, t), t->role);
}

/* What the client answers now, in the words of the tables. */
static void answer(const struct sf_r22_client *c, char *verdict, char *ask, char *change,
                   char *usable)
{
    const struct sf_r22_record *r = sf_r22_client_record(c);
    int files = sf_r22_client_to_read(c);
    uint32_t i;
    *ask = *change = *usable = 0;
    strcpy(verdict, c->ended ? "end"
                    : files == OUTPUTS    ? "read-outputs"
                    : files == BINDINGS   ? "read-bindings"
                    : files               ? "read-both"
                                          : "go");
    for (i = 1; i < 10; i++)
        if (sf_r22_client_may_ask(c, i))
            sprintf(ask + strlen(ask), "%s%" PRIu32, *ask ? "," : "", i);
    for (i = 21; i < 40; i++)
        if (sf_r22_client_may_change(c, i))
            sprintf(change + strlen(change), "%s%" PRIu32, *change ? "," : "", i);
    for (i = 0; r && i < r->discovery.count; i++)
        if (r->usable >> i & 1)
            sprintf(usable + strlen(usable), "%s%" PRIu64, *usable ? "," : "",
                    r->discovery.rows[i].allocation_id);
    if (!*ask)
        strcpy(ask, "-");
    if (!*change)
        strcpy(change, "-");
    if (!*usable)
        strcpy(usable, "-");
}

static void expect(const char *name, const char *step, const char *want, const char *got)
{
    if (strcmp(want, got)) {
        fprintf(stderr, "%s: %s: table %s, client %s\n", name, step, want, got);
        wrong++;
    }
}

static void state(char **f)
{
    struct sf_r22_client c;
    struct sf_r22_target held[SF_R22_MAX_TARGETS], t;
    char verdict[32], ask[200], change[200], usable[200], *s = f[9];
    uint64_t rows[16][2], facts, binding, allocation;
    uint32_t count = 0, i, j;
    uint8_t b[ROOM];
    size_t n;
    binding = number(&s);
    allocation = number(&s);
    assert(!start(&c, (uint32_t)atoi(f[8]), atoi(f[7])));
    for (s = f[12]; *s && *s != '-'; count++) {
        assert(count < SF_R22_MAX_TARGETS);
        memset(&t, 0, sizeof(t));
        t.allocation_id = number(&s);
        t.allocation_generation = number(&s);
        t.output_id = number(&s);
        t.output_generation = number(&s);
        t.width = number(&s);
        t.height = number(&s);
        t.binding_generation = number(&s);
        t.role = (uint32_t)number(&s);
        /* Grants come with rising ids. */
        for (i = count; i && held[i - 1].allocation_id > t.allocation_id; i--)
            held[i] = held[i - 1];
        held[i] = t;
    }
    for (i = 0; i < count; i++)
        assert(!grant(&c, &held[i]));
    /* Grants and bindings that came and went before. */
    c.highest_allocation = allocation;
    c.highest_binding = binding;
    if (strcmp(f[10], "-")) {
        s = f[10];
        facts = number(&s);
        for (j = 0; *s; j++) {
            rows[j][0] = number(&s);
            rows[j][1] = number(&s);
        }
        assert(!sf_r22_client_opened(&c, OUTPUTS));
        /* C before C23 does not add const to what an array pointer points at. */
        (void)sf_r22_client_read(&c, OUTPUTS, b,
                                 outputs_bytes(b, facts, (const uint64_t (*)[2])rows, j), 1001);
    }
    if ((n = unhex(f[11], b)) && !sf_r22_client_opened(&c, BINDINGS))
        (void)sf_r22_client_read(&c, BINDINGS, b, n, 1002);
    if ((n = unhex(f[13], b)))
        (void)sf_r22_client_discovery(&c, b, n);
    answer(&c, verdict, ask, change, usable);
    expect(f[1], "answer", f[2], verdict);
    expect(f[1], "may ask", f[4], ask);
    expect(f[1], "usable", f[5], usable);
    assert((*change != '-') <= !strcmp(f[6], "all"));
}

static void feed(char **f)
{
    static const uint64_t one[1][2] = {{1, 3}};
    struct sf_r22_client c;
    char pin[2][24] = {"", ""}, *step, *next;
    uint64_t fresh = 1;
    assert(!start(&c, 3, 0));
    for (step = f[2]; step; step = next) {
        char verb[12], which, a[24] = "", w[24] = "", *at;
        const char *want, *got;
        uint8_t b[ROOM];
        uint64_t facts, revision = 0;
        size_t n;
        int k, other, status;
        next = strstr(step, ", ");
        if (next) {
            *next = 0;
            next += 2;
        }
        assert(sscanf(step, "%11s %c %23s %23s", verb, &which, a, w) >= 3);
        k = which == 'b';
        if (!strcmp(verb, "open")) {
            strcpy(pin[k], a);
            (void)sf_r22_client_opened(&c, k + 1);
            continue;
        }
        if (!strcmp(verb, "announce")) {
            /* The table names no qid here. */
            want = w;
            status = announce(&c, k ? SF_R22_OUTPUT_BINDINGS : SOPHIA_SF_OUTPUTS,
                              strtoull(a, NULL, 10), fresh++);
            got = status ? "end" : "ok";
        } else {
            assert(!strcmp(verb, "read"));
            want = a;
            at = pin[k];
            other = at[strlen(at) - 1] == 'x';
            facts = strtoull(at, &at, 10);
            if (*at == '.')
                revision = strtoull(at + 1, NULL, 10);
            n = k ? bindings_bytes(b, facts ? facts : 9, revision ? revision : 1,
                                   other ? SF_R22_RETIRING : SF_R22_BOUND)
                  : outputs_bytes(b, facts ? facts : 9, one, 1);
            if (!strcmp(pin[k], "malformed"))
                n--;
            else if (!strcmp(pin[k], "foreign"))
                b[8]++, b[SOPHIA_SF_HEADER_BYTES + 8]++;
            status = sf_r22_client_read(&c, k + 1, b, n,
                                        1000 + facts * 100 + revision * 2 + (uint64_t)other);
            got = status                                              ? "end"
                  : c.feeds[k].newer && facts < c.feeds[k].announced ? "again"
                                                                     : "ok";
        }
        expect(f[1], step, want, got);
        assert(c.ended == (status != 0));
    }
}

/* The source of one offer when the connection ends. Only the loans know it. */
static size_t control(uint8_t *b, const char *magic, uint64_t sequence)
{
    const uint64_t v[] = {EPOCH, GRANT, CHANNEL, sequence, 1, 101, 1};
    unsigned i;
    memset(b, 0, 96);
    memcpy(b, magic, 4);
    sf_put(b + 4, 96, 4);
    for (i = 0; i < 7; i++)
        sf_put(b + 8 + 8 * i, v[i], 8);
    return 96;
}

/* SP2D with bar 21 on source 1, and maybe its overlay 22. */
static size_t row_bytes(uint8_t *b, int overlay)
{
    const uint64_t v[] = {EPOCH, GRANT, CHANNEL, 1 + (uint64_t)overlay, 21, 1, 1, 3, 64, 2, 1};
    const uint32_t bytes = 104 + 64 * (uint32_t)overlay;
    unsigned i;
    memset(b, 0, ROOM);
    memcpy(b, "SP2D", 4);
    sf_put(b + 4, bytes, 4);
    for (i = 0; i < 11; i++)
        sf_put(b + 8 + 8 * i, v[i], 8);
    sf_put(b + 96, 1, 4);
    sf_put(b + 100, SF_R22_BAR, 4);
    if (overlay) {
        memcpy(b + 104, b + 40, 64);
        sf_put(b + 104, 22, 8);
        sf_put(b + 164, SF_R22_OVERLAY, 4);
    }
    return bytes;
}

static void bar(struct sf_r22_client *c)
{
    static const uint64_t one[1][2] = {{1, 3}};
    const struct sf_r22_target t = {21, 1, 1, 3, 64, 2, 1, 1, SF_R22_BAR};
    uint8_t b[ROOM];
    assert(!start(c, 2, 0));
    assert(!sf_r22_client_opened(c, OUTPUTS) && !sf_r22_client_opened(c, BINDINGS));
    assert(!sf_r22_client_read(c, OUTPUTS, b, outputs_bytes(b, 9, one, 1), 1));
    assert(!sf_r22_client_read(c, BINDINGS, b, bindings_bytes(b, 9, 1, SF_R22_BOUND), 2));
    assert(!grant(c, &t));
    assert(!sf_r22_client_discovery(c, b, row_bytes(b, 0)) && sf_r22_client_record(c)->usable == 1);
}

static void close_row(char **f)
{
    static const char order[][10] = {"offer", "written", "request", "accept", "release", "refused"};
    static struct sf_r22_loans l;
    struct sf_r22_loan_result result;
    struct sf_r22_client c;
    uint8_t b[ROOM];
    uint64_t sequence = 9;
    unsigned k;
    char *s;
    bar(&c);
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 2, 8, 8));
    /* Files to read stop neither an offer nor its settlement. */
    assert(!announce(&c, SOPHIA_SF_OUTPUTS, 10, 8) && sf_r22_client_to_read(&c) == OUTPUTS);
    for (s = strtok(f[2], " "); s && *s != '-'; s = strtok(NULL, " ")) {
        for (k = 0; k < 6 && strcmp(s, order[k]); k++)
            ;
        assert(k < 6);
        if (k == 0)
            assert(!sf_r22_loans_start(&l, sf_r22_client_record(&c), 0, 101, 1, b));
        else if (k == 1 || k == 5)
            assert(!sf_r22_loans_written(&l, 1, k == 1 ? SF_R22_WRITTEN_OK
                                                       : SF_R22_WRITTEN_REFUSED));
        else if (k == 3) {
            memset(b, 0, 88);
            sf_put(b, 88, 4);
            sf_put(b + 4, 1, 2);
            sf_put(b + 6, SOPHIA_SF_RESOURCE_STATUS, 2);
            sf_put(b + 8, EPOCH, 8);
            sf_put(b + 24, sequence, 8);
            sf_put(b + 32, 1, 8);
            sf_put(b + 40, EPOCH, 8);
            sf_put(b + 48, GRANT, 8);
            sf_put(b + 56, 101, 8);
            sf_put(b + 64, 1, 8);
            sf_put(b + 72, 2, 2);
            sf_put(b + 80, 512, 8);
            assert(!sf_r22_loans_event(&l, b, 88, sequence++, &result));
        } else {
            control(b, k == 2 ? "SP1Q" : "SP1R", sequence);
            if (k == 2) {
                sf_put(b + 72, 64, 4);
                sf_put(b + 76, 2, 4);
                sf_put(b + 80, 512, 8);
            }
            assert(!sf_r22_loans_event(&l, b, 96, sequence++, &result));
        }
    }
    assert(announce(&c, SOPHIA_SF_OUTPUTS, 8, 7) == -1 && !sf_r22_client_record(&c));
    expect(f[1], "source", f[3], l.slots[0].phase == SF_R22_LOAN_FREE ? "free" : "taken");
    assert(sf_r22_loans_start(&l, sf_r22_client_record(&c), 0, 102, 1, b) == -1);
}

/* One step of the second table, and what the client answers after it. */
static void step(char **f)
{
    static struct sf_r22_client c;
    static struct sf_r22_loans l;
    static char last[120];
    static uint64_t pinned[2]; /* the qid of each open file */
    const struct sf_r22_record *record;
    struct sf_r22_loan_result result;
    char verdict[32], ask[200], change[200], usable[200], got[40] = "-", word[24] = "", *s = f[3];
    uint8_t b[ROOM], out[SF_R22_OFFER_BYTES];
    size_t n = unhex(f[4], b);
    uint64_t v, id, generation;
    uint32_t i;
    if (strcmp(last, f[0])) {
        assert(strlen(f[0]) < sizeof(last));
        strcpy(last, f[0]);
        assert(!start(&c, 3, 0));
        assert(!sf_r22_loans_init(&l, EPOCH, GRANT, CHANNEL, 3, 64, 64));
    }
    if (!strcmp(f[2], "announced")) {
        (void)sf_r22_client_announced(&c, b, n);
    } else if (!strcmp(f[2], "opened")) {
        assert(sscanf(s, "%23s %" SCNu64, word, &v) == 2);
        (void)sf_r22_client_opened(&c, strcmp(word, "outputs") ? BINDINGS : OUTPUTS);
        pinned[strcmp(word, "outputs") != 0] = v;
    } else if (!strcmp(f[2], "read")) {
        i = strcmp(s, "outputs") != 0;
        (void)sf_r22_client_read(&c, (int)i + 1, b, n, pinned[i]);
    } else if (!strcmp(f[2], "discovered")) {
        (void)sf_r22_client_discovery(&c, b, n);
    } else if (!strcmp(f[2], "negotiated")) {
        struct sf_r22_limits limits = granted((uint32_t)number(&s), 0);
        limits.base.base.max_allocations_total = (uint32_t)number(&s);
        limits.base.base.max_allocations_per_output = (uint32_t)number(&s);
        limits.base.base.max_popouts_per_output = (uint32_t)number(&s);
        v = number(&s);
        limits.base.max_overlays = (uint32_t)v;
        assert(!sf_r22_client_init(&c, EPOCH, GRANT, CHANNEL, &limits, v ? SF_R20_OVERLAY : 0));
    } else if (!strcmp(f[2], "allocated")) {
        (void)sf_r22_client_result(&c, b, n, !strcmp(s, "popout")    ? SF_R22_POPOUT
                                             : !strcmp(s, "overlay") ? SF_R22_OVERLAY
                                                                     : SF_R22_BAR);
    } else if (!strcmp(f[2], "start")) {
        assert(sscanf(s, "%" SCNu64 " %" SCNu64 ".%" SCNu64, &v, &id, &generation) == 3);
        record = sf_r22_client_record(&c);
        for (i = 0; record && i < record->discovery.count &&
                    record->discovery.rows[i].allocation_id != v; i++)
            ;
        if (sf_r22_loans_start(&l, record, i, id, generation, out))
            strcpy(got, "refused");
        else
            sprintf(got, "%" PRIu64, l.last_number);
    } else if (!strcmp(f[2], "written")) {
        assert(sscanf(s, "%" SCNu64 " %23s", &v, word) == 2);
        i = !strcmp(word, "ok");
        assert(i || !strcmp(word, "again"));
        assert(!sf_r22_loans_written(&l, v, i ? SF_R22_WRITTEN_OK : SF_R22_WRITTEN_REFUSED));
        strcpy(got, i ? "ok" : "freed");
    } else if (!strcmp(f[2], "loan-event")) {
        assert(!sf_r22_loans_event(&l, b, n, strtoull(s, NULL, 10), &result));
        strcpy(got, result.change == SF_R22_LOAN_GOES_ON   ? "ok"
                    : result.change == SF_R22_LOAN_RETURNED ? "returned"
                    : result.accepted                       ? "settled accepted"
                                                            : "settled");
    } else {
        assert(!strcmp(f[2], "source"));
        strcpy(got, l.slots[atoi(s) - 1].phase == SF_R22_LOAN_FREE ? "free" : "taken");
    }
    expect(f[0], f[1], f[9], got);
    if (!strcmp(f[2], "opened") || !strcmp(f[2], "negotiated"))
        return;
    answer(&c, verdict, ask, change, usable);
    expect(f[0], f[1], f[5], strncmp(verdict, "read-", 5) ? verdict : "wait");
    expect(f[0], f[1], f[6], ask);
    expect(f[0], f[1], f[7], change);
    expect(f[0], f[1], f[8], usable);
}

static unsigned table(const char *path)
{
    static char line[8192];
    unsigned rows = 0;
    FILE *in = fopen(path, "r");
    assert(in);
    while (fgets(line, sizeof(line), in)) {
        char *f[14], *s = line;
        unsigned n = 0;
        if (*line == '#')
            continue;
        while (*s) {
            assert(n < 14);
            f[n++] = s;
            s += strcspn(s, "\t\n");
            assert(*s);
            *s++ = 0;
        }
        /* Accepted before at most four may be held without an overlay. Its answers stand up
         * to the third grant. The fourth, a second popout, now ends the client for good. */
        if (n == 10 && !strcmp(f[0], "a-sixth-live-allocation") &&
            (replaced || !strncmp(f[1], "grant 24.1 ", 11))) {
            assert(replaced || !strcmp(f[5], "go"));
            replaced++;
            f[5] = "end";
            f[6] = f[7] = f[8] = "-";
        }
        if (n == 10)
            step(f);
        else if (!strcmp(f[0], "state") && n == 14)
            state(f);
        else if (!strcmp(f[0], "feed") && n == 3)
            feed(f);
        else if (!strcmp(f[0], "close") && n == 4)
            close_row(f);
        else
            assert(!"a row of an unknown kind");
        rows++;
    }
    fclose(in);
    return rows;
}

/* What no table says: bad arguments change nothing, and after the end nothing helps. */
static void arguments(void)
{
    const struct sf_r22_target next = {22, 1, 1, 3, 64, 2, 1, 0, SF_R22_BAR};
    static const uint64_t one[1][2] = {{1, 3}};
    struct sf_r22_client c, before;
    uint8_t b[ROOM] = {0};
    struct sf_r22_limits v = granted(1, 0);
    size_t n;
    assert(sf_r22_client_init(NULL, 1, 1, 1, &v, 0) == -4);
    assert(sf_r22_client_init(&c, 0, 1, 1, &v, 0) == -4);
    assert(sf_r22_client_init(&c, 1, 0, 1, &v, 0) == -4);
    assert(!sf_r22_client_init(&c, 1, 1, 0, &v, 0)); /* the channel is not known yet */
    assert(sf_r22_client_init(&c, 1, 1, 1, NULL, 0) == -4);
    assert(start(&c, 0, 0) == -4 && start(&c, 4, 0) == -4);
    v.base.base.max_allocations_total = 0;
    assert(sf_r22_client_init(&c, 1, 1, 1, &v, 0) == -4);
    v = granted(1, 0);
    v.base.base.max_allocations_per_output = 0;
    assert(sf_r22_client_init(&c, 1, 1, 1, &v, 0) == -4);
    bar(&c);
    before = c;
    assert(sf_r22_client_announced(&c, NULL, 56) == -4);
    assert(sf_r22_client_opened(&c, 0) == -4 && sf_r22_client_opened(&c, 3) == -4);
    n = outputs_bytes(b, 9, one, 1);
    assert(sf_r22_client_read(&c, OUTPUTS, b, n, 1) == -4); /* not open */
    assert(sf_r22_client_read(&c, 0, b, n, 1) == -4 && sf_r22_client_read(&c, 3, b, n, 1) == -4);
    assert(sf_r22_client_read(&c, OUTPUTS, NULL, n, 1) == -4);
    assert(sf_r22_client_discovery(&c, NULL, 104) == -4);
    assert(sf_r22_client_result(&c, NULL, 208, SF_R22_BAR) == -4);
    n = result_bytes(b, 1, &next);
    assert(sf_r22_client_result(&c, b, n, 0) == -4 && sf_r22_client_result(&c, b, n, 3) == -4);
    assert(!memcmp(&c, &before, sizeof(c)));
    assert(!sf_r22_client_opened(&c, OUTPUTS) && sf_r22_client_opened(&c, OUTPUTS) == -4);
    n = outputs_bytes(b, 9, one, 1);
    assert(sf_r22_client_read(&c, OUTPUTS, b, n, 0) == -4 && c.feeds[0].open);
    assert(!sf_r22_client_read(&c, OUTPUTS, b, n, 1));
    assert(!announce(&c, SOPHIA_SF_OUTPUTS, 9, 1) && !sf_r22_client_to_read(&c));
    assert(!sf_r22_client_may_ask(&c, 0) && !sf_r22_client_may_ask(&c, 2));
    assert(sf_r22_client_may_change(&c, 21) && !sf_r22_client_may_change(&c, 22));
    assert(!sf_r22_client_may_ask(NULL, 1) && !sf_r22_client_may_change(NULL, 21) &&
           !sf_r22_client_record(NULL) && !sf_r22_client_to_read(NULL));
    /* The end. */
    assert(announce(&c, SOPHIA_SF_OUTPUTS, 8, 9) == -1);
    before = c;
    n = outputs_bytes(b, 11, one, 1);
    assert(announce(&c, SOPHIA_SF_OUTPUTS, 9, 1) == -1 && sf_r22_client_opened(&c, OUTPUTS) == -1 &&
           sf_r22_client_read(&c, OUTPUTS, b, n, 9) == -1 &&
           sf_r22_client_discovery(&c, b, n) == -1 && grant(&c, &next) == -1);
    assert(!memcmp(&c, &before, sizeof(c)) && !c.record.usable);
    assert(!sf_r22_client_may_change(&c, 21) && !sf_r22_client_record(&c));
}

static int read_outputs(struct sf_r22_client *c, uint64_t facts, const uint64_t (*rows)[2],
                        uint32_t count, uint64_t qid)
{
    uint8_t b[ROOM];
    size_t n = outputs_bytes(b, facts, rows, count);
    assert(!sf_r22_client_opened(c, OUTPUTS));
    return sf_r22_client_read(c, OUTPUTS, b, n, qid);
}

/* Each rule without the others that would end the same case in the tables. */
static void alone(void)
{
    static const uint64_t two[2][2] = {{1, 3}, {2, 1}}, other[2][2] = {{1, 3}, {2, 2}};
    const struct sf_r22_target held = {21, 1, 1, 3, 64, 2, 1, 0, SF_R22_BAR};
    struct sf_r22_target t;
    struct sf_r22_client first, c;
    uint8_t b[ROOM];
    assert(!start(&first, 2, 0));
    assert(!read_outputs(&first, 9, two, 2, 1) && !grant(&first, &held));
    /* The same facts with other outputs, before any bindings are read. */
    c = first;
    assert(read_outputs(&c, 9, two, 1, 3) == -1);
    c = first;
    assert(read_outputs(&c, 9, other, 2, 3) == -1);
    /* One qid with other facts, before its announcement. */
    c = first;
    assert(read_outputs(&c, 10, two, 2, 1) == -1);
    c = first;
    assert(!read_outputs(&c, 10, two, 2, 3));
    /* A refused change names the allocation that it leaves alone. */
    c = first;
    assert(!sf_r22_client_result(&c, b, result_bytes(b, 2, &held), SF_R22_BAR));
    assert(c.held_count == 1);
    assert(!sf_r22_client_result(&c, b, result_bytes(b, 3, &held), SF_R22_BAR));
    assert(!c.held_count);
    /* A held allocation has one output and one role. */
    c = first;
    t = held;
    t.output_id = 2;
    assert(sf_r22_client_result(&c, b, result_bytes(b, 3, &t), SF_R22_BAR) == -1);
    c = first;
    t = held;
    t.allocation_generation = 2;
    t.role = SF_R22_POPOUT;
    assert(grant(&c, &t) == -1);
    c = first;
    t.role = SF_R22_BAR;
    assert(!grant(&c, &t));
    /* A grant against the last file, when a record has shown a newer binding of the source. */
    bar(&c);
    assert(!sf_r22_client_result(&c, b, result_bytes(b, 3, &held), SF_R22_BAR));
    c.seen[0].binding_generation = 2;
    t = held;
    t.allocation_id = 22;
    first = c;
    assert(!grant(&c, &t));
    c = first;
    t.output_id = 2;
    assert(grant(&c, &t) == -1);
    /* A grant that there is room for, from another connection or another grant. */
    {
        static const unsigned at[] = {8, SOPHIA_SF_HEADER_BYTES + 8, SOPHIA_SF_HEADER_BYTES + 16};
        unsigned k;
        size_t n;
        for (k = 0; k < 4; k++) {
            assert(!start(&c, 2, 0));
            n = result_bytes(b, 1, &held);
            if (k < 3)
                b[at[k]]++;
            assert(sf_r22_client_result(&c, b, n, SF_R22_BAR) == (k < 3 ? -1 : 0));
        }
    }
    /* A popout whose bar is not held takes no place of a bar. */
    assert(!start(&c, 2, 0));
    t = held;
    t.role = SF_R22_POPOUT;
    assert(!grant(&c, &t));
    t = held;
    t.allocation_id = 22;
    assert(!grant(&c, &t) && c.held_count == 2);
    /* CONTENT_OVERLAY can be selected with max_overlays 0. Then neither a grant nor a row
     * may be an overlay. */
    {
        struct sf_r22_limits v = granted(2, 0);
        unsigned k;
        t = held;
        t.allocation_id = 22;
        t.role = SF_R22_OVERLAY;
        for (k = 0; k < 4; k++) {
            v.base.max_overlays = k & 1;
            assert(!sf_r22_client_init(&c, EPOCH, GRANT, CHANNEL, &v, k & 2 ? SF_R20_OVERLAY : 0));
            first = c;
            assert(grant(&c, &held) == 0 && grant(&c, &t) == (k == 3 ? 0 : -1));
            c = first;
            assert(sf_r22_client_discovery(&c, b, row_bytes(b, 1)) ==
                   (k == 3 ? 0 : -1));
        }
    }
    /* A binding that has retired is stale and not newer. Neither row is usable. */
    bar(&c);
    assert(!sf_r22_client_result(&c, b, result_bytes(b, 3, &held), SF_R22_BAR));
    assert(!read_outputs(&c, 10, two, 0, 3) && !sf_r22_client_opened(&c, BINDINGS));
    {
        struct sf_r22_bindings v = {1, EPOCH, GRANT, 10, 2, 0, {{0}}};
        size_t n;
        assert(!sf_r22_bindings_encode(b, ROOM, 2, &v, &n));
        assert(!sf_r22_client_read(&c, BINDINGS, b, n, 4) && !sf_r22_client_to_read(&c));
    }
    assert(sf_r22_client_record(&c)->match.rows[0] == SF_R22_ROW_STALE && !c.record.usable);
}

int main(void)
{
    unsigned rows = table("src/tests/shell_r22_joined.tsv");
    unsigned steps = table("src/tests/shell_r22_client.tsv");
    unsigned identity = table("src/tests/shell_r22_identity.tsv") +
                        table("src/tests/shell_r22_identity_more.tsv");
    unsigned held = table("src/tests/shell_r22_held.tsv");
    arguments();
    alone();
    printf("revision 22 client: %u joined rows, %u, %u and %u steps, %u wrong\n", rows,
           steps, identity, held, wrong);
    return rows != 123 || steps != 1044 || identity != 518 || replaced != 5 || held != 428 ||
           wrong;
}
