/* Draft revision 22 selection and Limits against rows shared with the Rust SDK
 * and written from the layout, not by this codec. */
#include "../r22/selection.c"
#include "../sophia_shell_panel.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

enum { SIZE = SF_R22_LIMITS_BYTES, ROOM = SIZE + 8 };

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

static void offer_row(const struct sophia_sf_negotiate *offer, uint64_t implemented,
                      const char *result)
{
    uint64_t capabilities = 5;
    unsigned long long welcome;
    int status = sf_r22_select(offer, implemented, &capabilities);
    if (!strcmp(result, "end-attach")) {
        assert(status == -1 && capabilities == 5);
    } else {
        assert(sscanf(result, "welcome:22:%llx", &welcome) == 1);
        assert(!status && capabilities == welcome);
    }
}

/* Returns whether the row is accepted. */
static int limits_row(const char *name, const uint8_t *b, size_t n, uint64_t extensions,
                      const char *result)
{
    uint8_t again[SIZE];
    struct sf_r22_limits v, before;
    size_t m = 77;
    int accept = !strcmp(result, "accept");
    assert(accept || !strcmp(result, "close"));
    memset(&v, 0xa5, sizeof(v));
    before = v;
    if (sf_r22_limits_decode(b, n, extensions, &v) != (accept ? 0 : -1)) {
        fprintf(stderr, "limits row %s\n", name);
        abort();
    }
    if (!accept) {
        assert(!memcmp(&v, &before, sizeof(v)));
        return 0;
    }
    memset(again, 0xa5, sizeof(again));
    assert(sf_r22_limits_encode(again, SIZE - 1, extensions, &v, &m) == -4);
    assert(m == 77 && again[0] == 0xa5);
    assert(!sf_r22_limits_encode(again, SIZE, extensions, &v, &m) && m == SIZE);
    assert(!memcmp(again, b, SIZE));
    return 1;
}

/* Also leaves the files of two rows for the tests below. */
static void table(uint8_t *plain, uint8_t *pointer)
{
    FILE *f = fopen("src/tests/shell_r22_selection.tsv", "r");
    static char line[1024];
    char name[64], golden[64], result[64];
    unsigned offers = 0, replies = 0, limits = 0, accepted = 0;
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        unsigned lo, hi, published;
        unsigned long long a, c;
        int used = 0;
        if (line[0] == '#')
            continue;
        if (sscanf(line, "offer %63s %63s %u %u %llx %llx %63s", name, golden, &lo, &hi, &a, &c,
                   result) == 7) {
            offers++;
            offer_row(&(struct sophia_sf_negotiate){(uint16_t)lo, (uint16_t)hi, a}, c, result);
        } else if (sscanf(line, "reply %63s %63s %llx %u %llx %u %63s", name, golden, &a, &lo, &c,
                          &published, result) == 7) {
            struct sophia_sf_negotiate offer;
            struct sophia_sf_negotiated reply = {(uint16_t)lo, 7, c, 16, 128, 16,
                                                 (uint16_t)published};
            replies++;
            assert(!sf_r22_offer(a & ~SF_R22_BASE, &offer) && offer.required_capabilities == a);
            assert(!strcmp(result, "accept") || !strcmp(result, "close"));
            assert(sf_r22_reply(&offer, &reply) == (strcmp(result, "accept") ? -1 : 0));
        } else {
            uint8_t b[ROOM];
            size_t n;
            assert(sscanf(line, "limits %63s %63s %llx %63s %n", name, golden, &a, result, &used) ==
                       4 &&
                   used);
            limits++;
            n = unhex(line + used, b);
            accepted += (unsigned)limits_row(name, b, n, a, result);
            if (!strcmp(name, "two-sources"))
                memcpy(plain, b, SIZE);
            if (!strcmp(name, "pointer-granted"))
                memcpy(pointer, b, SIZE);
        }
    }
    fclose(f);
    assert(offers == 25 && replies == 12 && limits == 49 && accepted == 7);
}

/* Values named by hand, so that two swapped fields cannot cancel out. */
static void fields(const uint8_t *pointer)
{
    struct sf_r22_limits v;
    assert(!sf_r22_limits_decode(pointer, SIZE, SF_R20_POINTER, &v));
    assert(v.base.header.epoch == 7 && v.base.base.grant_connection_epoch == 7 &&
           v.base.base.grant_content_epoch == 8 && v.base.base.limits_generation == 9);
    assert(v.base.hover_granted && v.base.press_granted && v.base.drag_granted &&
           v.base.drag_axis_steps == 256 && v.base.drag_max_rate_millihz == 60000);
    assert(!v.base.max_overlays && v.max_bar_sources == 2);
}

