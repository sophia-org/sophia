/* Draft shell revision 22: SP1O, SP1Q, SP1R and one pixel loan for each source. */
#include "loans.h"
#include "../shell_files/internal.h"
#include "selection.h"

enum { ACCEPTED = 2, CANCELLED = 4, REASON_CANCELLED = 11 };

static int inside(struct sf_r22_rect r, uint64_t width, uint64_t height)
{
    return r.x >= 0 && r.y >= 0 && r.width && r.height && (uint64_t)r.x + r.width <= width &&
           (uint64_t)r.y + r.height <= height;
}

static int fits(uint64_t width, uint64_t height)
{
    return width && height && height <= INT32_MAX && width <= SF_R22_BAR_SOURCE_BYTES / 4 / height;
}

static struct sf_r22_rect rect(const uint8_t *b)
{
    return (struct sf_r22_rect){(int32_t)sf_signed(b, 4), (int32_t)sf_signed(b + 4, 4),
                                   (uint32_t)sf_get(b + 8, 4), (uint32_t)sf_get(b + 12, 4)};
}

static int offer_check(const struct sf_r22_offer *v)
{
    const struct sf_r22_loan *l = &v->loan;
    const struct sf_r22_target *t = &l->row;
    return v->connection_epoch && v->content_epoch && v->channel && l->number && l->resource_id &&
                   l->resource_generation && t->allocation_id && t->allocation_generation &&
                   t->output_id && t->output_generation && t->binding_generation &&
                   !t->source && !t->role && fits(t->width, t->height) &&
                   inside(v->damage, t->width, t->height)
               ? 0
               : -1;
}

int sf_r22_offer_encode(void *dst, size_t capacity, const struct sf_r22_offer *v, size_t *written)
{
    uint8_t *b = dst;
    if (!dst || !v || !written || capacity < SF_R22_OFFER_BYTES)
        return -4;
    if (offer_check(v))
        return -1;
    memcpy(b, "SP1O", 4);
    sf_put(b + 4, SF_R22_OFFER_BYTES, 4);
    sf_put(b + 8, v->connection_epoch, 8);
    sf_put(b + 16, v->content_epoch, 8);
    sf_put(b + 24, v->channel, 8);
    sf_put(b + 32, v->loan.number, 8);
    sf_put(b + 40, v->loan.resource_id, 8);
    sf_put(b + 48, v->loan.resource_generation, 8);
    sf_put(b + 56, v->loan.row.allocation_id, 8);
    sf_put(b + 64, v->loan.row.allocation_generation, 8);
    sf_put(b + 72, v->loan.row.output_id, 8);
    sf_put(b + 80, v->loan.row.output_generation, 8);
    sf_put(b + 88, v->loan.row.binding_generation, 8);
    sf_put(b + 96, v->loan.row.width, 4);
    sf_put(b + 100, v->loan.row.height, 4);
    sf_put(b + 104, v->loan.row.width * 4, 4);
    sf_put(b + 108, 1, 4);
    sf_put(b + 112, (uint32_t)v->damage.x, 4);
    sf_put(b + 116, (uint32_t)v->damage.y, 4);
    sf_put(b + 120, v->damage.width, 4);
    sf_put(b + 124, v->damage.height, 4);
    *written = SF_R22_OFFER_BYTES;
    return 0;
}

int sf_r22_offer_decode(const void *src, size_t bytes, struct sf_r22_offer *out)
{
    const uint8_t *b = src;
    struct sf_r22_offer v;
    if (!src || !out)
        return -4;
    if (bytes != SF_R22_OFFER_BYTES || memcmp(b, "SP1O", 4) || sf_get(b + 4, 4) != bytes)
        return -1;
    memset(&v, 0, sizeof(v));
    v.connection_epoch = sf_get(b + 8, 8);
    v.content_epoch = sf_get(b + 16, 8);
    v.channel = sf_get(b + 24, 8);
    v.loan = (struct sf_r22_loan){
        sf_get(b + 32, 8),
        sf_get(b + 40, 8),
        sf_get(b + 48, 8),
        {sf_get(b + 56, 8), sf_get(b + 64, 8), sf_get(b + 72, 8), sf_get(b + 80, 8),
         sf_get(b + 96, 4), sf_get(b + 100, 4), sf_get(b + 88, 8), 0, 0}};
    v.damage = rect(b + 112);
    if (offer_check(&v) || sf_get(b + 104, 4) != v.loan.row.width * 4 || sf_get(b + 108, 4) != 1)
        return -1;
    *out = v;
    return 0;
}

