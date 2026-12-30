#include "colour.h"
#include <inttypes.h>
#include <string.h>

#ifdef __linux__
#ifdef SOPHIA_APPLICATION_PULL
struct window {
    struct session *session;
    struct controls controls;
    struct sm_px_configure latest;
    int dirty, ack, retiring;
    uint64_t closing, loan_deadline, retry_at;
};

static void redraw(struct window *w)
{
    w->dirty = 1;
}

static int draw(struct window *w)
{
    struct sophia_pull *p = &w->session->producer;
    if (w->closing || w->ack || !w->dirty || p->loan.state.phase != AVAILABLE ||
        (w->retry_at && now_ms() < w->retry_at))
        return 0;
    if (sophia_pull_draw(p, w->latest, paint, &w->controls.colour))
        return -1;
    w->dirty = 0;
    w->retry_at = 0;
    w->loan_deadline = now_ms() + 5000;
    report("COLOUR frame frame=%" PRIu64 " configure=%" PRIu64 " width=%u height=%u colour=%u",
           p->loan.state.frame, p->loan.serial, p->loan.width, p->loan.height, w->controls.colour);
    return 0;
}

static int receipt(struct window *w, const struct sophia_app_result *r)
{
    struct sophia_pull *p = &w->session->producer;
    if (r->op == SOPHIA_APP_READ) {
        if (sophia_pull_event(p, r))
            return -1;
        if (p->loan.state.phase == RELEASE)
            report("COLOUR outcome frame=%" PRIu64 " result=%s", p->loan.state.frame,
                   p->loan.reason ? "Superseded" : "Accepted");
        if (p->loan.state.phase == AVAILABLE) {
            w->loan_deadline = 0;
            if (p->loan.reason) {
                redraw(w);
                w->retry_at = now_ms() + 500;
            }
            report("COLOUR released frame=%" PRIu64 " slot=1 generation=%" PRIu64,
                   p->loan.state.frame, p->loan.state.frame);
            return 0;
        }
    } else if (r->op != SOPHIA_APP_WRITE || p->loan.state.phase != REQUEST)
        return -1;
    return sophia_app_read_pixel(p->app, SOPHIA_APP_PULL, p->loan.name);
}
#else
enum { SLOT = 1, QUEUE = 16 };
struct view {
    struct sm_px_configure size;
    unsigned colour;
};

struct window {
    struct session *session;
    struct growth growth;
    struct controls controls;
    struct sm_px_configure latest;
    struct view queue[QUEUE];
    unsigned count, painted, accepted_colour;
    uint64_t frame, retry, closing;
    unsigned backoff;
    int pending_write, retiring;
    unsigned char offer[80];
};

/* Keep the oldest work under backpressure and always retain the latest state. */
static void redraw(struct window *w)
{
    if (w->count == QUEUE)
        --w->count;
    w->queue[w->count++] = (struct view){w->latest, w->controls.colour};
}

static int submit(struct window *w)
{
    w->retry = 0;
    return sophia_app_write_pixel(&w->session->app, SOPHIA_APP_FRAMES, w->latest.window,
                                  w->offer, sizeof w->offer);
}

static int fits(const struct sm_px_producer *, const struct sm_px_configure *, size_t);

static int unchanged(void *context, unsigned char *pixels, size_t bytes)
{
    (void)context;
    (void)pixels;
    (void)bytes;
    return 1;
}

static int draw(struct window *w)
{
    struct sm_px_producer *p = w->growth.active;
    if (w->closing || !w->count || w->pending_write || !sm_px_free(p, SLOT))
        return 0;
    /* The resize was refused. Input tagged with it still changes the
     * last answered image. Never retry the refused request for input. */
    while (w->count && w->queue[0].size.serial == w->growth.refused) {
        if (p->answered && w->queue[0].colour != w->accepted_colour)
            break;
        --w->count;
        memmove(w->queue, w->queue + 1, w->count * sizeof w->queue[0]);
    }
    if (!w->count)
        return 0;
    struct view view = w->queue[0];
    int fallback = view.size.serial == w->growth.refused;
    if (fallback && sm_px_resume_answered(p))
        return -1;
    if (!fallback && !fits(p, &view.size, p->capacity))
        return grow(&w->growth, view.size);
    --w->count;
    memmove(w->queue, w->queue + 1, w->count * sizeof view);
    if (!fallback && view.size.serial != p->configure && sm_px_reconfigure(p, view.size))
        return -1;
    /* A solid colour changes every pixel, or none after coalescing. */
    int same = sm_px_patch_base(p, SLOT) == w->frame && view.colour == w->painted;
    struct sm_px_rect d = {0, 0, same ? 0 : p->width, same ? 0 : p->height};
    if (w->frame == UINT64_MAX ||
        sm_px_draw_mapped_with_damage(p, SLOT, ++w->frame, d, same ? unchanged : paint,
                                      &view.colour, w->offer))
        return -1;
    w->painted = view.colour;
    report("COLOUR frame frame=%" PRIu64 " configure=%" PRIu64 " width=%u height=%u colour=%u",
           w->frame, p->configure, p->width, p->height, view.colour);
    w->pending_write = 1;
    w->backoff = 2;
    return submit(w);
}

