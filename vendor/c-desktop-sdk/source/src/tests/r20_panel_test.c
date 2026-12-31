/* TARGET_POINTER on the panel session, built with TARGET_POINTER=1. The host is
 * scripted here; none offers revision 20 yet. The revision 19 test runs first,
 * in this same build. */
#define main revision_19
#include "shell_panel_session_test.c"
#undef main
#include "../r20/panel.h"

enum { CAPS = 0x70040783 };
static const struct sophia_sf_negotiated welcome = {20, PEER_EPOCH, CAPS, 16, 128, 16, 1};
static const struct sf_r20_place here = {8, 3, 1, 21, 1, 1, 1, 1, 2, 100};
static const struct sf_r20_place there = {8, 3, 1, 21, 1, 1, 1, 2, 2, 101};
static uint8_t limits_bytes[512];

static struct sophia_ss_config asks(void)
{
    struct sophia_ss_config c = rig_config;
    c.offer = sf_r20_panel_hello();
    return c;
}

/* As admit, with the revision 20 object. */
static void admit_pointer(struct rig *r)
{
    struct sophia_sf_record old;
    struct sf_r20_limits v;
    size_t n;
    admit(r);
    memset(&v, 0, sizeof v);
    assert(!sophia_sf_decode(r->p.object_data[SOPHIA_SF_LIMITS],
                             r->p.object_bytes[SOPHIA_SF_LIMITS], &old));
    v.header = old.header;
    v.base = old.value.limits;
    v.base.max_candidate_targets = 128;
    v.base.max_popout_extent_px = 2048;
    v.base.max_height_px = 4096;
    v.base.max_candidate_bytes = 8192;
    v.base.max_pending_actions = 4;
    v.hover_granted = v.press_granted = v.drag_granted = 1;
    v.drag_axis_steps = 256;
    v.drag_max_rate_millihz = 60000;
    assert(!sf_r20_limits_encode(limits_bytes, sizeof limits_bytes, SF_R20_POINTER, &v, &n));
    r->p.object_data[SOPHIA_SF_LIMITS] = limits_bytes;
    r->p.object_bytes[SOPHIA_SF_LIMITS] = n;
    r->p.welcome_override = &welcome;
}

static void open_pointer(struct rig *r)
{
    struct sophia_ss_config c = asks();
    admit_pointer(r);
    assert(!attach(r, &c, 0));
    assert(!sf_r20_panel_limits(&r->s));
    rig_settle(r);
    assert(sophia_ss_state(&r->s) == SOPHIA_SS_READY);
    rig_ack(r);
    assert(sf_r20_panel_limits(&r->s)->base.max_candidate_targets == 128);
}

static void offers(void)
{
    struct rig r;
    struct sophia_ss_config c = asks(), v;
    const size_t n = sophia_ss_storage_bytes(4096, 8192);
    unsigned i;
    assert(c.offer.required_capabilities == 0x70040781);
    admit_pointer(&r);
    for (i = 0; i < 64; ++i) {
        v = c;
        v.offer.required_capabilities ^= UINT64_C(1) << i;
        assert(attach(&r, &v, i & 1) == SOPHIA_9P_ARGUMENT);
    }
    for (i = 0; i < 2; ++i) {
        v = c;
        if (i)
            v.offer.minimum_revision = 19;
        else
            v.offer.maximum_revision = 21;
        assert(attach(&r, &v, 0) == SOPHIA_9P_ARGUMENT);
    }
    for (i = SOPHIA_SF_LAUNCHER; i <= SOPHIA_SF_EDGE; ++i) {
        v = c;
        v.profile = (enum sophia_sf_profile)i;
        assert(attach(&r, &v, 0) == SOPHIA_9P_ARGUMENT);
    }
    assert(sophia_ss_open_fd(&r.s, r.fd[0], &c, r.storage, n) == SOPHIA_9P_ARGUMENT);
    rig_close(&r);
}

