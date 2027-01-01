/* Frame streams and input, from two tables that are shared with the Rust SDK and were written from the
 * layouts, not by this code. */
#include "../r22/input.c"
#include "../r22/streams.c"
#include "../r22/requests.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = 2048, EPOCH = 41, GRANT = 42, OUT = 8192 };
static struct sf_r22_client c;
static struct sf_r22_requests q;
static struct sf_r22_loans l;
static struct sf_r22_streams s;
static struct sf_r22_input in;
static uint64_t sequence;

static size_t unhex(const char *t, uint8_t *b)
{
    size_t n = 0;
    unsigned v;
    for (; *t && *t != '-'; t += 2) {
        assert(n < ROOM && sscanf(t, "%2x", &v) == 1);
        b[n++] = (uint8_t)v;
    }
    return n;
}

static void begin(const long long *a)
{
    struct sf_r22_limits v = {.max_bar_sources = 2};
    struct sophia_sf_limits *b = &v.base.base;
    b->max_allocations_total = 16;
    b->max_allocations_per_output = 4;
    b->max_pending_allocation_requests = 4;
    b->max_width_px = 8192;
    b->max_height_px = 4096;
    b->max_resource_bytes = 4194304;
    b->max_popout_extent_px = 1024;
    b->max_margin_logical = 512;
    b->max_popouts_per_output = 1;
    b->max_candidate_bytes = (uint32_t)a[0];
    b->max_candidate_surfaces = (uint32_t)a[1];
    b->max_candidate_placements = 32;
    b->max_candidate_targets = (uint32_t)a[2];
    v.base.hover_granted = (uint16_t)a[3];
    v.base.press_granted = (uint16_t)a[4];
    v.base.drag_granted = (uint16_t)a[5];
    v.base.drag_axis_steps = 64;
    b->max_pending_actions = (uint32_t)a[6];
    b->grant_connection_epoch = EPOCH;
    b->grant_content_epoch = GRANT;
    assert(!sf_r22_client_init(&c, EPOCH, GRANT, GRANT, &v, 0) && !sf_r22_requests_init(&q, &v));
    assert(!sf_r22_loans_init(&l, EPOCH, GRANT, GRANT, 2, 64, 64));
    l.names = 2;
    sf_r22_streams_init(&s, &v);
    sf_r22_input_init(&in, &v);
    sequence = 0;
}

static int ask(const long long *a, uint8_t *out)
{
    const struct sophia_sf_allocation_request v = {
        .transaction = (uint64_t)a[0], .operation = (uint16_t)a[1], .role = (uint16_t)a[2],
        .edge = (uint16_t)a[3], .prior_id = (uint64_t)a[5], .parent_id = (uint64_t)a[6],
        .parent_presentation_epoch = (uint64_t)a[7], .anchor_x = (int32_t)a[8],
        .anchor_y = (int32_t)a[9], .anchor_width = (uint32_t)a[10],
        .anchor_height = (uint32_t)a[11], .desired_width = (uint32_t)a[12],
        .desired_height = (uint32_t)a[13], .margin_top = (int16_t)a[14],
        .margin_right = (int16_t)a[15], .margin_bottom = (int16_t)a[16],
        .margin_left = (int16_t)a[17]};
    return sf_r22_requests_make(&q, &c, &v, (uint64_t)a[4], out);
}

