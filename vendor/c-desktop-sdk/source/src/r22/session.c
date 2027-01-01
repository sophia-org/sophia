/* Reading output-bindings at draft shell revision 22. See session.h. */
#include "session.h"
#include "pixels.h"
#include "../shell_files/session_internal.h"
#include "../shell_session/internal.h"

struct sophia_sf_negotiate sf_r22_session_hello(uint64_t extensions)
{
    struct sophia_sf_negotiate v = {0};
    (void)sf_r22_offer(extensions, &v);
    return v;
}

int sf_r22_bar_offer(const struct sophia_sf_negotiate *v)
{
    return v->minimum_revision == SF_R22_REVISION && v->maximum_revision == SF_R22_REVISION &&
           (v->required_capabilities & ~SF_R20_POINTER) == SF_R22_BASE;
}

int sf_r22_bar_limits(struct sophia_sf_client *c, size_t bytes)
{
    const uint64_t extensions = c->welcome.capabilities & SF_R20_POINTER;
    struct sf_r22_limits v;
    if (sf_r22_limits_decode(c->object_storage, bytes, extensions, &v))
        return -1;
    memset(&c->object, 0, sizeof(c->object));
    c->object.header = v.base.header;
    c->object.value.limits = v.base.base;
    /* The object is immutable for the connection. */
    if (c->have_limits)
        return 0;
    c->r22.limits = v;
    /* The first Linux host uses the content epoch as its pixel channel. It is known
     * before any SP2D, and no SP2D can change it. */
    if (sf_r22_client_init(&c->r22.client, c->epoch, v.base.base.grant_content_epoch,
                           v.base.base.grant_content_epoch, &v, extensions) ||
        sf_r22_requests_init(&c->r22.requests, &v))
        return -1;
    /* An event can wait here since before Limits. One that was taken before is not
     * missed: no file was opened yet, and each later open shows at least its facts. */
    return c->event_ready ? sf_r22_bar_heard(c, &c->event) : 0;
}

static int frame(uint16_t kind) { return kind >= SOPHIA_SFT_OPENED && kind <= SOPHIA_SFT_OUTCOME; }

int sf_r22_bar_heard(struct sophia_sf_client *c, const struct sophia_sf_record *r)
{
    const size_t n = (size_t)sf_get(c->event_bytes, 4);
    const int begun = c->r22.client.sources != 0; /* Limits was read */
    if (r->header.kind == SOPHIA_SF_OBJECT_PUBLISHED)
        return begun ? sf_r22_client_announced(&c->r22.client, c->event_bytes, n) : 0;
    if (r->header.kind == SOPHIA_SF_RESOURCE_STATUS || r->header.kind == SOPHIA_SF_RESOURCE_RELEASED)
        return sf_r22_pixels_event(c->r22.pixels, c->event_bytes, n, r->header.sequence);
    if (frame(r->header.kind))
        return sf_r22_pixels_frame(c->r22.pixels, r);
    if (sf_r22_input_kind(r->header.kind))
        return sf_r22_pixels_input(c->r22.pixels, c->event_bytes, n);
    if (r->header.kind != SOPHIA_SF_ALLOCATION_RESULT)
        return 0;
    /* Nothing can be asked for before Limits. */
    if (!begun ||
        sf_r22_requests_result(&c->r22.requests, &c->r22.client, c->event_bytes, n))
        return -1;
    if (r->value.allocation_result.status == 1) {
        c->r22.discovery_due = 1;
        if (c->r22.pixels)
            sf_r22_pixels_granted(c->r22.pixels, &r->value.allocation_result);
    }
    return 0;
}

static int ack(uint64_t kind) { return kind == SOPHIA_SF_ACTION_ACK || kind == SF_R20_POINTER_ACK; }