/* Nothing but the exact answer. Above all, not the revision 19 one. */
static void answers(void)
{
    unsigned i;
    for (i = 0; i < 73; ++i) {
        struct rig r;
        struct sophia_sf_negotiated w = welcome;
        struct sophia_ss_config c = asks();
        admit_pointer(&r);
        if (i < 64)
            w.capabilities ^= UINT64_C(1) << i;
        else if (i == 64)
            w.limits_published = 0;
        else if (i == 65)
            w = exact;
        else if (i == 66)
            w.selected_revision = 19;
        else if (i == 67)
            w.selected_revision = 21;
        else if (i == 68) { /* An older bar is not moved to revision 20. */
            c.offer = (struct sophia_sf_negotiate){5, 20, 0};
            w.capabilities = 0x41;
        } else if (i == 69) /* The object of revision 19. */
            r.p.object_bytes[SOPHIA_SF_LIMITS] = 264 + 32, peer_put(limits_bytes, 296, 4);
        else if (i == 70) /* A permission that is neither 0 nor 1. */
            peer_put(limits_bytes + 32 + 264, 2, 2);
        else if (i == 71) { /* An overlay that nobody asked for. */
            peer_put(limits_bytes + 32 + 280, 1, 4);
            peer_put(limits_bytes + 32 + 284, 512, 4);
            peer_put(limits_bytes + 32 + 288, 4096, 4);
            peer_put(limits_bytes + 32 + 292, 5000, 4);
        } else { /* A refusal is final too. */
            r.p.refuse_negotiation = 1;
        }
        r.p.welcome_override = &w;
        assert(!attach(&r, &c, i & 1));
        rig_settle(&r);
        if (sophia_ss_state(&r.s) <= SOPHIA_SS_READY)
            fprintf(stderr, "answer %u left state %d\n", i, sophia_ss_state(&r.s));
        assert(sophia_ss_state(&r.s) > SOPHIA_SS_READY && !sf_r20_panel_state(&r.s));
        rig_close(&r);
    }
}

static void bind_pointer(struct rig *r)
{
    open_pointer(r);
    discover(r, 0);
    assert(!sophia_ss_panel_bind(&r->s, &panel, &bar, TOPOLOGY, source, sizeof source));
    rig_run(r, 8);
    assert(sophia_ss_panel_ready(&panel));
}

static struct sf_r20_pointer record(uint16_t kind, uint64_t id)
{
    struct sf_r20_pointer v;
    memset(&v, 0, sizeof v);
    v.header.kind = kind;
    v.header.epoch = PEER_EPOCH;
    v.transaction = 3;
    v.grant_content_epoch = GRANT;
    v.event_id = id;
    return v;
}

static struct sf_r20_pointer hover(uint64_t id, const struct sf_r20_place *at, uint64_t sequence)
{
    struct sf_r20_pointer v = record(SF_R20_POINTER_HOVER, id);
    v.value.hover.state = at ? 1 : 2;
    v.value.hover.reason = !at;
    if (at)
        v.value.hover.place = *at;
    v.value.hover.sequence = sequence;
    return v;
}

static struct sf_r20_pointer press(uint64_t id, const struct sf_r20_place *at, uint64_t press_id)
{
    struct sf_r20_pointer v = record(SF_R20_POINTER_PRESS, id);
    v.value.press.place = *at;
    v.value.press.press_id = press_id;
    return v;
}

static struct sf_r20_pointer end(uint64_t id, uint64_t press_id, uint16_t outcome, uint16_t reason)
{
    struct sf_r20_pointer v = record(SF_R20_POINTER_PRESS_END, id);
    v.value.press_end.press_id = press_id;
    v.value.press_end.outcome = outcome;
    v.value.press_end.reason = reason;
    return v;
}

static struct sf_r20_pointer drag(uint64_t id, uint64_t press_id, uint32_t x, uint64_t sequence)
{
    struct sf_r20_pointer v = record(SF_R20_POINTER_DRAG, id);
    v.value.drag.press_id = press_id;
    v.value.drag.x = x;
    v.value.drag.final = 1;
    v.value.drag.sequence = sequence;
    return v;
}

static struct sf_r20_pointer steps(uint64_t id, const struct sf_r20_place *at, uint64_t sequence)
{
    struct sf_r20_pointer v = record(SF_R20_POINTER_STEPS, id);
    v.value.steps.place = *at;
    v.value.steps.vertical = -2;
    v.value.steps.sequence = sequence;
    return v;
}

static void say(struct rig *r, struct sf_r20_pointer v)
{
    uint8_t b[SF_R20_POINTER_MAX_BYTES];
    size_t n;
    v.header.sequence = ++r->p.sequence;
    assert(!sf_r20_pointer_encode(b, sizeof b, &v, &n));
    peer_raw(&r->p, b, n);
}

static void heard(struct rig *r, struct sf_r20_pointer v)
{
    const struct sf_r20_pointer *got;
    say(r, v);
    v.header.sequence = r->p.sequence;
    rig_run(r, 8);
    got = sf_r20_panel_pointer(&r->s);
    assert(got && !memcmp(got, &v, sizeof v));
    taken(r, v.header.kind);
    assert(!sf_r20_panel_pointer(&r->s));
}