int sf_r22_reply_decode(const void *src, size_t bytes, struct sf_r22_reply *out)
{
    const uint8_t *b = src;
    struct sf_r22_reply v;
    if (!src || !out)
        return -4;
    if (bytes != SF_R22_REPLY_BYTES || sf_get(b + 4, 4) != bytes)
        return -1;
    memset(&v, 0, sizeof(v));
    v.release = !memcmp(b, "SP1R", 4);
    if (!v.release && memcmp(b, "SP1Q", 4))
        return -1;
    v.connection_epoch = sf_get(b + 8, 8);
    v.content_epoch = sf_get(b + 16, 8);
    v.channel = sf_get(b + 24, 8);
    v.sequence = sf_get(b + 32, 8);
    v.number = sf_get(b + 40, 8);
    v.resource_id = sf_get(b + 48, 8);
    v.resource_generation = sf_get(b + 56, 8);
    if (!v.connection_epoch || !v.content_epoch || !v.channel || !v.sequence || !v.number ||
        !v.resource_id || !v.resource_generation)
        return -1;
    if (v.release) {
        v.reason = sf_get(b + 88, 8);
        if (!sf_zero(b + 64, 24) || (v.reason && v.reason != REASON_CANCELLED))
            return -1;
    } else {
        v.area = rect(b + 64);
        if (!fits(v.area.width, v.area.height) || !inside(v.area, INT32_MAX, INT32_MAX) ||
            sf_get(b + 80, 8) != (uint64_t)v.area.width * v.area.height * 4 || !sf_zero(b + 88, 8))
            return -1;
    }
    *out = v;
    return 0;
}

int sf_r22_loans_init(struct sf_r22_loans *l, uint64_t connection_epoch, uint64_t content_epoch,
                      uint64_t channel, uint32_t sources, uint32_t max_ids, uint32_t max_live)
{
    if (!l || !connection_epoch || !content_epoch || !channel || !sources ||
        sources > SF_R22_MAX_SOURCES || !max_live || max_ids < max_live ||
        max_ids > SF_R22_MAX_IDS)
        return -4;
    memset(l, 0, sizeof(*l));
    l->connection_epoch = connection_epoch;
    l->content_epoch = content_epoch;
    l->channel = channel;
    l->sources = sources;
    l->max_ids = max_ids;
    l->max_live = max_live;
    return 0;
}

static int may_lend(const struct sf_r22_loans *l, const struct sf_r22_record *r, uint32_t at,
                    uint64_t id, uint64_t generation)
{
    const struct sf_r22_target *row;
    const struct sf_r22_picture *known = NULL;
    uint64_t highest = 0;
    uint32_t i, used = 0, names = 0;
    /* Only an accepted record has a usable row. */
    if (!l || !r || at >= r->discovery.count || !(r->usable >> at & 1) ||
        r->sources != l->sources || r->discovery.connection_epoch != l->connection_epoch ||
        r->discovery.content_epoch != l->content_epoch || r->discovery.channel != l->channel)
        return 0;
    row = &r->discovery.rows[at];
    if ((row->role != SF_R22_BAR && (row->role != SF_R22_POPOUT || !l->names)) || !row->source ||
        row->source > l->sources || l->last_number == UINT64_MAX || !id ||
        l->slots[row->source - 1].phase != SF_R22_LOAN_FREE || !fits(row->width, row->height))
        return 0;
    if (l->slots[row->source - 1].stale[row->role - 1].id == row->allocation_id &&
        l->slots[row->source - 1].stale[row->role - 1].generation == row->allocation_generation)
        return 0;
    for (i = 0; i < l->picture_count; i++) {
        const struct sf_r22_picture *p = &l->pictures[i];
        used += p->live != 0;
        if (p->loan.resource_id > highest)
            highest = p->loan.resource_id;
        if (p->loan.resource_id == id)
            known = p;
        names += p->loan.row.source == row->source && p->loan.row.role == row->role;
        /* The slot moves to another binding only when Session has returned every picture. */
        if (p->live && p->loan.row.source == row->source &&
            p->loan.row.binding_generation != row->binding_generation)
            return 0;
    }
    for (i = 0; i < l->sources; i++)
        used += l->slots[i].phase != SF_R22_LOAN_FREE;
    if (used >= l->max_live)
        return 0;
    if (!known)
        return id > highest && generation == 1 && l->picture_count < l->max_ids &&
               (!l->names || names < l->names);
    return !known->live && known->loan.row.source == row->source &&
           known->loan.row.role == row->role && known->loan.resource_generation != UINT64_MAX &&
           generation == known->loan.resource_generation + 1;
}

