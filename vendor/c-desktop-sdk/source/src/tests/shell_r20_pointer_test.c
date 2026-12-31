/* TARGET_POINTER of draft shell revision 20: every field of the pinned layout,
 * the target flags of every row of the pinned pointer table, and what a client
 * keeps. */
#include "../shell_files/internal.h"
#include "../shell_files/r20.h"
#include "shell_files_vectors.h"
#include <assert.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

enum { H = SOPHIA_SF_HEADER_BYTES, SIZE = SF_R20_POINTER_MAX_BYTES, FIELDS = 78 };

/* From spec/sophia-shell-r20.kdl: a valid value, then values that are not. */
static const struct {
    unsigned kind, at, size;
    int64_t value, wrong[2];
} fields[FIELDS] = {
    {60, 0, 8, 3, {0, 0}}, /* PointerHover.transaction */
    {60, 8, 8, 7, {0, 0}}, /* PointerHover.grant_connection_epoch */
    {60, 16, 8, 8, {0, 0}}, /* PointerHover.grant_content_epoch */
    {60, 24, 8, 11, {0, 0}}, /* PointerHover.output_id */
    {60, 32, 8, 12, {0, 0}}, /* PointerHover.output_generation */
    {60, 40, 8, 13, {0, 0}}, /* PointerHover.candidate_generation */
    {60, 48, 8, 14, {0, 0}}, /* PointerHover.presentation_epoch */
    {60, 56, 8, 15, {0, 0}}, /* PointerHover.interaction_generation */
    {60, 64, 8, 16, {0, 0}}, /* PointerHover.allocation_id */
    {60, 72, 8, 17, {0, 0}}, /* PointerHover.allocation_generation */
    {60, 80, 8, 18, {0, 0}}, /* PointerHover.target_id */
    {60, 88, 8, 19, {0, 0}}, /* PointerHover.target_generation */
    {60, 96, 8, 20, {0, 0}}, /* PointerHover.action_id */
    {60, 104, 8, 21, {0, 0}}, /* PointerHover.event_id */
    {60, 112, 2, 1, {0, 3}}, /* PointerHover.state */
    {60, 114, 2, 0, {9, 9}}, /* PointerHover.reason */
    {60, 116, 4, 0, {1, 1}}, /* PointerHover.reserved */
    {60, 120, 8, 22, {0, 0}}, /* PointerHover.sequence */
    {61, 0, 8, 3, {0, 0}}, /* PointerPress.transaction */
    {61, 8, 8, 7, {0, 0}}, /* PointerPress.grant_connection_epoch */
    {61, 16, 8, 8, {0, 0}}, /* PointerPress.grant_content_epoch */
    {61, 24, 8, 11, {0, 0}}, /* PointerPress.output_id */
    {61, 32, 8, 12, {0, 0}}, /* PointerPress.output_generation */
    {61, 40, 8, 13, {0, 0}}, /* PointerPress.candidate_generation */
    {61, 48, 8, 14, {0, 0}}, /* PointerPress.presentation_epoch */
    {61, 56, 8, 15, {0, 0}}, /* PointerPress.interaction_generation */
    {61, 64, 8, 16, {0, 0}}, /* PointerPress.allocation_id */
    {61, 72, 8, 17, {0, 0}}, /* PointerPress.allocation_generation */
    {61, 80, 8, 18, {0, 0}}, /* PointerPress.target_id */
    {61, 88, 8, 19, {0, 0}}, /* PointerPress.target_generation */
    {61, 96, 8, 20, {0, 0}}, /* PointerPress.action_id */
    {61, 104, 8, 21, {0, 0}}, /* PointerPress.event_id */
    {61, 112, 8, 23, {0, 0}}, /* PointerPress.press_id */
    {61, 120, 8, 0, {1, 1}}, /* PointerPress.reserved */
    {62, 0, 8, 3, {0, 0}}, /* PointerPressEnd.transaction */
    {62, 8, 8, 7, {0, 0}}, /* PointerPressEnd.grant_connection_epoch */
    {62, 16, 8, 8, {0, 0}}, /* PointerPressEnd.grant_content_epoch */
    {62, 24, 8, 21, {0, 0}}, /* PointerPressEnd.event_id */
    {62, 32, 8, 23, {0, 0}}, /* PointerPressEnd.press_id */
    {62, 40, 2, 3, {0, 4}}, /* PointerPressEnd.outcome */
    {62, 42, 2, 6, {9, 9}}, /* PointerPressEnd.reason */
    {62, 44, 4, 0, {1, 1}}, /* PointerPressEnd.reserved */
    {63, 0, 8, 3, {0, 0}}, /* PointerDrag.transaction */
    {63, 8, 8, 7, {0, 0}}, /* PointerDrag.grant_connection_epoch */
    {63, 16, 8, 8, {0, 0}}, /* PointerDrag.grant_content_epoch */
    {63, 24, 8, 21, {0, 0}}, /* PointerDrag.event_id */
    {63, 32, 8, 23, {0, 0}}, /* PointerDrag.press_id */
    {63, 40, 4, 256, {4097, 4097}}, /* PointerDrag.x */
    {63, 44, 4, 4096, {4097, 4097}}, /* PointerDrag.y */
    {63, 48, 2, 1, {2, 2}}, /* PointerDrag.final */
    {63, 50, 2, 0, {1, 1}}, /* PointerDrag.reserved */
    {63, 52, 4, 0, {1, 1}}, /* PointerDrag.reserved_tail */
    {63, 56, 8, 22, {0, 0}}, /* PointerDrag.sequence */
    {64, 0, 8, 3, {0, 0}}, /* PointerSteps.transaction */
    {64, 8, 8, 7, {0, 0}}, /* PointerSteps.grant_connection_epoch */
    {64, 16, 8, 8, {0, 0}}, /* PointerSteps.grant_content_epoch */
    {64, 24, 8, 11, {0, 0}}, /* PointerSteps.output_id */
    {64, 32, 8, 12, {0, 0}}, /* PointerSteps.output_generation */
    {64, 40, 8, 13, {0, 0}}, /* PointerSteps.candidate_generation */
    {64, 48, 8, 14, {0, 0}}, /* PointerSteps.presentation_epoch */
    {64, 56, 8, 15, {0, 0}}, /* PointerSteps.interaction_generation */
    {64, 64, 8, 16, {0, 0}}, /* PointerSteps.allocation_id */
    {64, 72, 8, 17, {0, 0}}, /* PointerSteps.allocation_generation */
    {64, 80, 8, 18, {0, 0}}, /* PointerSteps.target_id */
    {64, 88, 8, 19, {0, 0}}, /* PointerSteps.target_generation */
    {64, 96, 8, 20, {0, 0}}, /* PointerSteps.action_id */
    {64, 104, 8, 21, {0, 0}}, /* PointerSteps.event_id */
    {64, 112, 2, -16, {-17, 17}}, /* PointerSteps.steps_vertical */
    {64, 114, 2, 3, {-17, 17}}, /* PointerSteps.steps_horizontal */
    {64, 116, 4, 0, {1, 1}}, /* PointerSteps.reserved */
    {64, 120, 8, 22, {0, 0}}, /* PointerSteps.sequence */
    {283, 0, 8, 3, {0, 0}}, /* PointerAck.transaction */
    {283, 8, 8, 7, {0, 0}}, /* PointerAck.grant_connection_epoch */
    {283, 16, 8, 8, {0, 0}}, /* PointerAck.grant_content_epoch */
    {283, 24, 8, 22, {0, 0}}, /* PointerAck.sequence */
    {283, 32, 2, 2, {0, 4}}, /* PointerAck.kind */
    {283, 34, 2, 0, {1, 1}}, /* PointerAck.reserved */
    {283, 36, 4, 0, {1, 1}}, /* PointerAck.reserved_tail */
};

