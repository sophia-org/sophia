/* The example panel with one slider across the middle of its bar, for a
 * disposable desktop whose Session offers TARGET_POINTER. Built only with
 * TARGET_POINTER=1.
 *
 * The slider takes vertical wheel steps and a horizontal drag. Each record and
 * each PointerAck is one line on standard error. Every second PointerSteps is
 * acknowledged only when the next drag has begun, so its ack crosses the
 * capture. The popout never opens, because a drag target gets no Action. */
#define _POSIX_C_SOURCE 200809L
#include "panel.h"
static int trial_event(struct sophia_ss *, const struct sophia_sf_record **);
static int trial_ack(struct sophia_ss *);
static int trial_commit(struct sophia_ss_panel *, const struct sophia_sft_commit *, uint64_t *);
#define sophia_panel_hello sf_r20_panel_hello
#define sophia_ss_event trial_event
#define sophia_ss_ack trial_ack
#define sophia_ss_panel_commit trial_commit
#include "../../examples/panel/main.c"
#undef sophia_ss_event
#undef sophia_ss_ack
#undef sophia_ss_panel_commit

static int hold_steps;

static void trace(const struct sf_r20_pointer *p)
{
    switch (p->header.kind) {
    case SF_R20_POINTER_PRESS:
        fputs("r20 press A\n", stderr);
        break;
    case SF_R20_POINTER_PRESS_END:
        fprintf(stderr, "r20 end %u", p->value.press_end.outcome);
        if (p->value.press_end.reason)
            fprintf(stderr, ":%u", p->value.press_end.reason);
        fputc('\n', stderr);
        break;
    case SF_R20_POINTER_DRAG:
        hold_steps = 0;
        fprintf(stderr, "r20 drag %u%s\n", p->value.drag.x, p->value.drag.final ? " final" : "");
        break;
    case SF_R20_POINTER_STEPS:
        hold_steps = !(p->value.steps.sequence & 1);
        fprintf(stderr, "r20 steps %d,%d\n", p->value.steps.vertical, p->value.steps.horizontal);
        break;
    default: /* The slider has no HOVER flag. */
        fputs("r20 unexpected hover\n", stderr);
    }
}

static int trial_event(struct sophia_ss *s, const struct sophia_sf_record **e)
{
    const int status = sophia_ss_event(s, e);
    const struct sf_r20_pointer *p = status ? NULL : sf_r20_panel_pointer(s);
    if (p)
        trace(p);
    return status;
}

static int trial_ack(struct sophia_ss *s)
{
    const struct sf_r20_pointer_state *p;
    while ((p = sf_r20_panel_state(s)) != NULL) {
        struct sf_r20_pointer_state next = *p;
        struct sf_r20_pointer ack;
        uint64_t ticket;
        int status;
        if (sf_r20_pointer_ack(&next, next_transaction, 1, &ack) != 1 ||
            (ack.value.ack.kind == 3 && hold_steps))
            break;
        status = sf_r20_panel_ack(s, next_transaction, &ticket);
        if (took(status, &ticket))
            return status == SOPHIA_9P_BUSY ? sophia_ss_ack(s) : -1;
        next_transaction++;
        fprintf(stderr, "r20 ack %u %llu\n", ack.value.ack.kind,
                (unsigned long long)ack.value.ack.sequence);
    }
    return sophia_ss_ack(s);
}

static int trial_commit(struct sophia_ss_panel *a, const struct sophia_sft_commit *example,
                        uint64_t *ticket)
{
    const struct sf_r20_limits *l = sf_r20_panel_limits(&session);
    struct sophia_sft_commit v = *example;
    struct sf_r20_target slider = {
        v.candidate.targets[0], SF_R20_PRESS | SF_R20_DRAG_X | SF_R20_STEPS_VERTICAL};
    if (!l || !l->press_granted || !l->drag_granted) {
        fputs("r20 Session did not grant press and drag\n", stderr);
        return SOPHIA_9P_ARGUMENT;
    }
    slider.target.bounds_x = (int32_t)(sites[0].pixel_width / 4);
    slider.target.bounds_y = 0;
    slider.target.bounds_width = sites[0].pixel_width / 2;
    slider.target.bounds_height = sites[0].pixel_height;
    v.candidate.target_count = 0;
    memset(v.candidate.targets, 0, sizeof v.candidate.targets);
    fprintf(stderr, "r20 slider at %d width %u of bar, axis %u\n", slider.target.bounds_x,
            slider.target.bounds_width, l->drag_axis_steps);
    return sf_r20_panel_commit(a, &v, &slider, 1, ticket);
}
