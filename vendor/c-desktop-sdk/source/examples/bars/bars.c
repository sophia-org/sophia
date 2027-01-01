/* See bars.h. */
#define _POSIX_C_SOURCE 200809L
#include "bars.h"
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

enum { BAR = SOPHIA_OB_BAR, POPOUT = SOPHIA_OB_POPOUT };
enum { CREATE = 1, RELEASE = 3 };
enum { GRANTED = 1, REFUSED = 2, INVALIDATED = 4 };
enum { ACCEPTED = 2 };
enum { PREPARED = 1, PRESENTED = 2 };
enum { CANCELLED = 11 }; /* the reason */
/* A cancelled picture is offered once more. Session may be short of memory for long, so
 * after that only a click on the bar allows another try. */
enum { TRIES = 2 };
enum { RETRY_MS = 1000 }; /* of a cancelled cleanup, as revision 20 sets it */

static int fail(const char *what)
{
    fprintf(stderr, "sophia-bars-c: %s\n", what);
    return -1;
}

/* One line in one write, so that no other writer can split it. */
static void line(const char *format, ...)
{
    char b[128];
    va_list v;
    int n;
    va_start(v, format);
    n = vsnprintf(b, sizeof(b), format, v);
    va_end(v);
    if (n > 0 && write(STDERR_FILENO, b, (size_t)n) < 0)
        return; /* nobody reads it */
}

void bars_paint(uint8_t *to, uint32_t source, int popout, uint32_t tone, uint32_t width,
                uint32_t height)
{
    static const uint32_t palette[3][4] = {{0x102040, 0x2060a0, 0x40a0e0, 0xa0e0ff},
                                           {0x401020, 0xa02060, 0xe040a0, 0xffa0e0},
                                           {0x204010, 0x60a020, 0xa0e040, 0xe0ffa0}};
    uint32_t x, y;
    for (y = 0; y < height; y++)
        for (x = 0; x < width; x++, to += 4) {
            const uint32_t at = popout ? 3 * ((x / 20 + y / 20) % 2) : (x / 32 + y / 8 + tone) % 4;
            const uint32_t rgb = palette[source - 1][at];
            to[0] = (uint8_t)rgb;
            to[1] = (uint8_t)(rgb >> 8);
            to[2] = (uint8_t)(rgb >> 16);
            to[3] = 255;
        }
}

int bars_start(struct bars *b, struct sophia_ss *s, uint8_t *const *sources, uint32_t count)
{
    static void *storage; /* for the one session of this program */
    const size_t bytes = sophia_ob_storage_bytes();
    memset(b, 0, sizeof(*b));
    b->session = s;
    if (!storage && !(storage = malloc(bytes)))
        return fail("no memory");
    return sophia_ob_attach(&b->px, s, sources, count, storage, bytes)
               ? fail("the sources are not those that Session grants")
               : 0;
}

/* What is held on this binding: its bar or its popout. */
static int held(const struct bars *b, uint64_t binding, uint32_t role)
{
    struct sophia_ob_target t;
    return sophia_ob_held(b->px, binding, role, &t);
}

static int same(struct sophia_ob_name a, struct sophia_ob_name b)
{
    return a.id == b.id && a.generation == b.generation;
}

/* Still Bound, as far as the files that were read and announced say? Otherwise what
 * Session refuses for it is no error. */
static int bound(const struct bars *b, uint64_t binding)
{
    struct sophia_ob_binding v;
    uint32_t i;
    for (i = 0; sophia_ob_current(b->px) && sophia_ob_get_binding(b->px, i, &v); i++)
        if (v.binding_generation == binding)
            return v.state == SOPHIA_OB_BOUND;
    return 0;
}

static uint32_t with_binding(const struct bars *b, uint64_t binding)
{
    uint32_t i;
    for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++)
        if (binding && b->bar[i].binding == binding)
            return i + 1;
    return 0;
}

/* 1 if it went, 0 if it must wait, or -1. */
static int took(struct bars *b, int status, const uint64_t *ticket)
{
    if (status == SOPHIA_9P_BUSY)
        return 0;
    if (status || b->ticket_count == SOPHIA_SS_SLOTS)
        return fail("a record could not be sent");
    b->tickets[b->ticket_count++] = *ticket;
    return 1;
}

