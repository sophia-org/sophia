/* Pixel loans on a revision 22 session. See pixels.h. */
#include "pixels.h"
#include "../shell_files/session_internal.h"
#include "../shell_session/internal.h"

enum { NAMES = 2, STALE = 116, INVALID = 22, AGAIN = 11 }; /* two destinations to a pair */

static int live(const struct sf_r22_pixels *p)
{
    return p && p->session && !ss_final(p->session) && !p->session->files.terminal &&
           p->session->files.r22.pixels == p;
}

int sf_r22_pixels_attach(struct sophia_ss *s, struct sf_r22_pixels *p, uint8_t *const *sources,
                         uint32_t count)
{
    const struct sf_r22_limits *v = sf_r22_session_limits(s);
    uint32_t i;
    if (!v || !p || !sources || s->files.r22.pixels || s->files.r22.requests.last_id)
        return SOPHIA_9P_ARGUMENT;
    memset(p, 0, sizeof(*p));
    if (count != v->max_bar_sources ||
        sf_r22_loans_init(&p->loans, s->files.epoch, v->base.base.grant_content_epoch,
                          s->files.r22.client.channel, count, v->base.base.max_resource_ids,
                          v->base.base.max_live_resources))
        return s->files.terminal = SOPHIA_9P_INVALID;
    p->loans.names = NAMES;
    sf_r22_streams_init(&p->streams, v);
    sf_r22_input_init(&p->input, v);
    for (i = 0; i < count; i++)
        p->source[i] = sources[i];
    p->session = s;
    s->files.r22.pixels = p;
    return 0;
}

static const struct sf_r22_target *row(const struct sf_r22_pixels *p, uint64_t allocation,
                                       uint32_t *at)
{
    const struct sf_r22_record *r = sf_r22_client_record(&p->session->files.r22.client);
    for (*at = 0; r && *at < r->discovery.count; ++*at)
        if ((r->usable >> *at & 1) && r->discovery.rows[*at].allocation_id == allocation)
            return &r->discovery.rows[*at];
    return NULL;
}

static struct sf_r22_target *painting(struct sf_r22_pixels *p, uint64_t allocation)
{
    uint32_t i;
    for (i = 0; p && allocation && i < SF_R22_MAX_SOURCES; i++)
        if (p->filling[i].allocation_id == allocation)
            return &p->filling[i];
    return NULL;
}

uint8_t *sf_r22_pixels_fill(struct sf_r22_pixels *p, uint64_t allocation)
{
    const struct sf_r22_target *v;
    uint64_t id, generation;
    uint32_t at;
    if (!live(p) || !(v = row(p, allocation, &at)) || p->filling[v->source - 1].allocation_id ||
        !sf_r22_loans_name(&p->loans, &p->session->files.r22.client.record, at, &id, &generation))
        return NULL;
    p->filling[v->source - 1] = *v;
    return p->source[v->source - 1];
}

void sf_r22_pixels_abort(struct sf_r22_pixels *p, uint64_t allocation)
{
    struct sf_r22_target *v = painting(p, allocation);
    if (v)
        v->allocation_id = 0;
}

int sf_r22_pixels_offer(struct sf_r22_pixels *p, uint64_t allocation)
{
    struct sf_r22_target *painted = painting(p, allocation);
    const struct sf_r22_target *v;
    uint64_t id, generation;
    uint32_t at;
    if (!painted)
        return SOPHIA_9P_ARGUMENT;
    if (!live(p))
        return p->session->files.terminal ? p->session->files.terminal : SOPHIA_9P_CLOSED;
    v = row(p, allocation, &at);
    if (!v || memcmp(v, painted, sizeof(*v))) {
        painted->allocation_id = 0;
        return SOPHIA_9P_AGAIN;
    }
    /* Another offer waits for its reply, or the other source has taken the last place. */
    if (!sf_r22_loans_name(&p->loans, &p->session->files.r22.client.record, at, &id, &generation) ||
        sf_r22_loans_start(&p->loans, &p->session->files.r22.client.record, at, id, generation,
                           p->out))
        return SOPHIA_9P_BUSY;
    painted->allocation_id = 0;
    p->waiting = 1;
    (void)ss_pump(p->session, 0);
    return 0;
}

