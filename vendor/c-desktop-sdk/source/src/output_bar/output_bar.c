/* The calls of sophia_shell_output_bar.h over src/r22. They add no rule of their own. */
#include "sophia_shell_output_bar.h"
#include "../r22/pixels.h"
#include "../r22/sources.h"
#include <string.h>

struct sophia_ob {
    struct sf_r22_pixels px;
};
struct aligned {
    char c;
    struct sophia_ob ob;
};
/* A constant that has drifted from its private twin does not compile. */
typedef char same_numbers[(int)SOPHIA_OB_MAX_SOURCES == (int)SF_R22_SOURCES &&
                          (int)SOPHIA_OB_MAX_SOURCES == (int)SF_R22_MAX_SOURCES &&
                          SOPHIA_OB_SOURCE_BYTES == SF_R22_BAR_SOURCE_BYTES &&
                          SOPHIA_OB_BINDINGS == SF_R22_OUTPUT_BINDINGS &&
                          (int)SOPHIA_OB_BAR == (int)SF_R22_BAR &&
                          (int)SOPHIA_OB_POPOUT == (int)SF_R22_POPOUT &&
                          (int)SOPHIA_OB_BOUND == (int)SF_R22_BOUND &&
                          (int)SOPHIA_OB_RETIRING == (int)SF_R22_RETIRING &&
                          (int)SOPHIA_OB_NONE == (int)SF_R22_NONE &&
                          (int)SOPHIA_OB_SAME == (int)SF_R22_CHANGE_NONE &&
                          (int)SOPHIA_OB_SHOW_BAR == (int)SF_R22_CHANGE_BAR &&
                          (int)SOPHIA_OB_SHOW_POPOUT == (int)SF_R22_CHANGE_POPOUT &&
                          (int)SOPHIA_OB_HIDE_POPOUT == (int)SF_R22_CHANGE_LEAVE &&
                          (int)SOPHIA_OB_HOVER == (int)SF_R20_HOVER &&
                          (int)SOPHIA_OB_PRESS == (int)SF_R20_PRESS &&
                          (int)SOPHIA_OB_STEPS_VERTICAL == (int)SF_R20_STEPS_VERTICAL &&
                          (int)SOPHIA_OB_STEPS_HORIZONTAL == (int)SF_R20_STEPS_HORIZONTAL &&
                          (int)SOPHIA_OB_DRAG_X == (int)SF_R20_DRAG_X &&
                          (int)SOPHIA_OB_DRAG_Y == (int)SF_R20_DRAG_Y &&
                          (int)SOPHIA_OB_EVENT_HOVER == (int)SF_R20_POINTER_HOVER &&
                          (int)SOPHIA_OB_EVENT_PRESS == (int)SF_R20_POINTER_PRESS &&
                          (int)SOPHIA_OB_EVENT_PRESS_END == (int)SF_R20_POINTER_PRESS_END &&
                          (int)SOPHIA_OB_EVENT_DRAG == (int)SF_R20_POINTER_DRAG &&
                          (int)SOPHIA_OB_EVENT_STEPS == (int)SF_R20_POINTER_STEPS
                      ? 1
                      : -1];

struct sophia_sf_negotiate sophia_ob_hello(int pointer)
{
    return sf_r22_session_hello(pointer ? SF_R20_POINTER : 0);
}

int sophia_ob_sources_parse(const char *list, int fds[SOPHIA_OB_MAX_SOURCES])
{
    return sf_r22_sources_parse(list, fds);
}

int sophia_ob_sources_map(const int *fds, int count, uint8_t *maps[SOPHIA_OB_MAX_SOURCES])
{
    return sf_r22_sources_map(fds, count, maps);
}

void sophia_ob_sources_unmap(uint8_t *maps[SOPHIA_OB_MAX_SOURCES]) { sf_r22_sources_unmap(maps); }

int sophia_ob_get_limits(const struct sophia_ss *s, struct sophia_ob_limits *out)
{
    const struct sf_r22_limits *v = sf_r22_session_limits(s);
    if (!v || !out)
        return 0;
    *out = (struct sophia_ob_limits){v->max_bar_sources,   v->base.hover_granted,
                                     v->base.press_granted, v->base.drag_granted,
                                     v->base.drag_axis_steps, v->base.drag_max_rate_millihz};
    return 1;
}

size_t sophia_ob_storage_bytes(void) { return sizeof(struct sophia_ob); }

int sophia_ob_attach(struct sophia_ob **out, struct sophia_ss *s, uint8_t *const *sources,
                     uint32_t count, void *storage, size_t bytes)
{
    struct sophia_ob *b = storage;
    int r;
    if (!out || !b || bytes < sizeof(*b) || (uintptr_t)storage % offsetof(struct aligned, ob))
        return SOPHIA_9P_ARGUMENT;
    r = sf_r22_pixels_attach(s, &b->px, sources, count);
    if (!r)
        *out = b;
    return r;
}

