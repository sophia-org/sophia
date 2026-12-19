/* The opt-in edge provider profile: an exact r10 offer, role=edge in api, an
 * exact welcome, and Limits/Outputs as its only objects. The owned ring path
 * is in owned_ring_session.h. Existing profiles keep their own checks. */
#include "shell_session_peer.h"

#define EDGE SOPHIA_SF_EDGE_CAPABILITIES
#define EDGE_API "sophia-shell-files version=1 role=edge epoch=17 fd_transfer=none\n"

static struct sophia_ss_config edge_config(uint16_t minimum, uint16_t maximum, uint64_t caps)
{
    struct sophia_ss_config c = rig_config;
    c.profile = SOPHIA_SF_EDGE;
    c.offer = (struct sophia_sf_negotiate){minimum, maximum, caps};
    return c;
}

static void offers_are_exact(void)
{
    static const struct sophia_sf_negotiate refused[] = {
        {10, 10, 0},
        {10, 10, EDGE | (UINT64_C(1) << 5)},  /* catalog */
        {10, 10, EDGE | (UINT64_C(1) << 9)},  /* indicators */
        {10, 10, EDGE | (UINT64_C(1) << 11)}, /* native launcher keyboard */
        {10, 10, EDGE | (UINT64_C(1) << 14)}, /* DMA-BUF */
        {10, 10, EDGE | (UINT64_C(1) << 18)}, /* SFT */
        {10, 10, EDGE & ~SOPHIA_SF_CAP_OWNED_RING},
        {10, 10, EDGE & ~(UINT64_C(1) << 1)},
        {10, 10, EDGE & ~(UINT64_C(1) << 8)},
        {11, 13, EDGE},
        {5, 9, EDGE},
        {9, 10, EDGE},
        {10, 13, EDGE},
    };
    struct sophia_ss s;
    struct sophia_ss_config c = rig_config;
    size_t i, bytes = sophia_ss_storage_bytes(c.msize, c.queue_bytes);
    void *storage = malloc(bytes);
    int fd[2];
    assert(storage && !socketpair(AF_UNIX, SOCK_STREAM, 0, fd));
    for (i = 0; i < sizeof(refused) / sizeof(refused[0]); i++) {
        c = edge_config(refused[i].minimum_revision, refused[i].maximum_revision,
                        refused[i].required_capabilities);
        assert(sophia_ss_open_fd(&s, fd[0], &c, storage, bytes) == SOPHIA_9P_ARGUMENT);
    }
    /* No other profile takes the edge mask, at r10 or its own revisions, and
     * no value past edge exists. */
    {
        static const enum sophia_sf_profile others[] = {SOPHIA_SF_BAR, SOPHIA_SF_LAUNCHER,
                                                        SOPHIA_SF_DOCK, SOPHIA_SF_DESCRIPTOR};
        static const uint16_t ranges[][2] = {{10, 10}, {1, 13}, {5, 6}, {8, 8}};
        size_t p, k;
        for (p = 0; p < sizeof(others) / sizeof(others[0]); p++)
            for (k = 0; k < sizeof(ranges) / sizeof(ranges[0]); k++) {
                c = edge_config(ranges[k][0], ranges[k][1], EDGE);
                c.profile = others[p];
                assert(sophia_ss_open_fd(&s, fd[0], &c, storage, bytes) == SOPHIA_9P_ARGUMENT);
            }
    }
    c.profile = (enum sophia_sf_profile)(SOPHIA_SF_EDGE + 1);
    assert(sophia_ss_open_fd(&s, fd[0], &c, storage, bytes) == SOPHIA_9P_ARGUMENT);
    close(fd[0]);
    close(fd[1]);
    free(storage);
}

static void start(struct rig *r, const struct sophia_ss_config *c,
                  struct sophia_sf_negotiated *welcome, const char *api, uint8_t limits)
{
    rig_start(r, c);
    welcome->connection_epoch = PEER_EPOCH;
    welcome->max_descriptors = 16;
    welcome->max_label_bytes = 128;
    welcome->max_pending_activations = 16;
    welcome->limits_published = limits;
    r->p.welcome_override = welcome;
    r->p.api_override = api;
    r->p.revision = welcome->selected_revision;
    rig_settle(r);
}