static int check_tickets(struct bars *b)
{
    unsigned i = 0;
    while (i < b->ticket_count) {
        enum sophia_ss_outcome outcome;
        if (sophia_ss_outcome(b->session, b->tickets[i], &outcome, NULL))
            return fail("a record was lost");
        if (outcome == SOPHIA_SS_SUBMITTED)
            b->tickets[i] = b->tickets[--b->ticket_count];
        else if (outcome == SOPHIA_SS_ADMITTED_LOCAL || outcome == SOPHIA_SS_IN_FLIGHT)
            i++;
        else
            return fail("Session did not take a record");
    }
    return 0;
}

/* Returns 1 when the answer must wait for room. */
static int action(struct bars *b, const struct sophia_sf_action *a)
{
    struct sophia_ob_stream v;
    struct sophia_ob_target t;
    uint32_t i = 0;
    uint64_t ticket;
    int known = 0, sent;
    if (a->kind == 3) /* Session withdrew it. */
        return 0;
    if (a->kind == 2)
        known = b->popout.allocation && b->popout.allocation == a->allocation_id;
    else
        for (i = 0; i < SOPHIA_OB_MAX_SOURCES && !known; i++) {
            known = sophia_ob_held(b->px, b->bar[i].binding, BAR, &t) &&
                    sophia_ob_get_stream(b->px, b->bar[i].binding, &v) && v.shown[0].id &&
                    t.allocation_id == a->allocation_id &&
                    t.allocation_generation == a->allocation_generation && a->kind == 1 &&
                    (a->target_id == 1 || a->target_id == 2) && a->target_generation == 1 &&
                    a->action_id == a->target_id;
        }
    sent = sophia_ob_answer(b->px, a->event_id, known, &ticket);
    if (sent == SOPHIA_9P_AGAIN) /* a cancel has crossed */
        return 0;
    sent = took(b, sent, &ticket);
    if (sent <= 0)
        return sent ? -1 : 1;
    if (!known)
        return 0;
    if (a->kind == 2) {
        b->popout.closing = 1;
        line("r22 dismiss %llu\n", (unsigned long long)a->output_id);
        return 0;
    }
    line("r22 action %llu %llu\n", (unsigned long long)a->output_id,
         (unsigned long long)a->target_id);
    if (b->bar[i - 1].retry_at && !b->bar[i - 1].patient) {
        b->bar[i - 1].retry_at = 0;
        b->bar[i - 1].hurried = 1;
    }
    if (a->target_id == 1) {
        b->bar[i - 1].repaints++;
        b->bar[i - 1].owed = 0;
        if (b->bar[i - 1].cancelled >= TRIES)
            b->bar[i - 1].cancelled = TRIES - 1;
    } else if ((!b->popout.allocation && !b->popout.request) || b->popout.closing)
        b->wish = i;
    return 0;
}

static int allocated(struct bars *b, const struct sophia_sf_allocation_result *a)
{
    uint32_t i;
    if (a->status == GRANTED)
        b->granted = 1;
    if (a->status == INVALIDATED) {
        if (a->allocation_id == b->popout.allocation)
            b->popout.closing = b->popout.ended = 1;
        else
            for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++)
                if (bound(b, b->bar[i].binding) && !held(b, b->bar[i].binding, BAR) &&
                    b->bar[i].painted)
                    return fail("Session took back a bar");
        return 0;
    }
    if (b->popout.request == a->allocation_request_id) {
        b->popout.request = 0;
        if (b->popout.allocation) /* released, or refused because status 4 crossed it */
            b->popout.ended = 1;
        else if (a->status == GRANTED)
            b->popout.allocation = a->allocation_id;
        else if (bound(b, b->popout.binding))
            return fail("Session refused a popout");
        return 0;
    }
    for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++)
        if (b->bar[i].request == a->allocation_request_id) {
            b->bar[i].request = 0;
            b->bar[i].reserve = a->pixel_height < a->allowed_reservation_extent
                                    ? a->pixel_height
                                    : a->allowed_reservation_extent;
            return a->status == GRANTED || !bound(b, b->bar[i].binding)
                       ? 0
                       : fail("Session refused a bar");
        }
    return fail("an answer to no request");
}