static int receipt(struct window *w, const struct sophia_app_result *r)
{
    struct sm_px_record record;
    if (sm_px_receipt(w->growth.active, r->data, r->bytes, &record))
        return -1;
    const uint64_t *v = record.value;
    /* This client waits for Released before painting the next frame. */
    if (record.kind == PX_OUTCOME && v[PX_RESULT] == 4)
        w->accepted_colour = w->painted;
    /* A presentation may free the last answer place. */
    if (record.kind == PX_PRESENTED && w->growth.stage == ASKING && w->growth.retry)
        w->growth.retry = now_ms();
    if (record.kind == PX_OUTCOME)
        report("COLOUR outcome frame=%" PRIu64 " result=%s", v[PX_FRAME],
               v[PX_RESULT] == 4 ? "Accepted" : v[PX_RESULT] == 2 ? "Superseded" : "Refused");
    else if (record.kind == PX_RELEASED)
        report("COLOUR released frame=%" PRIu64 " slot=%" PRIu64 " generation=%" PRIu64,
               w->frame, v[PX_SLOT], v[PX_SLOT_GENERATION]);
    else if (v[PX_RESULT] == 1)
        report("COLOUR Shown frame=%" PRIu64 " time_usec=%" PRIu64 " refresh_count=%" PRIu64,
               v[PX_FRAME], v[PX_TIME], v[PX_REFRESH]);
    else
        report("COLOUR NeverShown frame=%" PRIu64 " cause=%" PRIu64, v[PX_FRAME], v[PX_CAUSE]);
    return sophia_app_read_pixel(&w->session->app, SOPHIA_APP_FRAMES, w->latest.window);
}

static int fits(const struct sm_px_producer *p, const struct sm_px_configure *size, size_t capacity)
{
    const uint64_t *limits = p->channel.value;
    uint64_t x = ((uint64_t)size->width * size->scale + 60) / 120;
    uint64_t y = ((uint64_t)size->height * size->scale + 60) / 120;
    return x <= limits[PX_MAX_WIDTH] && y <= limits[PX_MAX_HEIGHT] &&
           sm_px_image_bytes(capacity, x ? x : 1, y ? y : 1);
}
#endif

/* A pending pixel operation or Ack can return ESTALE before End.
 * Require Retired for this window on app-v1. Read it only once. */
static int await_retired(struct window *w)
{
    if (w->retiring)
        return 0;
    if (!w->closing)
        w->closing = now_ms() + 5000;
    w->retiring = 1;
    return sophia_app_read(&w->session->app, 0);
}