static void edge_session(void)
{
    struct rig r;
    struct sophia_ss_config c = edge_config(10, 10, EDGE);
    struct sophia_sf_negotiated welcome = {0};
    struct sophia_sf_record request;
    uint64_t ticket;
    welcome.selected_revision = SOPHIA_SF_REVISION_OWNED_RING;
    welcome.capabilities = EDGE;
    start(&r, &c, &welcome, EDGE_API, 1);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && sophia_ss_epoch(&r.s) == PEER_EPOCH);
    assert(sophia_ss_welcome(&r.s)->capabilities == EDGE);
    rig_run(&r, 4);
    rig_ack(&r);
    /* No catalog, indicators or descriptor feeds for this role. */
    assert(sophia_ss_object(&r.s, SOPHIA_SF_CATALOG, 1, 1) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ss_object(&r.s, SOPHIA_SF_INDICATORS, 1, 1) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ss_object(&r.s, SOPHIA_SF_DESCRIPTORS, 1, 1) == SOPHIA_9P_ARGUMENT);
    {
        /* Role-specific records are refused before anything is queued. */
        static const uint16_t refused[] = {
            SOPHIA_SF_NATIVE_ALLOCATION_REQUEST, SOPHIA_SF_NATIVE_CANDIDATE,
            SOPHIA_SF_NATIVE_INPUT_ACK, SOPHIA_SF_NATIVE_ACTIVATE, SOPHIA_SF_CATALOG_CANDIDATE,
            SOPHIA_SF_CATALOG_ACTIVATE, SOPHIA_SF_INDICATOR_ACTIVATE,
            SOPHIA_SF_DESCRIPTOR_CANDIDATE};
        size_t i;
        for (i = 0; i < sizeof(refused) / sizeof(refused[0]); i++) {
            request = rig_request(90);
            request.header.kind = refused[i];
            assert(sophia_ss_submit(&r.s, &request, 1, &ticket) == SOPHIA_9P_ARGUMENT);
        }
    }
    request = rig_request(91);
    assert(!sophia_ss_submit(&r.s, &request, 1, &ticket));
    assert(rig_until(&r, ticket, 64) == SOPHIA_SS_SUBMITTED);
    assert(!sophia_ss_object(&r.s, SOPHIA_SF_OUTPUTS, 1, OUTPUTS_QID));
    rig_close(&r);
}

/* A host that names another role or selects anything but exact r10 0x8182
 * fails negotiation; nothing is downgraded. */