static const struct sf_r20_place place = {11, 12, 13, 14, 15, 16, 17, 18, 19, 20};
static const struct sf_r20_place other = {11, 12, 13, 14, 15, 16, 17, 28, 19, 20};

static struct sf_r20_limits limits(int hover, int press, int drag)
{
    struct sf_r20_limits v;
    memset(&v, 0, sizeof(v));
    v.base.grant_connection_epoch = 7;
    v.base.grant_content_epoch = 8;
    v.hover_granted = (uint16_t)hover;
    v.press_granted = (uint16_t)press;
    v.drag_granted = (uint16_t)drag;
    v.drag_axis_steps = drag ? 256 : 0;
    v.drag_max_rate_millihz = drag ? 60000 : 0;
    v.base.max_pending_actions = 3;
    return v;
}

static void layout(void)
{
    static const struct {
        unsigned kind, size;
    } bodies[] = {{60, 128}, {61, 128}, {62, 48}, {63, 64}, {64, 128}, {283, 40}};
    unsigned i, f, w, n, seen = 0;
    for (i = 0; i < 6; i++) {
        uint8_t b[SIZE + 4] = {0}, c[SIZE + 4], again[SIZE];
        struct sf_r20_pointer r, before;
        size_t size = H + bodies[i].size, written;
        int event = bodies[i].kind != 283;
        const struct {
            unsigned at, size, wrong;
        } header[] = {{4, 2, 2}, {6, 2, 37}, {8, 8, 9}, {16, 8, event}, {24, 8, !event}};
        sf_put(b, size, 4);
        sf_put(b + 4, 1, 2);
        sf_put(b + 6, bodies[i].kind, 2);
        sf_put(b + 8, 7, 8);
        sf_put(b + (event ? 24 : 16), 5, 8);
        for (f = 0; f < FIELDS; f++)
            if (fields[f].kind == bodies[i].kind)
                sf_put(b + H + fields[f].at, (uint64_t)fields[f].value, fields[f].size);
        assert(!sf_r20_pointer_decode(b, size, &r));
        assert(!sf_r20_pointer_encode(again, size, &r, &written) && written == size);
        assert(!memcmp(again, b, size));
        assert(sf_r20_pointer_encode(again, size - 1, &r, &written) == -4);
        before = r;
        for (f = 0; f < FIELDS; f++) {
            if (fields[f].kind != bodies[i].kind)
                continue;
            seen++;
            for (w = 0; w < 2; w++) {
                memcpy(c, b, sizeof(c));
                sf_put(c + H + fields[f].at, (uint64_t)fields[f].wrong[w], fields[f].size);
                if (sf_r20_pointer_decode(c, size, &r) != -1) {
                    fprintf(stderr, "kind %u offset %u\n", bodies[i].kind, fields[f].at);
                    abort();
                }
            }
        }
        for (n = 0; n <= size + 4; n++) {
            if (n == size)
                continue;
            memcpy(c, b, sizeof(c));
            assert(sf_r20_pointer_decode(c, n, &r) == -1);
            sf_put(c, n, 4);
            assert(sf_r20_pointer_decode(c, n, &r) == -1);
            assert(sf_r20_pointer_decode(c, size, &r) == -1);
        }
        for (n = 0; n < 5; n++) {
            memcpy(c, b, sizeof(c));
            sf_put(c + header[n].at, header[n].wrong, header[n].size);
            assert(sf_r20_pointer_decode(c, size, &r) == -1);
        }
        assert(!memcmp(&r, &before, sizeof(r)));
    }
    assert(seen == FIELDS);
}