int sf_r22_bar_refused(struct sophia_sf_client *c, uint64_t ticket)
{
    const struct sf_r22_requests *q = &c->r22.requests;
    uint32_t i;
    if (ack(sf_get(c->tx_storage + 6, 2)))
        return -1;
    for (i = 0; i < q->count && q->tickets[i] != ticket; i++)
        ;
    if (i < q->count)
        sf_r22_requests_refused(&c->r22.requests, q->open[i].base.allocation_request_id);
    else if (c->r22.pixels)
        (void)sf_r22_pixels_refused(c->r22.pixels, ticket);
    return 0;
}

int sf_r22_bar_candidate(const uint8_t *b, size_t n)
{
    struct sf_r22_allocation_request v;
    const uint64_t kind = sf_get(b + 6, 2);
    /* streams.c and input.c make these, and a caller cannot submit a record. */
    if ((kind >= SOPHIA_SFT_OPEN && kind <= SOPHIA_SFT_COMMIT) ||
        kind == SOPHIA_SF_RESOURCE_RETIRE || kind == SOPHIA_SF_INDICATOR_ACTIVATE || ack(kind))
        return 0;
    return sf_r22_request_decode(b, n, &v);
}

static int feed(uint16_t kind)
{
    return kind == SOPHIA_SF_OUTPUTS        ? SF_R22_READ_OUTPUTS
           : kind == SF_R22_OUTPUT_BINDINGS ? SF_R22_READ_BINDINGS
                                            : 0;
}

void sf_r22_bar_opening(struct sophia_sf_client *c, uint16_t kind)
{
    const int file = feed(kind);
    if (!c->have_limits || !file)
        return;
    /* The session has one open at a time, so an earlier one has failed. */
    c->r22.client.feeds[file - 1].open = 0;
    (void)sf_r22_client_opened(&c->r22.client, file);
}

int sf_r22_bar_outputs(struct sophia_sf_client *c, size_t bytes)
{
    return sf_r22_client_read(&c->r22.client, SF_R22_READ_OUTPUTS, c->object_storage, bytes,
                              c->object_qid);
}

int sf_r22_bar_event(const struct sophia_sf_client *c, const uint8_t *b, size_t n,
                     struct sophia_sf_record *r)
{
    const uint16_t kind = (uint16_t)sf_get(b + 6, 2);
    /* sf_r22_pixels_input judges it. The caller gets an Action whole and the header of a
     * pointer record. */
    if (kind == SOPHIA_SF_ACTION)
        return c->have_limits ? sf_r20_action_decode(b, n, &c->r22.limits.base, r) : -1;
    if (sf_r22_input_kind(kind)) {
        struct sf_r20_pointer v;
        if (sf_r20_pointer_decode(b, n, &v))
            return -1;
        memset(r, 0, sizeof(*r));
        r->header = v.header;
        return 0;
    }
    if (kind == SOPHIA_SF_SUBMITTED && n == SOPHIA_SF_HEADER_BYTES + 16u &&
        sf_get(b + SOPHIA_SF_HEADER_BYTES + 8, 2) == SF_R20_POINTER_ACK) {
        /* The older codec does not know the kind that this receipt names. */
        uint8_t copy[SOPHIA_SF_HEADER_BYTES + 16];
        memcpy(copy, b, n);
        sf_put(copy + SOPHIA_SF_HEADER_BYTES + 8, SOPHIA_SF_ACTION_ACK, 2);
        if (sophia_sf_decode(copy, n, r))
            return -1;
        r->value.submitted.candidate_kind = SF_R20_POINTER_ACK;
        return 0;
    }
    if (sf_get(b + 6, 2) == SOPHIA_SF_OBJECT_PUBLISHED)
        return sf_r22_published_decode(b, n, r);
    if (sf_get(b + 6, 2) == SOPHIA_SF_ALLOCATION_RESULT) {
        struct sf_r22_allocation_result v;
        if (sf_r22_result_decode(b, n, &v))
            return -1;
        memset(r, 0, sizeof(*r));
        r->header = v.header;
        r->value.allocation_result = v.base;
        return 0;
    }
    /* The frame events, and a Submitted that names a frame record. */
    return sophia_sf_decode_revision(b, n, SOPHIA_SFT_REVISION, r) ? -1 : 0;
}

