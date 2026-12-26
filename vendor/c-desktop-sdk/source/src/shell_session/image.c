/* The ISB image adapter: discovery through the session's 9P
 * wire, producer attach, journal routing and ImageBegin tickets. */
#include "internal.h"
#include "control.h"
#include "../shell_files/session_internal.h"
#include "../sophia_shell_image.h"
#include "../sophia_shell_frames.h"
#include "../image_producer/internal.h"
#include <poll.h>
#include <unistd.h>

#define SEALED_BIT SOPHIA_SF_CAP_SEALED_IMAGE
#define DMA_BIT SOPHIA_SF_CAP_DMABUF_IMAGE
#define CONTENT_BIT SOPHIA_SF_CAP_CONTENT_SURFACE
#define RING_BIT SOPHIA_SF_CAP_OWNED_RING

enum { STAGE_NEGOTIATING, STAGE_DISCOVERING, STAGE_CONNECTING, STAGE_RUNNING };

int sophia_ss_image_init(struct sophia_ss_image *img, const struct sophia_ss_image_config *c)
{
    if (!img || !c || c->endpoint_dir < 0 || !c->formats ||
        c->formats_capacity < SOPHIA_SS_IMAGE_FORMATS_MIN)
        return SOPHIA_IPR_ARGUMENT;
    memset(img, 0, sizeof(*img));
    img->config = *c;
    img->producer.fd = -1;
    img->ring.memory.fd = -1;
    return SOPHIA_IPR_OK;
}

/* The image bit a mode requires (sealed at r9, owned ring at r10); the
 * other image bits must be absent. */
static uint64_t image_bit(uint16_t revision)
{
    return revision == SOPHIA_SF_REVISION_OWNED_RING || revision == SOPHIA_SFT_REVISION ? RING_BIT : SEALED_BIT;
}

static int image_mask(uint64_t capabilities, uint16_t revision, int dma_buf)
{
    uint64_t image = image_bit(revision) |
                     (dma_buf && revision == SOPHIA_SF_REVISION_OWNED_RING ? DMA_BIT : 0);
    uint64_t want = image | CONTENT_BIT;
    if ((capabilities & SOPHIA_SFT_TERMINAL_ONLY_CAPABILITY) &&
        !(capabilities & SOPHIA_SFT_CAPABILITY))
        return 0;
    if (dma_buf && revision != SOPHIA_SF_REVISION_OWNED_RING)
        return 0;
    return (capabilities & want) == want &&
           !(capabilities & (SEALED_BIT | DMA_BIT | RING_BIT) & ~image);
}

int sophia_ss_image_attach(struct sophia_ss *s, struct sophia_ss_image *img)
{
    const struct sophia_sf_negotiate *o;
    uint16_t revision;
    if (!s || !img || img->session)
        return SOPHIA_IPR_ARGUMENT;
    o = &s->files.offer;
    revision = o->required_capabilities & SOPHIA_SFT_CAPABILITY ? SOPHIA_SFT_REVISION : o->required_capabilities & RING_BIT ? SOPHIA_SF_REVISION_OWNED_RING
                                                   : SOPHIA_SF_REVISION_IMAGE_CHANNEL;
    if (revision == SOPHIA_SFT_REVISION && img->config.ring_slots != 2) return SOPHIA_IPR_ARGUMENT;
    if (o->minimum_revision > revision || o->maximum_revision < revision ||
        !image_mask(o->required_capabilities, revision, img->config.dma_buf))
        return SOPHIA_IPR_ARGUMENT;
    if ((s->state != SOPHIA_SS_NEGOTIATING && s->state != SOPHIA_SS_READY) || s->image)
        return SOPHIA_IPR_BUSY;
    if (s->files.negotiated && (s->files.welcome.selected_revision != revision ||
                                !image_mask(s->files.welcome.capabilities, revision,
                                            img->config.dma_buf)))
        return SOPHIA_IPR_ARGUMENT;
    img->session = s;
    s->image = img;
    s->files.image_mode = 1;
    return SOPHIA_IPR_OK;
}

struct sophia_ip *sophia_ss_image_producer(struct sophia_ss_image *img)
{
    return img && img->started ? &img->producer : NULL;
}

int sophia_ss_image_poll_fd(const struct sophia_ss_image *img)
{
    return img && img->started ? sophia_ip_poll_fd(&img->producer) : -1;
}

