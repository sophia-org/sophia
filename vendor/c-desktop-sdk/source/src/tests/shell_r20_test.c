/* Draft shell revision 20: every row of the pinned selection and Limits
 * tables, then refusals the tables do not list. */
#include "../shell_files/internal.h"
#include "../shell_files/r20.h"
#include "../sophia_shell_panel.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

#define BOTH (SF_R20_POINTER | SF_R20_OVERLAY)
enum { H = SOPHIA_SF_HEADER_BYTES, SIZE = SF_R20_LIMITS_BYTES };

/* A valid revision 19 record, encoded by the revision 19 codec. */
static size_t old_limits(uint8_t *b, size_t capacity)
{
    struct sophia_sf_record r;
    size_t n;
    memset(&r, 0, sizeof(r));
    r.header.kind = SOPHIA_SF_LIMITS;
    r.header.epoch = 7;
    r.value.limits = (struct sophia_sf_limits){
        7, 8, 9, 4194304, 8388608, 16777216, 16777216, 67108864, 1, 0, 65536, 65488, 8192, 4096,
        64, 4096, 4, 16, 16, 4, 1, 3, 8, 32, 64, 8192, 8, 2, 1, 8, 1, 16, 1, 64, 65536, 131072,
        262144, 16, 512, 1024, 512, 50, 512, 32, 4, 1000, 2000, 500, 1000, 1000, 2000, 1000, 250,
        2000, 120000};
    assert(!sophia_sf_encode(b, capacity, &r, &n) && n == H + 264);
    return n;
}

/* One table row on that prefix. `v` is the table's columns from size on. */
static void put(uint8_t *b, const unsigned long *v)
{
    static const unsigned at[] = {196, 136, 264, 266, 268, 270, 272, 276, 280, 284, 288, 292};
    unsigned i;
    memset(b, 0, H + 300);
    old_limits(b, H + 300);
    sf_put(b, H + v[0], 4);
    for (i = 0; i < 12; i++)
        sf_put(b + H + at[i], v[i + 1], at[i] >= 264 && at[i] < 272 ? 2 : 4);
}

static void limits_table(void)
{
    FILE *f = fopen("spec/golden/sophia-shell-r20-limits.tsv", "r");
    char line[512], name[64], client[16];
    unsigned long long e;
    unsigned long v[13];
    unsigned rows = 0, accepted = 0;
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        uint8_t b[H + 300], again[SIZE];
        struct sf_r20_limits out, made;
        size_t n;
        int accept;
        if (line[0] == '#')
            continue;
        assert(sscanf(line,
                      "%63s %llx %lu %lu %lu %lu %lu %lu %lu %lu %lu %lu %lu %lu %lu %15s", name,
                      &e, v, v + 1, v + 2, v + 3, v + 4, v + 5, v + 6, v + 7, v + 8, v + 9, v + 10,
                      v + 11, v + 12, client) == 16);
        rows++;
        accept = !strcmp(client, "accept");
        assert(accept || !strcmp(client, "close"));
        put(b, v);
        memset(&out, 0xa5, sizeof(out));
        made = out;
        if (sf_r20_limits_decode(b, H + v[0], e, &out) != (accept ? 0 : -1)) {
            fprintf(stderr, "limits row %s\n", name);
            abort();
        }
        if (accept) {
            accepted++;
            assert(out.base.max_popout_extent_px == v[1] && out.base.max_candidate_targets == v[2]);
            assert(!sf_r20_limits_encode(again, SIZE, e, &out, &n) && n == SIZE);
            assert(!memcmp(again, b, SIZE));
        } else {
            assert(!memcmp(&out, &made, sizeof(out)));
        }
        /* The encoder refuses the same values, where the struct can hold them. */
        if (v[0] == 296 && !v[6]) {
            unsigned long good[] = {296, 2048, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
            put(b, good);
            assert(!sf_r20_limits_decode(b, SIZE, 0, &made));
            made.base.max_popout_extent_px = (uint32_t)v[1];
            made.base.max_candidate_targets = (uint32_t)v[2];
            made.hover_granted = (uint16_t)v[3];
            made.press_granted = (uint16_t)v[4];
            made.drag_granted = (uint16_t)v[5];
            made.drag_axis_steps = (uint32_t)v[7];
            made.drag_max_rate_millihz = (uint32_t)v[8];
            made.max_overlays = (uint32_t)v[9];
            made.max_overlay_extent_px = (uint32_t)v[10];
            made.max_overlay_bytes = (uint32_t)v[11];
            made.overlay_lifetime_ms = (uint32_t)v[12];
            assert(sf_r20_limits_encode(again, SIZE, e, &made, &n) == (accept ? 0 : -1));
        }
    }
    fclose(f);
    assert(rows == 37 && accepted == 11);
}