/* The transaction is 3 and the journal sequence 5 in every event here. */
static struct sf_r20_pointer event(uint16_t kind, uint64_t id)
{
    struct sf_r20_pointer r;
    memset(&r, 0, sizeof(r));
    r.header.kind = kind;
    r.header.epoch = 7;
    r.header.sequence = 5;
    r.transaction = 3;
    r.grant_content_epoch = 8;
    r.event_id = id;
    return r;
}

static struct sf_r20_pointer over(uint64_t id, struct sf_r20_place at, uint64_t sequence)
{
    struct sf_r20_pointer r = event(SF_R20_POINTER_HOVER, id);
    r.value.hover.place = at;
    r.value.hover.state = 1;
    r.value.hover.sequence = sequence;
    return r;
}

static struct sf_r20_pointer left(uint64_t id, uint16_t reason, uint64_t sequence)
{
    struct sf_r20_pointer r = event(SF_R20_POINTER_HOVER, id);
    r.value.hover.state = 2;
    r.value.hover.reason = reason;
    r.value.hover.sequence = sequence;
    return r;
}

static struct sf_r20_pointer press(uint64_t id, struct sf_r20_place at, uint64_t press_id)
{
    struct sf_r20_pointer r = event(SF_R20_POINTER_PRESS, id);
    r.value.press.place = at;
    r.value.press.press_id = press_id;
    return r;
}

static struct sf_r20_pointer end(uint64_t id, uint64_t press_id, uint16_t outcome, uint16_t reason)
{
    struct sf_r20_pointer r = event(SF_R20_POINTER_PRESS_END, id);
    r.value.press_end.press_id = press_id;
    r.value.press_end.outcome = outcome;
    r.value.press_end.reason = reason;
    return r;
}

static struct sf_r20_pointer drag(uint64_t id, uint64_t press_id, uint32_t x, uint16_t final,
                                  uint64_t sequence)
{
    struct sf_r20_pointer r = event(SF_R20_POINTER_DRAG, id);
    r.value.drag.press_id = press_id;
    r.value.drag.x = x;
    r.value.drag.final = final;
    r.value.drag.sequence = sequence;
    return r;
}

static struct sf_r20_pointer steps(uint64_t id, int16_t vertical, uint64_t sequence)
{
    struct sf_r20_pointer r = event(SF_R20_POINTER_STEPS, id);
    r.value.steps.place = place;
    r.value.steps.vertical = vertical;
    r.value.steps.sequence = sequence;
    return r;
}