/* A loan that ended without a picture. That is normal for a popout that is dismissed
 * meanwhile, and when the allocation has ended and its event is still to come. */
static int not_lent(struct bars *b, uint32_t source, uint32_t role, int normal)
{
    b->bar[source - 1].lent = 0;
    if (normal) {
        if (role == POPOUT)
            b->popout.closing = 1;
        return 0;
    }
    return bound(b, b->bar[source - 1].binding) ? fail("Session did not take a picture") : 0;
}

static int status(struct bars *b, const struct sophia_sf_resource_status *v)
{
    uint32_t i;
    for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++) {
        struct sophia_ob_loan l;
        if (!b->bar[i].lent || !sophia_ob_get_loan(b->px, i + 1, &l) ||
            l.name.id != v->resource_id || l.name.generation != v->resource_generation)
            continue;
        if (v->status != ACCEPTED) {
            if (l.role == BAR && v->reason == CANCELLED) {
                b->bar[i].painted = 0; /* the repaint is still owed */
                b->bar[i].cancelled++;
            }
            return not_lent(b, i + 1, l.role, v->reason == CANCELLED);
        }
        b->bar[i].lent = 0;
        if (l.role == BAR)
            b->bar[i].cancelled = 0;
        return 0;
    }
    return 0;
}

static int outcome(struct bars *b, const struct sophia_sft_outcome *o)
{
    const uint32_t i = with_binding(b, o->facts_generation);
    struct bars_bar *v = &b->bar[i ? i - 1 : 0];
    if (!i || o->candidate.kind == PREPARED)
        return 0;
    if (o->candidate.kind != PRESENTED) {
        struct sophia_ob_stream s;
        /* Only the bar was to change. A lock does this, and nothing tells of its end, so
         * another frame has to wait for a click. */
        if (o->candidate.reason == CANCELLED && !v->with_popout &&
            sophia_ob_get_stream(b->px, v->binding, &s)) {
            if (!s.shown[1].id) {
                v->owed = 1;
                return 0;
            }
            /* The popout was to go. */
            v->retry_at = b->now_ms + RETRY_MS;
            v->patient = v->hurried;
            v->hurried = 0;
            return 0;
        }
        if (!bound(b, v->binding))
            return 0;
        if (o->candidate.reason != CANCELLED || !v->with_popout)
            return fail("Session did not show a frame");
        b->popout.closing = 1; /* Session is withdrawing it. */
        return 0;
    }
    v->hurried = v->patient = 0;
    if (!v->ready) {
        v->ready = 1;
        line("r22 ready %llu %llu %u\n", (unsigned long long)v->output,
             (unsigned long long)v->binding, i);
    }
    if (v->with_popout && !b->popout.told) {
        b->popout.told = 1;
        line("r22 popout %llu\n", (unsigned long long)v->output);
    }
    return 0;
}

/* 0, 1 to hear it again later, or -1. */
static int event(struct bars *b, const struct sophia_sf_record *e)
{
    uint32_t i;
    switch (e->header.kind) {
    case SOPHIA_SF_OBJECT_PUBLISHED: {
        const struct sophia_sf_object_published *v = &e->value.object_published;
        b->objects[v->object_kind].generation = v->generation;
        b->objects[v->object_kind].qid = v->qid;
        b->objects[v->object_kind].due = 1;
        return 0;
    }
    case SOPHIA_SF_ALLOCATION_RESULT:
        return allocated(b, &e->value.allocation_result);
    case SOPHIA_SF_RESOURCE_STATUS:
        return status(b, &e->value.resource_status);
    case SOPHIA_SF_ACTION:
        return action(b, &e->value.action);
    case SOPHIA_SFT_OUTCOME:
        return outcome(b, &e->value.frame.outcome);
    case SOPHIA_SFT_REFUSED:
        /* A commit that crossed the end of its stream goes again on the next one. */
        for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++) {
            struct sophia_ob_stream v;
            if (sophia_ob_get_stream(b->px, b->bar[i].binding, &v) &&
                v.stream_id == e->value.frame.refused.stream_id &&
                (e->value.frame.refused.request_kind != SOPHIA_SFT_COMMIT ||
                 v.open) &&
                bound(b, b->bar[i].binding))
                return fail("Session refused a frame");
        }
        return 0;
    default: /* A stream opened or closed, a picture is back, or a pointer record. */
        return 0;
    }
}