short sophia_ss_image_poll_events(const struct sophia_ss_image *img)
{
    short events;
    if (!img || !img->started)
        return 0;
    events = sophia_ip_poll_events(&img->producer);
#if SOPHIA_CONTROL_RING
    events |= ss_control_events(img);
#endif
    if (events && ss_ring_poll_out(img))
        events |= POLLOUT;
    return events;
}

int64_t sophia_ss_image_timeout(const struct sophia_ss_image *img, uint64_t now_ms)
{
    int64_t t;
    if (!img || !img->started)
        return -1;
    t = sophia_ip_timeout(&img->producer, now_ms);
#if SOPHIA_CONTROL_RING
    if (ss_control_pending(img)) {
        int64_t left = img->control.deadline > now_ms ? (int64_t)(img->control.deadline - now_ms) : 0;
        if (t < 0 || left < t)
            t = left;
    }
#endif
    if (ss_ring_active(img)) {
        int64_t ring = ss_ring_timeout(img, now_ms);
        if (ring >= 0 && (t < 0 || ring < t))
            t = ring;
    }
    if ((img->stage == STAGE_DISCOVERING || img->stage == STAGE_CONNECTING) && !img->file) {
        int64_t retry = img->retry_at <= now_ms ? 0
                        : img->retry_at - now_ms > INT64_MAX ? INT64_MAX
                                                            : (int64_t)(img->retry_at - now_ms);
        if (t < 0 || retry < t)
            t = retry;
    }
    return t;
}

/* The session's EAGAIN policy: 4 ms doubling to 256 ms, saturating. */
static void back_off(struct sophia_ss_image *img, uint64_t now)
{
    img->retry_delay = !img->retry_delay ? 4u : img->retry_delay < 256u ? 2u * img->retry_delay
                                                                        : 256u;
    img->retry_at = now > UINT64_MAX - img->retry_delay ? UINT64_MAX : now + img->retry_delay;
}

static int start_producer(struct sophia_ss_image *img, uint64_t now)
{
    const struct sophia_sf_negotiated *w = &img->session->files.welcome;
    struct sophia_ip_config c = img->config.producer;
    c.role = SOPHIA_IC_ROLE_SHELL;
    c.revision = w->selected_revision == SOPHIA_SFT_REVISION ? SOPHIA_SF_REVISION_OWNED_RING : w->selected_revision;
    c.connection_epoch = img->session->files.epoch;
    c.granted_kinds = ((w->capabilities & SEALED_BIT) ? SOPHIA_IC_KIND_BIT_SEALED : 0u) |
                      ((w->capabilities & DMA_BIT) ? SOPHIA_IC_KIND_BIT_DMABUF : 0u) |
                      ((w->capabilities & RING_BIT) ? SOPHIA_IC_KIND_BIT_OWNED_RING : 0u);
    /* At r10 discovery may advertise DMA-BUF to every client while
     * ChannelReady grants it only to some: the producer tolerates the
     * advertised superset, ChannelReady narrows expect to the grant,
     * and config.dma_buf alone selects the DMA lifecycle. A ring-only
     * client granted 4 can therefore never begin a DMA source. */
    if (c.revision == SOPHIA_SF_REVISION_OWNED_RING &&
        (w->capabilities & RING_BIT))
        c.granted_kinds |= SOPHIA_IC_KIND_BIT_DMABUF;
    if (sophia_ip_init(&img->producer, &c, now) != SOPHIA_IPR_OK) {
        /* A configuration that cannot serve this epoch: close as the caller. */
        memset(&img->producer, 0, sizeof(img->producer));
        img->producer.fd = -1;
        img->producer.channel = SOPHIA_IPC_CLOSED;
        img->producer.cause = SOPHIA_IPX_CALLER;
        return 0;
    }
    return 1;
}

static const char *const files[] = {"image-channel", "image-limits", "image-formats"};

static int read_next(struct sophia_ss_image *img)
{
    struct sophia_sf_client *c = &img->session->files;
    void *buf = img->file == 1 ? (void *)img->text
                : img->file == 2 ? (void *)img->limits
                                 : img->config.formats;
    /* Larger caller storage never widens the formats object's budget. */
    size_t cap = img->file == 1 ? sizeof(img->text)
                 : img->file == 2 ? sizeof(img->limits)
                 : img->config.formats_capacity < SOPHIA_IC_MAX_FORMATS_BYTES
                     ? img->config.formats_capacity
                     : SOPHIA_IC_MAX_FORMATS_BYTES;
    return sf_session_file_read(c, files[img->file - 1], buf, cap);
}

