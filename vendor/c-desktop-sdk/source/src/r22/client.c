/* Draft shell revision 22: Outputs, OutputBindings, grants and discovery together. */
#include "client.h"
#include "../shell_files/internal.h"

enum { GRANTED = 1, REJECTED = 2 };

int sf_r22_client_init(struct sf_r22_client *c, uint64_t connection_epoch, uint64_t content_epoch,
                       uint64_t channel, const struct sf_r22_limits *limits, uint64_t extensions)
{
    const struct sophia_sf_limits *v = limits ? &limits->base.base : NULL;
    if (!c || !connection_epoch || !content_epoch || !v || !limits->max_bar_sources ||
        limits->max_bar_sources > 3 || !v->max_allocations_total || !v->max_allocations_per_output)
        return -4;
    memset(c, 0, sizeof(*c));
    c->connection_epoch = connection_epoch;
    c->content_epoch = content_epoch;
    c->channel = channel;
    c->sources = limits->max_bar_sources;
    c->most_allocations = v->max_allocations_total;
    c->most_on_output = v->max_allocations_per_output;
    c->popouts = v->max_popouts_per_output != 0;
    c->overlay = (extensions & SF_R20_OVERLAY) && limits->base.max_overlays;
    return 0;
}

int sf_r22_client_end(struct sf_r22_client *c)
{
    c->ended = 1;
    c->record.usable = 0;
    return -1;
}

static int same_output(uint64_t id, uint64_t generation, uint64_t id2, uint64_t generation2)
{
    return id == id2 && generation == generation2;
}

/* A binding generation has one source, one output and one output generation for life. */
static int known_as(const struct sf_r22_client *c, uint64_t generation, uint32_t source,
                    uint64_t output, uint64_t output_generation)
{
    uint32_t i;
    for (i = 0; i < 3; i++) {
        const struct sf_r22_binding *s = &c->seen[i];
        if (s->binding_generation == generation &&
            ((source && s->source != source) ||
             !same_output(s->output_id, s->output_generation, output, output_generation)))
            return 0;
    }
    return 1;
}

static void keep(struct sf_r22_client *c, uint64_t generation, uint32_t source, uint64_t output,
                 uint64_t output_generation)
{
    struct sf_r22_binding *s = &c->seen[source - 1];
    if (generation > s->binding_generation)
        *s = (struct sf_r22_binding){.output_id = output, .output_generation = output_generation,
                                     .binding_generation = generation, .source = source};
}

/* Compares all that is known, after each change. */
static int judge(struct sf_r22_client *c)
{
    static const struct sf_r22_bindings unread;
    const struct sf_r22_known known = {c->connection_epoch, c->content_epoch, c->channel,
                                       c->highest_binding, c->highest_allocation, &c->outputs,
                                       /* Without bindings every row is newer, but the limit
                                        * and the grants count already. */
                                       c->feeds[1].have ? &c->bindings : &unread, c->held,
                                       c->held_count};
    const struct sf_r22_discovery none = {c->connection_epoch, c->content_epoch, c->channel, 0,
                                          {{0}}};
    struct sf_r22_match m;
    uint32_t i, j;
    if (c->have_record && sf_r22_record_judge(&c->record, &known))
        return sf_r22_client_end(c);
    if (c->feeds[0].have && c->feeds[1].have &&
        (sf_r22_match(&known, &none, &m) || m.pair == SF_R22_PAIR_MISMATCH))
        return sf_r22_client_end(c);
    for (i = 0; i < c->held_count; i++) {
        /* A grant names no source. */
        if (!known_as(c, c->held[i].binding_generation, 0, c->held[i].output_id,
                      c->held[i].output_generation))
            return sf_r22_client_end(c);
        for (j = 0; j < c->bindings.count; j++)
            if (c->held[i].binding_generation == c->bindings.rows[j].binding_generation &&
                !same_output(c->held[i].output_id, c->held[i].output_generation,
                             c->bindings.rows[j].output_id, c->bindings.rows[j].output_generation))
                return sf_r22_client_end(c);
        for (j = 0; j < i; j++)
            if (c->held[i].binding_generation == c->held[j].binding_generation &&
                !same_output(c->held[i].output_id, c->held[i].output_generation,
                             c->held[j].output_id, c->held[j].output_generation))
                return sf_r22_client_end(c);
    }
    return 0;
}

static uint64_t facts(const struct sf_r22_client *c, int feed)
{
    return feed ? c->bindings.facts_generation : c->outputs.facts_generation;
}