const struct sf_r22_picture *sf_r22_pixels_picture(const struct sf_r22_pixels *p,
                                                   uint64_t allocation)
{
    const struct sf_r22_picture *best = NULL;
    const struct sf_r22_client *c;
    uint32_t i, j;
    if (!live(p))
        return NULL;
    c = &p->session->files.r22.client;
    for (i = 0; i < c->held_count; i++)
        for (j = 0; c->held[i].allocation_id == allocation && j < p->loans.picture_count; j++) {
            const struct sf_r22_picture *v = &p->loans.pictures[j];
            if (v->live && v->loan.row.allocation_id == allocation &&
                v->loan.row.allocation_generation == c->held[i].allocation_generation &&
                (!best || v->loan.number > best->loan.number))
                best = v;
        }
    return best;
}

int sf_r22_pixels_drive(struct sf_r22_pixels *p)
{
    struct sophia_sf_client *c = &p->session->files;
    int r;
    if (!p->waiting)
        return 0;
    r = sophia_9p_write(c->wire, c->r22.pull_fid, 0, p->out, sizeof(p->out), &p->op.handle);
    if (!r)
        p->waiting = 0;
    return sf_started(&p->op, r);
}

int sf_r22_pixels_owns(const struct sf_r22_pixels *p, struct sophia_9p_handle h)
{
    return p->op.active && p->op.handle.slot == h.slot && p->op.handle.serial == h.serial;
}

int sf_r22_pixels_reply(struct sf_r22_pixels *p, const struct sophia_9p_reply *r)
{
    enum sf_r22_loan_written v = SF_R22_WRITTEN_OK;
    p->op.active = 0;
    p->refused = r->type == 7 ? r->error : 0;
    if (r->type == 7) {
        p->session->files.remote_error = r->error;
        if (r->error != STALE && r->error != INVALID && r->error != AGAIN)
            return SOPHIA_9P_INVALID;
        v = r->error == STALE ? SF_R22_WRITTEN_STALE : SF_R22_WRITTEN_REFUSED;
    } else if (r->type != 119 || r->count != SF_R22_OFFER_BYTES)
        return SOPHIA_9P_INVALID;
    return sf_r22_loans_written(&p->loans, p->loans.last_number, v) ? SOPHIA_9P_INVALID : 0;
}

int sf_r22_pixels_event(struct sf_r22_pixels *p, const uint8_t *b, size_t n, uint64_t sequence)
{
    struct sf_r22_loan_result r;
    if (!p || sf_r22_loans_event(&p->loans, b, n, sequence, &r))
        return -1;
    if (r.change == SF_R22_LOAN_RETURNED)
        sf_r22_streams_returned(&p->streams, &r.loan);
    return 0;
}

int sf_r22_pixels_frame(struct sf_r22_pixels *p, const struct sophia_sf_record *r)
{
    return p ? sf_r22_streams_event(&p->streams, &p->loans, r) : -1;
}

int sf_r22_pixels_input(struct sf_r22_pixels *p, const uint8_t *b, size_t n)
{
    return p ? sf_r22_input_event(&p->input, &p->session->files.r22.client, &p->streams, b, n) : -1;
}

void sf_r22_pixels_granted(struct sf_r22_pixels *p, const struct sophia_sf_allocation_result *v)
{
    sf_r22_streams_granted(&p->streams, &p->session->files.r22.client, v);
}

int sf_r22_pixels_popout(const struct sf_r22_pixels *p)
{
    return sf_r22_loans_popout(&p->loans);
}