/* One set per pass. ENOENT on image-channel alone means absent; on a
 * companion, any terminal read failure or an over-long file fails discovery. */
static void discovery(struct sophia_ss_image *img, uint64_t now)
{
    struct sophia_sf_client *c = &img->session->files;
    size_t n;
    enum sophia_ip_cause failure = SOPHIA_IPX_NONE;
    int r;
    if (!img->file) {
        /* A status read in flight holds the shared reader: wait for it. */
        if (now < img->retry_at || c->status_pending)
            return;
        img->file = 1;
        img->read_error = 0;
        img->pass++;
        if (read_next(img))
            img->file = 0;
        return;
    }
    r = sf_session_file_result(c, &n, &img->read_error);
    if (r == SOPHIA_9P_BUSY)
        return;
    /* Wire 11 on a discovery file ends the image attempt. A complete
     * set with mismatched generations still retries below. */
    if (r) {
        failure = SOPHIA_IPX_DISCOVERY;
        if (r == SOPHIA_9P_REMOTE && img->file == 1 && img->read_error == SOPHIA_9P_ENOENT)
            failure = SOPHIA_IPX_ABSENT;
    } else {
        if (img->file == 1)
            img->text_used = n;
        else if (img->file == 2)
            img->limits_used = n;
        else
            img->formats_used = n;
        if (img->file < 3) {
            img->file++;
            if (read_next(img)) {
                img->file = 0;
                back_off(img, now);
            }
            return;
        }
    }
    img->file = 0;
    r = sophia_ip_internal_discover(&img->producer, img->text, img->text_used,
                                    img->limits, img->limits_used, img->config.formats,
                                    img->formats_used, failure, img->pass, now);
    if (r == SOPHIA_IPR_OK) {
        img->stage = STAGE_CONNECTING;
        img->retry_delay = 0;
        img->retry_at = now;
    } else if (r == SOPHIA_IPR_AGAIN)
        back_off(img, now);
    else
        img->stage = STAGE_RUNNING;
}

static void connecting(struct sophia_ss_image *img, uint64_t now)
{
    struct sophia_ic_discovery d;
    int fd = -1, r;
    if (now < img->retry_at)
        return;
    if (sophia_ic_discovery_decode(img->text, img->text_used, &d) != SOPHIA_IC_OK) {
        sophia_ip_close(&img->producer);
        img->stage = STAGE_RUNNING;
        return;
    }
    r = sophia_ip_connect(img->config.endpoint_dir, d.endpoint, &fd);
    if (r == SOPHIA_IPR_AGAIN) {
        back_off(img, now);
        return;
    }
    if (r != SOPHIA_IPR_OK || sophia_ip_attach(&img->producer, fd, now) != SOPHIA_IPR_OK) {
        if (fd >= 0)
            close(fd);
        sophia_ip_close(&img->producer);
    }
    img->stage = STAGE_RUNNING;
}

/* Ticket outcomes: an ImageBegin refused or never sent is a definitive
 * pre-admission refusal; one whose fate is unknown loses the journal. */
static void tickets(struct sophia_ss_image *img)
{
    unsigned i;
    for (i = 0; i < SOPHIA_IP_MAX_OFFERS; i++) {
        struct sophia_ss_image_ticket *t = &img->tickets[i];
        enum sophia_ss_outcome outcome;
        if (!t->ticket)
            continue;
        if (sophia_ss_outcome(img->session, t->ticket, &outcome, NULL))
            outcome = SOPHIA_SS_UNAVAILABLE;
        switch (outcome) {
        case SOPHIA_SS_ADMITTED_LOCAL:
        case SOPHIA_SS_IN_FLIGHT:
            continue;
        case SOPHIA_SS_REFUSED:
        case SOPHIA_SS_DROPPED_UNSENT:
            (void)sophia_ip_begin_refused(&img->producer, t->offer, img->producer.last_now);
            break;
        case SOPHIA_SS_SUBMITTED:
            break;
        default:
            img->lost = 1;
            break;
        }
        t->ticket = t->offer = 0;
    }
}

