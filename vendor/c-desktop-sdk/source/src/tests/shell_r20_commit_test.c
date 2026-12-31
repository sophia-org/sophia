/* FrameCommit at draft shell revision 20: the rows of the pinned scene table
 * that have no overlay, then refusals the table does not list. */
#include "../shell_files/internal.h"
#include "../shell_files/r20.h"
#include "../sophia_shell_panel.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

enum { H = SOPHIA_SF_HEADER_BYTES, MAX = SOPHIA_SFT_MAX_BYTES, ROW = SF_R20_TARGET_BYTES };

static struct sf_r20_limits limits(unsigned targets, int pointer)
{
    struct sf_r20_limits v;
    memset(&v, 0, sizeof(v));
    v.base.max_candidate_targets = targets;
    v.hover_granted = v.press_granted = v.drag_granted = (uint16_t)pointer;
    return v;
}

static struct sophia_sft_record scene(uint16_t surfaces, int retire)
{
    struct sophia_sft_record r;
    struct sophia_sf_candidate *c = &r.value.commit.candidate;
    uint16_t i;
    memset(&r, 0, sizeof(r));
    r.header.kind = SOPHIA_SFT_COMMIT;
    r.header.epoch = 41;
    r.header.submission = 9;
    c->transaction = 10;
    c->grant_connection_epoch = 41;
    c->grant_content_epoch = 42;
    c->candidate_generation = 1;
    c->output_id = 8;
    c->output_generation = 3;
    c->facts_generation = 5;
    c->pacing_permit = 1;
    c->interaction_generation = 1;
    c->surface_count = c->placement_count = surfaces;
    for (i = 0; i < surfaces; i++) {
        struct sophia_sf_content_surface *s = &c->surfaces[i];
        s->allocation_id = i + 1u;
        s->allocation_generation = i + 4u;
        s->scale_generation = 1;
        s->role = i + 1;
        s->edge = 1;
        s->parent_surface_index = i ? 0 : UINT16_MAX;
        if (i)
            s->anchor_width = s->anchor_height = 24;
        c->placements[i].resource_id = i + 6u;
        c->placements[i].resource_generation = 1;
        c->placements[i].surface_index = i;
    }
    if (retire) {
        r.value.commit.has_retire = 1;
        r.value.commit.retire = (struct sophia_sft_retire){2, 5, 3};
    }
    return r;
}

/* Spread over the surfaces. With `pointer`, every allowed flag set in turn. */
static void fill(struct sf_r20_target *t, size_t n, uint16_t surfaces, int pointer)
{
    static const uint32_t sets[] = {0, 1, 2, 3, 6, 15, 19, 50};
    size_t i;
    for (i = 0; i < n; i++) {
        t[i].target = (struct sophia_sf_content_target){
            (uint16_t)(i % surfaces), 1, i + 1, 2, i + 100, (int32_t)i, 3, 4, 5};
        t[i].flags = pointer ? sets[i % 8] : 0;
    }
}

/* The Rust SDK's test expects the same number for the same scene. */
static uint64_t fnv(const uint8_t *b, size_t n)
{
    uint64_t h = UINT64_C(0xcbf29ce484222325);
    while (n--)
        h = (h ^ *b++) * UINT64_C(0x100000001b3);
    return h;
}

static void scene_table(void)
{
    FILE *f = fopen("spec/golden/sophia-shell-r20-scene.tsv", "r");
    char line[256], name[64], extensions[16], result[16];
    unsigned revision, most, surfaces, placements, count, scene_bytes, rows = 0;
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        struct sf_r20_target targets[129], out[SF_R20_MAX_TARGETS];
        struct sophia_sft_record r, got;
        struct sf_r20_limits v, room;
        uint8_t b[MAX], c[MAX];
        size_t n, m = 0;
        int expected, pointer;
        if (line[0] == '#')
            continue;
        assert(sscanf(line, "%63s %u %15s %u %u %u %u %u %15s", name, &revision, extensions, &most,
                      &surfaces, &placements, &count, &scene_bytes, result) == 9);
        if (surfaces == 3) /* an overlay */
            continue;
        rows++;
        assert(surfaces == placements && count <= 129);
        pointer = !strcmp(extensions, "0x40000000");
        v = limits(most, pointer);
        room = limits(128, pointer);
        expected = !strcmp(result, "accept")        ? 0
                   : !strcmp(result, "over-limits") ? SF_R20_OVER_LIMITS
                                                    : -1;
        fill(targets, count, (uint16_t)surfaces, pointer);
        r = scene((uint16_t)surfaces, 0);
        if (revision == 19) {
            /* The revision 19 codec stops at 64. */
            assert(!sf_r20_commit_encode(b, MAX, &room, &r, targets, count, &n));
            assert(sophia_panel_decode(SOPHIA_PANEL_WELCOME, b, n, &got) == expected);
            continue;
        }
        if (sf_r20_commit_encode(b, MAX, &v, &r, targets, count, &n) != expected) {
            fprintf(stderr, "scene row %s\n", name);
            abort();
        }
        if (count > 128) {
            /* One row more than the most, put in by hand. */
            assert(!sf_r20_commit_encode(b, MAX, &room, &r, targets, 128, &n));
            memcpy(b + n, b + n - ROW, ROW);
            n += ROW;
            sf_put(b, n, 4);
            sf_put(b + H + 8, scene_bytes, 4);
            sf_put(b + H + 16 + 68, count, 2);
        } else {
            assert(!sf_r20_commit_encode(b, MAX, &room, &r, targets, count, &n));
        }
        assert(sf_get(b + H + 8, 4) == scene_bytes && n == H + 16 + scene_bytes);
        assert(sf_r20_commit_decode(b, n, &v, &got, out, &m) == expected);
        if (expected)
            continue;
        assert(m == count && !memcmp(&got, &r, sizeof(r)));
        assert(!sf_r20_commit_encode(c, MAX, &v, &got, out, m, &m) && m == n);
        assert(!memcmp(b, c, n));
    }
    fclose(f);
    assert(rows == 8);
}