static void refusals(const uint8_t *plain, const uint8_t *pointer)
{
    const uint64_t others[] = {UINT64_C(1) << 31, UINT64_C(1) << 32, UINT64_C(1) << 33,
                               UINT64_C(1) << 35, SF_R22_BASE};
    struct sophia_sf_negotiate offer = {1, 2, 3};
    struct sophia_sf_negotiated reply = {22, 7, SF_R22_BASE | 2, 16, 128, 16, 1};
    struct sf_r22_limits good, v;
    uint8_t b[ROOM], dst[SIZE];
    uint64_t capabilities = 5;
    size_t n, m = 77, i;

    /* No other extension can be offered, served or read. */
    for (i = 0; i < sizeof(others) / sizeof(*others); i++) {
        assert(sf_r22_offer(others[i], &offer) == -4 && offer.required_capabilities == 3);
        assert(sf_r22_limits_decode(plain, SIZE, others[i], &v) == -4);
    }
    assert(!sf_r22_offer(0, &offer) && offer.minimum_revision == 22 &&
           offer.maximum_revision == 22 && offer.required_capabilities == UINT64_C(0x430040781));
    for (i = 0; i < sizeof(others) / sizeof(*others); i++)
        assert(sf_r22_select(&offer, others[i], &capabilities) == -4 && capabilities == 5);
    assert(!sf_r22_reply(&offer, &reply));
    /* A client never accepts an answer to an offer it could not have made. */
    offer.minimum_revision = 21;
    assert(sf_r22_reply(&offer, &reply) == -1);

    /* The pointer fields need the pointer selection, in both directions. */
    assert(sf_r22_limits_decode(pointer, SIZE, 0, &v) == -1);
    assert(!sf_r22_limits_decode(pointer, SIZE, SF_R20_POINTER, &good));
    memset(dst, 0xa5, sizeof(dst));
    assert(sf_r22_limits_encode(dst, SIZE, 0, &good, &m) == -1);
#define REFUSED(change)                                                                            \
    do {                                                                                           \
        v = good;                                                                                  \
        change;                                                                                    \
        assert(sf_r22_limits_encode(dst, SIZE, SF_R20_POINTER, &v, &m) == -1);                     \
        assert(m == 77 && dst[0] == 0xa5);                                                         \
    } while (0)
    REFUSED(v.max_bar_sources = 0);
    REFUSED(v.max_bar_sources = 4);
    REFUSED(v.base.max_overlays = 1; v.base.max_overlay_extent_px = 1024;
            v.base.max_overlay_bytes = 1048576; v.base.overlay_lifetime_ms = 5000);
    REFUSED(v.base.drag_granted = 0);
    REFUSED(v.base.base.max_candidate_targets = 129);
    REFUSED(v.base.base.max_popout_extent_px = 2049);
    REFUSED(v.base.base.max_panels_per_output = 0);
    REFUSED(v.base.base.max_panels_per_output = 2);
    REFUSED(v.base.header.epoch = 0);
    REFUSED(v.base.header.epoch = 6);
#undef REFUSED

    /* Every length but the right one, with and without a matching length field. */
    for (n = 0; n <= ROOM; n++) {
        if (n == SIZE)
            continue;
        memset(b, 0, sizeof(b));
        memcpy(b, plain, SIZE);
        assert(sf_r22_limits_decode(b, n, 0, &v) == -1);
        sf_put(b, n, 4);
        assert(sf_r22_limits_decode(b, n, 0, &v) == -1);
        assert(sf_r22_limits_decode(b, SIZE, 0, &v) == -1);
    }
    /* After the revision 19 body only the two source fields are ever nonzero. */
    for (i = SOPHIA_SF_HEADER_BYTES + 264; i < SIZE; i++) {
        memcpy(b, plain, SIZE);
        b[i] ^= 0x40;
        assert(sf_r22_limits_decode(b, SIZE, 0, &v) == -1);
    }
    assert(sf_r22_limits_decode(NULL, SIZE, 0, &v) == -4);
    assert(sf_r22_limits_decode(plain, SIZE, 0, NULL) == -4);
    assert(sf_r22_limits_encode(NULL, SIZE, 0, &good, &m) == -4);
    assert(sf_r22_limits_encode(dst, SIZE, 0, NULL, &m) == -4);
    assert(sf_r22_limits_encode(dst, SIZE, 0, &good, NULL) == -4);
    assert(sf_r22_offer(0, NULL) == -4 && sf_r22_select(NULL, 0, &capabilities) == -4);
    assert(sf_r22_select(&offer, 0, NULL) == -4 && sf_r22_reply(&offer, NULL) == -4);
    /* The ordinary panel still offers revision 19. */
    assert(sophia_panel_hello().minimum_revision == 19 &&
           sophia_panel_hello().maximum_revision == 19);
}

int main(void)
{
    uint8_t plain[SIZE], pointer[SIZE];
    table(plain, pointer);
    fields(pointer);
    refusals(plain, pointer);
    return 0;
}