/* The bar of this binding must wait with a change: see sf_r22_streams_popout. */
int sf_r22_pixels_keeps(const struct sf_r22_pixels *p, uint64_t allocation)
{
    const struct sf_r22_client *c = &p->session->files.r22.client;
    uint32_t i;
    for (i = 0; i < c->held_count; i++)
        if (c->held[i].allocation_id == allocation && c->held[i].role == SF_R22_BAR)
            return sf_r22_streams_popout(&p->streams, c->held[i].binding_generation);
    return 0;
}

/* The submit with this ticket was refused. */
int sf_r22_pixels_refused(struct sf_r22_pixels *p, uint64_t ticket)
{
    struct sf_r22_streams *s = &p->streams;
    uint32_t i;
    for (i = 0; i < SF_R22_MAX_SOURCES; i++) {
        const struct sf_r22_stream *v = &s->of[i];
        if (v->ticket == ticket)
            return v->frame.pending_transaction
                       ? sf_r22_streams_refused(s, &p->loans, SOPHIA_SFT_COMMIT,
                                                v->frame.pending_transaction)
                       : sf_r22_streams_refused(s, &p->loans, SOPHIA_SFT_OPEN, v->frame.opening);
        if (v->close_ticket == ticket)
            return sf_r22_streams_refused(s, &p->loans, SOPHIA_SFT_CLOSE, v->frame.closing);
    }
    for (i = 0; i < p->loans.picture_count; i++)
        if (p->loans.pictures[i].live && p->loans.pictures[i].ticket == ticket)
            return sf_r22_streams_refused(s, &p->loans, SOPHIA_SF_RESOURCE_RETIRE,
                                          p->loans.pictures[i].retiring);
    return 0;
}

enum { RECORD = 128, ACK = 160, COMMIT = 400, TARGET = 48 }; /* the most of each, with the envelope */

/* May a record of this size go now? At once: nothing else is on its way. */
static int may(const struct sf_r22_pixels *p, const uint64_t *ticket, size_t bytes, int at_once)
{
    if (!p || !p->session || !ticket)
        return SOPHIA_9P_ARGUMENT;
    if (!live(p))
        return p->session->files.terminal ? p->session->files.terminal : SOPHIA_9P_CLOSED;
    return ss_room(p->session, bytes) && (!at_once || sf_r22_session_idle(p->session))
               ? 0
               : SOPHIA_9P_BUSY;
}

static int send(struct sf_r22_pixels *p, int made, const uint8_t *b, size_t n, uint64_t *ticket)
{
    if (made)
        return made == -4 ? SOPHIA_9P_ARGUMENT : SOPHIA_9P_BUSY;
    return ss_admit_encoded(p->session, b, n, ticket); /* there is room */
}

static struct sf_r22_stream *of(struct sf_r22_pixels *p, uint64_t binding)
{
    return (struct sf_r22_stream *)sf_r22_streams_find(&p->streams, binding);
}

int sf_r22_pixels_open(struct sf_r22_pixels *p, uint64_t binding, uint64_t *ticket)
{
    uint8_t b[RECORD];
    size_t n = 0;
    int r = may(p, ticket, sizeof(b), 1);
    if (r)
        return r;
    r = sf_r22_streams_open(&p->streams, &p->session->files.r22.client, binding, b, sizeof(b), &n);
    r = send(p, r, b, n, ticket);
    if (!r) {
        of(p, binding)->ticket = *ticket;
        (void)ss_pump(p->session, 0);
    }
    return r;
}

int sf_r22_pixels_close(struct sf_r22_pixels *p, uint64_t binding, uint64_t *ticket)
{
    uint8_t b[RECORD];
    size_t n = 0;
    int r = may(p, ticket, sizeof(b), 0);
    if (r)
        return r;
    r = sf_r22_streams_close(&p->streams, binding, b, sizeof(b), &n);
    r = send(p, r, b, n, ticket);
    if (!r) {
        of(p, binding)->close_ticket = *ticket;
        (void)ss_pump(p->session, 0);
    }
    return r;
}

