#include "session_internal.h"
#include "../shell_session/control.h"

/* Capability bits that only the pull profiles use. */
#define SOPHIA_PANEL_BITS (UINT64_C(3) << 28)
static const char *const names[] = {"events", "transaction", "submit", "ack"};
int sophia_sf_client_init(struct sophia_sf_client *c, struct sophia_9p_client *wire,
                          struct sophia_sf_negotiate offer)
{
    return sophia_sf_client_init_profile(c, wire, offer, SOPHIA_SF_BAR, NULL, 0);
}
int sophia_sf_client_init_profile(struct sophia_sf_client *c, struct sophia_9p_client *wire,
                                  struct sophia_sf_negotiate offer, enum sophia_sf_profile profile,
                                  void *storage, size_t capacity)
{
    const struct sophia_sf_buffers buffers = {storage, capacity, NULL, 0};
    return sophia_sf_client_init_buffers(c, wire, offer, profile, &buffers);
}
static int disjoint(const void *left, size_t n, const void *right, size_t m)
{
    uintptr_t a = (uintptr_t)left, b = (uintptr_t)right;
    return !n || !m ||
           (a <= UINTPTR_MAX - n && b <= UINTPTR_MAX - m && (a + n <= b || b + m <= a));
}
static int external_buffer(const struct sophia_sf_client *c, const struct sophia_9p_client *wire,
                           const void *p, size_t n, size_t minimum)
{
    return ((!p) == (!n)) &&
           (!p || (n >= minimum && n <= SOPHIA_SF_MAX_RECORD &&
                   disjoint(p, n, c, sizeof(*c)) && disjoint(p, n, wire, sizeof(*wire)) &&
                   disjoint(p, n, wire->storage,
                            sophia_9p_storage_bytes(wire->offered, wire->capacity))));
}
int sf_session_attached_wire(const struct sophia_9p_client *wire, uint32_t root, uint16_t fids)
{
    size_t i;
    if (!wire || wire->terminal || wire->phase != 2 || wire->capacity < 8 ||
        wire->capacity > SOPHIA_9P_REQUESTS || wire->fid_limit < fids ||
        wire->fid_count != 1 || wire->fids[0] != root || root == SOPHIA_9P_NOFID ||
        wire->rx_used || !wire->storage ||
        !sophia_9p_storage_bytes(wire->offered, wire->capacity))
        return 0;
    for (i = 0; i < 2u * wire->capacity; ++i)
        if (wire->slots[i].state) return 0;
    return 1;
}
static int initialize(struct sophia_sf_client *c, struct sophia_9p_client *wire,
                                  struct sophia_sf_negotiate offer, enum sophia_sf_profile profile,
                                  const struct sophia_sf_buffers *buffers, int attached, uint32_t root)
{
    const struct sophia_sf_buffers v = buffers ? *buffers : (struct sophia_sf_buffers){0};
    if (!c || !wire || (attached ? !sf_session_attached_wire(wire, root, 8) : wire->phase != 0) || !offer.minimum_revision ||
        offer.minimum_revision > offer.maximum_revision || wire->capacity < 8 ||
        profile < SOPHIA_SF_BAR || profile > SOPHIA_SF_EDGE ||
        !external_buffer(c, wire, v.objects, v.object_capacity, 296) ||
        !external_buffer(c, wire, v.transaction, v.transaction_capacity, 8192) ||
        !disjoint(v.objects, v.object_capacity, v.transaction, v.transaction_capacity) ||
        !disjoint(c, sizeof(*c), wire, sizeof(*wire)) ||
        !disjoint(c, sizeof(*c), wire->storage, sophia_9p_storage_bytes(wire->offered, wire->capacity)))
        return SOPHIA_9P_ARGUMENT;
    if (profile == SOPHIA_SF_DESCRIPTOR && !sf_descriptor_offer(&offer))
        return SOPHIA_9P_ARGUMENT;
    /* The edge mask belongs to the edge profile alone. */
    if (profile != SOPHIA_SF_EDGE && offer.required_capabilities == SOPHIA_SF_EDGE_CAPABILITIES)
        return SOPHIA_9P_ARGUMENT;
    if (profile == SOPHIA_SF_EDGE &&
        (offer.minimum_revision != SOPHIA_SF_REVISION_OWNED_RING ||
         offer.maximum_revision != SOPHIA_SF_REVISION_OWNED_RING ||
         offer.required_capabilities != SOPHIA_SF_EDGE_CAPABILITIES))
        return SOPHIA_9P_ARGUMENT;
    /* A bar at revision 19 is the authenticated panel profile and nothing else. */
#ifdef SOPHIA_TARGET_POINTER
    /* The trial runs against a scripted host, so on any platform. */
    if (profile == SOPHIA_SF_BAR && sf_r20_pointer_offer(&offer)) {
        if (!attached)
            return SOPHIA_9P_ARGUMENT;
    } else
#endif
#ifdef SOPHIA_OUTPUT_BAR
    if (profile == SOPHIA_SF_BAR && sf_r22_bar_offer(&offer)) {
        if (!attached || (v.objects && v.object_capacity < 1024))
            return SOPHIA_9P_ARGUMENT;
    } else
#endif
    if (profile == SOPHIA_SF_BAR &&
        (offer.minimum_revision == 19 || (offer.required_capabilities & SOPHIA_PANEL_BITS))) {
#if defined(__linux__) && defined(__x86_64__)
        if (!attached || offer.minimum_revision != 19 || offer.maximum_revision != 19 ||
            offer.required_capabilities != SOPHIA_PANEL_REQUIRED)
#endif
            return SOPHIA_9P_ARGUMENT;
    }
    if (profile == SOPHIA_SF_LAUNCHER || profile == SOPHIA_SF_DOCK) {
        unsigned revision = profile == SOPHIA_SF_LAUNCHER ? 7 : 8;
        uint64_t mask = profile == SOPHIA_SF_LAUNCHER ? 0x9a0 : 0x11a2;
#if defined(__linux__) && defined(__x86_64__)
        if (profile == SOPHIA_SF_LAUNCHER && attached &&
            offer.required_capabilities == SOPHIA_LAUNCHER_CAPABILITIES) {
            if (offer.minimum_revision != 19 || offer.maximum_revision != 19)
                return SOPHIA_9P_ARGUMENT;
            revision = 19;
            mask = SOPHIA_LAUNCHER_CAPABILITIES;
        }
#endif
        /* Image profiles: r9 sealed or r10 owned ring, never both. */
        if (offer.required_capabilities & SOPHIA_SF_CAP_SEALED_IMAGE) {
            revision = 9;
            mask |= SOPHIA_SF_CAP_SEALED_IMAGE;
        } else if (offer.required_capabilities & SOPHIA_SF_CAP_OWNED_RING) {
            revision = offer.required_capabilities & SOPHIA_SFT_CAPABILITY ? 13 : 10;
            mask |= SOPHIA_SF_CAP_OWNED_RING | (offer.required_capabilities &
                (SOPHIA_SFT_CAPABILITY | SOPHIA_SFT_TERMINAL_ONLY_CAPABILITY |
                 SOPHIA_SFT_LEAN_CAPABILITY));
            /* The r10 DMA-BUF opt-in is part of the exact native mask
             * only when the caller requested it. */
            if (offer.required_capabilities & SOPHIA_SF_CAP_DMABUF_IMAGE)
                mask |= SOPHIA_SF_CAP_DMABUF_IMAGE;
        }
        if (offer.minimum_revision > revision || offer.maximum_revision < revision ||
            offer.required_capabilities != mask)
            return SOPHIA_9P_ARGUMENT;
    }
    memset(c, 0, sizeof(*c));
    c->wire = wire;
    c->offer = offer;
    c->profile = profile;
    c->object_storage = v.objects ? v.objects : c->object_bytes;
    c->object_capacity = v.objects ? v.object_capacity : sizeof(c->object_bytes);
    c->tx_storage = v.transaction ? v.transaction : c->tx;
    c->tx_capacity = v.transaction ? v.transaction_capacity : sizeof(c->tx);
    c->next_submission = 1;
    c->object_fid = UINT32_MAX;
    if (attached) {
        c->root = root;
        c->bootstrap = 2; /* Preserve the admitted identity; start at api. */
        return sf_session_drive(c);
    }
    return sf_started(&c->boot_op, sophia_9p_version(wire, &c->boot_op.handle));
}
int sophia_sf_client_init_buffers(struct sophia_sf_client *c, struct sophia_9p_client *wire,
                                  struct sophia_sf_negotiate offer, enum sophia_sf_profile profile,
                                  const struct sophia_sf_buffers *buffers)
{
    return initialize(c, wire, offer, profile, buffers, 0, SOPHIA_9P_NOFID);
}
int sophia_sf_client_init_attached(struct sophia_sf_client *c, struct sophia_9p_client *wire,
                                  uint32_t root, struct sophia_sf_negotiate offer,
                                  enum sophia_sf_profile profile, const struct sophia_sf_buffers *buffers)
{
    return initialize(c, wire, offer, profile, buffers, 1, root);
}
int sophia_sf_client_ready(const struct sophia_sf_client *c)
{
    if (!c || c->terminal || c->refused || !c->negotiated)
        return 0;
    if (c->profile == SOPHIA_SF_DESCRIPTOR)
        return c->bootstrap_custody_consumed && c->welcome_consumed &&
               (!(c->welcome.capabilities & (1u << 7)) || c->have_limits);
    return c->have_limits;
}
const struct sophia_sf_negotiated *sophia_sf_client_welcome(const struct sophia_sf_client *c)
{
    return c && c->negotiated ? &c->welcome : NULL;
}
static int bootstrap_drive(struct sophia_sf_client *c)
{
    int r;
    unsigned index;
    if (c->boot_op.active || c->bootstrap >= 14)
        return 0;
    if (c->bootstrap == 1)
        r = sophia_9p_attach(c->wire, "", "", &c->boot_op.handle, &c->root);
    else if (c->bootstrap == 2) {
        const char *api = "api";
        r = sophia_9p_walk(c->wire, c->root, &api, 1, &c->boot_op.handle, &c->api_fid);
    } else if (c->bootstrap == 3)
        r = sophia_9p_lopen(c->wire, c->api_fid, 0, &c->boot_op.handle);
    else if (c->bootstrap == 4) {
        uint32_t count = 257u - (uint32_t)c->api_used;
        if (c->api_iounit && count > c->api_iounit)
            count = c->api_iounit;
        r = sophia_9p_read(c->wire, c->api_fid, c->api_used, count, &c->boot_op.handle);
    } else if (c->bootstrap == 5)
        r = sophia_9p_clunk(c->wire, c->api_fid, &c->boot_op.handle);
    else {
        index = (c->bootstrap - 6) / 2;
        if (!(c->bootstrap % 2))
            r = sophia_9p_walk(c->wire, c->root, &names[index], 1, &c->boot_op.handle,
                               &c->fids[index]);
        else
            r = sophia_9p_lopen(c->wire, c->fids[index], index == 0 ? 0 : (index == 1 ? 2 : 1),
                                &c->boot_op.handle);
    }
    return sf_started(&c->boot_op, r);
}
static int queue_paired_submit(struct sophia_sf_client *c)
{
    uint8_t b[24];
    size_t cap = c->wire->msize - 23u;
    int r;
    if (!c->negotiated || c->submit_stage != 1 || !c->submit_op.active || c->submit_pair)
        return 0;
    if (c->iounit[1] && cap > c->iounit[1])
        cap = c->iounit[1];
    /* Earlier fragments must have replied before the final fragment is issued. */
    if (c->tx_size - c->tx_offset > cap)
        return 0;
    if (sophia_sf_submit_encode(b, c->epoch, c->next_submission - 1, (uint32_t)c->tx_size))
        return SOPHIA_9P_INVALID;
    r = sophia_9p_write(c->wire, c->fids[2], 0, b, 24, &c->paired_submit_op.handle);
    if (r == SOPHIA_9P_BUSY)
        return 0; /* No request queued; the sequential path remains valid. */
    if (r)
        return r;
    c->paired_submit_op.active = c->submit_pair = c->submit_sent = 1;
    return 0;
}
int sf_session_drive(struct sophia_sf_client *c)
{
    int r = bootstrap_drive(c);
    if (r || c->bootstrap < 14)
        return r;
    if (!c->event_ready && !c->event_op.active) {
        uint32_t count = (uint32_t)(sizeof(c->event_bytes) - c->event_used);
        if (c->iounit[0] && count > c->iounit[0])
            count = c->iounit[0];
        r = sophia_9p_read(c->wire, c->fids[0], c->event_offset, count, &c->event_op.handle);
        r = sf_started(&c->event_op, r);
        if (r)
            return r;
    }
    /* Retain successful reusable writers. Refusals still clunk their assembly.
     * Await the covering ACK before admitting another record on this token. */
    if (c->submit_stage == 4 && c->transaction_mode == 1 && !c->submit_error)
        c->submit_stage = 7;
    if (c->submit_stage == 7 && c->acked_sequence >= c->submitted_sequence)
        c->submit_stage = 0;
    if (c->submit_stage && !c->submit_pair && !c->submit_op.active && !(c->submit_stage == 2 && c->submit_wait)) {
        if (c->submit_stage == 1) {
            size_t n = c->tx_size - c->tx_offset, cap = c->wire->msize - 23u;
            if (c->iounit[1] && cap > c->iounit[1])
                cap = c->iounit[1];
            if (n > cap)
                n = cap;
            r = sophia_9p_write(c->wire, c->fids[1], c->tx_offset, c->tx_storage + c->tx_offset, n,
                                &c->submit_op.handle);
        } else if (c->submit_stage == 2 && c->combined_submit) {
            sf_put(c->tx_storage + 24, c->fold_sequence, 8);
            r = sophia_9p_write(c->wire, c->frame_submit_fid, 0, c->tx_storage, c->tx_size,
                               &c->submit_op.handle);
        } else if (c->submit_stage == 2) {
            uint8_t b[24];
            if (sophia_sf_submit_encode(b, c->epoch, c->next_submission - 1, (uint32_t)c->tx_size))
                return -1;
            r = sophia_9p_write(c->wire, c->fids[2], 0, b, 24, &c->submit_op.handle);
        } else if (c->submit_stage == 4)
            r = sophia_9p_clunk(c->wire, c->fids[1], &c->submit_op.handle);
        else if (c->submit_stage == 5) {
            const char *name = c->transaction_mode == 2 ? "transaction" : "transaction-reuse";
            if (!c->transaction_mode &&
                (!c->negotiated || c->acked_sequence < c->submitted_sequence))
                r = SOPHIA_9P_BUSY;
            else
                r = sophia_9p_walk(c->wire, c->root, &name, 1, &c->submit_op.handle, &c->fids[1]);
        }
        else if (c->submit_stage == 6) {
            /* Clunk cannot release accepted custody. A caller may defer its
             * cumulative ack behind an object fetch or event consumption;
             * keep servicing those lanes without opening a busy transaction. */
            if (c->submitted && c->acked_sequence < c->submitted_sequence)
                r = SOPHIA_9P_BUSY;
            else
                r = sophia_9p_lopen(c->wire, c->fids[1], 2, &c->submit_op.handle);
        }
        else if (c->submit_stage == 8) {
            const char *name = "frame-submit";
            r = sophia_9p_walk(c->wire, c->root, &name, 1, &c->submit_op.handle, &c->frame_submit_fid);
        } else if (c->submit_stage == 9)
            r = sophia_9p_lopen(c->wire, c->frame_submit_fid, 1, &c->submit_op.handle);
        else
            r = SOPHIA_9P_BUSY;
        r = sf_started(&c->submit_op, r);
        if (r)
            return r;
        if (c->submit_stage == 2 && c->submit_op.active)
            c->submit_sent = 1;
    }
    r = queue_paired_submit(c);
    if (r)
        return r;
    r = sf_session_object_drive(c);
    if (r)
        return r;
    r = sf_session_file_drive(c);
    if (r)
        return r;
    if (c->panel && (r = sf_panel_drive(c->panel)) != 0)
        return r;
#ifdef SOPHIA_OUTPUT_BAR
    if (sf_session_output_bar(c) && (r = sf_r22_bar_drive(c)) != 0)
        return r;
#endif
    return sf_session_control_drive(c);
}
/* ESTALE on the events, submit or ack stream is kept distinct from a
 * protocol violation. Object retention never set it. */
