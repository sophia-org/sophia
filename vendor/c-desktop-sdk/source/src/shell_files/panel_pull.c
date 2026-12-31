/* One journal, fid and source for the bar and its optional child. */
#include "../sophia_shell_panel.h"
#include "session_internal.h"
#include "transfer_records.h"

enum loan_phase { DISCOVERY = 1, AVAILABLE, REQUEST, STATUS, RELEASE, FAILED };

static int advance(struct sophia_panel_loan *loan, int valid, enum loan_phase next)
{
    loan->phase = valid ? next : FAILED;
    return valid ? 0 : -1;
}

static struct binding site(const struct sophia_panel *p, unsigned i)
{
    const struct sophia_sf_allocation_result *a = &p->site[i];
    return (struct binding){p->grant,
                            p->channel,
                            a->allocation_id,
                            a->output_id,
                            a->output_generation,
                            a->pixel_width,
                            a->pixel_height,
                            0,
                            a->allocation_generation,
                            p->topology,
                            p->active ? p->active->id : 0,
                            p->active ? p->active->generation : 0};
}

int sophia_panel_ready(const struct sophia_panel *p)
{
    return p->wire && !p->wire->terminal && p->loan.phase == AVAILABLE && !p->writing && !p->active &&
           !p->filling;
}

static int discover_site(struct sophia_panel *p, const struct sophia_sf_allocation_result *a, unsigned i)
{
    const struct sophia_sf_allocation_result *bar = &p->site[0];
    int r;
    if (!a->allocation_id || !a->allocation_generation || !a->output_id || !a->output_generation ||
        !a->scale_generation || !a->scale_numerator || !a->scale_denominator || a->status != 1 ||
        a->reason || a->grant_connection_epoch != p->loan.epoch || a->grant_content_epoch != p->grant ||
        !a->pixel_width || !a->pixel_height || a->pixel_width > SOPHIA_PANEL_BYTES / 4 / a->pixel_height ||
        a->pixel_width > p->limits.max_width_px || a->pixel_height > p->limits.max_height_px ||
        a->pixel_width * a->pixel_height * 4 > p->limits.max_resource_bytes ||
        a->parent_id != (i ? bar->allocation_id : 0) ||
        a->parent_generation != (i ? bar->allocation_generation : 0))
        return -1;
    if (i &&
        (!p->limits.max_popouts_per_output || p->limits.max_allocations_per_output < 2 ||
         a->pixel_width > p->limits.max_popout_extent_px ||
         a->pixel_height > p->limits.max_popout_extent_px || !sophia_panel_ready(p) || p->shown[1] ||
         p->next[1] || (p->site[1].allocation_id && !p->dismissed) ||
         a->allocation_id == bar->allocation_id || a->output_id != bar->output_id ||
         a->output_generation != bar->output_generation ||
         a->scale_generation != bar->scale_generation || a->scale_numerator != bar->scale_numerator ||
         a->scale_denominator != bar->scale_denominator ||
         (a->allocation_id == p->site[1].allocation_id &&
          a->allocation_generation <= p->site[1].allocation_generation)))
        return -1;
    r = sophia_9p_read(p->wire, p->fid, 0, 136, &p->op);
    if (r)
        return r;
    p->site[i] = *a;
    p->loan.phase = DISCOVERY;
    p->dismissed = 0;
    return 0;
}

struct sophia_sf_negotiate sophia_panel_hello(void)
{
    return (struct sophia_sf_negotiate){19, 19, SOPHIA_PANEL_REQUIRED};
}