int sf_r22_client_announced(struct sf_r22_client *c, const void *src, size_t bytes)
{
    struct sophia_sf_record r;
    const struct sophia_sf_object_published *v = &r.value.object_published;
    struct sf_r22_feed *f;
    int feed;
    if (!c || !src)
        return -4;
    if (c->ended)
        return -1;
    if (sf_r22_published_decode(src, bytes, &r) || r.header.epoch != c->connection_epoch)
        return sf_r22_client_end(c);
    if (v->object_kind != SOPHIA_SF_OUTPUTS && v->object_kind != SF_R22_OUTPUT_BINDINGS)
        return 0;
    feed = v->object_kind == SF_R22_OUTPUT_BINDINGS;
    f = &c->feeds[feed];
    /* One qid is one publication. */
    if (v->generation < f->announced ||
        (v->qid == f->announced_qid && v->generation != f->announced) ||
        (f->have && v->qid == f->read_qid && v->generation != facts(c, feed)))
        return sf_r22_client_end(c);
    f->announced = v->generation;
    f->announced_qid = v->qid;
    f->newer_since_open = f->open;
    /* A file can be read before its announcement. Under the same facts only the qid tells
     * an older announcement from a newer one, and it is taken as newer until then. */
    f->newer = f->have && v->generation >= facts(c, feed) && v->qid != f->read_qid;
    return 0;
}

int sf_r22_client_opened(struct sf_r22_client *c, int file)
{
    struct sf_r22_feed *f;
    if (!c || (file != SF_R22_READ_OUTPUTS && file != SF_R22_READ_BINDINGS) ||
        c->feeds[file - 1].open)
        return -4;
    if (c->ended)
        return -1;
    f = &c->feeds[file - 1];
    f->open = 1;
    f->newer_since_open = 0;
    f->at_open = f->announced;
    return 0;
}

/* The rows are a set by output id. The transaction is no output fact. */
static int same_outputs(const struct sophia_sf_outputs *a, const struct sophia_sf_outputs *b)
{
    uint32_t i, j;
    if (a->output_count != b->output_count)
        return 0;
    for (i = 0; i < a->output_count; i++) {
        const struct sophia_sf_content_output_facts_entry *x = &a->outputs[i], *y = b->outputs;
        for (j = 0; j < b->output_count && y->output_id != x->output_id; j++)
            y++;
        if (j == b->output_count || y->output_generation != x->output_generation ||
            y->local_width != x->local_width || y->local_height != x->local_height ||
            y->scale_numerator != x->scale_numerator ||
            y->scale_denominator != x->scale_denominator ||
            y->scale_generation != x->scale_generation)
            return 0;
    }
    return 1;
}

static int take_outputs(struct sf_r22_client *c, const void *src, size_t bytes, uint64_t qid)
{
    struct sophia_sf_record r;
    const struct sophia_sf_outputs *v = &r.value.outputs;
    if (sophia_sf_decode(src, bytes, &r) || r.header.kind != SOPHIA_SF_OUTPUTS ||
        r.header.epoch != c->connection_epoch ||
        v->grant_connection_epoch != c->connection_epoch ||
        v->grant_content_epoch != c->content_epoch ||
        v->facts_generation < c->feeds[0].at_open ||
        v->facts_generation < c->outputs.facts_generation ||
        (v->facts_generation == c->outputs.facts_generation ? !same_outputs(v, &c->outputs)
                                                            : qid == c->feeds[0].read_qid))
        return -1;
    c->outputs = *v;
    return 0;
}

static int same_bindings(const struct sf_r22_bindings *a, const struct sf_r22_bindings *b)
{
    uint32_t i, j;
    if (a->facts_generation != b->facts_generation || a->count != b->count)
        return 0;
    for (i = 0; i < a->count; i++) {
        const struct sf_r22_binding *x = &a->rows[i], *y = b->rows;
        for (j = 0; j < b->count && y->output_id != x->output_id; j++)
            y++;
        if (j == b->count || y->output_generation != x->output_generation ||
            y->binding_generation != x->binding_generation || y->state != x->state ||
            y->reason != x->reason || y->source != x->source)
            return 0;
    }
    return 1;
}

/* What a later file may do with a generation. Each file lists every Bound and Retiring
 * binding, and generations are issued in order and published at once. So one that is not
 * above the highest in an earlier file and is not in the last file has retired, even if
 * no file that was read ever showed it. */