int sf_r22_bar_event_allowed(const struct sophia_sf_record *r)
{
    const uint16_t object = r->value.object_published.object_kind;
    if (r->header.kind != SOPHIA_SF_OBJECT_PUBLISHED)
        return (r->header.kind >= SOPHIA_SF_NEGOTIATED && r->header.kind <= SOPHIA_SF_SUBMITTED) ||
               r->header.kind == SOPHIA_SF_ALLOCATION_RESULT ||
               r->header.kind == SOPHIA_SF_INDICATOR_ACTIVATION_OUTCOME ||
               r->header.kind == SOPHIA_SF_RESOURCE_STATUS ||
               r->header.kind == SOPHIA_SF_RESOURCE_RELEASED || frame(r->header.kind) ||
               sf_r22_input_kind(r->header.kind);
    /* Limits never changes, so no host announces it. */
    return object == SOPHIA_SF_OUTPUTS || object == SOPHIA_SF_INDICATORS ||
           object == SF_R22_OUTPUT_BINDINGS;
}

/* One whole file, opened at c->object_qid. */
int sf_r22_bar_bindings(struct sophia_sf_client *c, size_t bytes)
{
    const struct sf_r22_bindings *last = &c->r22.bindings;
    struct sf_r22_bindings v;
    if (!c->have_limits || !c->object_qid ||
        sf_r22_bindings_decode(c->object_storage, bytes, c->r22.limits.max_bar_sources, &v) ||
        v.connection_epoch != c->epoch || v.content_epoch != c->limits.grant_content_epoch ||
        (c->object_generation && v.facts_generation != c->object_generation))
        return -1;
    /* Revisions can be skipped, because a superseded file is never read. */
    if (c->object_qid == c->r22.qid
            ? v.facts_generation != last->facts_generation ||
                  v.bindings_revision != last->bindings_revision
            : c->r22.qid && (v.facts_generation < last->facts_generation ||
                             v.bindings_revision <= last->bindings_revision))
        return -1;
    if (sf_r22_client_read(&c->r22.client, SF_R22_READ_BINDINGS, c->object_storage, bytes,
                           c->object_qid))
        return -1;
    if (c->object_qid != c->r22.qid)
        c->r22.discovery_due = 1;
    c->r22.bindings = v;
    c->r22.qid = c->object_qid;
    memset(&c->object, 0, sizeof(c->object));
    c->object.header.kind = SF_R22_OUTPUT_BINDINGS;
    c->object.header.epoch = v.connection_epoch;
    return 0;
}

enum { PULL_WALK, PULL_OPEN, PULL_READ };

int sf_r22_bar_drive(struct sophia_sf_client *c)
{
    static const char *const name = "pixel-pull-v1";
    struct sophia_9p_handle *op = &c->r22.pull_op.handle;
    int r;
    if (c->r22.pixels && (r = sf_r22_pixels_drive(c->r22.pixels)) != 0)
        return r;
    if (!c->have_limits || c->r22.pull_op.active)
        return 0;
    if (c->r22.pull_stage == PULL_WALK)
        r = sophia_9p_walk(c->wire, c->root, &name, 1, op, &c->r22.pull_fid);
    else if (c->r22.pull_stage == PULL_OPEN)
        r = sophia_9p_lopen(c->wire, c->r22.pull_fid, 2, op);
    else if (!c->r22.discovery_due)
        return 0;
    else if (!(r = sophia_9p_read(c->wire, c->r22.pull_fid, 0, SF_R22_DISCOVERY_BYTES, op)))
        c->r22.discovery_due = 0; /* what falls due from here on is read again */
    return sf_started(&c->r22.pull_op, r);
}

int sf_r22_bar_reply(struct sophia_sf_client *c, const struct sophia_9p_reply *r)
{
    if (r->type == 7)
        c->remote_error = r->error;
    if (c->r22.pull_stage == PULL_READ)
        return r->type == 117 && r->data && !sf_r22_client_discovery(&c->r22.client, r->data, r->count)
                   ? 0
                   : SOPHIA_9P_INVALID;
    /* The record must arrive in one read. */
    if (c->r22.pull_stage == PULL_WALK
            ? r->type != 111 || r->count != 1
            : r->type != 13 || (r->iounit && r->iounit < SF_R22_DISCOVERY_BYTES))
        return SOPHIA_9P_INVALID;
    c->r22.pull_stage++;
    return 0;
}