int sf_r22_loans_ready(const struct sf_r22_loans *l, const struct sf_r22_record *r, uint32_t at,
                       uint64_t id, uint64_t generation)
{
    return l && !l->writing && may_lend(l, r, at, id, generation);
}

int sf_r22_loans_name(const struct sf_r22_loans *l, const struct sf_r22_record *r, uint32_t at,
                      uint64_t *id, uint64_t *generation)
{
    uint64_t highest = 0;
    uint32_t i;
    /* Ids only rise, so the pictures are in their order. */
    for (i = 0; i < l->picture_count; i++) {
        const struct sf_r22_loan *v = &l->pictures[i].loan;
        highest = v->resource_id;
        if (may_lend(l, r, at, v->resource_id, v->resource_generation + 1)) {
            *id = v->resource_id;
            *generation = v->resource_generation + 1;
            return 1;
        }
    }
    *id = highest + 1;
    *generation = 1;
    return may_lend(l, r, at, *id, 1);
}

int sf_r22_loans_popout(const struct sf_r22_loans *l)
{
    uint32_t i;
    for (i = 0; i < l->sources; i++)
        if (l->slots[i].phase != SF_R22_LOAN_FREE && l->slots[i].loan.row.role == SF_R22_POPOUT)
            return 1;
    for (i = 0; i < l->picture_count; i++)
        if (l->pictures[i].live && l->pictures[i].loan.row.role == SF_R22_POPOUT)
            return 1;
    return 0;
}

int sf_r22_loans_start(struct sf_r22_loans *l, const struct sf_r22_record *r, uint32_t at,
                       uint64_t id, uint64_t generation, uint8_t out[SF_R22_OFFER_BYTES])
{
    const struct sf_r22_target *row;
    struct sf_r22_offer v;
    struct sf_r22_loan loan;
    size_t n;
    if (!out || !sf_r22_loans_ready(l, r, at, id, generation))
        return -1;
    row = &r->discovery.rows[at];
    loan = (struct sf_r22_loan){l->last_number + 1, id, generation, *row};
    v = (struct sf_r22_offer){l->connection_epoch, l->content_epoch, l->channel, loan,
                              {0, 0, (uint32_t)row->width, (uint32_t)row->height}};
    v.loan.row.source = v.loan.row.role = 0;
    if (sf_r22_offer_encode(out, SF_R22_OFFER_BYTES, &v, &n))
        return -1;
    l->last_number = loan.number;
    l->writing = row->source;
    l->slots[row->source - 1].loan = loan;
    l->slots[row->source - 1].phase = SF_R22_LOAN_OFFERED;
    return 0;
}

/* Session took the offer: its write reply or SP1R says so. No start is allowed before one. */
static struct sf_r22_picture *spend(struct sf_r22_loans *l, const struct sf_r22_loan *loan)
{
    uint32_t i;
    for (i = 0; i < l->picture_count; i++)
        if (l->pictures[i].loan.resource_id == loan->resource_id)
            break;
    if (i == l->picture_count)
        l->picture_count++;
    l->pictures[i].loan = *loan;
    l->pictures[i].retiring = l->pictures[i].ticket = 0;
    return &l->pictures[i];
}

int sf_r22_loans_written(struct sf_r22_loans *l, uint64_t number, enum sf_r22_loan_written reply)
{
    uint32_t at;
    enum sf_r22_loan_phase phase;
    const struct sf_r22_loan *loan;
    if (!l || !l->writing || reply > SF_R22_WRITTEN_REFUSED)
        return -1;
    at = l->writing - 1;
    phase = l->slots[at].phase;
    loan = &l->slots[at].loan;
    /* An event for the loan has already shown that Session took it. */
    if (loan->number != number || (reply != SF_R22_WRITTEN_OK && phase != SF_R22_LOAN_OFFERED))
        return -1;
    if (reply == SF_R22_WRITTEN_OK)
        spend(l, loan);
    if (reply == SF_R22_WRITTEN_STALE) {
        l->slots[at].stale[loan->row.role - 1].id = loan->row.allocation_id;
        l->slots[at].stale[loan->row.role - 1].generation = loan->row.allocation_generation;
    }
    if (reply != SF_R22_WRITTEN_OK || phase == SF_R22_LOAN_RELEASED)
        l->slots[at].phase = SF_R22_LOAN_FREE;
    l->writing = 0;
    return 0;
}