/* An announced object must be fetched before later events can be acknowledged. */
static int fetch(struct bars *b)
{
    const struct sophia_sf_record *o;
    int kind, r;
    if (b->fetching) {
        r = sophia_ss_object_result(b->session, &o);
        if (r == SOPHIA_9P_BUSY)
            return 0;
        /* AGAIN: a newer one replaced it, and its own announcement follows. */
        if (r && r != SOPHIA_9P_AGAIN)
            return fail("an object could not be read");
        b->fetching = 0;
    }
    for (kind = SOPHIA_SF_LIMITS; kind <= (int)SOPHIA_SF_OBJECT_KINDS; kind++) {
        if (!b->objects[kind].due)
            continue;
        r = sophia_ss_object(b->session, (uint16_t)kind, b->objects[kind].generation,
                             b->objects[kind].qid);
        if (r == SOPHIA_9P_BUSY)
            return 0;
        if (r)
            return fail("an object could not be asked for");
        b->objects[kind].due = 0;
        b->fetching = 1;
        return 0;
    }
    return 0;
}

static int request(struct bars *b, const struct sophia_sf_allocation_request *want,
                   uint64_t binding, uint64_t *id)
{
    uint64_t ticket, given;
    const int r = took(b, sophia_ob_request(b->px, want, binding, &given, &ticket),
                       &ticket);
    if (r > 0)
        *id = given;
    return r;
}

static int ask_bar(struct bars *b, struct bars_bar *v)
{
    const struct sophia_sf_outputs *outputs = sophia_ob_outputs(b->px);
    struct sophia_sf_allocation_request want = {
        .transaction = 1, .operation = CREATE, .role = BAR, .edge = 1,
        .desired_height = BARS_HEIGHT};
    uint32_t i;
    if (!sophia_ob_may_ask(b->px, v->binding))
        return 0;
    /* This read of SP2D came before any grant. */
    if (!b->granted && sophia_ob_pixel_targets(b->px))
        return fail("Session shows targets that nobody asked for");
    for (i = 0; outputs && i < outputs->output_count; i++)
        if (outputs->outputs[i].output_id == v->output)
            want.desired_width = outputs->outputs[i].local_width;
    return request(b, &want, v->binding, &v->request);
}

static int ask_popout(struct bars *b)
{
    const struct bars_bar *v = &b->bar[b->wish - 1];
    struct sophia_ob_target t;
    struct sophia_ob_stream s;
    struct sophia_sf_allocation_request want = {
        .transaction = 1, .operation = CREATE, .role = POPOUT, .edge = 1,
        .desired_width = BARS_POPOUT_WIDTH, .desired_height = BARS_POPOUT_HEIGHT};
    int r;
    if (!sophia_ob_held(b->px, v->binding, BAR, &t) ||
        !sophia_ob_get_stream(b->px, v->binding, &s) || !s.shown[0].id) { /* its bar has gone */
        b->wish = 0;
        return 1;
    }
    if (s.next[0].id) /* the epoch must be the one on screen */
        return 0;
    want.parent_id = t.allocation_id;
    want.parent_presentation_epoch = s.presentation_epoch;
    want.anchor_width = t.width;
    want.anchor_height = t.height;
    r = request(b, &want, 0, &b->popout.request);
    if (r > 0) {
        b->popout.binding = v->binding;
        b->wish = 0;
    }
    return r;
}