void ss_image_drive(struct sophia_ss *s, uint64_t now)
{
    struct sophia_ss_image *img = s->image;
    if (!img)
        return;
    if (!img->started) {
        if (!s->files.negotiated || now < img->producer.last_now)
            return;
        img->started = 1;
        img->stage = start_producer(img, now) ? STAGE_DISCOVERING : STAGE_RUNNING;
    }
    if (now < img->producer.last_now)
        return;
    tickets(img);
    if (img->stage == STAGE_DISCOVERING) {
        if (sophia_ip_channel(&img->producer) != SOPHIA_IPC_IDLE)
            img->stage = STAGE_RUNNING;
        else if (!ss_final(s))
            discovery(img, now);
    }
    if (img->stage == STAGE_CONNECTING) {
        if (sophia_ip_channel(&img->producer) != SOPHIA_IPC_DISCOVERED)
            img->stage = STAGE_RUNNING;
        else
            connecting(img, now);
    }
    if (ss_ring_active(img) && img->stage == STAGE_RUNNING && !ss_final(s))
        ss_ring_drive(img, now);
    if ((ss_final(s) || img->lost) && img->started) {
#if SOPHIA_CONTROL_RING
        ss_control_close(img);
#endif
        sophia_ip_journal_lost(&img->producer);
        if (ss_ring_active(img))
            ss_ring_lost(img);
    }
}

/* Image events at the head of the journal: decode and route, then the
 * session consumes them. A contradiction closes the channel, not the 9P
 * session; the producer keeps custody. */
int ss_image_event(struct sophia_ss *s, const struct sophia_sf_record *e)
{
    struct sophia_ss_image *img = s->image;
    struct sophia_ic_record v;
    if (!img || !sf_session_image_kind(e->header.kind))
        return 0;
    if (e->header.kind == SOPHIA_SS_RING_EVENT) {
        /* In DMA mode no ring exists to route to; the record is still
         * consumed as an image record, never reinterpreted. */
        if (img->started && ss_ring_active(img))
            ss_ring_event(img, s->files.event_bytes, (size_t)sf_get(s->files.event_bytes, 4));
        return 1;
    }
    if (img->started && sophia_ic_record_decode(s->files.event_bytes,
                                                (size_t)sf_get(s->files.event_bytes, 4),
                                                &v) == SOPHIA_IC_OK)
        (void)sophia_ip_record(&img->producer, &v, s->now_ms);
    return 1;
}

/* ResourceStatus for a live image offer is the producer's too; the
 * application still receives it. Status 1 (admitted) is not final. */
void ss_image_status(struct sophia_ss *s)
{
    struct sophia_ss_image *img = s->image;
    const struct sophia_sf_record *e;
    const struct sophia_sf_resource_status *v;
    struct sophia_ip_offer_info info;
    enum sophia_ip_status status;
    if (!img || !img->started || sophia_sf_client_event(&s->files, &e) ||
        e->header.sequence <= img->status_seen)
        return;
    img->status_seen = e->header.sequence;
    if (e->header.kind == SOPHIA_SFT_OUTCOME) { ss_ring_frame_outcome(img, e); return; }
    if (e->header.kind == SOPHIA_SFT_REFUSED) { ss_ring_frame_refused(img, e); return; }
    if (e->header.kind != SOPHIA_SF_RESOURCE_STATUS) return;
    /* Ring slots claim their own statuses. A DMA-BUF producer offer in
     * the same mixed connection is not a ring slot: its status belongs
     * to the producer, never to the RingProducer. */
    if (ss_ring_active(img) && ss_ring_status(img, e))
        return;
    v = &e->value.resource_status;
    if (v->status < 2 || v->status > 4 ||
        sophia_ip_offer(&img->producer, v->transaction, &info) != SOPHIA_IPR_OK ||
        info.resource_id != v->resource_id || info.resource_generation != v->resource_generation)
        return;
    status = v->status == 2 ? SOPHIA_IPS_ACCEPTED
             : v->status == 3 ? SOPHIA_IPS_REJECTED
                              : SOPHIA_IPS_CANCELLED;
    (void)sophia_ip_resource_status(&img->producer, v->resource_id, v->resource_generation, status,
                                    v->status == 3 && v->reason == 13, s->now_ms);
}

int sophia_ss_image_dispatch(struct sophia_ss_image *img, short revents, uint64_t now_ms)
{
    int r;
    if (!img || !img->session)
        return -(int)SOPHIA_IPR_ARGUMENT;
    if (!img->started)
        return 0;
#if SOPHIA_CONTROL_RING
    if (ss_control_side(img, &revents, now_ms)) {
        sophia_ss_close(img->session);
        return -(int)SOPHIA_IPR_CLOSED;
    }
#endif
    r = sophia_ip_dispatch(&img->producer, revents, now_ms);
    if (r >= 0)
        ss_image_drive(img->session, now_ms);
#if SOPHIA_CONTROL_RING
    if (r >= 0 && ss_control_pending(img) && ss_control_drive(img, now_ms)) {
        sophia_ss_close(img->session);
        return -(int)SOPHIA_IPR_CLOSED;
    }
#endif
    return r;
}