int sophia_panel_bind(struct sophia_panel *p, struct sophia_9p_client *wire, uint32_t fid,
                      const struct sophia_sf_negotiate *h, const struct sophia_sf_negotiated *w,
                      const struct sophia_sf_limits *limits, const struct sophia_sf_allocation_result *a,
                      uint64_t channel, uint64_t topology, void *source, size_t capacity)
{
    int exact;
    if (!h || !w)
        return -1;
    exact = h->minimum_revision == 19 && h->maximum_revision == 19 &&
            h->required_capabilities == SOPHIA_PANEL_REQUIRED && w->selected_revision == 19 &&
            w->capabilities == SOPHIA_PANEL_WELCOME && w->limits_published;
#ifdef SOPHIA_TARGET_POINTER
    exact = exact || (sf_r20_pointer_offer(h) && !sf_r20_reply(h, w));
#endif
    return exact ? sf_panel_start(p, wire, fid, w->connection_epoch, limits, a, channel, topology,
                                  source, capacity)
                 : -1;
}

int sf_panel_start(struct sophia_panel *p, struct sophia_9p_client *wire, uint32_t fid, uint64_t epoch,
                   const struct sophia_sf_limits *limits, const struct sophia_sf_allocation_result *a,
                   uint64_t channel, uint64_t topology, void *source, size_t capacity)
{
    if (!p || p->wire || !wire || !a || !channel || !topology || !source ||
        capacity != SOPHIA_PANEL_BYTES || !a->grant_content_epoch || !limits ||
        limits->grant_connection_epoch != epoch ||
        limits->grant_content_epoch != a->grant_content_epoch || !limits->max_resource_ids ||
        !limits->max_live_resources || !epoch)
        return -1;
    p->limits = *limits;
    p->wire = wire;
    p->fid = fid;
    p->source = source;
    p->loan.epoch = epoch;
    p->grant = a->grant_content_epoch;
    p->channel = channel;
    p->topology = topology;
    return discover_site(p, a, 0);
}

int sf_panel_discover(struct sophia_panel *p, const struct sophia_sf_allocation_result *a)
{
    return discover_site(p, a, 0);
}

int sophia_panel_popout(struct sophia_panel *p, const struct sophia_sf_allocation_result *a)
{
    return !a ? -1 : discover_site(p, a, 1);
}

int sophia_panel_release_popout(struct sophia_panel *p, uint64_t id, uint64_t generation)
{
    if (!id || p->dismissed || p->site[1].allocation_id != id ||
        p->site[1].allocation_generation != generation)
        return -1;
    /* Keep the loan's original binding through both Rwrite and SP1R. */
    p->dismissed = 1;
    /* Keep shown[1] for the eventual bar-only commit. */
    return 0;
}

static void finish(struct sophia_panel *p)
{
    if (p->loan.phase == AVAILABLE && !p->writing) {
        /* A release may overtake the write reply. */
        p->active->admitted = !p->reason && !p->active->retiring;
        p->active = NULL;
    }
}

int sophia_panel_reply(struct sophia_panel *p, const struct sophia_9p_reply *r)
{
    if (!r || r->handle.serial != p->op.serial || r->handle.slot != p->op.slot)
        return advance(&p->loan, 0, FAILED);
    if (p->loan.phase == DISCOVERY) {
        unsigned i, count = p->site[1].allocation_id ? 2 : 1;
        uint8_t b[136];
        size_t n = 40 + 48 * count;
        scope(b, "SP1D", n, p->loan.epoch, site(p, 0));
        sf_put(b + 32, p->topology, 8);
        for (i = 0; i < count; i++) {
            struct binding t = site(p, i);
            uint8_t *row = b + 40 + 48 * i;
            target(row, t);
            sf_put(row + 32, t.width, 8);
            sf_put(row + 40, t.height, 8);
        }
        return advance(&p->loan, r->type == 117 && r->count == n && r->data && !memcmp(b, r->data, n),
                       AVAILABLE);
    }
    if (p->loan.phase == FAILED || !p->writing || r->type != 119 || r->count != 128)
        return advance(&p->loan, 0, FAILED);
    p->writing = 0;
    finish(p);
    return 0;
}