/* Takes the popout apart: off the screen, its picture back, then its allocation. */
static int close_popout(struct bars *b)
{
    const struct sophia_sf_allocation_request want = {
        .transaction = 1, .operation = RELEASE, .prior_id = b->popout.allocation};
    struct sophia_ob_stream s;
    struct sophia_ob_picture p = {{0, 0}, 0, 0, 0, 0, 0, 0};
    uint64_t ticket;
    if ((sophia_ob_get_stream(b->px, b->popout.binding, &s) && (s.shown[1].id || s.next[1].id)) ||
        b->popout.request)
        return 0;
    while (sophia_ob_next_picture(b->px, p.name.id, &p))
        if (!p.retiring && p.role == POPOUT)
            return took(b, sophia_ob_retire(b->px, p.name.id, &ticket), &ticket);
    if (sophia_ob_popout_busy(b->px))
        return 0;
    if (!b->popout.ended)
        return request(b, &want, 0, &b->popout.request);
    memset(&b->popout, 0, sizeof(b->popout));
    return 1;
}

/* The next frame of this bar, if there is something to show. */
static int show(struct bars *b, uint32_t source)
{
    struct bars_bar *v = &b->bar[source - 1];
    struct sophia_ob_stream s;
    struct sophia_ob_target t;
    struct sophia_ob_picture p;
    const int streams = sophia_ob_get_stream(b->px, v->binding, &s);
    const int mine = b->popout.binding == v->binding && b->popout.allocation;
    struct sophia_ob_scene scene = {.binding_generation = v->binding,
                                    .reservation_extent = v->reserve, .area_count = 2};
    struct sophia_ob_area areas[2] = {{{0}, 0}, {{0}, 0}};
    uint64_t ticket;
    uint32_t i;
    int r;
    /* A popout that is asked for names what the bar shows now. */
    if (!sophia_ob_held(b->px, v->binding, BAR, &t) || (streams && s.next[0].id) || v->retry_at ||
        (b->popout.request && !b->popout.allocation && b->popout.binding == v->binding))
        return 0;
    if (mine && b->popout.closing && streams && s.shown[1].id)
        scene.change = SOPHIA_OB_HIDE_POPOUT;
    else if (!v->owed && sophia_ob_newest(b->px, t.allocation_id, &p) &&
             (!streams || !same(p.name, s.shown[0])))
        scene.change = SOPHIA_OB_SHOW_BAR;
    else if (mine && !b->popout.closing && streams && !s.shown[1].id &&
             sophia_ob_newest(b->px, b->popout.allocation, &p))
        scene.change = SOPHIA_OB_SHOW_POPOUT;
    else
        return 0;
    /* Session closes a stream that idles, so open one when a frame is ready. */
    if (!streams || s.closed)
        return took(b, sophia_ob_open(b->px, v->binding, &ticket), &ticket);
    if (!s.credit)
        return 0;
    for (i = 0; i < 2; i++) {
        const uint32_t half = t.width / 2;
        areas[i].target = (struct sophia_sf_content_target){
            0, 1, i + 1, 1, i + 1, i ? (int32_t)half : 0, 0,
            i ? t.width - half : half, t.height};
    }
    scene.areas = areas;
    r = took(b, sophia_ob_commit(b->px, &scene, &ticket), &ticket);
    if (r > 0)
        v->with_popout = sophia_ob_get_stream(b->px, v->binding, &s) && s.next[1].id;
    return r;
}