/* What a single field cannot show. */
static void values(void)
{
    struct sf_r20_pointer wrong[6], none = left(21, 1, 1), out;
    uint8_t b[SIZE], c[SIZE];
    size_t n, i;
    wrong[0] = over(21, place, 1);
    wrong[0].value.hover.reason = 1;
    wrong[1] = left(21, 0, 1);
    wrong[2] = end(21, 1, 2, 2);
    wrong[3] = end(21, 1, 3, 0);
    wrong[4] = end(21, 1, 3, 1);
    wrong[5] = steps(21, 0, 1);
    for (i = 0; i < 6; i++)
        assert(sf_r20_pointer_encode(b, SIZE, &wrong[i], &n) == -1);
    /* Over none names no target. */
    assert(!sf_r20_pointer_encode(b, SIZE, &none, &n) && !sf_r20_pointer_decode(b, n, &out));
    assert(out.value.hover.state == 2 && out.value.hover.reason == 1);
    for (i = 24; i < 104; i += 8) {
        memcpy(c, b, sizeof(c));
        c[H + i] = 1;
        assert(sf_r20_pointer_decode(c, n, &out) == -1);
    }
}

/* Released has reason 0. Cancelled has 2 to 8: reason 1 is for hover only. */
static void press_end_reasons(void)
{
    struct sf_r20_pointer good = end(21, 1, 3, 6), out;
    uint8_t b[SIZE], c[SIZE];
    size_t n;
    uint16_t outcome, reason;
    assert(!sf_r20_pointer_encode(b, SIZE, &good, &n));
    for (outcome = 0; outcome <= 4; outcome++)
        for (reason = 0; reason <= 9; reason++) {
            int valid = outcome == 3 ? reason >= 2 && reason <= 8
                                     : (outcome == 1 || outcome == 2) && !reason;
            struct sf_r20_pointer r = end(21, 1, outcome, reason);
            size_t m;
            assert(sf_r20_pointer_encode(c, SIZE, &r, &m) == (valid ? 0 : -1));
            sf_put(b + H + 40, outcome, 2);
            sf_put(b + H + 42, reason, 2);
            assert(sf_r20_pointer_decode(b, n, &out) == (valid ? 0 : -1));
        }
}

static const struct sophia_sf_content_target target = {.surface_index = 0,
                                                       .action_kind = 1,
                                                       .target_id = 18,
                                                       .target_generation = 19,
                                                       .action_id = 20,
                                                       .bounds_x = 1,
                                                       .bounds_y = 2,
                                                       .bounds_width = 30,
                                                       .bounds_height = 20};

static uint32_t flag(const char *word)
{
    static const char *const names[] = {"HOVER",            "PRESS",  "STEPS_VERTICAL",
                                        "STEPS_HORIZONTAL", "DRAG_X", "DRAG_Y"};
    unsigned i;
    for (i = 0; i < 6; i++)
        if (!strcmp(word, names[i]))
            return 1u << i;
    fprintf(stderr, "unknown flag %s\n", word);
    abort();
}

static void flags_table(void)
{
    FILE *f = fopen("spec/golden/sophia-shell-r20-pointer.tsv", "r");
    char line[1024];
    unsigned sets = 0, refused = 0;
    assert(f);
    while (fgets(line, sizeof(line), f)) {
        char *column[6], *at = line, *set;
        int granted[3] = {0, 0, 0}, i, accept;
        struct sf_r20_limits v;
        assert(strchr(line, '\n'));
        line[strcspn(line, "\n")] = 0;
        if (line[0] == '#')
            continue;
        for (i = 0; i < 6; i++) {
            column[i] = at;
            at = strchr(at, '\t');
            assert(at || i == 5);
            if (at)
                *at++ = 0;
        }
        /* Rows on Limits, and the control without the bit, name no flags. */
        if (!strcmp(column[2], "none") || !strcmp(column[2], "limits"))
            continue;
        assert(sscanf(column[2], "%d %d %d", granted, granted + 1, granted + 2) == 3 ||
               !strcmp(column[2], "any"));
        v = limits(granted[0], granted[1], granted[2]);
        accept = strcmp(column[5], "commit malformed") != 0;
        for (set = column[3]; set; set = at) {
            uint8_t row[SF_R20_TARGET_BYTES], expected[SF_R20_TARGET_BYTES];
            struct sophia_sf_content_target out;
            uint32_t flags = 0, got;
            char *word;
            at = strstr(set, ", ");
            if (at) {
                *at = 0;
                at += 2;
            }
            word = strstr(set, " on ");
            if (word)
                *word = 0;
            if (!strcmp(set, "bit 6"))
                flags = 1u << 6;
            else if (strcmp(set, "none"))
                for (word = strtok(set, " "); word; word = strtok(NULL, " "))
                    flags |= flag(word);
            sets++;
            refused += !accept;
            assert(!sf_r20_target_encode(expected, &v, &target, 0));
            sf_put(expected + 44, flags, 4);
            if (sf_r20_target_encode(row, &v, &target, flags) != (accept ? 0 : -1) ||
                sf_r20_target_decode(expected, &v, &out, &got) != (accept ? 0 : -1)) {
                fprintf(stderr, "pointer row %s\n", column[1]);
                abort();
            }
            if (accept)
                assert(!memcmp(row, expected, sizeof(row)) && got == flags &&
                       out.target_id == 18 && out.bounds_height == 20);
        }
    }
    fclose(f);
    assert(sets == 102 && refused == 11);
}