static void act(struct rig *r, uint64_t id, uint16_t kind, const struct sf_r20_place *at)
{
    uint8_t b[256];
    struct sophia_sf_record v = {0};
    size_t n;
    v.header.kind = SOPHIA_SF_ACTION;
    v.header.epoch = PEER_EPOCH;
    v.header.sequence = ++r->p.sequence;
    v.value.action = (struct sophia_sf_action){
        .transaction = 3, .grant_connection_epoch = PEER_EPOCH, .grant_content_epoch = GRANT,
        .output_id = at->output_id, .output_generation = at->output_generation,
        .candidate_generation = at->candidate_generation,
        .presentation_epoch = at->presentation_epoch,
        .interaction_generation = at->interaction_generation, .allocation_id = at->allocation_id,
        .allocation_generation = at->allocation_generation, .target_id = at->target_id,
        .target_generation = at->target_generation, .action_id = at->action_id, .event_id = id,
        .kind = kind, .reason = kind == 3 ? 2 : 0};
    assert(!sf_r20_action_encode(b, sizeof b, sf_r20_panel_limits(&r->s), &v, &n));
    peer_raw(&r->p, b, n);
}

/* One PointerAck reaches the host. Its receipt names kind 283, which the
 * scripted peer's encoder does not know. */
static void acknowledges(struct rig *r, uint16_t kind, uint64_t sequence)
{
    struct sf_r20_pointer got;
    uint64_t ticket;
    r->p.policy = P_SILENT;
    assert(!sf_r20_panel_ack(&r->s, 70, &ticket));
    rig_run(r, 8);
    assert(!sf_r20_pointer_decode(r->p.staged, peer_get(r->p.last_submit + 16, 4), &got));
    assert(got.header.kind == SF_R20_POINTER_ACK && got.header.epoch == PEER_EPOCH);
    assert(got.header.submission == peer_get(r->p.last_submit + 8, 8) && got.transaction == 70);
    assert(got.grant_content_epoch == GRANT && got.value.ack.kind == kind);
    assert(got.value.ack.sequence == sequence);
    peer_submitted(&r->p, got.header.submission, SOPHIA_SF_ACTION_ACK);
    peer_put(r->p.journal + r->p.journal_used - 8, SF_R20_POINTER_ACK, 2);
    submitted(r, ticket);
    r->p.policy = P_ACCEPT;
}

static void answers_action(struct rig *r, uint64_t id)
{
    struct sophia_sf_record got;
    uint64_t ticket;
    assert(!sf_r20_panel_answer(&r->s, 71, id, 1, &ticket));
    submitted(r, ticket);
    assert(!sophia_sf_decode(r->p.staged, peer_get(r->p.last_submit + 16, 4), &got));
    assert(got.header.kind == SOPHIA_SF_ACTION_ACK && got.value.action_ack.event_id == id);
    assert(got.value.action_ack.target_id == here.target_id);
    assert(got.value.action_ack.disposition == 1);
    assert(got.value.action_ack.presentation_epoch == here.presentation_epoch);
    assert(sf_r20_panel_answer(&r->s, 71, id, 1, &ticket) == SOPHIA_9P_AGAIN);
}

/* Target 1 is a button that scrolls and 2 a slider that does. The rest cycle
 * through these flags. */
static void fill(struct sf_r20_target *t, size_t n)
{
    static const uint32_t flags[] = {SF_R20_HOVER | SF_R20_PRESS | SF_R20_STEPS_VERTICAL,
                                     SF_R20_PRESS | SF_R20_DRAG_X | SF_R20_STEPS_VERTICAL, 0,
                                     SF_R20_HOVER};
    size_t i;
    for (i = 0; i < n; ++i) {
        t[i].target = (struct sophia_sf_content_target){
            0, 1, i + 1, 2, i + 100, (int32_t)(i * 15), 0, 15, 24};
        t[i].flags = flags[i % 4];
    }
}

