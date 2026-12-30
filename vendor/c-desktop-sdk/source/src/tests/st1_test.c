#include "st1/producer.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

/* Literal little-endian vectors independent of the encoder. */
static const uint8_t discovery[88] = {
    'S','T','1','D',88, [8]=41, [16]=41, [24]=41, [32]=1, [40]=1,
    [48]=1, [56]=1, [64]=1, [72]=0x80,7, [80]=24
};
static const uint8_t offer[128] = {
    'S','T','1','O',128, [8]=41, [16]=41, [24]=41, [32]=1, [40]=1, [48]=1,
    [56]=1, [64]=1, [72]=1, [80]=1, [88]=1, [96]=0x80,7, [100]=24,
    [104]=0,30, [108]=1, [120]=0x80,7, [124]=24
};
static const uint8_t request[96] = {
    'S','T','1','Q',96, [8]=41, [16]=41, [24]=41, [32]=9, [40]=1, [48]=1,
    [56]=1, [72]=0x80,7, [76]=24, [80]=0,0xd0,2
};
static const uint8_t release[96] = {
    'S','T','1','R',96, [8]=41, [16]=41, [24]=41, [32]=11, [40]=1, [48]=1, [56]=1
};
static const struct sophia_sf_resource_status accepted = {1,41,41,1,1,2,0,0,184320};
static const struct sophia_sf_resource_released returned = {1000003,41,41,1,1,0};

#include "panel_vector.h"

static void terminal(struct st1 p)
{
    uint8_t buf[128];
    assert(p.phase == FAILED);
    assert(st1_offer(&p, buf) && st1_control(&p, release, sizeof release, 11));
    assert(st1_retired(&p) && st1_return(&p, &returned));
    assert(p.phase == FAILED);
}

static const struct sophia_sf_negotiated welcome = {
    .connection_epoch = 41, .selected_revision = 18, .capabilities = 0x08000783
};

static void negotiation(void)
{
    const struct st1 initial = {.epoch = 41};
    struct st1 bad = initial;
    struct sophia_sf_negotiated w = welcome;
    unsigned i;

    assert(st1_hello(&initial).minimum_revision == 18 && st1_hello(&initial).maximum_revision == 18);
    assert(st1_hello(&initial).required_capabilities == UINT64_C(0x08000781));
    assert(st1_discover(&bad, discovery, sizeof discovery));
    terminal(bad);
    bad = initial;
    w.selected_revision = 16;
    w.capabilities = 0x02000783;
    assert(st1_welcome(&bad, &w));
    assert(st1_welcome(&bad, &welcome)); /* No fallback after a refusal. */
    terminal(bad);
    bad = initial;
    w.selected_revision = 18;
    assert(st1_welcome(&bad, &w));
    bad = initial;
    w = welcome;
    w.selected_revision = 16;
    assert(st1_welcome(&bad, &w));
    bad = initial;
    w = welcome;
    w.connection_epoch++;
    assert(st1_welcome(&bad, &w));
    /* Reject every missing or extra capability, including SFT. */
    for (i = 0; i < 64; i++) {
        bad = initial;
        w = welcome;
        w.capabilities ^= UINT64_C(1) << i;
        assert(st1_welcome(&bad, &w));
        terminal(bad);
    }
}

int main(void)
{
    uint8_t buf[128];
    struct st1 p = {.epoch = 41}, bad;
    struct sophia_sf_resource_status status;
    struct sophia_sf_resource_released r;
    size_t i;

    FILE *file = fopen("spec/golden/sophia-shell-transfer-v1.tsv", "rb");
    assert(file);
    vector(file, discovery, sizeof discovery);
    vector(file, offer, sizeof offer);
    vector(file, request, sizeof request);
    vector(file, release, sizeof release);
    assert(fgetc(file) == EOF && !ferror(file));
    assert(!fclose(file));
    negotiation();
    assert(!st1_welcome(&p, &welcome));
    bad = p;
    memcpy(buf, discovery, sizeof discovery);
    memcpy(buf, "PT3D", 4);
    assert(st1_discover(&bad, buf, sizeof discovery));
    terminal(bad);
    for (i = 0; i < sizeof discovery; i++) {
        bad = p;
        memcpy(buf, discovery, sizeof discovery);
        buf[i] ^= 1;
        assert(st1_discover(&bad, buf, sizeof discovery));
        terminal(bad);
    }
    assert(!st1_discover(&p, discovery, sizeof discovery));
    assert(!st1_offer(&p, buf) && !memcmp(buf, offer, sizeof offer));
    assert(memcmp(buf, "PT3O", 4));
    bad = p;
    memcpy(buf, request, sizeof request);
    memcpy(buf, "PT3Q", 4);
    assert(st1_control(&bad, buf, sizeof request, 9));
    terminal(bad);
    for (i = 0; i < sizeof request; i++) {
        bad = p;
        memcpy(buf, request, sizeof request);
        buf[i] ^= 1;
        assert(st1_control(&bad, buf, sizeof request, 9));
        terminal(bad);
    }
    bad = p;
    memcpy(buf, request, sizeof request);
    memset(buf + 64, 0xff, 4); /* x + width would wrap. */
    assert(st1_control(&bad, buf, sizeof request, 9));
    terminal(bad);
    bad = p;
    assert(st1_control(&bad, request, sizeof request - 1, 9));
    terminal(bad);
    bad = p;
    status = accepted;
    status.status = 4;
    status.reason = 11;
    status.admitted_bytes = 0;
    assert(st1_status(&bad, &status)); /* cancelled before request */
    terminal(bad);

    assert(!st1_control(&p, request, sizeof request, 9));
    bad = p;
    st1_cancel(&bad);
    assert(st1_sent(&bad, ST1_BYTES));
    terminal(bad);
    bad = p;
    assert(st1_sent(&bad, ST1_BYTES - 1));
    terminal(bad);
    assert(!st1_sent(&p, ST1_BYTES));
    bad = p;
    assert(st1_control(&bad, release, sizeof release, 11)); /* release before status */
    terminal(bad);
    bad = p;
    status.status = 3; /* issued transfer failed, no retirement */
    status.reason = 5; /* incomplete */
    assert(st1_status(&bad, &status));
    terminal(bad);
    bad = p;
    status = accepted;
    status.grant_content_epoch++;
    assert(st1_status(&bad, &status));
    terminal(bad);

    assert(!st1_status(&p, &accepted));
    bad = p;
    memcpy(buf, release, sizeof release);
    memcpy(buf, "PT3R", 4);
    assert(st1_control(&bad, buf, sizeof release, 11));
    terminal(bad);
    for (i = 0; i < sizeof release; i++) {
        bad = p;
        memcpy(buf, release, sizeof release);
        buf[i] ^= 1;
        assert(st1_control(&bad, buf, sizeof release, 11));
        terminal(bad);
    }
    assert(!st1_control(&p, release, sizeof release, 11));
    bad = p;
    assert(st1_return(&bad, &returned)); /* producer release is not retirement */
    terminal(bad);
    assert(!st1_retired(&p));
    assert(!st1_offer(&p, buf) && buf[32] == 2 && buf[40] == 2);
    bad = p;
    r = returned;
    r.transaction++;
    assert(st1_return(&bad, &r));
    terminal(bad);
    assert(!st1_return(&p, &returned) && p.returned == 1 && p.phase == REQUEST);
    assert(st1_return(&p, &returned)); /* duplicate */
    terminal(p);
    return 0;
}