static int remote_failure(struct sophia_sf_client *c, uint32_t error, int stream)
{
    c->remote_error = error;
    if (stream && error == 116)
        c->stale = 1;
    return SOPHIA_9P_INVALID;
}
static int submission_reply(struct sophia_sf_client *c, const struct sophia_9p_reply *r)
{
    if (r->type == 7 && c->submit_stage == 8 && r->error == 2) {
        c->frame_submit_mode = 2;
        c->submit_stage = 0;
        return 0;
    }
    if (r->type == 7 && c->submit_stage == 5 && !c->transaction_mode && r->error == 2) {
        c->transaction_mode = 2;
        return 0;
    }
    if (r->type == 7 && c->submit_stage == 2) {
        /* EAGAIN transferred nothing: never re-driven in this service pass. */
        if (r->error == 11) {
            if (c->submitted)
                return SOPHIA_9P_INVALID;
            c->submit_sent = 0;
            c->submit_wait = 1;
            return 0;
        }
        /* The folded ACK is confirmed only by the exact Rwrite; the caller re-covers it. */
        c->fold_sequence = 0;
        /* EALREADY after observed custody is that custody; otherwise fatal. */
        if (r->error == 114 && c->submitted) {
            c->submit_replied = 1;
            c->submit_stage = 4;
            return 0;
        }
        /* Any other valid Rlerror, unknown errno included, is a definitive
         * refusal with no meaning beyond its errno: nothing was journaled,
         * and clunk discards the staging. */
        if (r->error != 114 && r->error != 116 && c->negotiated && !c->submitted) {
            c->submit_sent = 0;
            c->submit_error = r->error;
            c->submit_stage = 4;
            return 0;
        }
    }
    if (r->type == 7)
        return remote_failure(c, r->error, 1);
    if (c->submit_stage == 8) {
        if (r->type != 111 || r->count != 1) return SOPHIA_9P_INVALID;
        c->submit_stage = 9;
        return 0;
    }
    if (c->submit_stage == 9) {
        if (r->type != 13) return SOPHIA_9P_INVALID;
        c->frame_submit_iounit = r->iounit;
        c->frame_submit_mode = 1;
        c->submit_stage = 0;
        return 0;
    }
    if (c->submit_stage >= 4) {
        if (c->submit_stage == 5 && r->count != 1)
            return SOPHIA_9P_INVALID;
        if (c->submit_stage == 6) {
            c->iounit[1] = r->iounit;
            if (!c->transaction_mode)
                c->transaction_mode = 1;
        }
        if (c->submit_stage == 6 && c->transaction_mode == 1 &&
            c->welcome.selected_revision == 13 && !c->frame_submit_mode)
            c->submit_stage = 8;
        else
            c->submit_stage = c->submit_stage == 6 ? 0 : (uint8_t)(c->submit_stage + 1);
        return 0;
    }
    if (r->type != 119 || !r->count)
        return SOPHIA_9P_INVALID;
    if (c->submit_stage == 1) {
        c->tx_offset += r->count;
        if (c->tx_offset == c->tx_size)
            c->submit_stage = 2;
    } else {
        if (r->count != (c->combined_submit ? c->tx_size : 24u))
            return SOPHIA_9P_INVALID;
        c->submit_replied = 1;
        if (c->combined_submit && sf_session_lean(c)) {
            /* Lean: the exact Rwrite is custody and confirms the header word. */
            if (c->fold_sequence > c->acked_sequence)
                c->acked_sequence = c->fold_sequence;
            c->fold_sequence = 0;
            c->submitted = 1;
        }
        c->submit_stage = c->submitted ? 4 : 3;
    }
    return 0;
}
/* Defer reconciliation until the reply batch is drained so a pending events
 * read can establish custody even after a contradictory record reply. */