/* The events of one loan, as in shell_r22_loans_test.c. */
static void loan(const char *magic, const struct sf_r22_loan *v)
{
    struct sf_r22_loan_result r;
    uint8_t b[96] = {0};
    const int status = !strcmp(magic, "status"), back = !strcmp(magic, "back");
    const size_t n = status ? 88 : back ? 74 : 96;
    ++sequence;
    if (status || back) {
        sf_put(b, n, 4);
        sf_put(b + 4, 1, 2);
        sf_put(b + 6, status ? 33 : 34, 2);
        sf_put(b + 24, sequence, 8);
        sf_put(b + 32, v->number, 8);
        sf_put(b + 40, EPOCH, 8);
        sf_put(b + 48, GRANT, 8);
        sf_put(b + 56, v->resource_id, 8);
        sf_put(b + 64, v->resource_generation, 8);
        if (status) {
            sf_put(b + 72, 2, 2);
            sf_put(b + 80, v->row.width * v->row.height * 4, 8);
        }
    } else {
        memcpy(b, magic, 4);
        sf_put(b + 4, 96, 4);
        sf_put(b + 16, GRANT, 8);
        sf_put(b + 24, GRANT, 8);
        sf_put(b + 32, sequence, 8);
        sf_put(b + 40, v->number, 8);
        sf_put(b + 48, v->resource_id, 8);
        sf_put(b + 56, v->resource_generation, 8);
        if (b[3] == 'Q') {
            sf_put(b + 72, v->row.width, 4);
            sf_put(b + 76, v->row.height, 4);
            sf_put(b + 80, v->row.width * v->row.height * 4, 8);
        }
    }
    sf_put(b + 8, EPOCH, 8);
    assert(!sf_r22_loans_event(&l, b, n, sequence, &r));
    if (back)
        sf_r22_streams_returned(&s, &r.loan);
}
static void picture(uint64_t allocation, char *got)
{
    const struct sf_r22_record *r = sf_r22_client_record(&c);
    uint8_t o[SF_R22_OFFER_BYTES];
    uint64_t id, generation;
    uint32_t at;
    struct sf_r22_loan v;
    assert(r);
    for (at = 0; at < r->discovery.count && r->discovery.rows[at].allocation_id != allocation; at++)
        ;
    assert(at < r->discovery.count && sf_r22_loans_name(&l, r, at, &id, &generation));
    assert(!sf_r22_loans_start(&l, r, at, id, generation, o));
    v = l.slots[r->discovery.rows[at].source - 1].loan;
    assert(!sf_r22_loans_written(&l, v.number, SF_R22_WRITTEN_OK));
    loan("SP1Q", &v);
    loan("status", &v);
    loan("SP1R", &v);
    snprintf(got, 64, "%" PRIu64 ".%" PRIu64, id, generation);
}
static void returned(const char *name)
{
    uint64_t id, generation;
    uint32_t i;
    assert(sscanf(name, "%" SCNu64 ".%" SCNu64, &id, &generation) == 2);
    for (i = 0; i < l.picture_count && l.pictures[i].loan.resource_id != id; i++)
        ;
    assert(i < l.picture_count && l.pictures[i].loan.resource_generation == generation);
    loan("back", &l.pictures[i].loan);
}

static char *name(char *to, struct sf_r22_name v)
{
    return to + (v.id ? snprintf(to, 48, " %" PRIu64 ".%" PRIu64, v.id, v.generation) : snprintf(to, 48, " -"));
}
static void state(char *to)
{
    static const char *const states[] = {"closed", "opening", "open", "closing", "unknown"};
    uint32_t i;
    if (c.ended) {
        strcpy(to, "ended");
        return;
    }
    for (i = 0; i < 2; i++) {
        const struct sf_r22_stream *v = &s.of[i];
        to += snprintf(to, 48, "%s", i ? " | " : "");
        if (!v->binding_generation) {
            to += snprintf(to, 48, "none");
            continue;
        }
        assert(sf_r22_streams_find(&s, v->binding_generation) == v);
        to += snprintf(to, 48, "%s%s", states[v->frame.state], v->frame.credit ? "+" : "");
        to = name(name(to, v->shown[0]), v->shown[1]);
        assert(!v->frame.pending_transaction == !v->next[0].id);
        if (v->next[0].id)
            to = name(name(to + snprintf(to, 48, " >"), v->next[0]), v->next[1]);
        assert(sf_r22_streams_popout(&s, v->binding_generation) ==
               (v->shown[1].id || v->next[1].id));
    }
}

static int commit(const long long *a, unsigned count, uint8_t *out, size_t *n)
{
    struct sf_r20_target t[15] = {{{0}, 0}};
    unsigned i;
    const struct sf_r22_scene v = {(uint64_t)a[0], (enum sf_r22_change)a[1], (uint32_t)a[2], t, count};
    for (i = 0; i < count; i++)
        t[i].target = (struct sophia_sf_content_target){
            (uint16_t)a[3 + i], 1, i + 1, 1, i + 1, (int32_t)(10 * i), 0, 10, 10};
    return sf_r22_streams_commit(&s, &l, &c, &v, out, OUT, n);
}