static int returned(struct sf_r22_loans *l, const struct sophia_sf_resource_released *v,
                    struct sf_r22_loan_result *out)
{
    uint32_t i;
    for (i = 0; i < l->picture_count; i++) {
        struct sf_r22_picture *p = &l->pictures[i];
        if (p->live && p->loan.resource_id == v->resource_id &&
            p->loan.resource_generation == v->resource_generation) {
            p->live = 0;
            *out = (struct sf_r22_loan_result){SF_R22_LOAN_RETURNED, 0, p->loan};
            return 0;
        }
    }
    return -1;
}

int sf_r22_loans_event(struct sf_r22_loans *l, const void *src, size_t bytes, uint64_t sequence,
                       struct sf_r22_loan_result *out)
{
    struct sf_r22_reply r = {0};
    struct sophia_sf_record record;
    const struct sophia_sf_resource_status *s = NULL;
    enum sf_r22_loan_phase phase, next;
    const struct sf_r22_loan *loan;
    uint32_t i;
    if (!l || !src || !out || !sequence)
        return -1;
    if (sf_r22_reply_decode(src, bytes, &r)) {
        if (sophia_sf_decode(src, bytes, &record))
            return -1;
        /* An ordinary record has no channel. */
        r.channel = l->channel;
        r.sequence = record.header.sequence;
        r.connection_epoch = record.header.epoch;
        if (record.header.kind == SOPHIA_SF_RESOURCE_RELEASED) {
            const struct sophia_sf_resource_released *v = &record.value.resource_released;
            if (r.sequence != sequence || r.connection_epoch != l->connection_epoch ||
                v->grant_connection_epoch != l->connection_epoch ||
                v->grant_content_epoch != l->content_epoch)
                return -1;
            return returned(l, v, out);
        }
        if (record.header.kind != SOPHIA_SF_RESOURCE_STATUS)
            return -1;
        s = &record.value.resource_status;
        if (s->grant_connection_epoch != r.connection_epoch || s->next_ordinal)
            return -1;
        r.content_epoch = s->grant_content_epoch;
        r.number = s->transaction;
        r.resource_id = s->resource_id;
        r.resource_generation = s->resource_generation;
    }
    if (r.sequence != sequence || r.connection_epoch != l->connection_epoch ||
        r.content_epoch != l->content_epoch || r.channel != l->channel)
        return -1;
    for (i = 0; i < l->sources; i++)
        if (l->slots[i].phase != SF_R22_LOAN_FREE && l->slots[i].loan.number == r.number)
            break;
    if (i == l->sources)
        return -1;
    loan = &l->slots[i].loan;
    phase = l->slots[i].phase;
    if (r.resource_id != loan->resource_id || r.resource_generation != loan->resource_generation)
        return -1;
    if (s) {
        int asked = phase == SF_R22_LOAN_REQUESTED;
        if (asked && s->status == ACCEPTED && !s->reason &&
            s->admitted_bytes == loan->row.width * loan->row.height * 4)
            next = SF_R22_LOAN_ACCEPTED;
        else if ((asked || phase == SF_R22_LOAN_OFFERED) && s->status == CANCELLED &&
                 s->reason == REASON_CANCELLED && !s->admitted_bytes)
            next = SF_R22_LOAN_CANCELLED;
        else
            return -1;
    } else if (r.release) {
        if (phase != (r.reason ? SF_R22_LOAN_CANCELLED : SF_R22_LOAN_ACCEPTED))
            return -1;
        next = l->writing == i + 1 ? SF_R22_LOAN_RELEASED : SF_R22_LOAN_FREE;
    } else {
        /* The offer's damage was the whole image, so Session copies all of it. */
        if (phase != SF_R22_LOAN_OFFERED || r.area.x || r.area.y ||
            r.area.width != loan->row.width || r.area.height != loan->row.height)
            return -1;
        next = SF_R22_LOAN_REQUESTED;
    }
    if (r.release)
        spend(l, loan)->live = !r.reason;
    l->slots[i].phase = next;
    *out = (struct sf_r22_loan_result){r.release ? SF_R22_LOAN_SETTLED : SF_R22_LOAN_GOES_ON,
                                       r.release && !r.reason, *loan};
    return 0;
}