static int ready(const struct sophia_ss *s)
{
    return s && s->state == SOPHIA_SS_READY && !s->files.terminal &&
           sf_session_output_bar(&s->files) && s->files.have_limits;
}

const struct sf_r22_limits *sf_r22_session_limits(const struct sophia_ss *s)
{
    return ready(s) ? &s->files.r22.limits : NULL;
}

const struct sf_r22_bindings *sf_r22_session_bindings(const struct sophia_ss *s)
{
    return ready(s) && s->files.r22.qid ? &s->files.r22.bindings : NULL;
}

const struct sf_r22_client *sf_r22_session_client(const struct sophia_ss *s)
{
    return ready(s) ? &s->files.r22.client : NULL;
}

/* Has everything that was received been judged? The buffer holds an event until it is
 * taken. That event, or a part of the next one, can be a newer publication. An SP2D
 * record can show a bar that was asked for. */
static int settled(const struct sophia_ss *s)
{
    const struct sophia_sf_client *c = &s->files;
    return ready(s) && !c->event_used && !c->r22.discovery_due &&
           !(c->r22.pull_stage == PULL_READ && c->r22.pull_op.active);
}

int sf_r22_session_may_ask(const struct sophia_ss *s, uint64_t binding_generation)
{
    return settled(s) && sf_r22_client_may_ask(&s->files.r22.client, binding_generation);
}

int sf_r22_session_may_change(const struct sophia_ss *s, uint64_t allocation_id)
{
    return settled(s) && sf_r22_client_may_change(&s->files.r22.client, allocation_id);
}

int sf_r22_session_idle(const struct sophia_ss *s)
{
    return !s->queued && !s->flight && !s->files.submit_stage;
}

int sf_r22_session_request(struct sophia_ss *s, const struct sophia_sf_allocation_request *want,
                           uint64_t binding_generation, uint64_t *request_id, uint64_t *ticket)
{
    struct sf_r22_requests *q;
    uint8_t b[SF_R22_REQUEST_BYTES];
    int r;
    if (!s || !want || !request_id || !ticket)
        return SOPHIA_9P_ARGUMENT;
    if (ss_final(s))
        return ss_status(s);
    if (!ready(s))
        return s->state == SOPHIA_SS_READY && sf_session_output_bar(&s->files) ? SOPHIA_9P_BUSY
                                                                               : SOPHIA_9P_ARGUMENT;
    /* In a queue a newer publication could overtake it. Only a release may wait there. */
    if (!ss_room(s, sizeof(b)) ||
        (want->operation != 3 && (!settled(s) || !sf_r22_session_idle(s))))
        return SOPHIA_9P_BUSY;
    /* A pair of destinations has one popout until its last picture has come back. */
    if (want->operation == 1 && want->role == SF_R22_POPOUT && s->files.r22.pixels &&
        sf_r22_pixels_popout(s->files.r22.pixels))
        return SOPHIA_9P_BUSY;
    /* The commit after a change replaces the bar's picture, and can replace no other. */
    if (want->operation == 2 && s->files.r22.pixels &&
        sf_r22_pixels_keeps(s->files.r22.pixels, want->prior_id))
        return SOPHIA_9P_BUSY;
    q = &s->files.r22.requests;
    r = sf_r22_requests_make(q, &s->files.r22.client, want, binding_generation, b);
    if (r)
        return r == -4 ? SOPHIA_9P_ARGUMENT : SOPHIA_9P_BUSY;
    (void)ss_admit_encoded(s, b, sizeof(b), ticket); /* there is room */
    q->tickets[q->count - 1] = *ticket;
    *request_id = q->last_id;
    (void)ss_pump(s, 0);
    return 0;
}
