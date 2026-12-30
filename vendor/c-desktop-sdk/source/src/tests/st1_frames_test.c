#include "st1/producer.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void layouts(void)
{
    FILE *file = fopen("spec/golden/sophia-shell-transfer-frames-v1.tsv", "r");
    char line[1024], verdict[8], hex[961];
    unsigned kind, allowed = 0, refused = 0;
    assert(file && fgets(line, sizeof line, file) && line[0] == '#');
    while (fgets(line, sizeof line, file)) {
        struct sophia_sf_record r;
        uint8_t bytes[480];
        size_t i, n;
        assert(sscanf(line, "%7s %*s %u %960s", verdict, &kind, hex) == 3);
        n = strlen(hex) / 2;
        assert(strlen(hex) == 2*n);
        for (i = 0; i < n; i++)
            assert(sscanf(hex + 2*i, "%2hhx", &bytes[i]) == 1);
        assert(!sophia_sf_decode_revision(bytes, n, SOPHIA_SFT_REVISION, &r));
        assert(r.header.kind == kind);
        if (st1_frame_layout(&r)) {
            assert(!strcmp(verdict, "allow"));
            allowed++;
        } else {
            assert(!strcmp(verdict, "refuse") && r.value.frame.commit.has_image);
            refused++;
        }
    }
    assert(feof(file) && !ferror(file) && !fclose(file));
    assert(allowed == 4 && refused == 2);
}

static void selection(void)
{
    const struct st1 initial = {.epoch = 41, .mode = ST1_FRAMES};
    struct sophia_sf_negotiated w = { .connection_epoch = 41, .selected_revision = 18,
                                      .capabilities = 0x08040783 };
    struct st1 p = initial;
    unsigned i;
    assert(st1_hello(&p).required_capabilities == 0x08040781);
    assert(!st1_welcome(&p, &w));
    for (i = 0; i < 64; ++i) {
        struct sophia_sf_negotiated bad = w;
        bad.capabilities ^= UINT64_C(1) << i;
        p = initial;
        assert(st1_welcome(&p, &bad) && st1_welcome(&p, &w));
    }
    p = initial;
    w.selected_revision = 13;
    assert(st1_welcome(&p, &w));
}

static struct sophia_sf_record request(struct st1 *p, uint16_t kind, uint64_t id, size_t size)
{
    uint8_t b[240];
    size_t n;
    struct sophia_sf_record r, decoded;
    assert(!st1_frame_request(p, &r) && st1_frame_layout(&r));
    assert(st1_frame_request(p, &decoded)); /* One outstanding request. */
    assert(!sophia_sf_encode_revision(b, sizeof b, SOPHIA_SFT_REVISION, &r, &n) && n == size);
    assert(!sophia_sf_decode_revision(b, n, SOPHIA_SFT_REVISION, &decoded));
    assert(decoded.header.submission == id && decoded.header.kind == kind);
    return decoded;
}

static void reject(struct st1 p, const struct sophia_sf_record *event)
{
    assert(st1_frame_event(&p, event) && p.phase == FAILED);
}

static const struct sophia_sf_resource_released predecessor = {1000006,41,41,1,1,0};

static void commit(struct st1 *p, uint64_t n)
{
    struct sophia_sf_record r = request(p, SOPHIA_SFT_COMMIT, 3+n, n == 1 ? 216 : 240);
    const struct sophia_sft_commit *v = &r.value.frame.commit;
    struct sophia_sf_record e = {0};
    struct sophia_sft_outcome *o = &e.value.frame.outcome;
    struct st1 bad;
    assert(v->candidate.transaction == 1000003+n && v->candidate.candidate_generation == n);
    assert(v->candidate.pacing_permit == 1 && v->candidate.placements[0].resource_id == n);
    assert(!v->has_image && v->has_retire == (n == 2));
    if (n == 2)
        assert(v->retire.transaction == 1000006 && v->retire.resource_id == 1 &&
               v->retire.resource_generation == 1);
    e.header.epoch = 41;
    e.header.kind = SOPHIA_SFT_REFUSED;
    reject(*p, &e);
    e.header.kind = SOPHIA_SFT_OUTCOME;
    o->stream_id = o->facts_generation = o->allocation_id = o->allocation_generation = 1;
    o->candidate = (struct sophia_sf_candidate_outcome){1000003+n,41,41,n,1,1,1,0,0,20,30};
    o->stream_id++;
    reject(*p, &e);
    o->stream_id--;
    o->credit_expires_msec = 100;
    reject(*p, &e);
    o->credit_expires_msec = 0;
    assert(!st1_frame_event(p, &e));
    reject(*p, &e);
    bad = *p;
    assert(st1_return(&bad, &predecessor)); /* Before terminal. */
    o->candidate.kind = 2;
    o->candidate.presentation_epoch = 40+n;
    reject(*p, &e); /* Each Presented must renew credit through explicit Close. */
    o->credit_expires_msec = 100;
    o->candidate.transaction++;
    reject(*p, &e);
    o->candidate.transaction--;
    assert(!st1_frame_event(p, &e));
    reject(*p, &e);
}

int main(void)
{
    struct st1 p = {.epoch = 41, .mode = ST1_FRAMES, .phase = RELEASE, .frame = 1}, other;
    struct sophia_sf_record r;
    uint8_t release[96] = {'S','T','1','R',96,[8]=41,[16]=41,[24]=41,[32]=11,
                           [40]=1,[48]=1,[56]=1};
    uint8_t second[96] = {'S','T','1','Q',96,[8]=41,[16]=41,[24]=41,[32]=18,
                          [40]=2,[48]=2,[56]=1,[72]=0x80,7,[76]=24,[80]=0,0xd0,2};
    const struct sophia_sf_resource_status status = {2,41,41,2,1,2,0,0,184320};
    uint8_t offer[128];
    struct sophia_sf_resource_released wrong = predecessor;
    layouts();
    selection();
    assert(!st1_control(&p, release, sizeof release, 11));
    r = request(&p, SOPHIA_SFT_OPEN, 3, 104);
    assert(r.value.frame.stream.transaction == 1000003);
    r.header.kind = SOPHIA_SFT_OPENED;
    reject(p, &r);
    r.value.frame.stream.ttl_ms = 250;
    r.value.frame.stream.key.content_epoch++;
    reject(p, &r);
    r.value.frame.stream.key.content_epoch--;
    assert(!st1_frame_event(&p, &r));
    commit(&p, 1);
    assert(!st1_offer(&p, offer) && p.frame == 2);
    assert(!st1_control(&p, second, sizeof second, 18));
    assert(!st1_sent(&p, ST1_BYTES) && !st1_status(&p, &status));
    release[40] = release[48] = 2;
    release[32] = 20;
    assert(!st1_control(&p, release, sizeof release, 20));
    commit(&p, 2);
    r = request(&p, SOPHIA_SFT_CLOSE, 6, 104);
    assert(r.value.frame.stream.transaction == 1000007);
    r.header.kind = SOPHIA_SFT_CLOSED;
    r.value.frame.stream.reason = 11;
    other = p;
    assert(!st1_return(&other, &predecessor) && !st1_frame_event(&other, &r));
    assert(st1_return(&other, &predecessor));
    assert(!st1_frame_event(&p, &r));
    other = p;
    wrong.transaction++;
    assert(st1_return(&other, &wrong));
    assert(!st1_return(&p, &predecessor) && p.phase == CLOSED && p.returned == 1);
    assert(st1_return(&p, &predecessor));
    puts("ST1 frames: 6 layout vectors, exact selection, two outcomes per frame, retirement OK");
    return 0;
}