static void target_rows(void)
{
    /* Surface, action kind, ids, then an empty, negative or overflowing box. */
    static const struct {
        unsigned at, size;
        int64_t value;
    } wrong[] = {{0, 2, 8},   {2, 2, 2},   {4, 8, 0},  {12, 8, 0},          {20, 8, 0},
                 {28, 4, -1}, {32, 4, -1}, {36, 4, 0}, {40, 4, 0},          {36, 4, INT32_MAX},
                 {40, 4, INT32_MAX}};
    const struct sf_r20_limits v = limits(1, 1, 1);
    uint8_t row[SF_R20_TARGET_BYTES], c[SF_R20_TARGET_BYTES];
    struct sophia_sf_content_target out;
    uint32_t flags;
    size_t i;
    assert(!sf_r20_target_encode(
        row, &v, &target, SF_R20_HOVER | SF_R20_PRESS | SF_R20_DRAG_X | SF_R20_DRAG_Y));
    for (i = 0; i < sizeof(wrong) / sizeof(*wrong); i++) {
        memcpy(c, row, sizeof(c));
        sf_put(c + wrong[i].at, (uint64_t)wrong[i].value, wrong[i].size);
        assert(sf_r20_target_decode(c, &v, &out, &flags) == -1);
    }
}

static struct sophia_sf_record action(uint64_t id, uint16_t kind)
{
    struct sophia_sf_record r;
    memset(&r, 0, sizeof(r));
    r.header.kind = SOPHIA_SF_ACTION;
    r.header.epoch = 7;
    r.header.sequence = 5;
    r.value.action = (struct sophia_sf_action){.transaction = 3,
                                               .grant_connection_epoch = 7,
                                               .grant_content_epoch = 8,
                                               .output_id = 11,
                                               .output_generation = 12,
                                               .candidate_generation = 13,
                                               .presentation_epoch = 14,
                                               .interaction_generation = 15,
                                               .allocation_id = 16,
                                               .allocation_generation = 17,
                                               .target_id = kind == 2 ? 0 : 18,
                                               .target_generation = kind == 2 ? 0 : 19,
                                               .action_id = kind == 2 ? 0 : 20,
                                               .event_id = id,
                                               .kind = kind};
    return r;
}

static void secondary(void)
{
    static const unsigned wrong[][2] = {{80, 0}, {112, 5}, {114, 1}, {116, 1}};
    const struct sf_r20_limits denied = limits(1, 0, 1), granted = limits(0, 1, 0);
    struct sophia_sf_record sent, out;
    uint8_t b[H + 120], c[H + 120];
    size_t n, i;
    uint16_t kind;
    for (kind = 1; kind <= 3; kind++) {
        sent = action(21, kind);
        assert(!sf_r20_action_encode(b, sizeof(b), &denied, &sent, &n) && n == sizeof(b));
        assert(!sf_r20_action_decode(b, n, &denied, &out) && out.value.action.kind == kind);
        assert(!sophia_sf_decode(b, n, &out));
    }
    sent = action(21, 4);
    assert(sf_r20_action_encode(b, sizeof(b), &denied, &sent, &n) == -1);
    assert(!sf_r20_action_encode(b, sizeof(b), &granted, &sent, &n));
    assert(sf_get(b + H + 112, 2) == 4);
    assert(!sf_r20_action_decode(b, n, &granted, &out) && out.value.action.kind == 4 &&
           out.value.action.target_id == 18 && out.value.action.event_id == 21);
    assert(sf_r20_action_decode(b, n, &denied, &out) == -1);
    /* Revision 19 has no such kind, and it has the rules of kind 1. */
    assert(sophia_sf_decode(b, n, &out) == -1);
    for (i = 0; i < 4; i++) {
        memcpy(c, b, sizeof(c));
        c[H + wrong[i][0]] = (uint8_t)wrong[i][1];
        assert(sf_r20_action_decode(c, n, &granted, &out) == -1);
    }
    assert(sf_r20_action_decode(b, H + 113, &granted, &out) == -1);
}