/* NULL after the end of the session. */
static const struct sf_r22_client *client(const struct sophia_ob *b)
{
    return b ? sf_r22_session_client(b->px.session) : NULL;
}

int sophia_ob_get_binding(const struct sophia_ob *b, uint32_t index, struct sophia_ob_binding *out)
{
    const struct sf_r22_client *c = client(b);
    const struct sf_r22_binding *v;
    if (!c || !out || index >= c->bindings.count)
        return 0;
    v = &c->bindings.rows[index];
    *out = (struct sophia_ob_binding){v->output_id, v->output_generation, v->binding_generation,
                                      v->source,    v->state,             v->reason};
    return 1;
}

int sophia_ob_current(const struct sophia_ob *b)
{
    const struct sf_r22_client *c = client(b);
    return c && !sf_r22_client_to_read(c);
}

const struct sophia_sf_outputs *sophia_ob_outputs(const struct sophia_ob *b)
{
    const struct sf_r22_client *c = client(b);
    return c && c->feeds[SF_R22_READ_OUTPUTS - 1].have ? &c->outputs : NULL;
}

int sophia_ob_pixel_targets(const struct sophia_ob *b)
{
    const struct sf_r22_client *c = client(b);
    return c && c->have_record ? (int)c->record.discovery.count : -1;
}

int sophia_ob_held(const struct sophia_ob *b, uint64_t binding, uint32_t role,
                   struct sophia_ob_target *out)
{
    const struct sf_r22_client *c = client(b);
    uint32_t i;
    for (i = 0; c && out && i < c->held_count; i++) {
        const struct sf_r22_target *v = &c->held[i];
        if (v->binding_generation != binding || v->role != role)
            continue;
        *out = (struct sophia_ob_target){
            v->allocation_id,     v->allocation_generation, v->binding_generation, v->output_id,
            v->output_generation, (uint32_t)v->width,       (uint32_t)v->height,   v->role};
        return 1;
    }
    return 0;
}

static int picture(const struct sf_r22_picture *v, struct sophia_ob_picture *out)
{
    const struct sf_r22_target *t;
    if (!v)
        return 0;
    t = &v->loan.row;
    *out = (struct sophia_ob_picture){{v->loan.resource_id, v->loan.resource_generation},
                                      t->allocation_id,
                                      t->allocation_generation,
                                      t->binding_generation,
                                      t->source,
                                      t->role,
                                      v->retiring != 0};
    return 1;
}

int sophia_ob_newest(const struct sophia_ob *b, uint64_t allocation, struct sophia_ob_picture *out)
{
    return b && out && picture(sf_r22_pixels_picture(&b->px, allocation), out);
}

int sophia_ob_next_picture(const struct sophia_ob *b, uint64_t after,
                           struct sophia_ob_picture *out)
{
    const struct sf_r22_picture *best = NULL;
    uint32_t i;
    for (i = 0; client(b) && out && i < b->px.loans.picture_count; i++) {
        const struct sf_r22_picture *v = &b->px.loans.pictures[i];
        if (v->live && v->loan.resource_id > after &&
            (!best || v->loan.resource_id < best->loan.resource_id))
            best = v;
    }
    return picture(best, out);
}

int sophia_ob_get_loan(const struct sophia_ob *b, uint32_t source, struct sophia_ob_loan *out)
{
    const struct sf_r22_loan *v;
    if (!client(b) || !out || !source || source > SF_R22_MAX_SOURCES)
        return 0;
    v = &b->px.loans.slots[source - 1].loan;
    if (!v->number)
        return 0;
    *out = (struct sophia_ob_loan){{v->resource_id, v->resource_generation},
                                   v->row.allocation_id,
                                   v->row.role,
                                   b->px.loans.slots[source - 1].phase != SF_R22_LOAN_FREE};
    return 1;
}

uint32_t sophia_ob_offer_error(const struct sophia_ob *b) { return b ? b->px.refused : 0; }

int sophia_ob_get_stream(const struct sophia_ob *b, uint64_t binding, struct sophia_ob_stream *out)
{
    const struct sf_r22_stream *v = b ? sf_r22_pixels_stream(&b->px, binding) : NULL;
    int i;
    if (!v || !out)
        return 0;
    memset(out, 0, sizeof(*out));
    out->stream_id = v->frame.key.stream_id;
    out->binding_generation = v->binding_generation;
    out->presentation_epoch = v->presentation_epoch;
    for (i = 0; i < 2; i++) {
        out->shown[i] = (struct sophia_ob_name){v->shown[i].id, v->shown[i].generation};
        out->next[i] = (struct sophia_ob_name){v->next[i].id, v->next[i].generation};
    }
    out->credit = v->frame.credit;
    out->open = v->frame.state == SOPHIA_SS_FRAME_OPEN;
    out->closed = v->frame.state == SOPHIA_SS_FRAME_CLOSED;
    return 1;
}

int sophia_ob_may_ask(const struct sophia_ob *b, uint64_t binding)
{
    return b && sf_r22_session_may_ask(b->px.session, binding);
}