static void selection_table(void)
{
    FILE *f = fopen("spec/golden/sophia-shell-r20-selection.tsv", "r");
    char line[512], name[64], result[64];
    unsigned offers = 0, replies = 0;
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        unsigned lo, hi;
        unsigned long long a, b;
        uint64_t capabilities = 5;
        if (sscanf(line, "offer %63s %u %u %llx %llx %63s", name, &lo, &hi, &a, &b, result) == 6) {
            struct sophia_sf_negotiate offer = {(uint16_t)lo, (uint16_t)hi, a};
            int status = sf_r20_select(&offer, b, &capabilities);
            offers++;
            if (!strcmp(result, "end-attach")) {
                assert(status == -1 && capabilities == 5);
            } else {
                unsigned long long welcome;
                assert(sscanf(result, "welcome:20:%llx", &welcome) == 1);
                assert(!status && capabilities == welcome);
            }
        } else if (sscanf(line, "reply %63s %llx %u %llx %63s", name, &a, &lo, &b, result) == 5) {
            struct sophia_sf_negotiate offer = {20, 20, a};
            struct sophia_sf_negotiated reply = {(uint16_t)lo, 7, b, 16, 128, 16, 1};
            replies++;
            assert(sf_r20_reply(&offer, &reply) == (strcmp(result, "accept") ? -1 : 0));
            reply.limits_published = 0;
            assert(sf_r20_reply(&offer, &reply) == -1);
        } else {
            assert(line[0] == '#');
        }
    }
    fclose(f);
    assert(offers == 18 && replies == 11);
}

static void offers(void)
{
    const uint64_t sets[] = {0, SF_R20_POINTER, SF_R20_OVERLAY, BOTH};
    struct sophia_sf_negotiate offer = {1, 2, 3};
    uint64_t capabilities;
    unsigned i;
    assert(sf_r20_offer(UINT64_C(1) << 32, &offer) == -4 && offer.required_capabilities == 3);
    for (i = 0; i < 4; i++) {
        assert(!sf_r20_offer(sets[i], &offer));
        assert(!sf_r20_select(&offer, BOTH, &capabilities));
        assert(capabilities == (UINT64_C(0x30040783) | sets[i]));
    }
    /* A client never accepts an answer to an offer it could not have made. */
    offer.minimum_revision = 19;
    assert(sf_r20_reply(&offer, &(struct sophia_sf_negotiated){20, 7, capabilities, 1, 1, 1, 1}) ==
           -1);
    assert(sf_r20_select(&offer, UINT64_C(1) << 32, &capabilities) == -4);
}