int sophia_ss_image_begin(struct sophia_ss_image *img, struct sophia_ic_metadata *metadata,
                          int source_fd, uint64_t now_ms, uint64_t *offer, uint64_t *ticket)
{
    struct sophia_ss *s;
    struct sophia_ic_record record;
    uint8_t bytes[SOPHIA_SS_IMAGE_BEGIN_BYTES];
    uint8_t body[SOPHIA_IC_METADATA_BYTES];
    size_t n;
    unsigned i, free_ticket = SOPHIA_IP_MAX_OFFERS;
    int r;
    if (!img || !img->session || !metadata || !offer || !ticket || source_fd < 0)
        return SOPHIA_IPR_ARGUMENT;
    s = img->session;
    if (!img->started || ss_final(s))
        return SOPHIA_IPR_CLOSED;
    /* r10 withdraws the sealed source: no fallback beside the ring. */
    if (ss_ring_mode(img))
        return SOPHIA_IPR_REFUSED;
    if (s->state != SOPHIA_SS_READY)
        return SOPHIA_IPR_AGAIN;
    for (i = 0; i < SOPHIA_IP_MAX_OFFERS; i++)
        if (!img->tickets[i].ticket) {
            free_ticket = i;
            break;
        }
    /* Room first: once the producer owns the fd, admission cannot fail. */
    if (free_ticket == SOPHIA_IP_MAX_OFFERS || !ss_room(s, SOPHIA_SS_IMAGE_BEGIN_BYTES))
        return SOPHIA_IPR_BUSY;
    r = sophia_ip_begin(&img->producer, metadata, source_fd, now_ms, body, offer);
    if (r != SOPHIA_IPR_OK)
        return r;
    memset(&record, 0, sizeof(record));
    record.header.kind = SOPHIA_IC_IMAGE_BEGIN;
    record.header.epoch = s->files.epoch;
    record.header.submission = 1;
    record.value.image = *metadata;
    if (sophia_ic_record_encode(bytes, sizeof(bytes), &record, &n) != SOPHIA_IC_OK ||
        n != sizeof(bytes) || memcmp(bytes + 32, body, sizeof(body)) ||
        ss_admit_encoded(s, bytes, n, ticket)) {
        /* Unreachable after the checks above; keep custody honest anyway. */
        (void)sophia_ip_begin_refused(&img->producer, *offer, now_ms);
        return SOPHIA_IPR_REFUSED;
    }
    img->tickets[free_ticket].ticket = *ticket;
    img->tickets[free_ticket].offer = *offer;
    (void)ss_pump(s, 0);
    return SOPHIA_IPR_OK;
}

/* The published formats object the adapter retained at discovery must
 * carry one exact row for this source: same output, fourcc and
 * modifier, opaque, and dimensions inside the row bounds. Anything
 * else is refused before the producer takes the fd. */
static int dma_format_row(const struct sophia_ss_image *img,
                          const struct sophia_ic_metadata *m)
{
    struct sophia_ic_record record;
    uint32_t i;
    if (!img->formats_used ||
        sophia_ic_record_decode(img->config.formats, img->formats_used, &record) !=
            SOPHIA_IC_OK ||
        record.header.kind != SOPHIA_IC_IMAGE_FORMATS)
        return 0;
    for (i = 0; i < record.value.formats.row_count; i++) {
        struct sophia_ic_format_row row;
        if (sophia_ic_format_row_at(&record.value.formats, i, &row) != SOPHIA_IC_OK)
            return 0;
        if (row.output == m->output && row.fourcc == m->source_format &&
            row.modifier == m->modifier && row.flags == SOPHIA_IC_FORMAT_OPAQUE &&
            m->width <= row.max_width && m->height <= row.max_height)
            return 1;
    }
    return 0;
}

