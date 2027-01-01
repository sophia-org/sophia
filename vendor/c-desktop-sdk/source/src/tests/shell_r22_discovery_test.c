/* Draft SP2D against bytes written from the layout, not by this codec. */
#include "../r22/discovery.c"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

enum { ROOM = SF_R22_DISCOVERY_BYTES + 128 };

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

/* Finds one row, or with a NULL name the row numbered `at`. */
static size_t fixture(const char *wanted, unsigned at, uint8_t *b, char *name, int *overlay,
                      int *accept)
{
    static char line[1200];
    char result[16];
    unsigned row = 0;
    int used;
    FILE *f = fopen("src/tests/shell_r22_discovery.tsv", "r");
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        if (line[0] == '#')
            continue;
        assert(sscanf(line, "%63s %*s %d %15s %n", name, overlay, result, &used) == 3);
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
    uint8_t b[ROOM];
    struct sf_r22_discovery v, before;
    char name[64];
    unsigned at, accepted = 0;
    size_t n, i;
    int overlay, accept;
    for (at = 0; (n = fixture(NULL, at, b, name, &overlay, &accept)); at++) {
        memset(&v, 0xa5, sizeof(v));
        before = v;
        if (sf_r22_discovery_decode(b, n, overlay, &v) != (accept ? 0 : -1)) {
            fprintf(stderr, "discovery %s\n", name);
            abort();
        }
        if (!accept) {
            assert(!memcmp(&v, &before, sizeof(v)));
            continue;
        }
        accepted++;
        for (i = 0; i < n; i++)
            assert(sf_r22_discovery_decode(b, i, overlay, &before) == -1);
    }
    assert(at == 98 && accepted == 18);
}

/* Values named by hand, so that two swapped fields cannot cancel out. */
static void fields(void)
{
    static const struct sf_r22_discovery want = {
        41, 42, 43, 5,
        {{0x61, 1, 0xa1, 3, 1920, 24, 11, 1, SF_R22_BAR},
         {0x62, 2, 0xb2, 4, 2560, 52, 12, 2, SF_R22_BAR},
         {0x63, 1, 0xc3, 5, 1280, 26, 13, 3, SF_R22_BAR},
         {0x71, 7, 0xb2, 4, 340, 220, 12, 2, SF_R22_POPOUT},
         {0x81, 7, 0xa1, 3, 512, 128, 11, 1, SF_R22_OVERLAY}}};
    struct sf_r22_discovery v;
    uint8_t b[ROOM];
    char name[64];
    size_t n;
    int overlay, accept;
    n = fixture("full", 0, b, name, &overlay, &accept);
    assert(n == 360 && overlay && accept);
    assert(!sf_r22_discovery_decode(b, n, 1, &v) && !memcmp(&v, &want, sizeof(v)));

    /* The same record without the extension. */
    assert(sf_r22_discovery_decode(b, n, 0, &v) == -1);
    assert(sf_r22_discovery_decode(b, n, 2, &v) == -4);
    assert(sf_r22_discovery_decode(NULL, n, 1, &v) == -4);
    assert(sf_r22_discovery_decode(b, n, 1, NULL) == -4);
}

int main(void)
{
    table();
    fields();
    puts("revision 22 discovery: 98 rows passed");
    return 0;
}