static int event(struct window *w, const struct sophia_app_record *e)
{
    struct sophia_app_client *app = &w->session->app;
    uint64_t id = w->latest.window;
    if (e->kind == SOPHIA_APP_END) {
        report("COLOUR close serial=%" PRIu64 " reason=End cause=%u", e->serial, e->cause);
        return await_retired(w);
    }
    enum action action;
    if (e->kind == SOPHIA_APP_CONFIGURE) {
        w->latest = (struct sm_px_configure){id, e->serial, e->width, e->height, e->scale};
        report("COLOUR configure serial=%" PRIu64 " width=%u height=%u scale=%u",
               e->serial, e->width, e->height, e->scale);
#ifdef SOPHIA_APPLICATION_PULL
        action = sophia_pull_fits(&w->session->producer, w->latest) ? REDRAW : CLOSE_WINDOW;
#else
        action = fits(w->growth.active, &w->latest, w->growth.active->channel.value[PX_MAX_SLOT_BYTES]) ? REDRAW : CLOSE_WINDOW;
#endif
    } else {
        action = input(&w->controls, e);
        if (e->kind == SOPHIA_APP_FOCUS)
            report("COLOUR focus serial=%" PRIu64 " lease=%" PRIu64 " group=%u",
                   e->serial, e->lease, e->group);
        else if (e->kind == SOPHIA_APP_UNFOCUS)
            report("COLOUR unfocus serial=%" PRIu64 " lease=%" PRIu64, e->serial, e->lease);
        else if (e->kind == SOPHIA_APP_CANCEL)
            report("COLOUR cancel serial=%" PRIu64 " lease=%" PRIu64 " scope=%u",
                   e->serial, e->lease, e->scope);
        else if (e->kind == SOPHIA_APP_INPUT && action != KEEP)
            report("COLOUR input serial=%" PRIu64 " lease=%" PRIu64 " colour=%u",
                   e->serial, e->lease, w->controls.colour);
    }
    if (action == REDRAW)
        redraw(w);
    if (action == CLOSE_WINDOW) {
        const char *reason = e->kind == SOPHIA_APP_CONFIGURE ? "outside_grant" :
                             e->kind == SOPHIA_APP_CLOSE_REQUESTED ? "CloseRequested" : "Escape";
        report("COLOUR close serial=%" PRIu64 " reason=%s", e->serial, reason);
        w->closing = now_ms() + 5000;
    }
    if (sophia_app_needs_ack(e)) {
#ifdef SOPHIA_APPLICATION_PULL
        w->ack = 1;
#endif
        return sophia_app_ack(app, id, e->serial);
    }
    return sophia_app_read(app, id);
}

#ifndef SOPHIA_APPLICATION_PULL
static int refused(struct window *w, uint32_t error)
{
    if (!w->pending_write || w->retry)
        return -1;
    if (error == SOPHIA_9P_EAGAIN) {
        report("COLOUR retry frame=%" PRIu64 " reason=EAGAIN", w->frame);
        w->retry = now_ms() + w->backoff;
        if (w->backoff < 64)
            w->backoff *= 2;
        return 0;
    }
    struct sm_px_producer *p = w->growth.active;
    if (error != SOPHIA_9P_ESTALE)
        return -1;
    if (p->configure >= w->latest.serial)
        return await_retired(w);
    if (sm_px_not_admitted(p, SLOT, w->frame))
        return -1;
    report("COLOUR stale frame=%" PRIu64 " configure=%" PRIu64, w->frame, p->configure);
    w->pending_write = 0;
    return 0;
}

#endif

static int dispatch(struct window *w, const struct sophia_app_result *r, int status, int *done)
{
    struct sophia_app_client *app = &w->session->app;
    uint64_t id = w->latest.window;
    /* Retire makes window files stale while app-v1 still owes Retired. */
#ifdef SOPHIA_APPLICATION_PULL
    if (r->file == SOPHIA_APP_PULL)
        return w->closing ? 0 : status ? -1 : receipt(w, r);
    if (status)
        return -1;
#else
    if (r->file == SOPHIA_APP_PIXEL_RING) {
        if (w->closing)
            return 0;
        /* Growth handles an already discarded ring locally. */
        int rc = growth_reply(&w->growth, r, status);
        return rc && status && r->remote_error == SOPHIA_9P_ESTALE ? await_retired(w) : rc;
    }
    if (w->closing && r->file == SOPHIA_APP_FRAMES)
        return 0;
    if (status) {
        if (r->file == SOPHIA_APP_MAIN && r->op == SOPHIA_APP_WRITE && w->retiring &&
            r->remote_error == SOPHIA_9P_ENOENT)
            return sophia_app_read(app, 0); /* Policy ended it before our Retire. */
        if (r->remote_error == SOPHIA_9P_ESTALE &&
            ((r->file == SOPHIA_APP_EVENTS && r->op == SOPHIA_APP_WRITE) ||
             (r->file == SOPHIA_APP_FRAMES && r->op == SOPHIA_APP_READ)))
            return await_retired(w);
        if (r->file == SOPHIA_APP_FRAMES && r->op == SOPHIA_APP_WRITE)
            return refused(w, r->remote_error);
        return -1;
    }
#endif
    if (r->file == SOPHIA_APP_EVENTS) {
        if (r->op == SOPHIA_APP_READ)
            return event(w, &r->record);
        if (r->op == SOPHIA_APP_WRITE && w->retiring)
            return 0;
#ifdef SOPHIA_APPLICATION_PULL
        w->ack = 0;
#endif
        if (r->op == SOPHIA_APP_WRITE && !w->closing)
            return sophia_app_read(app, id);
        if (r->op == SOPHIA_APP_WRITE && !w->retiring) {
            w->retiring = 1;
            return sophia_app_retire(app, id);
        }
#ifndef SOPHIA_APPLICATION_PULL
    } else if (r->file == SOPHIA_APP_FRAMES) {
        if (r->op == SOPHIA_APP_READ)
            return receipt(w, r);
        if (r->op == SOPHIA_APP_WRITE && w->pending_write && !w->retry) {
            w->pending_write = 0;
            return 0;
        }
#endif
    } else if (r->file == SOPHIA_APP_MAIN && w->retiring) {
        if (r->op == SOPHIA_APP_WRITE)
            return sophia_app_read(app, 0);
        if (r->op == SOPHIA_APP_READ && r->record.kind == SOPHIA_APP_RETIRED &&
            r->record.window == id) {
            report("COLOUR retired window=%" PRIu64 " cause=%u", id, r->record.cause);
            *done = 1;
            return 0;
        }
    } else if (r->file == SOPHIA_APP_PIXEL_CHANNEL && r->op == SOPHIA_APP_READ) {
        report("COLOUR channel closed");
        *done = 1;
        return 0;
    }
    return -1;
}