/* Tells the state one record and checks what is hovered and pressed. */
static void tell(struct sf_r20_pointer_state *s, struct sf_r20_pointer r, uint64_t hover,
                 uint64_t held)
{
    assert(!sf_r20_pointer_event(s, &r));
    assert(s->hovering == (hover != 0) && s->hover.target_id == hover);
    assert(s->pressed == (held != 0) && s->press.target_id == held);
}

static void acked(struct sf_r20_pointer_state *s, uint16_t kind, uint64_t sequence)
{
    struct sf_r20_pointer ack, out;
    uint8_t b[SIZE];
    size_t n;
    int owed = sf_r20_pointer_ack(s, 4, 6, &ack);
    assert(owed == (kind != 0));
    if (!owed)
        return;
    assert(ack.value.ack.kind == kind && ack.value.ack.sequence == sequence);
    assert(!sf_r20_pointer_encode(b, SIZE, &ack, &n) && !sf_r20_pointer_decode(b, n, &out));
    assert(out.header.submission == 6 && out.transaction == 4 && out.grant_content_epoch == 8);
}

static void follows(void)
{
    const struct sf_r20_limits v = limits(1, 1, 1);
    struct sf_r20_pointer_state s;
    struct sophia_sf_record a;
    sf_r20_pointer_start(&s, &v);
    /* press-flushes-hover, then admitted-click-survives-leave-and-reenter. */
    tell(&s, over(1, place, 1), 18, 0);
    tell(&s, over(2, other, 2), 28, 0);
    tell(&s, press(3, other, 1), 28, 28);
    tell(&s, left(4, 1, 3), 0, 28);
    tell(&s, over(5, other, 4), 28, 28);
    tell(&s, end(6, 1, 1, 0), 28, 0);
    a = action(7, 1);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1); /* hover is on another target */
    a.value.action.target_id = 28;
    assert(!sf_r20_pointer_action(&s, &a.value.action));
    /* A cancel repeats the id, and says nothing about the pointer. */
    a.value.action.kind = 3;
    assert(!sf_r20_pointer_action(&s, &a.value.action) && s.hover.target_id == 28);
    acked(&s, 1, 4);
    acked(&s, 0, 0);
    /* drag-one-axis, then steps. The kinds are acknowledged apart. */
    tell(&s, over(8, place, 5), 18, 0);
    tell(&s, press(9, place, 2), 18, 18);
    tell(&s, drag(10, 2, 0, 0, 1), 18, 18);
    tell(&s, drag(11, 2, 256, 1, 2), 18, 18);
    tell(&s, end(12, 2, 1, 0), 18, 0);
    tell(&s, steps(13, 1, 1), 18, 0);
    acked(&s, 1, 5);
    acked(&s, 2, 2);
    acked(&s, 3, 1);
    acked(&s, 0, 0);
    /* lock-while-pressed: afterwards nothing is hovered or pressed. */
    tell(&s, press(14, place, 5), 18, 18);
    tell(&s, left(15, 8, 6), 0, 18);
    tell(&s, end(16, 5, 3, 8), 0, 0);
    /* secondary-release and a dismissal take new ids. */
    a = action(17, 4);
    assert(!sf_r20_pointer_action(&s, &a.value.action));
    a = action(18, 2);
    assert(!sf_r20_pointer_action(&s, &a.value.action));
    acked(&s, 1, 6);
    acked(&s, 0, 0);
}

/* A cancel has the event_id and identity of its action. It takes no new id,
 * gets no ack and leaves the order of ids alone. */