static void mismatches_fail(void)
{
    static const struct {
        const char *api;
        uint16_t revision;
        uint64_t capabilities;
        uint8_t limits_published;
    } cases[] = {
        {"sophia-shell-files version=1 role=dock epoch=17 fd_transfer=none\n", 10, EDGE, 1},
        {"sophia-shell-files version=1 role=bar epoch=17 fd_transfer=none\n", 10, EDGE, 1},
        {EDGE_API, 13, EDGE | (UINT64_C(1) << 18), 1},
        {EDGE_API, 10, EDGE | (UINT64_C(1) << 14), 1},
        {EDGE_API, 10, UINT64_C(0x91a2), 1},
        {EDGE_API, 8, UINT64_C(0x0182), 1},
        {EDGE_API, 10, EDGE, 0},
    };
    size_t i;
    for (i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
        struct rig r;
        struct sophia_ss_config c = edge_config(10, 10, EDGE);
        struct sophia_sf_negotiated welcome = {0};
        welcome.selected_revision = cases[i].revision;
        welcome.capabilities = cases[i].capabilities;
        start(&r, &c, &welcome, cases[i].api, cases[i].limits_published);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
}

static void role_event(struct sophia_sf_record *e)
{
    if (e->header.kind == SOPHIA_SF_NATIVE_OPENING) {
        struct sophia_sf_native_opening *v = &e->value.native_opening;
        v->transaction = v->grant_content_epoch = v->opening = 1;
        v->grant_connection_epoch = PEER_EPOCH;
        v->output_id = v->output_generation = v->catalog_generation = v->state_revision = 1;
    } else if (e->header.kind == SOPHIA_SF_CATALOG_ACTIVATION_OUTCOME) {
        struct sophia_sf_catalog_activation_outcome *v = &e->value.catalog_activation_outcome;
        struct sophia_sf_record action;
        assert(!sophia_sf_decode(vector_Action, sizeof(vector_Action), &action));
        memset(&e->value, 0, sizeof(e->value));
        v->activation.action = action.value.action;
        v->activation.action.grant_connection_epoch = PEER_EPOCH;
        v->activation.catalog_generation = 1;
        v->status = 1;
        v->reason = 0;
        e->header.kind = SOPHIA_SF_CATALOG_ACTIVATION_OUTCOME;
    } else {
        struct sophia_sf_indicator_activation_outcome *v = &e->value.indicator_activation_outcome;
        v->transaction = v->snapshot_generation = v->event_id = 1;
        v->connection_epoch = PEER_EPOCH;
        v->status = 1;
    }
}

/* The host must not disclose another role's feeds to edge: a publication of
 * any object but Limits or Outputs, or a launcher/catalog/indicator event,
 * fails the session before the application sees it. */
static void unsolicited_disclosure_fails(void)
{
    static const uint16_t objects[] = {SOPHIA_SF_CATALOG, SOPHIA_SF_INDICATORS,
                                       SOPHIA_SF_DESCRIPTORS, SOPHIA_SF_TABS,
                                       SOPHIA_SF_SHORTCUTS};
    static const uint16_t events[] = {SOPHIA_SF_NATIVE_OPENING,
                                      SOPHIA_SF_CATALOG_ACTIVATION_OUTCOME,
                                      SOPHIA_SF_INDICATOR_ACTIVATION_OUTCOME};
    size_t i;
    for (i = 0; i < sizeof(objects) / sizeof(objects[0]) + sizeof(events) / sizeof(events[0]);
         i++) {
        struct rig r;
        struct sophia_ss_config c = edge_config(10, 10, EDGE);
        struct sophia_sf_negotiated welcome = {0};
        const struct sophia_sf_record *seen;
        welcome.selected_revision = SOPHIA_SF_REVISION_OWNED_RING;
        welcome.capabilities = EDGE;
        start(&r, &c, &welcome, EDGE_API, 1);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
        rig_run(&r, 4);
        rig_ack(&r);
        if (i < sizeof(objects) / sizeof(objects[0])) {
            peer_published(&r.p, objects[i], 2, 0x99);
        } else {
            /* Valid values of another role's events: only the edge filter
             * can refuse them. */
            struct sophia_sf_record e = {0};
            e.header.kind = events[i - sizeof(objects) / sizeof(objects[0])];
            role_event(&e);
            peer_record(&r.p, &e);
        }
        rig_run(&r, 16);
        assert(sophia_ss_event(&r.s, &seen) != 0);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
    {
        /* Outputs publication stays visible. */
        struct rig r;
        struct sophia_ss_config c = edge_config(10, 10, EDGE);
        struct sophia_sf_negotiated welcome = {0};
        const struct sophia_sf_record *seen = NULL;
        unsigned n;
        welcome.selected_revision = SOPHIA_SF_REVISION_OWNED_RING;
        welcome.capabilities = EDGE;
        start(&r, &c, &welcome, EDGE_API, 1);
        rig_run(&r, 4);
        rig_ack(&r);
        peer_published(&r.p, SOPHIA_SF_OUTPUTS, 2, OUTPUTS_QID);
        for (n = 0; n < 32 && sophia_ss_event(&r.s, &seen); n++)
            rig_step(&r);
        assert(seen && seen->header.kind == SOPHIA_SF_OBJECT_PUBLISHED &&
               seen->value.object_published.object_kind == SOPHIA_SF_OUTPUTS);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
        rig_close(&r);
    }
}

int main(void)
{
    offers_are_exact();
    edge_session();
    mismatches_fail();
    unsolicited_disclosure_fails();
    puts("shell_edge_profile_test: ok");
    return 0;
}