int sophia_ss_image_begin_dma_buf(struct sophia_ss_image *img, struct sophia_ic_metadata *metadata,
                                  const struct sophia_ic_plane *plane, int source_fd, int take_fd,
                                  uint64_t now_ms, uint64_t *offer, uint64_t *ticket)
{
    struct sophia_ss *s;
    struct sophia_ic_record record;
    uint8_t bytes[SOPHIA_SS_IMAGE_BEGIN_BYTES];
    uint8_t body[SOPHIA_IC_METADATA_BYTES];
    size_t n;
    unsigned i, free_ticket = SOPHIA_IP_MAX_OFFERS;
    int r;
    if (!img || !img->session || !metadata || !plane || !offer || !ticket || source_fd < 0)
        return SOPHIA_IPR_ARGUMENT;
    s = img->session;
    if (!img->started || ss_final(s))
        return SOPHIA_IPR_CLOSED;
    /* DMA-BUF exists only as the r10 opt-in; it selects the DMA
     * producer lifecycle instead of the ring on this connection. */
    if (!sf_session_image_r10(&s->files) || !img->config.dma_buf)
        return SOPHIA_IPR_REFUSED;
    if (s->state != SOPHIA_SS_READY)
        return SOPHIA_IPR_AGAIN;
    for (i = 0; i < SOPHIA_IP_MAX_OFFERS; i++)
        if (!img->tickets[i].ticket) {
            free_ticket = i;
            break;
        }
    /* Room first: once the producer owns the fd, admission cannot fail. */
    if (free_ticket == SOPHIA_IP_MAX_OFFERS || !ss_room(s, SOPHIA_SS_IMAGE_BEGIN_BYTES))
        return SOPHIA_IPR_BUSY;
    if (!dma_format_row(img, metadata))
        return SOPHIA_IPR_REFUSED;
    r = sophia_ip_begin_dma_buf(&img->producer, metadata, plane, source_fd, take_fd, now_ms,
                                body, offer);
    if (r != SOPHIA_IPR_OK)
        return r;
    memset(&record, 0, sizeof(record));
    record.header.kind = SOPHIA_IC_IMAGE_BEGIN;
    record.header.epoch = s->files.epoch;
    record.header.submission = 1;
    record.value.image = *metadata;
    if (sophia_ic_record_encode(bytes, sizeof(bytes), &record, &n) != SOPHIA_IC_OK ||
        n != sizeof(bytes) || memcmp(bytes + 32, body, sizeof(body)) ||
        ss_admit_encoded(s, bytes, n, ticket)) {
        /* Unreachable after the checks above; keep custody honest anyway. */
        (void)sophia_ip_begin_refused(&img->producer, *offer, now_ms);
        return SOPHIA_IPR_REFUSED;
    }
    img->tickets[free_ticket].ticket = *ticket;
    img->tickets[free_ticket].offer = *offer;
    (void)ss_pump(s, 0);
    return SOPHIA_IPR_OK;
}

int sophia_ss_image_cancel(struct sophia_ss_image *img, uint64_t offer, uint64_t now_ms,
                           uint64_t *ticket)
{
    struct sophia_ss *s;
    struct sophia_ip_slot *slot;
    struct sophia_sf_record record;
    uint8_t bytes[SOPHIA_SS_IMAGE_BEGIN_BYTES];
    size_t n;
    int r;
    if (!img || !img->session || !ticket)
        return SOPHIA_IPR_ARGUMENT;
    s = img->session;
    if (!img->started || ss_final(s))
        return SOPHIA_IPR_CLOSED;
    if (s->state != SOPHIA_SS_READY)
        return SOPHIA_IPR_AGAIN;
    slot = ip_slot(&img->producer, offer);
    if (!slot)
        return SOPHIA_IPR_ARGUMENT;
    memset(&record, 0, sizeof(record));
    record.header.kind = SOPHIA_SF_RESOURCE_CANCEL;
    record.header.epoch = s->files.epoch;
    record.header.submission = 1;
    record.value.resource_cancel.transaction = offer;
    record.value.resource_cancel.grant_connection_epoch = s->files.epoch;
    record.value.resource_cancel.grant_content_epoch = slot->metadata.admission_epoch;
    record.value.resource_cancel.resource_id = slot->metadata.resource_id;
    record.value.resource_cancel.resource_generation = slot->metadata.resource_generation;
    if (sophia_sf_encode(bytes, sizeof(bytes), &record, &n))
        return SOPHIA_IPR_REFUSED;
    /* Room first: once the producer marks the offer, the cancel must queue. */
    if (!ss_room(s, n))
        return SOPHIA_IPR_BUSY;
    r = sophia_ip_cancel(&img->producer, offer, now_ms);
    if (r != SOPHIA_IPR_OK)
        return r;
    if (ss_admit_encoded(s, bytes, n, ticket))
        return SOPHIA_IPR_REFUSED; /* unreachable after the room check */
    (void)ss_pump(s, 0);
    return SOPHIA_IPR_OK;
}