static int finish_paired_submit(struct sophia_sf_client *c)
{
    struct sophia_9p_reply reply = {0};
    if (!c->submit_pair || !c->pair_record_done || !c->pair_submit_done)
        return 0;
    reply.type = c->pair_reply_type;
    reply.count = c->pair_reply_count;
    reply.error = c->pair_reply_error;
    c->submit_pair = 0;
    if (!c->pair_record_ok) {
        c->pair_failed = 1;
        if (reply.type == 119 && reply.count == 24)
            c->submitted = 1; /* Known acceptance must never be replayed. */
        if (reply.type == 7 && reply.error != 114) {
            c->submit_sent = 0;
            c->submit_stage = 1; /* Failed record, not a retryable submit. */
        } else
            c->submit_stage = 2; /* Unknown unless custody was observed. */
        if (c->pair_record_type == 7)
            return remote_failure(c, c->pair_record_error, 1);
        return SOPHIA_9P_INVALID;
    }
    c->tx_offset = c->tx_size;
    c->submit_stage = 2;
    return submission_reply(c, &reply);
}
static int receive(struct sophia_sf_client *c, const struct sophia_9p_reply *r)
{
#if SOPHIA_CONTROL_RING
    if (c->control_image && c->control_image->control.request.serial == r->handle.serial)
        return ss_control_reply(c->control_image, r);
#endif
    if (sf_same(&c->boot_op, r->handle)) {
        c->boot_op.active = 0;
        if (r->type == 7)
            return remote_failure(c, r->error, 0);
        if (r->type == 111 && r->count != 1)
            return SOPHIA_9P_INVALID;
        if (c->bootstrap == 4) {
            if (r->count > 256u - c->api_used)
                return SOPHIA_9P_INVALID;
            if (r->count) {
                memcpy(c->event_bytes + c->api_used, r->data, r->count);
                c->api_used += r->count;
                return 0;
            }
            if (sf_api_epoch(c->event_bytes, c->api_used, &c->epoch) ||
                sf_api_profile(c->event_bytes, c->api_used, c->profile))
                return SOPHIA_9P_INVALID;
        }
        if (r->type == 13 && c->bootstrap == 3)
            c->api_iounit = r->iounit;
        else if (r->type == 13) {
            unsigned index = (c->bootstrap - 6) / 2;
            if (r->iounit && ((index == 2 && r->iounit < 24) || (index == 3 && r->iounit < 16)))
                return SOPHIA_9P_INVALID;
            c->iounit[index] = r->iounit;
        }
        c->bootstrap++;
        if (c->bootstrap == 14) {
            struct sophia_sf_record record = {0};
            record.header.kind = SOPHIA_SF_NEGOTIATE;
            record.value.negotiate = c->offer;
            return sf_session_queue(c, &record);
        }
        return 0;
    }
    if (sf_same(&c->submit_op, r->handle)) {
        c->submit_op.active = 0;
        if (c->submit_pair) {
            c->pair_record_done = 1;
            c->pair_record_type = r->type;
            c->pair_record_error = r->error;
            c->pair_record_ok = r->type == 119 && r->count == c->tx_size - c->tx_offset;
            return 0;
        }
        if (c->submit_stage == 2 && r->type == 119 && r->count == (c->combined_submit ? c->tx_size : 24u))
            c->submit_accepted = 1;
        return submission_reply(c, r);
    }
    if (sf_same(&c->paired_submit_op, r->handle)) {
        c->paired_submit_op.active = 0;
        c->pair_submit_done = 1;
        c->pair_reply_type = r->type;
        c->pair_reply_count = r->count;
        c->pair_reply_error = r->error;
        if (r->type == 119 && r->count == 24)
            c->submit_accepted = 1;
        return 0;
    }
    if (sf_same(&c->event_op, r->handle)) {
        c->event_op.active = 0;
        if (r->type == 7)
            return remote_failure(c, r->error, 1);
        if (r->type != 117 || !r->count || r->count > sizeof(c->event_bytes) - c->event_used ||
            r->count > UINT64_MAX - c->event_offset)
            return SOPHIA_9P_INVALID;
        memcpy(c->event_bytes + c->event_used, r->data, r->count);
        c->event_used += r->count;
        c->event_offset += r->count;
        return sf_session_event_parse(c);
    }
    if (sf_same(&c->ack_op, r->handle)) {
        c->ack_op.active = 0;
        if (r->type == 7)
            return remote_failure(c, r->error, 1);
        if (r->type != 119 || r->count != 16)
            return SOPHIA_9P_INVALID;
        c->acked_sequence = c->ack_pending;
        return 0;
    }
    if (sf_same(&c->object_op, r->handle)) {
        c->object_op.active = 0;
        return sf_session_object_reply(c, r);
    }
    if (sf_same(&c->file_op, r->handle)) {
        int status;
        c->file_op.active = 0;
        status = sf_session_file_reply(c, r);
        return status || !c->status_pending ? status : sf_session_status_finish(c);
    }
    if (sf_same(&c->ctl_op, r->handle)) {
        c->ctl_op.active = 0;
        return sf_session_control_reply(c, r);
    }
#ifdef SOPHIA_OUTPUT_BAR
    if (sf_same(&c->r22.pull_op, r->handle)) {
        c->r22.pull_op.active = 0;
        return sf_r22_bar_reply(c, r);
    }
    if (c->r22.pixels && sf_r22_pixels_owns(c->r22.pixels, r->handle))
        return sf_r22_pixels_reply(c->r22.pixels, r);
#endif
    return sf_panel_reply(c->panel, r);
}
int sophia_sf_client_service(struct sophia_sf_client *c, size_t budget)
{
    struct sophia_9p_reply reply;
    int r;
    unsigned i;
    if (!c)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    r = sf_session_drive(c);
    if (r)
        return c->terminal = r;
    r = sophia_9p_service(c->wire, budget);
    if (r)
        return c->terminal = r;
    for (i = 0; i < 64; i++) {
        r = sophia_9p_peek(c->wire, &reply);
        if (r == SOPHIA_9P_AGAIN)
            break;
        if (r)
            return c->terminal = r;
        r = receive(c, &reply);
        if (r)
            return c->terminal = r;
        r = sophia_9p_consume(c->wire, reply.handle);
        if (r)
            return c->terminal = r;
    }
    r = finish_paired_submit(c);
    if (r)
        return c->terminal = r;
    r = sf_session_drive(c);
    if (r)
        c->terminal = r;
    return r;
}
static void submission_arm(struct sophia_sf_client *c, size_t n)
{
    c->next_submission++;
    c->tx_size = n;
    c->tx_offset = 0;
    c->combined_submit = c->frame_submit_mode == 1 && c->transaction_mode == 1 &&
        sf_get(c->tx_storage + 6, 2) == SOPHIA_SFT_COMMIT && n <= c->wire->msize - 23u &&
        (!c->frame_submit_iounit || n <= c->frame_submit_iounit);
    c->submit_stage = c->combined_submit ? 2 : 1;
    c->fold_sequence = 0;
    if (c->combined_submit && sf_session_lean(c) && !c->ack_op.active) {
        uint64_t bound = c->fold_limit && c->fold_limit < c->consumed_sequence ? c->fold_limit
                                                                               : c->consumed_sequence;
        if (bound > c->acked_sequence)
            c->fold_sequence = bound;
    }
    c->submitted = c->submit_replied = 0;
    c->submitted_sequence = 0;
    c->submit_wait = c->submit_sent = 0;
    c->submit_error = 0;
    c->submit_pair = c->pair_record_done = c->pair_record_ok = 0;
    c->pair_submit_done = c->pair_failed = 0;
    c->pair_reply_type = 0;
    c->pair_reply_count = c->pair_reply_error = 0;
    c->pair_record_type = c->submit_accepted = 0;
    c->pair_record_error = 0;
}
int sf_session_queue(struct sophia_sf_client *c, const struct sophia_sf_record *value)
{
    struct sophia_sf_record r;
    size_t n;
    int status;
    if (c->submit_stage)
        return SOPHIA_9P_BUSY;
    if (c->next_submission == UINT64_MAX || value->header.kind < 256)
        return SOPHIA_9P_ARGUMENT;
    r = *value;
    r.header.epoch = c->epoch;
    r.header.submission = c->next_submission;
    r.header.sequence = 0;
    status = sophia_sf_encode_revision(c->tx_storage, c->tx_capacity,
                                       c->negotiated ? sf_submission_revision(c) : 8, &r, &n);
    if (!status && r.header.kind >= SOPHIA_SFT_OPEN && r.header.kind <= SOPHIA_SFT_COMMIT &&
        (!c->have_limits || n > c->limits.max_candidate_bytes)) return SOPHIA_9P_ARGUMENT;
    if (status)
        return status;
    submission_arm(c, n);
    return 0;
}
int sophia_sf_client_submit(struct sophia_sf_client *c, const struct sophia_sf_record *r)
{
    if (!c || !r || r->header.kind == SOPHIA_SF_NEGOTIATE)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (!sophia_sf_client_ready(c))
        return SOPHIA_9P_BUSY;
    if (!sf_session_candidate_allowed(c, r->header.kind))
        return SOPHIA_9P_ARGUMENT;
    return sf_session_queue(c, r);
}
int sophia_sf_client_submit_bytes(struct sophia_sf_client *c, const void *record, size_t bytes)
{
    const uint8_t *b = record;
    struct sophia_sf_record value;
    uint64_t kind;
    if (!c || !b || bytes < SOPHIA_SF_HEADER_BYTES || bytes > c->tx_capacity)
        return SOPHIA_9P_ARGUMENT;
    kind = sf_get(b + 6, 2);
    if (sf_get(b, 4) != bytes || sf_get(b + 4, 2) != 1 || kind <= SOPHIA_SF_NEGOTIATE ||
        sf_get(b + 16, 8) || sf_get(b + 24, 8))
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (!sophia_sf_client_ready(c) || c->submit_stage)
        return SOPHIA_9P_BUSY;
    if (sf_get(b + 8, 8) != c->epoch || c->next_submission == UINT64_MAX)
        return SOPHIA_9P_ARGUMENT;
    if (kind == SOPHIA_SF_KIND_IMAGE_BEGIN) {
        /* Sealed ingress at r9; at r10 only the DMA-BUF opt-in beside
         * the owned ring still submits ImageBegin. */
        if (!sf_session_image_r9(c) &&
            !(sf_session_image_r10(c) &&
              (c->welcome.capabilities & SOPHIA_SF_CAP_DMABUF_IMAGE)))
            return SOPHIA_9P_ARGUMENT;
#ifdef SOPHIA_OUTPUT_BAR
    } else if (sf_session_output_bar(c)) { /* sf_r22_bar_candidate takes only a request. */
#endif
    } else if (!sf_session_candidate_allowed(c, (uint16_t)kind))
        return SOPHIA_9P_ARGUMENT;
    /* tx is idle scratch until armed; a refused record changes no state. */
    memmove(c->tx_storage, b, bytes);
    sf_put(c->tx_storage + 16, c->next_submission, 8);
    if (kind == SOPHIA_SF_KIND_IMAGE_BEGIN) {
        if (!sf_session_image_begin_valid(c, c->tx_storage, bytes))
            return SOPHIA_9P_INVALID;
#ifdef SOPHIA_TARGET_POINTER
    } else if ((kind == SOPHIA_SFT_COMMIT || kind == SF_R20_POINTER_ACK) && sf_session_pointer(c)) {
        if (sf_r20_session_request(c, c->tx_storage, bytes))
            return SOPHIA_9P_INVALID;
#endif
#ifdef SOPHIA_OUTPUT_BAR
    } else if (sf_session_output_bar(c)) {
        if (sf_r22_bar_candidate(c->tx_storage, bytes))
            return SOPHIA_9P_INVALID;
#endif
    } else if (kind == SOPHIA_SFT_COMMIT && sf_session_panel(c)) {
        struct sophia_sft_record scene; /* May name the bar and its popout. */
        if (sophia_panel_decode(c->welcome.capabilities, c->tx_storage, bytes, &scene))
            return SOPHIA_9P_INVALID;
    } else if (sophia_sf_decode_revision(c->tx_storage, bytes, sf_submission_revision(c), &value))
        return SOPHIA_9P_INVALID;
    if (kind >= SOPHIA_SFT_OPEN && kind <= SOPHIA_SFT_COMMIT &&
        (!c->have_limits || bytes > c->limits.max_candidate_bytes)) return SOPHIA_9P_ARGUMENT;
    submission_arm(c, bytes);
    return 0;
}
int sophia_sf_client_submission(const struct sophia_sf_client *c, uint64_t *id,
                                enum sophia_sf_submission *stage)
{
    if (!c || !id || !stage)
        return SOPHIA_9P_ARGUMENT;
    *id = c->next_submission - 1;
    if (!*id)
        *stage = SOPHIA_SF_SUBMISSION_NONE;
    else if (c->submitted || (c->terminal && c->submit_accepted))
        *stage = SOPHIA_SF_SUBMISSION_CUSTODIED;
    else if (c->submit_error)
        *stage = SOPHIA_SF_SUBMISSION_REFUSED;
    else if (c->submit_pair)
        *stage = SOPHIA_SF_SUBMISSION_ISSUED;
    else if (c->submit_stage == 1 || (c->submit_stage == 2 && !c->submit_sent))
        *stage = SOPHIA_SF_SUBMISSION_STAGED;
    else if (c->submit_stage == 2 || c->submit_stage == 3)
        *stage = SOPHIA_SF_SUBMISSION_ISSUED;
    else
        *stage = SOPHIA_SF_SUBMISSION_NONE;
    return 0;
}
int sophia_sf_client_submit_retry(struct sophia_sf_client *c)
{
    if (!c)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (c->submit_stage != 2 || !c->submit_wait)
        return SOPHIA_9P_ARGUMENT;
    c->submit_wait = 0;
    return 0;
}
int sophia_sf_client_ack_through(struct sophia_sf_client *c, uint64_t sequence)
{
    uint8_t b[16];
    int r;
    if (!c)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (sequence > c->consumed_sequence)
        return SOPHIA_9P_ARGUMENT;
    if (c->ack_op.active || c->fold_sequence)
        return SOPHIA_9P_BUSY;
    if (sequence <= c->acked_sequence)
        return 0;
    if (sophia_sf_ack_encode(b, c->epoch, sequence))
        return SOPHIA_9P_ARGUMENT;
    r = sophia_9p_write(c->wire, c->fids[3], 0, b, 16, &c->ack_op.handle);
    if (!r) {
        c->ack_op.active = 1;
        c->ack_pending = sequence;
    }
    return r;
}