int run_window(struct session *s)
{
#ifdef SOPHIA_APPLICATION_PULL
    struct window w = {.session = s, .latest = s->first};
#else
    struct window w = {.session = s, .latest = s->first, .frame = 12};
    w.growth = (struct growth){.session = s, .active = &s->producer,
                               .other = &s->spare, .number = s->producer.request};
#endif
    uint64_t id = w.latest.window;
    struct sophia_app_client *app = &s->app;
    redraw(&w);
    if (draw(&w) ||
#ifndef SOPHIA_APPLICATION_PULL
        sophia_app_read_pixel(app, SOPHIA_APP_FRAMES, id) ||
#endif
        sophia_app_read(app, id) || sophia_app_read_pixel(app, SOPHIA_APP_PIXEL_CHANNEL, 0))
        return -1;
    for (;;) {
        int status = sophia_9p_service(app->wire, 65536);
        if (status && status != SOPHIA_9P_CLOSED)
            return -1;
        struct sophia_app_result r;
        int done = 0;
        while ((status = sophia_app_next(app, &r)) != SOPHIA_9P_AGAIN) {
            if (status == SOPHIA_9P_CLOSED) {
                report("COLOUR disconnected");
                return 0;
            }
            if ((status && status != SOPHIA_9P_REMOTE) || dispatch(&w, &r, status, &done))
                return -1;
            if (done)
                return 0;
        }
#ifndef SOPHIA_APPLICATION_PULL
        if (!w.closing && growth_tick(&w.growth))
            return -1;
#endif
        if (draw(&w) || (w.closing && now_ms() >= w.closing))
            return -1;
#ifdef SOPHIA_APPLICATION_PULL
        uint64_t end = w.closing ? w.closing : w.loan_deadline;
        if (end && now_ms() >= end)
            return -1;
        if (!end && !w.ack)
            end = w.retry_at;
        struct pollfd p[] = {interest(app->wire), {s->image, POLLIN, 0}};
        if (wait_until(p, 2, end) < 0)
#else
        if (!w.closing && w.retry && now_ms() >= w.retry && submit(&w))
            return -1;
        int receiving = !w.closing && w.growth.stage == SOURCE;
        struct pollfd p[] = {interest(app->wire), {s->image, receiving ? POLLIN : 0, 0}};
        uint64_t wake = w.closing ? w.closing : w.retry;
        if (!w.closing && w.growth.deadline && (!wake || w.growth.deadline < wake))
            wake = w.growth.deadline;
        if (!w.closing && w.growth.retry && (!wake || w.growth.retry < wake))
            wake = w.growth.retry;
        if (wait_until(p, 2, wake) < 0)
#endif
            return -1;
        if (p[1].revents & POLLHUP) {
            report("COLOUR disconnected");
            return 0;
        }
#ifdef SOPHIA_APPLICATION_PULL
        if (p[1].revents)
#else
        if (p[1].revents && (!receiving || p[1].revents != POLLIN || growth_source(&w.growth)))
#endif
            return -1;
    }
}
#endif