static int follows(const struct sf_r22_client *c, const struct sf_r22_binding *row)
{
    uint32_t i;
    for (i = 0; i < c->bindings.count; i++) {
        const struct sf_r22_binding *last = &c->bindings.rows[i];
        if (last->binding_generation == row->binding_generation)
            return last->source == row->source &&
                   same_output(last->output_id, last->output_generation, row->output_id,
                               row->output_generation) &&
                   (last->state == SF_R22_BOUND || row->state == SF_R22_RETIRING);
    }
    return row->binding_generation > c->highest_binding;
}

static int take_bindings(struct sf_r22_client *c, const void *src, size_t bytes, uint64_t qid)
{
    const struct sf_r22_bindings *last = &c->bindings;
    struct sf_r22_bindings v;
    uint32_t i;
    if (sf_r22_bindings_decode(src, bytes, c->sources, &v) ||
        v.connection_epoch != c->connection_epoch || v.content_epoch != c->content_epoch ||
        v.facts_generation < c->feeds[1].at_open || v.facts_generation < last->facts_generation)
        return -1;
    /* Each later publication has a higher revision. */
    if (qid == c->feeds[1].read_qid
            ? v.bindings_revision != last->bindings_revision || !same_bindings(&v, last)
            : v.bindings_revision <= last->bindings_revision)
        return -1;
    for (i = 0; i < v.count; i++) {
        const struct sf_r22_binding *row = &v.rows[i];
        if (row->source &&
            ((c->feeds[1].have && !follows(c, row)) ||
             !known_as(c, row->binding_generation, row->source, row->output_id,
                       row->output_generation)))
            return -1;
    }
    c->bindings = v;
    for (i = 0; i < v.count; i++) {
        const struct sf_r22_binding *row = &v.rows[i];
        if (!row->source)
            continue;
        keep(c, row->binding_generation, row->source, row->output_id, row->output_generation);
        if (row->binding_generation > c->highest_binding)
            c->highest_binding = row->binding_generation;
    }
    return 0;
}

int sf_r22_client_read(struct sf_r22_client *c, int file, const void *src, size_t bytes,
                       uint64_t qid)
{
    struct sf_r22_feed *f;
    if (!c || !src || !qid || (file != SF_R22_READ_OUTPUTS && file != SF_R22_READ_BINDINGS))
        return -4;
    if (c->ended)
        return -1;
    f = &c->feeds[file - 1];
    if (!f->open)
        return -4;
    if (file == SF_R22_READ_OUTPUTS ? take_outputs(c, src, bytes, qid)
                                    : take_bindings(c, src, bytes, qid))
        return sf_r22_client_end(c);
    if (qid == f->announced_qid && facts(c, file - 1) != f->announced)
        return sf_r22_client_end(c);
    f->have = 1;
    f->open = 0;
    f->read_qid = qid;
    /* An older file leaves the newer announcement standing. */
    f->newer = f->newer_since_open && qid != f->announced_qid;
    return judge(c);
}

int sf_r22_client_discovery(struct sf_r22_client *c, const void *src, size_t bytes)
{
    uint32_t i;
    if (!c || !src)
        return -4;
    if (c->ended)
        return -1;
    if (sf_r22_record_read(&c->record, src, bytes, c->overlay, c->sources))
        return sf_r22_client_end(c);
    c->have_record = 1;
    if (judge(c))
        return -1;
    /* A record has no revision, so an older generation here proves nothing. */
    for (i = 0; i < c->record.discovery.count; i++) {
        const struct sf_r22_target *row = &c->record.discovery.rows[i];
        if (!known_as(c, row->binding_generation, row->source, row->output_id,
                      row->output_generation))
            return sf_r22_client_end(c);
        keep(c, row->binding_generation, row->source, row->output_id, row->output_generation);
    }
    /* Held grants against what this record was the first to show. */
    return judge(c);
}

/* Is there room for a new allocation? One bar on an output, max_bar_sources bars, and one
 * popout and one overlay on the connection: so four, or five with an overlay. */
static int room(const struct sf_r22_client *c, uint64_t output, uint32_t role)
{
    const uint32_t most = role == SF_R22_BAR      ? c->sources
                          : role == SF_R22_POPOUT ? (uint32_t)c->popouts
                                                  : (uint32_t)c->overlay;
    uint32_t i, on_output = 0, same_role = 0;
    for (i = 0; i < c->held_count; i++) {
        const struct sf_r22_target *h = &c->held[i];
        if (role == SF_R22_BAR && h->role == role && h->output_id == output)
            return 0;
        on_output += h->output_id == output;
        same_role += h->role == role;
    }
    return c->held_count < c->most_allocations && on_output < c->most_on_output &&
           same_role < most;
}