uint8_t *sophia_panel_fill(struct sophia_panel *p, uint64_t id, uint64_t generation, size_t bytes)
{
    unsigned i = id != p->site[0].allocation_id;
    struct binding t = site(p, i);
    if (!sophia_panel_ready(p) || !id || t.allocation != id || generation != t.generation ||
        (i && p->dismissed) || bytes != t.width * t.height * 4)
        return NULL;
    p->filling = i + 1;
    return p->source;
}

void sophia_panel_abort(struct sophia_panel *p)
{
    p->filling = 0;
}

int sophia_panel_offer(struct sophia_panel *p, uint64_t id, uint64_t generation)
{
    unsigned i, live = 0, index = p->filling - 1;
    struct sophia_panel_resource *r, before;
    uint8_t out[128];
    int status;
    if (!id || !generation || index > 1 || (index && p->dismissed) || p->loan.phase != AVAILABLE ||
        p->loan.frame >= UINT64_MAX - 1000002)
        return -1;
    for (i = 0; i < SOPHIA_PANEL_IDS && p->resources[i].id && p->resources[i].id != id; ++i) {
    }
    if (i == SOPHIA_PANEL_IDS || i >= p->limits.max_resource_ids)
        return -1;
    r = &p->resources[i];
    /* New IDs share a high-water mark, including cancelled offers. */
    if (!r->id && i && id <= p->resources[i - 1].id)
        return -1;
    for (i = 0; i < SOPHIA_PANEL_IDS && p->resources[i].id; ++i)
        live += p->resources[i].admitted;
    if (live >= p->limits.max_live_resources || r->admitted || (r->id && r->target != index) ||
        generation != r->generation + 1)
        return -1;
    before = *r;
    *r = (struct sophia_panel_resource){
        id,    generation, p->site[index].allocation_id, p->site[index].allocation_generation, 0,
        index, 0};
    p->active = r;
    write_offer(out, "SP1O", site(p, index), p->loan.epoch, p->loan.frame + 1, p->topology);
    status = sophia_9p_write(p->wire, p->fid, 0, out, sizeof out, &p->op);
    if (status) {
        *r = before;
        p->active = NULL;
        return status;
    }
    p->loan.frame++;
    p->loan.phase = REQUEST;
    p->reason = p->filling = 0;
    p->writing = 1;
    return 0;
}

int sophia_panel_event(struct sophia_panel *p, const uint8_t *b, size_t n, uint64_t seq)
{
    struct binding t;
    if (!p->active || !b || !seq)
        return advance(&p->loan, 0, FAILED);
    t = site(p, p->active->target);
    if (n == 88) {
        struct sophia_sf_record r;
        const struct sophia_sf_resource_status *s = &r.value.resource_status;
        if (sophia_sf_decode(b, n, &r) || r.header.kind != SOPHIA_SF_RESOURCE_STATUS ||
            r.header.sequence != seq || r.header.submission || r.header.epoch != p->loan.epoch ||
            s->transaction != p->loan.frame || s->grant_connection_epoch != p->loan.epoch ||
            s->grant_content_epoch != t.grant || s->resource_id != t.id ||
            s->resource_generation != t.resource_generation || s->next_ordinal)
            return advance(&p->loan, 0, FAILED);
        p->reason = s->reason;
        if (s->status == 4 && s->reason == 11 && !s->admitted_bytes)
            return advance(&p->loan, p->loan.phase == REQUEST || p->loan.phase == STATUS, RELEASE);
        return advance(&p->loan,
                       p->loan.phase == STATUS && s->status == 2 && !s->reason &&
                           s->admitted_bytes == t.width * t.height * 4,
                       RELEASE);
    }
    if (p->loan.phase == REQUEST)
        return advance(&p->loan, matches_control(b, n, "SP1Q", t, p->loan.epoch,
                                                p->loan.frame, seq, 0, 1), STATUS);
    if (advance(&p->loan, p->loan.phase == RELEASE &&
                matches_control(b, n, "SP1R", t, p->loan.epoch, p->loan.frame, seq, p->reason, 0),
                AVAILABLE))
        return -1;
    finish(p);
    return 0;
}