int sophia_ob_request(struct sophia_ob *b, const struct sophia_sf_allocation_request *want,
                      uint64_t binding, uint64_t *request_id, uint64_t *ticket)
{
    return sf_r22_session_request(b ? b->px.session : NULL, want, binding, request_id, ticket);
}

int sophia_ob_popout_busy(const struct sophia_ob *b)
{
    return b && sf_r22_loans_popout(&b->px.loans);
}

uint8_t *sophia_ob_fill(struct sophia_ob *b, uint64_t allocation)
{
    return b ? sf_r22_pixels_fill(&b->px, allocation) : NULL;
}

void sophia_ob_abort(struct sophia_ob *b, uint64_t allocation)
{
    if (b)
        sf_r22_pixels_abort(&b->px, allocation);
}

int sophia_ob_offer(struct sophia_ob *b, uint64_t allocation)
{
    return b ? sf_r22_pixels_offer(&b->px, allocation) : SOPHIA_9P_ARGUMENT;
}

int sophia_ob_retire(struct sophia_ob *b, uint64_t id, uint64_t *ticket)
{
    return sf_r22_pixels_retire(b ? &b->px : NULL, id, ticket);
}

int sophia_ob_open(struct sophia_ob *b, uint64_t binding, uint64_t *ticket)
{
    return sf_r22_pixels_open(b ? &b->px : NULL, binding, ticket);
}

int sophia_ob_close(struct sophia_ob *b, uint64_t binding, uint64_t *ticket)
{
    return sf_r22_pixels_close(b ? &b->px : NULL, binding, ticket);
}

int sophia_ob_commit(struct sophia_ob *b, const struct sophia_ob_scene *v, uint64_t *ticket)
{
    struct sf_r20_target targets[SF_R20_MAX_TARGETS];
    struct sf_r22_scene scene = {0};
    size_t i;
    if (!v || v->area_count > SF_R20_MAX_TARGETS || (v->area_count && !v->areas))
        return SOPHIA_9P_ARGUMENT;
    for (i = 0; i < v->area_count; i++) {
        targets[i].target = v->areas[i].target;
        targets[i].flags = v->areas[i].flags;
    }
    scene.binding_generation = v->binding_generation;
    scene.change = (enum sf_r22_change)v->change;
    scene.reservation_extent = v->reservation_extent;
    scene.targets = targets;
    scene.count = v->area_count;
    return sf_r22_pixels_commit(b ? &b->px : NULL, &scene, ticket);
}

int sophia_ob_answer(struct sophia_ob *b, uint64_t event_id, int consumed, uint64_t *ticket)
{
    return sf_r22_pixels_answer(b ? &b->px : NULL, event_id, consumed ? 1 : 2, ticket);
}

uint64_t sophia_ob_last_candidate(const struct sophia_ob *b)
{
    return b ? b->px.streams.last_candidate : 0;
}

static void place(const struct sf_r20_place *v, struct sophia_ob_pointer *out)
{
    out->output_id = v->output_id;
    out->allocation_id = v->allocation_id;
    out->allocation_generation = v->allocation_generation;
    out->candidate_generation = v->candidate_generation;
    out->presentation_epoch = v->presentation_epoch;
    out->target_id = v->target_id;
    out->target_generation = v->target_generation;
    out->action_id = v->action_id;
}

int sophia_ob_get_pointer(const struct sophia_ob *b, struct sophia_ob_pointer *out)
{
    const struct sf_r20_pointer *v = b ? sf_r22_pixels_pointer(&b->px) : NULL;
    if (!v || !out)
        return 0;
    memset(out, 0, sizeof(*out));
    out->kind = v->header.kind;
    out->event_id = v->event_id;
    switch (v->header.kind) {
    case SF_R20_POINTER_HOVER:
        place(&v->value.hover.place, out);
        out->over = v->value.hover.state == 1;
        out->reason = v->value.hover.reason;
        break;
    case SF_R20_POINTER_PRESS:
        place(&v->value.press.place, out);
        out->press_id = v->value.press.press_id;
        break;
    case SF_R20_POINTER_PRESS_END:
        out->press_id = v->value.press_end.press_id;
        out->outcome = v->value.press_end.outcome;
        out->reason = v->value.press_end.reason;
        break;
    case SF_R20_POINTER_DRAG:
        out->press_id = v->value.drag.press_id;
        out->x = v->value.drag.x;
        out->y = v->value.drag.y;
        out->final = v->value.drag.final;
        break;
    default:
        place(&v->value.steps.place, out);
        out->vertical = v->value.steps.vertical;
        out->horizontal = v->value.steps.horizontal;
    }
    return 1;
}

int sophia_ob_ack(struct sophia_ob *b, uint64_t *ticket)
{
    return sf_r22_pixels_ack(b ? &b->px : NULL, ticket);
}

int sophia_ob_activate(struct sophia_ob *b, uint64_t event_id, uint64_t snapshot, uint64_t *ticket)
{
    return sf_r22_pixels_activate(b ? &b->px : NULL, event_id, snapshot, ticket);
}
