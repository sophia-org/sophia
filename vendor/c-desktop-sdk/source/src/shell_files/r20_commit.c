/* FrameCommit at draft shell revision 20: up to 128 targets, with their flags.
 * The rows are spliced into a revision 19 panel record that has none. */
#include "../sophia_shell_panel.h"
#include "internal.h"
#include "r20.h"

#define SCENE_BYTES_AT (SOPHIA_SF_HEADER_BYTES + 8u)
#define SCENE_AT (SOPHIA_SF_HEADER_BYTES + 16u)
#define SURFACES_AT (SCENE_AT + 64u)
#define PLACEMENTS_AT (SCENE_AT + 66u)
#define TARGETS_AT (SCENE_AT + 68u)
#define ROWS_AT (SCENE_AT + 72u)
/* Two surfaces with a placement each, and a predecessor. */
enum { OLD = ROWS_AT + 2 * 96 + 24, ROW = SF_R20_TARGET_BYTES };

int sf_r20_commit_encode(void *dst, size_t capacity, const struct sf_r20_limits *limits,
                         const struct sophia_sft_record *commit,
                         const struct sf_r20_target *targets, size_t count, size_t *written)
{
    uint8_t old[OLD], rows[SF_R20_MAX_TARGETS * ROW], *b = dst;
    size_t n, i, at, surfaces, size;
    if (!dst || !limits || !commit || (count && !targets) || !written)
        return -4;
    if (count > SF_R20_MAX_TARGETS || commit->header.kind != SOPHIA_SFT_COMMIT ||
        commit->value.commit.candidate.target_count)
        return -1;
    if (count > limits->base.max_candidate_targets)
        return SF_R20_OVER_LIMITS;
    if (sophia_panel_encode(SOPHIA_PANEL_WELCOME, commit, old, sizeof(old), &n))
        return -1;
    surfaces = commit->value.commit.candidate.surface_count;
    for (i = 0; i < count; i++)
        if (targets[i].target.surface_index >= surfaces ||
            sf_r20_target_encode(rows + i * ROW, limits, &targets[i].target, targets[i].flags))
            return -1;
    size = n + count * ROW;
    if (capacity < size)
        return -4;
    at = ROWS_AT + surfaces * 96;
    memcpy(b, old, at);
    memcpy(b + at, rows, count * ROW);
    memcpy(b + at + count * ROW, old + at, n - at);
    sf_put(b, size, 4);
    sf_put(b + SCENE_BYTES_AT, at - SCENE_AT + count * ROW, 4);
    sf_put(b + TARGETS_AT, count, 2);
    *written = size;
    return 0;
}

int sf_r20_commit_decode(const void *src, size_t bytes, const struct sf_r20_limits *limits,
                         struct sophia_sft_record *commit, struct sf_r20_target *targets,
                         size_t *count)
{
    const uint8_t *b = src;
    uint8_t old[OLD];
    struct sf_r20_target rows[SF_R20_MAX_TARGETS];
    struct sophia_sft_record r;
    size_t i, n, at, surfaces, total;
    if (!src || !limits || !commit || !targets || !count)
        return -4;
    if (bytes < ROWS_AT || sf_get(b, 4) != bytes)
        return -1;
    surfaces = (size_t)sf_get(b + SURFACES_AT, 2);
    n = (size_t)sf_get(b + TARGETS_AT, 2);
    if (surfaces < 1 || surfaces > 2 || sf_get(b + PLACEMENTS_AT, 2) != surfaces ||
        n > SF_R20_MAX_TARGETS)
        return -1;
    at = ROWS_AT + surfaces * 96;
    total = n * ROW;
    if (bytes < at + total || bytes - total > sizeof(old) ||
        sf_get(b + SCENE_BYTES_AT, 4) != at - SCENE_AT + total)
        return -1;
    memcpy(old, b, at);
    memcpy(old + at, b + at + total, bytes - at - total);
    sf_put(old, bytes - total, 4);
    sf_put(old + SCENE_BYTES_AT, at - SCENE_AT, 4);
    sf_put(old + TARGETS_AT, 0, 2);
    if (sophia_panel_decode(SOPHIA_PANEL_WELCOME, old, bytes - total, &r))
        return -1;
    if (n > limits->base.max_candidate_targets)
        return SF_R20_OVER_LIMITS;
    for (i = 0; i < n; i++)
        if (sf_r20_target_decode(b + at + i * ROW, limits, &rows[i].target, &rows[i].flags) ||
            rows[i].target.surface_index >= surfaces)
            return -1;
    *commit = r;
    if (n)
        memcpy(targets, rows, n * sizeof(*rows));
    *count = n;
    return 0;
}