int sf_r22_client_result(struct sf_r22_client *c, const void *src, size_t bytes, uint32_t role)
{
    struct sf_r22_allocation_result r;
    const struct sophia_sf_allocation_result *v = &r.base;
    struct sf_r22_target *h;
    if (!c || !src)
        return -4;
    if (c->ended)
        return -1;
    if (sf_r22_result_decode(src, bytes, &r) || r.header.epoch != c->connection_epoch ||
        v->grant_connection_epoch != c->connection_epoch ||
        v->grant_content_epoch != c->content_epoch)
        return sf_r22_client_end(c);
    if (v->status == GRANTED && role != SF_R22_BAR && role != SF_R22_POPOUT &&
        role != SF_R22_OVERLAY)
        return -4;
    if (v->status == REJECTED)
        return 0;
    for (h = c->held; h < c->held + c->held_count && h->allocation_id != v->allocation_id; h++)
        ;
    /* An allocation has one output and one binding for life. */
    if (h < c->held + c->held_count &&
        (h->binding_generation != r.binding_generation ||
         !same_output(h->output_id, h->output_generation, v->output_id, v->output_generation)))
        return sf_r22_client_end(c);
    if (v->status != GRANTED) {
        /* Released or invalidated. The journal is in order, so it names the held one. */
        if (h < c->held + c->held_count) {
            if (v->allocation_generation != h->allocation_generation)
                return sf_r22_client_end(c);
            *h = c->held[--c->held_count];
        }
        return judge(c);
    }
    if (h == c->held + c->held_count) {
        /* New ids come from one counter that only rises. */
        if (!room(c, v->output_id, role) || v->allocation_id <= c->highest_allocation)
            return sf_r22_client_end(c);
        c->held_count++;
    } else if (h->role != role || v->allocation_generation - 1 != h->allocation_generation) {
        /* A change raises the generation by one. */
        return sf_r22_client_end(c);
    }
    *h = (struct sf_r22_target){v->allocation_id, v->allocation_generation, v->output_id,
                                v->output_generation, v->pixel_width, v->pixel_height,
                                r.binding_generation, 0, role};
    if (v->allocation_id > c->highest_allocation)
        c->highest_allocation = v->allocation_id;
    return judge(c);
}

int sf_r22_client_to_read(const struct sf_r22_client *c)
{
    int i, files = 0;
    if (!c || c->ended)
        return 0;
    for (i = 0; i < 2; i++)
        if (!c->feeds[i].have || c->feeds[i].newer)
            files |= i + 1;
    if (c->feeds[0].have && c->feeds[1].have && facts(c, 0) != facts(c, 1))
        files |= facts(c, 0) < facts(c, 1) ? SF_R22_READ_OUTPUTS : SF_R22_READ_BINDINGS;
    return files;
}

static int bound(const struct sf_r22_client *c, uint64_t generation)
{
    uint32_t i;
    if (!c || !generation || c->ended || sf_r22_client_to_read(c))
        return 0;
    for (i = 0; i < c->bindings.count && c->bindings.rows[i].binding_generation != generation; i++)
        ;
    return i < c->bindings.count && c->bindings.rows[i].state == SF_R22_BOUND;
}

int sf_r22_client_may_ask(const struct sf_r22_client *c, uint64_t generation)
{
    uint32_t i;
    if (!bound(c, generation))
        return 0;
    for (i = 0; i < c->held_count; i++)
        if (c->held[i].role == SF_R22_BAR && c->held[i].binding_generation == generation)
            return 0;
    /* A row that is not granted yet shows that its bar was asked for. */
    for (i = 0; i < c->record.discovery.count; i++)
        if (c->record.match.rows[i] == SF_R22_ROW_UNGRANTED &&
            c->record.discovery.rows[i].role == SF_R22_BAR &&
            c->record.discovery.rows[i].binding_generation == generation)
            return 0;
    return 1;
}

int sf_r22_client_may_change(const struct sf_r22_client *c, uint64_t allocation_id)
{
    uint32_t i;
    for (i = 0; c && i < c->held_count; i++)
        if (c->held[i].allocation_id == allocation_id)
            return bound(c, c->held[i].binding_generation);
    return 0;
}

const struct sf_r22_record *sf_r22_client_record(const struct sf_r22_client *c)
{
    return c && !c->ended && c->have_record ? &c->record : NULL;
}