/* Draw, commit 128 targets, and have the scene presented. */
static void draw(struct rig *r)
{
    static struct sf_r20_target targets[SF_R20_MAX_TARGETS + 1], got[SF_R20_MAX_TARGETS];
    struct sophia_sft_commit v = scene(1, 1, 0);
    struct sophia_sft_record decoded;
    uint64_t ticket = 77;
    size_t n;
    bind_pointer(r);
    open_stream(r);
    transfer(r, 0, 1, 1, 0, 0);
    fill(targets, 129);
    /* Refused before the credit is spent. */
    assert(sf_r20_panel_commit(&panel, &v, targets, 129, &ticket) == SOPHIA_9P_ARGUMENT);
    targets[5].flags = SF_R20_DRAG_X;
    assert(sf_r20_panel_commit(&panel, &v, targets, 128, &ticket) == SOPHIA_9P_ARGUMENT);
    fill(targets, 129);
    assert(ticket == 77 && sophia_ss_panel_has_credit(&panel));
    assert(!sf_r20_panel_commit(&panel, &v, targets, 128, &ticket));
    assert(!sophia_ss_panel_has_credit(&panel));
    submitted(r, ticket);
    assert(!sf_r20_commit_decode(r->p.staged, peer_get(r->p.last_submit + 16, 4),
                                 sf_r20_panel_limits(&r->s), &decoded, got, &n));
    assert(n == 128 && got[1].flags == targets[1].flags && got[127].target.target_id == 128);
    outcome(r, 1, 2, 0);
    taken(r, SOPHIA_SFT_OUTCOME);
    assert(sophia_ss_panel_has_credit(&panel));
}

static void pointer_life(void)
{
    struct rig r;
    struct sophia_sf_record direct = {0};
    struct sophia_sft_commit plain = scene(2, 1, 0);
    uint64_t ticket = 77;
    draw(&r);
    assert(sf_r20_panel_ack(&r.s, 70, &ticket) == SOPHIA_9P_AGAIN);

    /* A click on the button, with hover first and one ack for two records. */
    heard(&r, hover(1, &here, 1));
    assert(sf_r20_panel_state(&r.s)->hovering);
    heard(&r, press(2, &here, 1));
    heard(&r, steps(3, &here, 1));
    heard(&r, hover(4, NULL, 2));
    assert(!sf_r20_panel_state(&r.s)->hovering && sf_r20_panel_state(&r.s)->pressed);
    acknowledges(&r, 1, 2);
    acknowledges(&r, 3, 1);
    assert(sf_r20_panel_ack(&r.s, 70, &ticket) == SOPHIA_9P_AGAIN);
    heard(&r, hover(5, &here, 3));
    heard(&r, end(6, 1, 1, 0));
    act(&r, 7, 1, &here);
    rig_run(&r, 8);
    assert(!sf_r20_panel_pointer(&r.s)); /* the event is no pointer record */
    taken(&r, SOPHIA_SF_ACTION);
    direct.header.kind = SOPHIA_SF_ACTION_ACK;
    assert(sophia_ss_submit(&r.s, &direct, 1, &ticket) == SOPHIA_9P_ARGUMENT && ticket == 77);
    answers_action(&r, 7);

    /* The secondary button, cancelled before the answer: none is owed. */
    act(&r, 8, 4, &here);
    taken(&r, SOPHIA_SF_ACTION);
    act(&r, 8, 3, &here);
    taken(&r, SOPHIA_SF_ACTION);
    assert(sf_r20_panel_answer(&r.s, 71, 8, 1, &ticket) == SOPHIA_9P_AGAIN);
    /* One that crosses with the answer changes nothing. */
    act(&r, 9, 1, &here);
    taken(&r, SOPHIA_SF_ACTION);
    answers_action(&r, 9);
    act(&r, 9, 3, &here);
    taken(&r, SOPHIA_SF_ACTION);
    assert(sf_r20_panel_state(&r.s)->last_event == 9);

    /* The slider has no hover, so none comes first. Its flags then change. */
    heard(&r, hover(10, NULL, 4));
    heard(&r, steps(11, &there, 2));
    heard(&r, press(12, &there, 2));
    heard(&r, drag(13, 2, 128, 1));
    heard(&r, end(14, 2, 3, 2));
    assert(!sf_r20_panel_state(&r.s)->pressed);
    acknowledges(&r, 1, 4);
    acknowledges(&r, 2, 1);
    acknowledges(&r, 3, 2); /* sent before the drag, and still owed */

    /* The ordinary commit still works, without flags. */
    plain.candidate.target_count = 1;
    plain.candidate.targets[0] = (struct sophia_sf_content_target){0, 1, 1, 3, 100, 0, 0, 15, 24};
    assert(!sophia_ss_panel_commit(&panel, &plain, &ticket));
    submitted(&r, ticket);
    outcome(&r, 2, 2, 0);
    taken(&r, SOPHIA_SFT_OUTCOME);
    rig_close(&r);
}