static void cancels(void)
{
    const struct sf_r20_limits v = limits(1, 1, 0);
    static const size_t identity[] = {offsetof(struct sophia_sf_action, output_id),
                                      offsetof(struct sophia_sf_action, output_generation),
                                      offsetof(struct sophia_sf_action, candidate_generation),
                                      offsetof(struct sophia_sf_action, presentation_epoch),
                                      offsetof(struct sophia_sf_action, interaction_generation),
                                      offsetof(struct sophia_sf_action, allocation_id),
                                      offsetof(struct sophia_sf_action, allocation_generation),
                                      offsetof(struct sophia_sf_action, target_id),
                                      offsetof(struct sophia_sf_action, target_generation),
                                      offsetof(struct sophia_sf_action, action_id),
                                      offsetof(struct sophia_sf_action, grant_connection_epoch),
                                      offsetof(struct sophia_sf_action, grant_content_epoch)};
    static const uint16_t kinds[] = {1, 2, 4};
    struct sf_r20_pointer_state s, before;
    struct sophia_sf_action out;
    struct sophia_sf_record a;
    size_t i;
    sf_r20_pointer_start(&s, &v);
    for (i = 0; i < 3; i++) {
        a = action(i + 1, kinds[i]);
        assert(!sf_r20_pointer_action(&s, &a.value.action));
    }
    /* Three are held, which is every place. */
    before = s;
    a = action(4, 1);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    for (i = 0; i < sizeof(identity) / sizeof(*identity); i++) {
        a = action(1, 3);
        ((uint8_t *)&a.value.action)[identity[i]] ^= 64;
        assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    }
    a = action(4, 3); /* never issued */
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    a = action(0, 3);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    a = action(2, 3); /* the dismissal has no target */
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    assert(!memcmp(&s, &before, sizeof(s)));
    /* Its transaction and reason are its own. */
    a = action(1, 3);
    a.value.action.transaction = 99;
    a.value.action.reason = 8;
    assert(!sf_r20_pointer_action(&s, &a.value.action));
    assert(s.last_event == 3 && !sf_r20_pointer_answer(&s, 1, &out));
    acked(&s, 0, 0);
    a = action(2, 2);
    a.value.action.kind = 3;
    assert(!sf_r20_pointer_action(&s, &a.value.action));
    /* An answer that crosses with the cancel, and a second answer. */
    assert(sf_r20_pointer_answer(&s, 3, &out) == 1 && out.kind == 4 && out.event_id == 3);
    assert(!sf_r20_pointer_answer(&s, 3, &out));
    a = action(3, 3);
    assert(sf_r20_pointer_action(&s, &a.value.action) == SF_R20_ANSWERED);
    /* The order goes on from the last id that was issued. */
    a = action(3, 1);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    tell(&s, over(4, place, 1), 18, 0);
    a = action(5, 1);
    assert(!sf_r20_pointer_action(&s, &a.value.action) && s.held_count == 1);
    a = action(6, 5);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
}

/* g-without-bit. The Limits object of a connection that did not select
 * TARGET_POINTER grants nothing, so its rows keep the reserved zero. */
static void without_the_bit(void)
{
    const uint32_t flags = SF_R20_PRESS | SF_R20_DRAG_X | SF_R20_STEPS_VERTICAL;
    struct sf_r20_limits v = limits(0, 0, 0);
    struct sophia_sf_content_target out;
    struct sophia_sf_record old;
    uint8_t object[512], row[SF_R20_TARGET_BYTES];
    uint32_t got;
    size_t n;
    assert(!sophia_sf_decode(vector_Limits, sizeof(vector_Limits), &old));
    v.header = old.header;
    v.base = old.value.limits;
    assert(!sf_r20_limits_encode(object, sizeof(object), 0, &v, &n));
    assert(!sf_r20_limits_decode(object, n, 0, &v));
    assert(sf_r20_target_encode(row, &v, &target, flags) == -1);
    assert(!sf_r20_target_encode(row, &v, &target, 0));
    assert(!sf_r20_target_decode(row, &v, &out, &got) && !got);
    sf_put(row + 44, flags, 4);
    assert(sf_r20_target_decode(row, &v, &out, &got) == -1);
}

/* One row may take the wheel and a drag. Both need PRESS and its permission,
 * and the drag needs its own. */
static void wheel_and_drag_flags(void)
{
    uint8_t row[SF_R20_TARGET_BYTES];
    unsigned step, slide, grants;
    for (step = 1; step < 4; step++)
        for (slide = 1; slide < 4; slide++)
            for (grants = 0; grants < 4; grants++) {
                const struct sf_r20_limits v = limits(0, grants & 1, grants >> 1);
                const uint32_t flags = step * SF_R20_STEPS_VERTICAL | slide * SF_R20_DRAG_X;
                assert(sf_r20_target_encode(row, &v, &target, flags | SF_R20_PRESS) ==
                       (grants == 3 ? 0 : -1));
                assert(sf_r20_target_encode(row, &v, &target, flags) == -1);
            }
}

static void refuse(struct sf_r20_pointer_state *s, struct sf_r20_pointer r)
{
    const struct sf_r20_pointer_state before = *s;
    assert(sf_r20_pointer_event(s, &r) == -1);
    /* Refusing changes nothing. */
    assert(!memcmp(s, &before, sizeof(before)));
}