/* One step. Writes what it gave. */
static void step(const char *act, const char *args, const uint8_t *b, size_t n, char *got)
{
    static uint8_t out[OUT];
    static struct sf_r22_streams before;
    static struct sf_r22_loans loans;
    const struct sf_r22_input told = in;
    long long a[18] = {0};
    const char *t = args;
    unsigned count = 0;
    size_t size = 0;
    int status;
    if (!strcmp(act, "picture")) {
        picture(strtoull(args, NULL, 10), got);
        return;
    }
    strcpy(got, "ok");
    if (!strcmp(act, "returned")) {
        returned(args);
        return;
    }
    for (; *t && strcmp(t, "-"); count++) {
        char *end;
        assert(count < 18);
        a[count] = strtoll(t, &end, 10);
        t = end + (*end == ' ');
    }
    if (!strcmp(act, "negotiated")) {
        begin(a);
        strcpy(got, "-");
        return;
    }
    before = s;
    loans = l;
    if (!strcmp(act, "ask") || !strcmp(act, "answer") || !strcmp(act, "ack") || !strcmp(act, "open") || !strcmp(act, "close") ||
        !strcmp(act, "commit") || !strcmp(act, "retire")) {
        if (act[1] == 'n')
            status = sf_r22_input_answer(&in, &s, (uint64_t)a[0], (uint16_t)a[1], out, OUT, &size);
        else if (act[1] == 'c')
            status = sf_r22_input_ack(&in, &s, out, OUT, &size);
        else if (*act == 'a') {
            status = ask(a, out);
            size = SF_R22_REQUEST_BYTES;
        } else
            status = *act == 'o'   ? sf_r22_streams_open(&s, &c, (uint64_t)a[0], out, OUT, &size)
                     : *act == 'r' ? sf_r22_streams_retire(&s, &l, (uint64_t)a[0], out, OUT, &size)
                     : act[1] == 'l' ? sf_r22_streams_close(&s, (uint64_t)a[0], out, OUT, &size)
                                     : commit(a, count - 3, out, &size);
        strcpy(got, !status ? "sent" : status == -1 ? "no" : "bad");
        if (status)
            assert(!memcmp(&before, &s, sizeof s) && !memcmp(&loans, &l, sizeof l) &&
                   !memcmp(&told, &in, sizeof in));
        else if (n != size || memcmp(b, out, n))
            strcpy(got, "sent other bytes");
        else if (*act == 'o') {
            const struct sf_r22_stream *v = sf_r22_streams_find(&s, (uint64_t)a[0]);
            assert(sf_r22_streams_find(&before, (uint64_t)a[0]) || !v->presentation_epoch);
        }
        return;
    }
    if (!strcmp(act, "announced"))
        status = sf_r22_client_announced(&c, b, n);
    else if (!strcmp(act, "opened"))
        status = sf_r22_client_opened(&c, (int)a[0]);
    else if (!strcmp(act, "read"))
        status = sf_r22_client_read(&c, (int)a[0], b, n, (uint64_t)a[1]);
    else if (!strcmp(act, "record"))
        status = sf_r22_client_discovery(&c, b, n);
    else if (!strcmp(act, "refused"))
        status = sf_r22_streams_refused(&s, &l, (uint16_t)a[0], (uint64_t)a[1]);
    else if (!strcmp(act, "result")) {
        struct sf_r22_allocation_result v;
        status = sf_r22_requests_result(&q, &c, b, n);
        if (!status && !sf_r22_result_decode(b, n, &v) && v.base.status == 1)
            sf_r22_streams_granted(&s, &c, &v.base);
    } else if (!strcmp(act, "input")) {
        assert(sf_r22_input_kind((uint16_t)sf_get(b + 6, 2)));
        status = sf_r22_input_event(&in, &c, &s, b, n);
        if (status)
            sf_r22_client_end(&c);
    } else {
        struct sophia_sf_record v;
        assert(!strcmp(act, "event"));
        status = sophia_sf_decode_revision(b, n, SOPHIA_SFT_REVISION, &v);
        if (!status)
            status = sf_r22_streams_event(&s, &l, &v);
        if (status)
            sf_r22_client_end(&c);
    }
    if (status)
        strcpy(got, "end");
}

static void run(const char *table)
{
    static char line[8192];
    FILE *f = fopen(table, "r");
    unsigned steps = 0, wrong = 0, cases = 0;
    assert(f);
    while (fgets(line, sizeof line, f)) {
        char *part[6], *t = line, got[64], now[256];
        static uint8_t b[ROOM];
        unsigned i;
        if (*line == '#')
            continue;
        line[strcspn(line, "\n")] = 0;
        for (i = 0; i < 6; i++) {
            part[i] = t;
            t += strcspn(t, "\t");
            assert(!*t == (i == 5));
            *t++ = 0;
        }
        step(part[1], part[2], b, unhex(part[3], b), got);
        state(now);
        steps++;
        cases += !strcmp(part[1], "negotiated");
        if (strcmp(got, part[4]) || strcmp(now, part[5])) {
            fprintf(stderr, "%s, step %u, %s %s: %s, %s; not %s, %s\n", part[0], steps, part[1],
                    part[2], got, now, part[4], part[5]);
            if (++wrong > 20)
                break;
        }
    }
    fclose(f);
    assert(!wrong);
    printf("%s: %u steps in %u cases passed\n", table, steps, cases);
}

int main(void)
{
    run("src/tests/shell_r22_streams.tsv");
    run("src/tests/shell_r22_input.tsv");
    return 0;
}