/* Paints and lends the next picture of this source. */
static int draw(struct bars *b, uint32_t source)
{
    struct bars_bar *v = &b->bar[source - 1];
    struct sophia_ob_target t;
    struct sophia_ob_stream s;
    struct sophia_ob_picture p;
    const int has_bar = sophia_ob_held(b->px, v->binding, BAR, &t);
    const int popout = b->popout.binding == v->binding && b->popout.allocation && !b->popout.closing &&
                       !b->popout.painted;
    /* One repaint at a time, so that each of them is seen. */
    const int bar = (!v->painted && v->cancelled < TRIES &&
                     (!v->cancelled || bound(b, v->binding))) ||
                    (v->painted && v->repaints && has_bar &&
                     sophia_ob_get_stream(b->px, v->binding, &s) &&
                     sophia_ob_newest(b->px, t.allocation_id, &p) && same(p.name, s.shown[0]) &&
                     !s.next[0].id);
    uint32_t role = v->filled;
    uint8_t *pixels;
    int r;
    if (role && !held(b, v->binding, role)) { /* it ended before its picture could go */
        sophia_ob_abort(b->px, v->filling);
        v->filled = 0;
        return 1;
    }
    if (!has_bar || v->lent || (!role && ((!popout && !bar) || v->retry_at)))
        return 0;
    if (!role) {
        role = popout ? POPOUT : BAR;
        pixels = sophia_ob_held(b->px, v->binding, role, &t)
                     ? sophia_ob_fill(b->px, t.allocation_id)
                     : NULL;
        if (!pixels) /* no row in SP2D yet, or no name has come back */
            return 0;
        if (role == POPOUT)
            b->popout.painted = 1;
        else if (v->painted) {
            v->tone++;
            v->repaints--;
        }
        if (role == BAR)
            v->painted = 1;
        bars_paint(pixels, source, role == POPOUT, v->tone, t.width, t.height);
        v->filling = t.allocation_id;
        v->filled = (uint8_t)role;
    }
    r = sophia_ob_offer(b->px, v->filling);
    if (r == SOPHIA_9P_BUSY)
        return 0;
    v->filled = 0;
    if (r == SOPHIA_9P_AGAIN) { /* not usable now: the same picture once it is again */
        if (role == POPOUT)
            b->popout.painted = 0;
        else
            v->painted = 0;
        return 1;
    }
    if (r)
        return fail("a picture could not be offered");
    v->lent = (uint8_t)role;
    return 1;
}

/* 1 if anything was done. */
static int advance(struct bars *b)
{
    struct sophia_ob_binding row;
    struct sophia_ob_loan loan;
    uint32_t i;
    int r = 0;
    for (i = 0; !r && sophia_ob_get_binding(b->px, i, &row); i++) {
        struct bars_bar *v = row.source ? &b->bar[row.source - 1] : NULL;
        if (!v || row.state != SOPHIA_OB_BOUND)
            continue;
        if (v->binding != row.binding_generation && !v->lent && !v->request) {
            memset(v, 0, sizeof(*v));
            if (b->wish == row.source)
                b->wish = 0;
            v->binding = row.binding_generation;
            v->output = row.output_id;
        }
        if (v->binding == row.binding_generation && !v->request && !held(b, v->binding, BAR))
            r = ask_bar(b, v);
    }
    for (i = 0; i < SOPHIA_OB_MAX_SOURCES && !r; i++) {
        /* The write of an offer was refused, so no event tells of it. */
        if (b->bar[i].lent && sophia_ob_get_loan(b->px, i + 1, &loan) && !loan.open)
            r = not_lent(b, i + 1, b->bar[i].lent, sophia_ob_offer_error(b->px) == 116) ? -1 : 1;
        if (!r)
            r = show(b, i + 1);
        if (!r)
            r = draw(b, i + 1);
    }
    if (!r && b->popout.allocation && b->popout.closing)
        r = close_popout(b);
    if (!r && b->wish && !b->popout.allocation && !b->popout.request)
        r = ask_popout(b);
    return r;
}

int bars_step(struct bars *b)
{
    const struct sophia_sf_record *e;
    int r = 0;
    uint32_t i;
    if (check_tickets(b))
        return -1;
    for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++)
        if (b->bar[i].retry_at && b->now_ms >= b->bar[i].retry_at)
            b->bar[i].retry_at = b->bar[i].patient = 0;
    while (!sophia_ss_event(b->session, &e) && !(r = event(b, e)))
        if (sophia_ss_consume(b->session))
            return 0; /* the session has ended, and the caller sees why */
    if (r < 0 || fetch(b))
        return -1;
    while ((r = advance(b)) > 0)
        ;
    if (r < 0)
        return sophia_ss_state(b->session) == SOPHIA_SS_READY ? -1 : 0;
    (void)sophia_ss_ack(b->session);
    return 0;
}

int bars_timeout(const struct bars *b)
{
    uint64_t first = 0;
    uint32_t i;
    for (i = 0; i < SOPHIA_OB_MAX_SOURCES; i++)
        if (b->bar[i].retry_at && (!first || b->bar[i].retry_at < first))
            first = b->bar[i].retry_at;
    return !first ? -1 : first > b->now_ms ? (int)(first - b->now_ms) : 0;
}
