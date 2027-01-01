#include "session_internal.h"

/* Only a session that owns a pull loan reads SP1 records. For every other
 * one the magic is an impossible record length, which ends it. */
static int pull_profile(const struct sophia_sf_client *c)
{
    return sf_session_panel(c) || sf_session_launcher(c);
}
int sf_session_event_parse(struct sophia_sf_client *c)
{
    size_t n;
    struct sophia_sf_record *r = &c->event;
    int status;
    if (c->event_ready || c->event_used < 4)
        return 0;
    if ((pull_profile(c)
#ifdef SOPHIA_OUTPUT_BAR
         || sf_session_output_bar(c)
#endif
             ) &&
        (!memcmp(c->event_bytes, "SP1Q", 4) || !memcmp(c->event_bytes, "SP1R", 4))) {
        if (c->event_used < 8)
            return 0;
        if (sf_get(c->event_bytes + 4, 4) != 96)
            return SOPHIA_9P_INVALID;
        if (c->event_used < 96)
            return 0;
        if (
#ifdef SOPHIA_OUTPUT_BAR
            sf_session_output_bar(c)
                ? sf_r22_pixels_event(c->r22.pixels, c->event_bytes, 96, c->sequence + 1)
                :
#endif
                sf_panel_control(c->panel, c->event_bytes, c->sequence + 1))
            return SOPHIA_9P_INVALID;
        memset(r, 0, sizeof(*r));
        r->header.kind = SF_PULL_CONTROL;
        r->header.epoch = c->epoch;
        r->header.sequence = ++c->sequence;
        c->event_ready = 1;
        return 0;
    }
    n = (size_t)sf_get(c->event_bytes, 4);
    if (n < 32 || n > sizeof(c->event_bytes))
        return SOPHIA_9P_INVALID;
    if (n > c->event_used)
        return 0;
    /* An inert bit 0 on a content role never grants descriptor disclosure. */
    if (sf_session_event_decode(c, c->event_bytes, n, r) || r->header.sequence <= c->sequence)
        return SOPHIA_9P_INVALID;
#ifdef SOPHIA_TARGET_POINTER
    if (sf_session_pointer(c) && sf_r20_session_follow(c, n))
        return SOPHIA_9P_INVALID;
#endif
#ifdef SOPHIA_OUTPUT_BAR
    /* The journal has no gap, as in the pull profile. */
    if (sf_session_output_bar(c) && (r->header.sequence != c->sequence + 1 ||
                                     sf_r22_bar_heard(c, r)))
        return SOPHIA_9P_INVALID;
#endif
    if (pull_profile(c) && (r->header.sequence != c->sequence + 1 ||
                            sf_panel_event(c->panel, r, c->event_bytes, n)))
        return SOPHIA_9P_INVALID;
    switch (r->header.kind) {
    case SOPHIA_SF_NEGOTIATED: {
        const struct sophia_sf_negotiated *v = &r->value.negotiated;
        if (c->negotiated || c->refused || v->selected_revision < c->offer.minimum_revision ||
            v->selected_revision > c->offer.maximum_revision ||
            (v->capabilities & c->offer.required_capabilities) != c->offer.required_capabilities)
            return SOPHIA_9P_INVALID;
#ifdef SOPHIA_TARGET_POINTER
        /* Exactly what was asked for. Nothing falls back to revision 19. */
        if (c->profile == SOPHIA_SF_BAR && (v->selected_revision == SF_R20_REVISION ||
                                            sf_r20_pointer_offer(&c->offer))) {
            if (!sf_r20_pointer_offer(&c->offer) || sf_r20_reply(&c->offer, v))
                return SOPHIA_9P_INVALID;
        } else
#endif
#ifdef SOPHIA_OUTPUT_BAR
        if (c->profile == SOPHIA_SF_BAR &&
            (v->selected_revision == SF_R22_REVISION || sf_r22_bar_offer(&c->offer))) {
            if (!sf_r22_bar_offer(&c->offer) || sf_r22_reply(&c->offer, v))
                return SOPHIA_9P_INVALID;
        } else
#endif
        if (c->profile == SOPHIA_SF_BAR &&
            (v->selected_revision == 19 || c->offer.required_capabilities == SOPHIA_PANEL_REQUIRED)) {
            if (v->selected_revision != 19 || v->capabilities != SOPHIA_PANEL_WELCOME ||
                c->offer.required_capabilities != SOPHIA_PANEL_REQUIRED || !v->limits_published)
                return SOPHIA_9P_INVALID;
        } else if (!sf_frame_welcome(&c->offer, v)) return SOPHIA_9P_INVALID;
        /* Sealed exists only at r9; owned rings serve r10 and explicit SFT. DMA-BUF
         * is r9 legacy or the r10 opt-in beside the ring. The revision is
         * never inferred. */
        if (c->image_mode &&
            (((v->capabilities & SOPHIA_SF_CAP_SEALED_IMAGE) &&
              v->selected_revision != SOPHIA_SF_REVISION_IMAGE_CHANNEL) ||
             ((v->capabilities & SOPHIA_SF_CAP_DMABUF_IMAGE) &&
              v->selected_revision != SOPHIA_SF_REVISION_IMAGE_CHANNEL &&
              !(v->selected_revision == SOPHIA_SF_REVISION_OWNED_RING &&
                (v->capabilities & SOPHIA_SF_CAP_OWNED_RING))) ||
             ((v->capabilities & SOPHIA_SF_CAP_OWNED_RING) &&
              v->selected_revision != SOPHIA_SF_REVISION_OWNED_RING &&
              v->selected_revision != SOPHIA_SFT_REVISION)))
            return SOPHIA_9P_INVALID;
        if (v->connection_epoch != c->epoch ||
            (c->profile == SOPHIA_SF_DESCRIPTOR && !sf_descriptor_welcome(c, v)))
            return SOPHIA_9P_INVALID;
        if (c->profile == SOPHIA_SF_LAUNCHER || c->profile == SOPHIA_SF_DOCK) {
            unsigned revision = c->offer.required_capabilities & SOPHIA_SFT_CAPABILITY ? 13
                                : c->offer.required_capabilities & SOPHIA_SF_CAP_SEALED_IMAGE ? 9
                                : c->offer.required_capabilities & SOPHIA_SF_CAP_OWNED_RING ? 10
                                : c->profile == SOPHIA_SF_LAUNCHER                        ? 7
                                                                                          : 8;
            if (c->offer.required_capabilities == SOPHIA_LAUNCHER_CAPABILITIES) {
                if (!v->limits_published)
                    return SOPHIA_9P_INVALID;
                revision = 19;
            }
            if (v->selected_revision != revision ||
                v->capabilities != c->offer.required_capabilities)
                return SOPHIA_9P_INVALID;
        }
        if (c->profile == SOPHIA_SF_EDGE &&
            (v->selected_revision != SOPHIA_SF_REVISION_OWNED_RING ||
             v->capabilities != SOPHIA_SF_EDGE_CAPABILITIES || !v->limits_published))
            return SOPHIA_9P_INVALID;
        c->welcome = *v;
        c->negotiated = 1;
        if (v->limits_published) {
            status = sophia_sf_client_object(c, SOPHIA_SF_LIMITS, 0, 0);
            if (status)
                return status;
        }
        break;
    }
    case SOPHIA_SF_REFUSED:
        c->refused = 1;
        break;
    case SOPHIA_SF_SUBMITTED:
        /* Custody cannot follow a definitive refusal of the same submission,
         * and a lean complete commit never has a Submitted. */
        if (!c->submit_stage || c->submitted || c->submit_error ||
            (c->combined_submit && sf_session_lean(c)) ||
            r->value.submitted.submission_id != c->next_submission - 1 ||
            r->value.submitted.candidate_kind != sf_get(c->tx_storage + 6, 2))
            return SOPHIA_9P_INVALID;
        c->submitted = 1;
        c->submitted_sequence = r->header.sequence;
        if (c->submit_replied)
            c->submit_stage = 4;
        break;
    default:
        break;
    }
    c->sequence = r->header.sequence;
    c->event_ready = 1;
    return 0;
}
int sophia_sf_client_event(struct sophia_sf_client *c, const struct sophia_sf_record **out)
{
    if (!c || !out)
        return SOPHIA_9P_ARGUMENT;
    if (!c->event_ready)
        return c->terminal ? c->terminal : SOPHIA_9P_AGAIN;
    *out = &c->event;
    return 0;
}
int sophia_sf_client_event_consume(struct sophia_sf_client *c)
{
    size_t n;
    int r;
    if (!c || !c->event_ready)
        return SOPHIA_9P_ARGUMENT;
    n = (size_t)sf_get(c->event_bytes, 4);
    if (c->event.header.kind == SF_PULL_CONTROL)
        n = 96;
    if (c->event.header.kind == SOPHIA_SF_SUBMITTED &&
        c->event.value.submitted.submission_id == 1)
        c->bootstrap_custody_consumed = 1;
    if (c->event.header.kind == SOPHIA_SF_NEGOTIATED)
        c->welcome_consumed = 1;
    c->consumed_sequence = c->event.header.sequence;
    c->event_used -= n;
    memmove(c->event_bytes, c->event_bytes + n, c->event_used);
    c->event_ready = 0;
    r = sf_session_event_parse(c);
    if (r)
        c->terminal = r;
    return r;
}
int sophia_sf_client_ack(struct sophia_sf_client *c)
{
    uint8_t b[16];
    int r;
    if (!c)
        return SOPHIA_9P_ARGUMENT;
    if (c->terminal)
        return c->terminal;
    if (c->ack_op.active || c->fold_sequence)
        return SOPHIA_9P_BUSY;
    if (c->consumed_sequence == c->acked_sequence)
        return 0;
    if (sophia_sf_ack_encode(b, c->epoch, c->consumed_sequence))
        return SOPHIA_9P_ARGUMENT;
    r = sophia_9p_write(c->wire, c->fids[3], 0, b, 16, &c->ack_op.handle);
    if (!r) {
        c->ack_op.active = 1;
        c->ack_pending = c->consumed_sequence;
    }
    return r;
}
