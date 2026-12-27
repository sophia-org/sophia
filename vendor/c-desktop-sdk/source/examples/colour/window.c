#include "colour.h"
#include <inttypes.h>
#include <string.h>

#ifdef __linux__
enum { SLOT = 1, QUEUE = 16 };
struct view {
    struct sm_px_configure size;
    unsigned colour;
};

struct window {
    struct session *session;
    struct controls controls;
    struct sm_px_configure latest;
    struct view queue[QUEUE];
    unsigned count;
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

static int draw(struct window *w)
{
    struct sm_px_producer *p = &w->session->producer;
    if (w->closing || !w->count || w->pending_write || !sm_px_free(p, SLOT))
        return 0;
    struct view view = w->queue[0];
    --w->count;
    memmove(w->queue, w->queue + 1, w->count * sizeof view);
    if (view.size.serial != p->configure && sm_px_reconfigure(p, view.size))
        return -1;
    if (w->frame == UINT64_MAX ||
        sm_px_draw_mapped(p, SLOT, ++w->frame, paint, &view.colour, w->offer))
        return -1;
    report("COLOUR frame frame=%" PRIu64 " configure=%" PRIu64 " width=%u height=%u colour=%u",
           w->frame, p->configure, p->width, p->height, view.colour);
    w->pending_write = 1;
    w->backoff = 2;
    return submit(w);
}

static int receipt(struct window *w, const struct sophia_app_result *r)
{
    struct sm_px_record record;
    if (sm_px_receipt(&w->session->producer, r->data, r->bytes, &record))
        return -1;
    const uint64_t *v = record.value;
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

static int fits(const struct sm_px_producer *p, const struct sm_px_configure *size)
{
    const uint64_t *limits = p->channel.value;
    uint64_t x = ((uint64_t)size->width * size->scale + 60) / 120;
    uint64_t y = ((uint64_t)size->height * size->scale + 60) / 120;
    return x <= limits[PX_MAX_WIDTH] && y <= limits[PX_MAX_HEIGHT] &&
           sm_px_image_bytes(p->capacity, x ? x : 1, y ? y : 1);
}

static int event(struct window *w, const struct sophia_app_record *e)
{
    struct sophia_app_client *app = &w->session->app;
    uint64_t id = w->latest.window;
    if (e->kind == SOPHIA_APP_END) {
        report("COLOUR close serial=%" PRIu64 " reason=End cause=%u", e->serial, e->cause);
        w->closing = now_ms() + 5000;
        w->retiring = 1;
        return sophia_app_read(app, 0);
    }
    enum action action;
    if (e->kind == SOPHIA_APP_CONFIGURE) {
        w->latest = (struct sm_px_configure){id, e->serial, e->width, e->height, e->scale};
        report("COLOUR configure serial=%" PRIu64 " width=%u height=%u scale=%u",
               e->serial, e->width, e->height, e->scale);
        action = fits(&w->session->producer, &w->latest) ? REDRAW : CLOSE;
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
    if (action == CLOSE) {
        const char *reason = e->kind == SOPHIA_APP_CONFIGURE ? "outside_grant" :
                             e->kind == SOPHIA_APP_CLOSE_REQUESTED ? "CloseRequested" : "Escape";
        report("COLOUR close serial=%" PRIu64 " reason=%s", e->serial, reason);
        w->closing = now_ms() + 5000;
    }
    if (sophia_app_needs_ack(e))
        return sophia_app_ack(app, id, e->serial);
    return sophia_app_read(app, id);
}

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
    struct sm_px_producer *p = &w->session->producer;
    if (error != SOPHIA_9P_ESTALE || p->configure >= w->latest.serial ||
        sm_px_not_admitted(p, SLOT, w->frame))
        return -1;
    report("COLOUR stale frame=%" PRIu64 " configure=%" PRIu64, w->frame, p->configure);
    w->pending_write = 0;
    return 0;
}

static int dispatch(struct window *w, const struct sophia_app_result *r, int status, int *done)
{
    struct sophia_app_client *app = &w->session->app;
    uint64_t id = w->latest.window;
    /* Retire makes window files stale while app-v1 still owes Retired. */
    if (w->closing && r->file == SOPHIA_APP_FRAMES)
        return 0;
    if (status) {
        if (r->file == SOPHIA_APP_FRAMES && r->op == SOPHIA_APP_WRITE)
            return refused(w, r->remote_error);
        return -1;
    }
    if (r->file == SOPHIA_APP_EVENTS) {
        if (r->op == SOPHIA_APP_READ)
            return event(w, &r->record);
        if (r->op == SOPHIA_APP_WRITE && !w->closing)
            return sophia_app_read(app, id);
        if (r->op == SOPHIA_APP_WRITE && !w->retiring) {
            w->retiring = 1;
            return sophia_app_retire(app, id);
        }
    } else if (r->file == SOPHIA_APP_FRAMES) {
        if (r->op == SOPHIA_APP_READ)
            return receipt(w, r);
        if (r->op == SOPHIA_APP_WRITE && w->pending_write && !w->retry) {
            w->pending_write = 0;
            return 0;
        }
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
    struct window w = {.session = s, .latest = s->first, .frame = 12};
    uint64_t id = w.latest.window;
    struct sophia_app_client *app = &s->app;
    redraw(&w);
    if (draw(&w) || sophia_app_read_pixel(app, SOPHIA_APP_FRAMES, id) ||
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
        if (draw(&w) || (w.closing && now_ms() >= w.closing))
            return -1;
        if (!w.closing && w.retry && now_ms() >= w.retry && submit(&w))
            return -1;
        struct pollfd p[] = {interest(app->wire), {s->image, POLLIN, 0}};
        if (wait_until(p, 2, w.closing ? w.closing : w.retry) < 0)
            return -1;
        if (p[1].revents & POLLHUP) {
            report("COLOUR disconnected");
            return 0;
        }
        if (p[1].revents)
            return -1;
    }
}
#endif