static void refusals(void)
{
    const unsigned long granted[] = {296, 2048, 128, 1, 1, 1, 0, 256, 60000, 1, 1024, 1048576, 5000};
    const unsigned long denied[] = {296, 2048, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    /* Offset in the body, width, value, accepted. */
    static const struct {
        unsigned at, size;
        uint32_t value;
        int accept;
    } edges[] = {{272, 4, 15, 0},      {272, 4, 16, 1},      {272, 4, 4096, 1},
                 {272, 4, 4097, 0},    {276, 4, 999, 0},     {276, 4, 1000, 1},
                 {276, 4, 1001, 0},    {276, 4, 60500, 0},   {276, 4, 240000, 1},
                 {276, 4, 241000, 0},  {284, 4, 1, 1},       {288, 4, 1, 1},
                 {260, 4, 1, 0},       {264, 2, 2, 0},       {266, 2, 2, 0},
                 {268, 2, 2, 0},       {270, 2, 1, 0},       {228, 4, 2001, 0},
                 {24, 4, 0, 0},        {0, 4, 0, 0},         {168, 4, 2, 0}};
    uint8_t b[H + 300], c[H + 300];
    struct sf_r20_limits out;
    struct sophia_sf_record old;
    size_t n, i;
    put(b, granted);
    assert(!sf_r20_limits_decode(b, SIZE, BOTH, &out));
    assert(out.header.epoch == 7 && out.hover_granted && out.press_granted && out.drag_granted &&
           out.drag_axis_steps == 256 && out.drag_max_rate_millihz == 60000 &&
           out.max_overlays == 1 && out.max_overlay_extent_px == 1024 &&
           out.max_overlay_bytes == 1048576 && out.overlay_lifetime_ms == 5000);
    for (i = 0; i < sizeof(edges) / sizeof(*edges); i++) {
        memcpy(c, b, sizeof(c));
        sf_put(c + H + edges[i].at, edges[i].value, edges[i].size);
        assert(sf_r20_limits_decode(c, SIZE, BOTH, &out) == (edges[i].accept ? 0 : -1));
    }
    /* Every length but the right one, with and without a matching length field. */
    for (n = 0; n <= sizeof(b); n++) {
        if (n == SIZE)
            continue;
        memcpy(c, b, sizeof(c));
        assert(sf_r20_limits_decode(c, n, BOTH, &out) == -1);
        sf_put(c, n, 4);
        assert(sf_r20_limits_decode(c, n, BOTH, &out) == -1);
        assert(sf_r20_limits_decode(c, SIZE, BOTH, &out) == -1);
    }
    /* The header: version, kind, epoch, submission and sequence. */
    for (i = 4; i < H; i += i < 8 ? 2 : 8) {
        memcpy(c, b, sizeof(c));
        sf_put(c + i, i == 8 ? 0 : 2, i < 8 ? 2 : 8);
        assert(sf_r20_limits_decode(c, SIZE, BOTH, &out) == -1);
    }
    /* With no extension, every byte after the old body is zero. */
    put(b, denied);
    for (i = 264; i < 296; i++) {
        memcpy(c, b, sizeof(c));
        c[H + i] = 1;
        assert(sf_r20_limits_decode(c, SIZE, 0, &out) == -1);
    }
    assert(sf_r20_limits_decode(b, SIZE, UINT64_C(1) << 32, &out) == -4);
    /* Neither revision reads the other's record. */
    assert(sophia_sf_decode(b, SIZE, &old) == -1);
    assert(sophia_sf_decode_revision(b, SIZE, 20, &old) == -4);
    n = old_limits(c, sizeof(c));
    assert(!sophia_sf_decode(c, n, &old) && sf_r20_limits_decode(c, n, 0, &out) == -1);
    sf_put(c + H + 136, 65, 4);
    assert(sophia_sf_decode(c, n, &old) == -1);
    old_limits(c, sizeof(c));
    sf_put(c + H + 196, 1025, 4);
    assert(sophia_sf_decode(c, n, &old) == -1);
    /* The ordinary panel still offers revision 19. */
    assert(sophia_panel_hello().minimum_revision == 19 &&
           sophia_panel_hello().maximum_revision == 19);
}

int main(void)
{
    limits_table();
    selection_table();
    offers();
    refusals();
    puts("shell revision 20: 37 limits, 18 offer and 11 reply rows, refusals: ok");
    return 0;
}
