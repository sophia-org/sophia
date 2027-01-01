/* Reading output-bindings at draft shell revision 22. See session.h. */
#include "session.h"
#include "../shell_files/session_internal.h"
#include "../shell_session/internal.h"

struct sophia_sf_negotiate sf_r22_session_hello(void)
{
    struct sophia_sf_negotiate v = {0};
    (void)sf_r22_offer(0, &v);
    return v;
}

int sf_r22_bar_offer(const struct sophia_sf_negotiate *v)
{
    return v->minimum_revision == SF_R22_REVISION && v->maximum_revision == SF_R22_REVISION &&
           v->required_capabilities == SF_R22_BASE;
}

int sf_r22_bar_limits(struct sophia_sf_client *c, size_t bytes)
{
    struct sf_r22_limits v;
    if (sf_r22_limits_decode(c->object_storage, bytes, 0, &v))
        return -1;
    memset(&c->object, 0, sizeof(c->object));
    c->object.header = v.base.header;
    c->object.value.limits = v.base.base;
    /* The object is immutable for the connection. */
    if (c->have_limits)
        return 0;
    c->r22.limits = v;
    /* Nothing here names the pixel channel. */
    if (sf_r22_client_init(&c->r22.client, c->epoch, v.base.base.grant_content_epoch, 0, &v, 0))
        return -1;
    /* An event can wait here since before Limits. One that was taken before is not
     * missed: no file was opened yet, and each later open shows at least its facts. */
    return c->event_ready ? sf_r22_bar_heard(c, &c->event) : 0;
}

int sf_r22_bar_heard(struct sophia_sf_client *c, const struct sophia_sf_record *r)
{
    return r->header.kind == SOPHIA_SF_OBJECT_PUBLISHED
               ? sf_r22_client_announced(&c->r22.client, c->event_bytes,
                                         (size_t)sf_get(c->event_bytes, 4))
               : 0;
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

int sf_r22_bar_event(const uint8_t *b, size_t n, struct sophia_sf_record *r)
{
    if (sf_get(b + 6, 2) == SOPHIA_SF_OBJECT_PUBLISHED)
        return sf_r22_published_decode(b, n, r);
    return sophia_sf_decode(b, n, r) ? -1 : 0;
}

int sf_r22_bar_event_allowed(const struct sophia_sf_record *r)
{
    const uint16_t object = r->value.object_published.object_kind;
    if (r->header.kind != SOPHIA_SF_OBJECT_PUBLISHED)
        return r->header.kind >= SOPHIA_SF_NEGOTIATED && r->header.kind <= SOPHIA_SF_SUBMITTED;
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
    c->r22.bindings = v;
    c->r22.qid = c->object_qid;
    memset(&c->object, 0, sizeof(c->object));
    c->object.header.kind = SF_R22_OUTPUT_BINDINGS;
    c->object.header.epoch = v.connection_epoch;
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
