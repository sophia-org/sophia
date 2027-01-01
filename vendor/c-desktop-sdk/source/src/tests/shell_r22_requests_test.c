/* Requests and results, from a table that is shared with the Rust SDK and was written from
 * the layouts, not by this code. */
#include "../r22/requests.c"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = 1024, EPOCH = 41, GRANT = 42 };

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

static void begin(struct sf_r22_client *c, struct sf_r22_requests *r, const long long *a)
{
    struct sf_r22_limits v = {.max_bar_sources = 2};
    struct sophia_sf_limits *b = &v.base.base;
    b->max_allocations_total = 16;
    b->max_allocations_per_output = 4;
    b->max_pending_allocation_requests = (uint32_t)a[0];
    b->max_width_px = (uint32_t)a[1];
    b->max_height_px = (uint32_t)a[2];
    b->max_resource_bytes = (uint64_t)a[3];
    b->max_popout_extent_px = (uint32_t)a[4];
    b->max_margin_logical = (uint32_t)a[5];
    b->max_popouts_per_output = (uint32_t)a[6];
    assert(!sf_r22_client_init(c, EPOCH, GRANT, GRANT, &v, 0) && !sf_r22_requests_init(r, &v));
}

static int ask(struct sf_r22_requests *r, const struct sf_r22_client *c, const long long *a,
               uint8_t *out)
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
    return sf_r22_requests_make(r, c, &v, (uint64_t)a[4], out);
}

static unsigned table(void)
{
    static char line[4096];
    static struct sf_r22_client c;
    static struct sf_r22_requests r;
    FILE *f = fopen("src/tests/shell_r22_requests.tsv", "r");
    unsigned steps = 0, wrong = 0;
    assert(f);
    while (fgets(line, sizeof line, f)) {
        char *part[5], *s = line;
        uint8_t b[ROOM], out[SF_R22_REQUEST_BYTES];
        long long a[18] = {0};
        unsigned i;
        int status = 0;
        const char *got;
        size_t n;
        if (*line == '#')
            continue;
        line[strcspn(line, "\n")] = 0;
        for (i = 0; i < 5; i++) {
            part[i] = s;
            s += strcspn(s, "\t");
            assert(!*s == (i == 4));
            *s++ = 0;
        }
        for (i = 0, s = part[2]; *s && strcmp(s, "-"); i++) {
            assert(i < 18);
            a[i] = strtoll(s, &s, 10);
            s += *s == ' ';
        }
        n = unhex(part[3], b);
        steps++;
        if (!strcmp(part[1], "negotiated")) {
            begin(&c, &r, a);
            continue;
        }
        if (!strcmp(part[1], "ask")) {
            const struct sf_r22_requests before = r;
            status = ask(&r, &c, a, out);
            got = !status ? "sent" : status == -1 ? "no" : "bad";
            if (status)
                assert(!memcmp(&before, &r, sizeof r));
            else if (n != sizeof out || memcmp(b, out, n))
                got = "sent other bytes";
        } else {
            if (!strcmp(part[1], "announced"))
                status = sf_r22_client_announced(&c, b, n);
            else if (!strcmp(part[1], "opened"))
                status = sf_r22_client_opened(&c, (int)a[0]);
            else if (!strcmp(part[1], "read"))
                status = sf_r22_client_read(&c, (int)a[0], b, n, (uint64_t)a[1]);
            else if (!strcmp(part[1], "refused"))
                sf_r22_requests_refused(&r, (uint64_t)a[0]);
            else {
                assert(!strcmp(part[1], "result"));
                status = sf_r22_requests_result(&r, &c, b, n);
            }
            assert(!status == !c.ended);
            got = status ? "end" : "ok";
        }
        if (strcmp(got, part[4])) {
            fprintf(stderr, "%s, %s %s: %s, not %s\n", part[0], part[1], part[2], got, part[4]);
            wrong++;
        }
    }
    fclose(f);
    assert(!wrong);
    return steps;
}

int main(void)
{
    struct sf_r22_client c = {0};
    struct sf_r22_requests r = {0};
    struct sophia_sf_allocation_request v = {0};
    struct sf_r22_limits limits = {0};
    uint8_t b[SF_R22_REQUEST_BYTES];
    limits.base.base.max_pending_allocation_requests = SF_R22_MAX_REQUESTS + 1;
    assert(sf_r22_requests_init(&r, &limits) == -4 && sf_r22_requests_init(&r, NULL) == -4);
    assert(sf_r22_requests_make(&r, &c, NULL, 1, b) == -4);
    assert(sf_r22_requests_make(NULL, &c, &v, 1, b) == -4);
    assert(sf_r22_requests_result(&r, &c, NULL, 0) == -4 && !c.ended);
    printf("revision 22 requests: %u steps passed\n", table());
    return 0;
}
