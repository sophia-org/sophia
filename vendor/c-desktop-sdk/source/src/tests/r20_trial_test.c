/* The trial panel's trace and acks, fed with records and no Session. The same
 * script as the Rust trial's test. */
#define _POSIX_C_SOURCE 200809L
#include "../r20/panel.h"
static struct sf_r20_pointer now;
static struct sf_r20_pointer_state told;
static int fake_ack(uint64_t transaction, uint64_t *ticket)
{
    struct sf_r20_pointer ack;
    *ticket = transaction;
    return sf_r20_pointer_ack(&told, transaction, 1, &ack) == 1 ? 0 : SOPHIA_9P_AGAIN;
}
#define sf_r20_panel_pointer(s) (&now)
#define sf_r20_panel_state(s) (&told)
#define sf_r20_panel_ack(s, transaction, ticket) fake_ack(transaction, ticket)
#define main trial_main
#include "../r20/trial_panel.c"
#undef main
#include <assert.h>

static uint64_t events, presses, drags, wheels;
static const struct sf_r20_place at = {8, 3, 1, 21, 1, 1, 1, 1, 1, 1};

static struct sf_r20_pointer *next(uint16_t kind)
{
    memset(&now, 0, sizeof now);
    now.header.kind = kind;
    now.header.epoch = 7;
    now.transaction = 3;
    now.grant_content_epoch = 8;
    now.event_id = now.header.sequence = ++events;
    return &now;
}
static void hear(void)
{
    if (sf_r20_pointer_event(&told, &now))
        exit(EXIT_FAILURE);
    trace(&now);
}
static void acks(void)
{
    /* The journal's own ack fails: there is no connection. */
    (void)trial_ack(&session);
    ticket_count = 0;
}
static void wheel(int16_t vertical)
{
    struct sf_r20_pointer *p = next(SF_R20_POINTER_STEPS);
    p->value.steps.place = at;
    p->value.steps.vertical = vertical;
    p->value.steps.sequence = ++wheels;
    hear();
    acks();
}
static void press(void)
{
    struct sf_r20_pointer *p = next(SF_R20_POINTER_PRESS);
    p->value.press.place = at;
    p->value.press.press_id = ++presses;
    hear();
}
static void drag(uint32_t x, uint16_t final)
{
    struct sf_r20_pointer *p = next(SF_R20_POINTER_DRAG);
    p->value.drag.press_id = presses;
    p->value.drag.x = x;
    p->value.drag.final = final;
    p->value.drag.sequence = ++drags;
    hear();
    if (final) {
        p = next(SF_R20_POINTER_PRESS_END);
        p->value.press_end.press_id = presses;
        p->value.press_end.outcome = 1;
        hear();
    }
    acks();
}

int main(void)
{
    static const char expected[] =
        "r20 steps 1,0\nr20 ack 3 1\n"
        "r20 press A\nr20 drag 0\nr20 ack 2 1\nr20 drag 256\nr20 ack 2 2\nr20 drag 0\nr20 ack 2 3\n"
        "r20 drag 0 final\nr20 end 1\nr20 ack 2 4\n"
        "r20 steps 1,0\n"
        "r20 press A\nr20 drag 0\nr20 ack 2 5\nr20 ack 3 2\n"
        "r20 drag 0 final\nr20 end 1\nr20 ack 2 6\n"
        "r20 steps -1,0\nr20 ack 3 3\n";
    FILE *tmp = tmpfile();
    const int saved = dup(STDERR_FILENO);
    char got[2048];
    size_t n;
    struct sf_r20_limits v;
    memset(&v, 0, sizeof v);
    v.base.grant_connection_epoch = 7;
    v.base.grant_content_epoch = 8;
    v.press_granted = v.drag_granted = 1;
    v.drag_axis_steps = 256;
    v.drag_max_rate_millihz = 60000;
    sf_r20_pointer_start(&told, &v);
    assert(tmp && saved >= 0 && dup2(fileno(tmp), STDERR_FILENO) == STDERR_FILENO);
    setvbuf(stderr, NULL, _IONBF, 0);
    wheel(1);
    press();
    drag(0, 0);
    drag(256, 0);
    drag(0, 0);
    drag(0, 1);
    wheel(1);
    press();
    drag(0, 0);
    drag(0, 1);
    wheel(-1);
    assert(dup2(saved, STDERR_FILENO) == STDERR_FILENO);
    rewind(tmp);
    n = fread(got, 1, sizeof got - 1, tmp);
    got[n] = 0;
    if (strcmp(got, expected))
        fprintf(stderr, "got:\n%s", got);
    assert(!strcmp(got, expected));
    puts("pointer trial panel: wheel and drag on one slider, held and crossing acks: ok");
    return 0;
}