static void refusals(void)
{
    static struct sf_r20_target targets[SF_R20_MAX_TARGETS], out[SF_R20_MAX_TARGETS];
    const struct sf_r20_limits granted = limits(128, 1), denied = limits(128, 0);
    struct sophia_sft_record r = scene(2, 1), got;
    uint8_t b[MAX], c[MAX];
    size_t n, m = 77, i;
    const size_t rows = H + 16 + 72 + 2 * 96;
    fill(targets, 128, 2, 1);
    assert(!sf_r20_commit_encode(b, MAX, &granted, &r, targets, 128, &n) && n == 6480);
    assert(fnv(b, n) == UINT64_C(0xc38d27f9f4e49865));
    assert(!sf_r20_commit_decode(b, n, &granted, &got, out, &m) && m == 128);
    /* The predecessor stays behind the targets. */
    assert(got.value.commit.has_retire && got.value.commit.retire.resource_id == 5);
    assert(out[7].flags == 50 && out[7].target.target_id == 8);
    assert(sf_r20_commit_encode(b, n - 1, &granted, &r, targets, 128, &m) == -4);
    /* A flag whose permission is denied, one that no revision knows, and a
     * target on a surface that the scene does not have. */
    m = 77;
    assert(sf_r20_commit_encode(c, MAX, &denied, &r, targets, 128, &m) == -1);
    assert(sf_r20_commit_decode(b, n, &denied, &got, out, &m) == -1);
    memcpy(c, b, n);
    c[rows + 127 * ROW + 44] = 64;
    assert(sf_r20_commit_decode(c, n, &granted, &got, out, &m) == -1);
    memcpy(c, b, n);
    c[rows] = 2;
    assert(sf_r20_commit_decode(c, n, &granted, &got, out, &m) == -1);
    targets[0].target.surface_index = 2;
    assert(sf_r20_commit_encode(c, MAX, &granted, &r, targets, 128, &m) == -1);
    targets[0].target.surface_index = 0;
    /* Counts and sizes that do not agree. */
    static const struct {
        unsigned at, value;
    } wrong[] = {{0, 6479}, {8 + H, 6407}, {80 + H, 1}, {80 + H, 3}, {82 + H, 1}, {84 + H, 127},
                 {84 + H, 129}, {12 + H, 0}, {12 + H, 3}};
    for (i = 0; i < sizeof(wrong) / sizeof(*wrong); i++) {
        memcpy(c, b, n);
        sf_put(c + wrong[i].at, wrong[i].value, 2);
        assert(sf_r20_commit_decode(c, n, &granted, &got, out, &m) == -1);
    }
    for (i = 0; i < n; i++) {
        memcpy(c, b, i);
        if (i >= 4)
            sf_put(c, i, 4);
        assert(sf_r20_commit_decode(c, i, &granted, &got, out, &m) == -1);
    }
    assert(m == 77);
    /* The record holds no targets of its own, and the old rules still apply. */
    r = scene(1, 0);
    r.value.commit.candidate.target_count = 1;
    r.value.commit.candidate.targets[0] = targets[0].target;
    assert(sf_r20_commit_encode(c, MAX, &granted, &r, targets, 1, &m) == -1);
    r = scene(2, 0);
    r.value.commit.candidate.surfaces[1].edge = 2;
    assert(sf_r20_commit_encode(c, MAX, &granted, &r, targets, 1, &m) == -1);
    /* With no flags, 64 targets are the bytes of revision 19. */
    r = scene(2, 1);
    fill(targets, 64, 2, 0);
    assert(!sf_r20_commit_encode(b, MAX, &denied, &r, targets, 64, &n));
    r.value.commit.candidate.target_count = 64;
    for (i = 0; i < 64; i++)
        r.value.commit.candidate.targets[i] = targets[i].target;
    assert(!sophia_panel_encode(SOPHIA_PANEL_WELCOME, &r, c, MAX, &m) && m == n);
    assert(!memcmp(b, c, n));
    r = scene(1, 0);
    assert(!sf_r20_commit_encode(b, MAX, &denied, &r, NULL, 0, &n));
    assert(!sf_r20_commit_decode(b, n, &denied, &got, out, &m) && !m);
}

int main(void)
{
    scene_table();
    refusals();
    puts("shell revision 20 commit: 8 scene rows, refusals: ok");
    return 0;
}