/* A press that drags has no steps. A step sent before it is still owed. */
static void wheel_and_drag(void)
{
    const struct sf_r20_limits v = limits(0, 1, 1);
    struct sf_r20_pointer_state s;
    sf_r20_pointer_start(&s, &v);
    tell(&s, steps(1, 1, 1), 0, 0);
    tell(&s, press(2, place, 1), 0, 18);
    tell(&s, drag(3, 1, 8, 0, 1), 0, 18);
    refuse(&s, steps(4, 1, 2));
    acked(&s, 2, 1);
    acked(&s, 3, 1); /* the ack crosses the drag */
    tell(&s, drag(4, 1, 9, 1, 2), 0, 18);
    refuse(&s, steps(5, 1, 2));
    tell(&s, end(5, 1, 1, 0), 0, 0);
    tell(&s, steps(6, -1, 2), 0, 0);
    acked(&s, 2, 2);
    acked(&s, 3, 2);
    acked(&s, 0, 0);
    /* A press with steps is not a drag, and the next one may be. */
    tell(&s, press(7, place, 2), 0, 18);
    tell(&s, steps(8, 1, 3), 0, 18);
    tell(&s, steps(9, 1, 4), 0, 18);
    refuse(&s, drag(10, 2, 8, 0, 3));
    tell(&s, end(10, 2, 1, 0), 0, 0);
    tell(&s, press(11, place, 3), 0, 18);
    tell(&s, drag(12, 3, 8, 1, 3), 0, 18);
    tell(&s, end(13, 3, 1, 0), 0, 0);
}

static void refuses(void)
{
    struct sf_r20_limits v = limits(1, 1, 1);
    struct sf_r20_pointer_state s;
    struct sf_r20_pointer stale = over(4, place, 2);
    struct sophia_sf_record a;
    sf_r20_pointer_start(&s, &v);
    tell(&s, over(1, place, 1), 18, 0);
    tell(&s, press(2, place, 4), 18, 18);
    tell(&s, drag(3, 4, 1, 0, 1), 18, 18);
    refuse(&s, over(4, place, 1));     /* a sequence again */
    refuse(&s, over(4, place, 3));     /* one missing */
    refuse(&s, press(4, place, 5));    /* one is held */
    refuse(&s, end(4, 5, 1, 0));       /* another press */
    refuse(&s, end(4, 4, 1, 0));       /* no final value came */
    refuse(&s, drag(4, 5, 1, 0, 2));   /* another press */
    refuse(&s, drag(4, 4, 257, 0, 2)); /* beyond the axis */
    refuse(&s, drag(4, 4, 1, 0, 3));
    refuse(&s, steps(4, 1, 2));
    refuse(&s, over(3, place, 2)); /* an old event_id */
    stale.grant_content_epoch = 9;
    refuse(&s, stale);
    tell(&s, drag(4, 4, 1, 1, 2), 18, 18);
    refuse(&s, drag(5, 4, 1, 1, 3));
    tell(&s, end(5, 4, 2, 0), 18, 0);
    refuse(&s, end(6, 4, 2, 0));
    refuse(&s, drag(6, 4, 1, 0, 3));
    refuse(&s, press(6, place, 4));

    a = action(5, 1);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    a = action(6, 3);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    a = action(6, 1);
    a.value.action.grant_connection_epoch = 9;
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);

    /* Hover has to be current: on the record's target, or on none. */
    v = limits(1, 1, 1);
    sf_r20_pointer_start(&s, &v);
    tell(&s, over(1, other, 1), 28, 0);
    refuse(&s, press(2, place, 1));
    refuse(&s, steps(2, 1, 1));
    a = action(2, 1);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    a = action(2, 4);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    a = action(2, 2); /* a dismissal needs none */
    assert(!sf_r20_pointer_action(&s, &a.value.action));
    /* A repaint changes the rest of the place, not the target. */
    stale = press(3, other, 1);
    stale.value.press.place.candidate_generation++;
    stale.value.press.place.presentation_epoch++;
    tell(&s, stale, 28, 28);
    /* During a press, hover and steps are about its target only. */
    refuse(&s, over(4, place, 2));
    tell(&s, left(4, 1, 2), 0, 28);
    refuse(&s, over(5, place, 3));
    refuse(&s, steps(5, 1, 1));
    stale = steps(5, 1, 1);
    stale.value.steps.place = other;
    tell(&s, stale, 0, 28);

    /* Each permission by itself. */
    v = limits(1, 0, 0);
    sf_r20_pointer_start(&s, &v);
    refuse(&s, press(1, place, 1));
    refuse(&s, steps(1, 1, 1));
    a = action(1, 4);
    assert(sf_r20_pointer_action(&s, &a.value.action) == -1);
    v = limits(0, 1, 0);
    sf_r20_pointer_start(&s, &v);
    refuse(&s, over(1, place, 1));
    tell(&s, press(1, place, 1), 0, 18);
    refuse(&s, drag(2, 1, 0, 1, 1));
}

int main(void)
{
    layout();
    values();
    press_end_reasons();
    flags_table();
    without_the_bit();
    wheel_and_drag_flags();
    target_rows();
    secondary();
    follows();
    cancels();
    wheel_and_drag();
    refuses();
    puts("shell revision 20 pointer: 6 records, 102 flag sets, client state: ok");
    return 0;
}