/* Revision 20 allows a popout of 2048 px. Revision 19 stops at 1024. */
static void wide_popout(void)
{
    struct rig r;
    struct sophia_sf_allocation_result wide = pop;
    bind_pointer(&r);
    wide.pixel_height = 100;
    wide.pixel_width = 2049;
    assert(sophia_ss_panel_popout(&panel, &wide) == SOPHIA_9P_ARGUMENT);
    wide.pixel_width = 2048;
    assert(!sophia_ss_panel_popout(&panel, &wide));
    rig_close(&r);
    if (HOST) {
        bind_bar(&r);
        wide.pixel_width = 1025;
        assert(sophia_ss_panel_popout(&panel, &wide) == SOPHIA_9P_ARGUMENT);
        rig_close(&r);
    }
}

/* A full queue refuses an ack and an answer without counting them as sent. */
static void room_comes_first(void)
{
    struct rig r;
    struct sophia_ss_reservation held;
    uint64_t ticket = 77;
    draw(&r);
    heard(&r, hover(1, &here, 1));
    act(&r, 2, 1, &here);
    taken(&r, SOPHIA_SF_ACTION);
    assert(!sophia_ss_reserve(&r.s, 4, 8192, &held));
    assert(sf_r20_panel_ack(&r.s, 70, &ticket) == SOPHIA_9P_BUSY);
    assert(sf_r20_panel_answer(&r.s, 71, 2, 1, &ticket) == SOPHIA_9P_BUSY && ticket == 77);
    assert(!sophia_ss_cancel(&r.s, &held));
    acknowledges(&r, 1, 1);
    answers_action(&r, 2);
    rig_close(&r);
}

/* One record that Session may not send ends the session. */
static void strays(void)
{
    unsigned i;
    for (i = 0; i < 14; ++i) {
        struct rig r;
        struct sf_r20_pointer v = hover(2, &here, 2);
        draw(&r);
        heard(&r, hover(1, &here, 1));
        if (i == 0)
            v.value.hover.sequence = 3;
        else if (i == 1)
            v.event_id = 1;
        else if (i == 2)
            v.grant_content_epoch++;
        else if (i == 3)
            v.header.epoch++;
        else if (i == 4)
            v = press(2, &there, 1); /* hover is on another target */
        else if (i == 5)
            v = steps(2, &there, 1);
        else if (i == 6)
            v = end(2, 1, 1, 0); /* no press */
        else if (i == 7)
            v = drag(2, 1, 1, 1);
        else if (i == 8) {
            heard(&r, press(2, &here, 1));
            v = hover(3, &there, 2); /* hover leaves the pressed target */
        } else if (i == 9) {
            heard(&r, press(2, &here, 1));
            v = press(3, &here, 2);
        } else if (i == 10) {
            r.p.sequence++; /* a journal gap */
        }
        if (i < 11)
            say(&r, v);
        else if (i == 11)
            act(&r, 2, 1, &there);
        else if (i == 12)
            act(&r, 2, 3, &here); /* a cancel of nothing */
        else {
            act(&r, 2, 1, &here);
            taken(&r, SOPHIA_SF_ACTION);
            act(&r, 2, 3, &there); /* a cancel of another target */
        }
        rig_run(&r, 8);
        if (sophia_ss_state(&r.s) != SOPHIA_SS_FAILED)
            fprintf(stderr, "stray %u left state %d\n", i, sophia_ss_state(&r.s));
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && !sf_r20_panel_pointer(&r.s));
        rig_close(&r);
    }
}

/* A revision 19 session has none of this. */
static void revision_19_has_none(void)
{
    struct rig r;
    struct sf_r20_target t;
    struct sophia_sft_commit v = scene(1, 1, 0);
    uint64_t ticket;
    bind_bar(&r);
    fill(&t, 1);
    assert(!sf_r20_panel_limits(&r.s) && !sf_r20_panel_state(&r.s));
    assert(sf_r20_panel_ack(&r.s, 70, &ticket) == SOPHIA_9P_ARGUMENT);
    assert(sf_r20_panel_answer(&r.s, 70, 1, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    assert(sf_r20_panel_commit(&panel, &v, &t, 1, &ticket) == SOPHIA_9P_ARGUMENT);
    say(&r, hover(1, &here, 1));
    rig_run(&r, 8);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
}

int main(void)
{
    assert(!revision_19());
    offers();
    answers();
    pointer_life();
    wide_popout();
    room_comes_first();
    strays();
    if (HOST)
        revision_19_has_none();
    puts("panel pointer trial: exact offer, 128 targets, records, acks and refusals: ok");
    return 0;
}