int sf_r22_pixels_commit(struct sf_r22_pixels *p, const struct sf_r22_scene *want,
                         uint64_t *ticket)
{
    uint8_t b[COMMIT + SF_R20_MAX_TARGETS * TARGET];
    size_t n = 0;
    int r;
    if (!want || want->count > SF_R20_MAX_TARGETS)
        return SOPHIA_9P_ARGUMENT;
    r = may(p, ticket, COMMIT + want->count * TARGET, 1);
    if (r)
        return r;
    r = sf_r22_streams_commit(&p->streams, &p->loans, &p->session->files.r22.client, want, b,
                              sizeof(b), &n);
    r = send(p, r, b, n, ticket);
    if (!r) {
        of(p, want->binding_generation)->ticket = *ticket;
        (void)ss_pump(p->session, 0);
    }
    return r;
}

int sf_r22_pixels_retire(struct sf_r22_pixels *p, uint64_t id, uint64_t *ticket)
{
    uint8_t b[RECORD];
    size_t n = 0;
    uint32_t i;
    int r = may(p, ticket, sizeof(b), 0);
    if (r)
        return r;
    r = sf_r22_streams_retire(&p->streams, &p->loans, id, b, sizeof(b), &n);
    r = send(p, r, b, n, ticket);
    if (!r) {
        for (i = 0; i < p->loans.picture_count; i++)
            if (p->loans.pictures[i].loan.resource_id == id)
                p->loans.pictures[i].ticket = *ticket;
        (void)ss_pump(p->session, 0);
    }
    return r;
}

const struct sf_r22_stream *sf_r22_pixels_stream(const struct sf_r22_pixels *p, uint64_t binding)
{
    return live(p) ? sf_r22_streams_find(&p->streams, binding) : NULL;
}

static int reply(struct sf_r22_pixels *p, int made, const uint8_t *b, size_t n, uint64_t *ticket)
{
    const int r = made == -1 ? SOPHIA_9P_AGAIN : send(p, made, b, n, ticket);
    if (!r)
        (void)ss_pump(p->session, 0);
    return r;
}

int sf_r22_pixels_answer(struct sf_r22_pixels *p, uint64_t event, uint16_t disposition,
                         uint64_t *ticket)
{
    uint8_t b[ACK];
    size_t n = 0;
    int r = may(p, ticket, sizeof(b), 0);
    if (r)
        return r;
    r = sf_r22_input_answer(&p->input, &p->streams, event, disposition, b, sizeof(b), &n);
    return reply(p, r, b, n, ticket);
}

int sf_r22_pixels_activate(struct sf_r22_pixels *p, uint64_t event, uint64_t snapshot,
                           uint64_t *ticket)
{
    uint8_t b[ACK];
    size_t n = 0;
    int r = may(p, ticket, sizeof(b), 0);
    if (r)
        return r;
    r = sf_r22_input_activate(&p->input, &p->streams, event, snapshot, b, sizeof(b), &n);
    return reply(p, r, b, n, ticket);
}

int sf_r22_pixels_ack(struct sf_r22_pixels *p, uint64_t *ticket)
{
    uint8_t b[ACK];
    size_t n = 0;
    int r = may(p, ticket, sizeof(b), 0);
    if (r)
        return r;
    r = sf_r22_input_ack(&p->input, &p->streams, b, sizeof(b), &n);
    return reply(p, r, b, n, ticket);
}

const struct sf_r20_pointer *sf_r22_pixels_pointer(const struct sf_r22_pixels *p)
{
    const struct sophia_sf_client *c = live(p) ? &p->session->files : NULL;
    return c && c->event_ready && sf_r22_input_kind(c->event.header.kind) &&
                   c->event.header.kind != SOPHIA_SF_ACTION
               ? &p->input.pointer
               : NULL;
}
