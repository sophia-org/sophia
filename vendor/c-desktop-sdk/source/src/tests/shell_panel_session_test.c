/* The revision 19 panel on the ordinary session. The admitted wire, allocations
 * and Session's side are scripted here; a live Session is a separate check. */
#define _GNU_SOURCE
#include "shell_session_peer.h"
#include "../sophia_shell_panel.h"

#if defined(__linux__) && defined(__x86_64__)
#include <errno.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/un.h>
#include <sys/wait.h>
#define HOST 1
#else
#define HOST 0
#endif

enum { GRANT = 42, TOPOLOGY = 5, BAR_PIXELS = 1920 * 24 * 4, POP_PIXELS = 340 * 280 * 4 };
static struct sophia_ss_panel panel;
static uint8_t source[SOPHIA_PANEL_BYTES], wire_memory[70000];
static struct sophia_9p_client wire;
static uint8_t discovery[136];
static const struct sophia_sf_negotiated exact = {19, PEER_EPOCH, SOPHIA_PANEL_WELCOME, 16, 128, 16, 1};
static const struct sophia_sf_allocation_result bar = {
    .grant_connection_epoch = PEER_EPOCH, .grant_content_epoch = GRANT, .status = 1, .output_id = 8,
    .output_generation = 3, .scale_generation = 1, .scale_numerator = 1, .scale_denominator = 1,
    .allocation_id = 1, .allocation_generation = 1, .pixel_width = 1920, .pixel_height = 24,
    .allowed_reservation_extent = 24};
static const struct sophia_sf_allocation_result pop = {
    .grant_connection_epoch = PEER_EPOCH, .grant_content_epoch = GRANT, .status = 1, .output_id = 8,
    .output_generation = 3, .scale_generation = 1, .scale_numerator = 1, .scale_denominator = 1,
    .parent_id = 1, .parent_generation = 1, .allocation_id = 2, .allocation_generation = 1,
    .pixel_width = 340, .pixel_height = 280, .acknowledged_anchor_width = 24,
    .acknowledged_anchor_height = 24};

static struct sophia_ss_config offer(void)
{
    struct sophia_ss_config c = rig_config;
    c.offer = sophia_panel_hello();
    return c;
}

/* A connected pair with an admitted root. The session is not open yet. */
static void admit(struct rig *r)
{
    static uint8_t limits[512];
    struct sophia_sf_record v;
    size_t n;
    memset(r, 0, sizeof *r);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, r->fd));
    r->storage = malloc(sophia_ss_storage_bytes(4096, 8192));
    assert(r->storage);
    r->p.fd = r->fd[1];
    r->p.attached_only = r->p.require_custody_ack = 1;
    r->p.revision = 13;
    r->now = 1000;
    assert(!sophia_9p_init(&wire, r->fd[0], 4096, 8, 32, wire_memory,
                           sophia_9p_storage_bytes(4096, 8)));
    wire.phase = 2;
    wire.fid_count = 1;
    wire.fids[0] = 41;
    peer_bind(&r->p, 41, F_ROOT);
    assert(!sophia_sf_decode(vector_Limits, sizeof vector_Limits, &v));
    v.header.epoch = v.value.limits.grant_connection_epoch = PEER_EPOCH;
    v.value.limits.grant_content_epoch = GRANT;
    v.value.limits.max_resource_bytes = SOPHIA_PANEL_BYTES;
    v.value.limits.max_staging_bytes = v.value.limits.max_resident_bytes = SOPHIA_PANEL_BYTES;
    v.value.limits.max_retiring_bytes = SOPHIA_PANEL_BYTES;
    v.value.limits.max_session_retiring_bytes = 3 * SOPHIA_PANEL_BYTES;
    v.value.limits.max_width_px = 2048;
    v.value.limits.max_chunk_bytes = 8192;
    v.value.limits.max_frame_payload = 8240;
    v.value.limits.max_input_queue_bytes = 8264;
    v.value.limits.max_height_px = v.value.limits.max_popout_extent_px = 1024;
    v.value.limits.max_popouts_per_output = 1;
    v.value.limits.max_allocations_per_output = v.value.limits.max_allocations_total = 2;
    v.value.limits.max_live_resources = v.value.limits.max_resource_ids = 4;
    v.value.limits.max_candidate_surfaces = v.value.limits.max_candidate_placements = 2;
    v.value.limits.max_candidate_targets = 8;
    v.value.limits.max_candidate_bytes = 2048;
    assert(!sophia_sf_encode(limits, sizeof limits, &v, &n));
    r->p.object_data[SOPHIA_SF_LIMITS] = limits;
    r->p.object_bytes[SOPHIA_SF_LIMITS] = n;
}

static int attach(struct rig *r, const struct sophia_ss_config *c, int staging)
{
    static uint8_t transaction_bytes[8192];
    size_t n = sophia_ss_storage_bytes(4096, 8192);
    return staging ? sophia_ss_open_attached_staging(&r->s, &wire, 41, c, r->storage, n,
                                                     transaction_bytes, sizeof transaction_bytes)
                   : sophia_ss_open_attached(&r->s, &wire, 41, c, r->storage, n);
}

static void open_exact(struct rig *r)
{
    struct sophia_ss_config c = offer();
    admit(r);
    r->p.welcome_override = &exact;
    assert(!attach(r, &c, 0));
    rig_settle(r);
    assert(sophia_ss_state(&r->s) == SOPHIA_SS_READY);
    rig_ack(r);
}

static void offers_are_exact(void)
{
    struct rig r;
    struct sophia_ss_config c = offer(), v;
    size_t n = sophia_ss_storage_bytes(4096, 8192);
    static uint8_t staging[8192];
    unsigned i, k;
    admit(&r);
    for (k = 0; k < 2; ++k) {
        for (i = 0; i < 64; ++i) {
            v = c;
            v.offer.required_capabilities ^= UINT64_C(1) << i;
            assert(attach(&r, &v, k) == SOPHIA_9P_ARGUMENT);
        }
        v = c;
        v.offer.minimum_revision = 18;
        assert(attach(&r, &v, k) == SOPHIA_9P_ARGUMENT);
        v = c;
        v.offer.maximum_revision = 20;
        assert(attach(&r, &v, k) == SOPHIA_9P_ARGUMENT);
        for (i = SOPHIA_SF_LAUNCHER; i <= SOPHIA_SF_EDGE; ++i) {
            v = c;
            v.profile = (enum sophia_sf_profile)i;
            assert(attach(&r, &v, k) == SOPHIA_9P_ARGUMENT);
        }
    }
    /* An unauthenticated descriptor cannot use this profile. */
    assert(sophia_ss_open_fd(&r.s, r.fd[0], &c, r.storage, n) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ss_open_fd_staging(&r.s, r.fd[0], &c, r.storage, n, staging, sizeof staging) ==
           SOPHIA_9P_ARGUMENT);
    for (k = 0; !HOST && k < 2; ++k)
        assert(attach(&r, &c, k) == SOPHIA_9P_ARGUMENT);
    assert(recv(r.fd[1], staging, 1, MSG_DONTWAIT) == -1);
    rig_close(&r);
}

static void welcomes_are_exact(void)
{
    unsigned i;
    for (i = 0; i < 68; ++i) {
        struct rig r;
        struct sophia_sf_negotiated w = exact;
        struct sophia_ss_config c = offer();
        if (i < 64)
            w.capabilities ^= UINT64_C(1) << i;
        else if (i == 64)
            w.limits_published = 0;
        else if (i == 65)
            w.selected_revision = 18;
        else {
            /* An older bar cannot be moved to revision 19 by the host. */
            c.offer = (struct sophia_sf_negotiate){5, 19, 0};
            if (i == 67)
                w.capabilities = 0x41;
        }
        admit(&r);
        r.p.welcome_override = &w;
        assert(!attach(&r, &c, i & 1));
        rig_settle(&r);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
}

static void words(uint8_t *out, const uint64_t *v, size_t count)
{
    size_t i;
    for (i = 0; i < count; ++i)
        peer_put(out + 8 * i, v[i], 8);
}

static void discover(struct rig *r, uint64_t version)
{
    memset(discovery, 0, sizeof discovery);
    memcpy(discovery, "SP1D", 4);
    peer_put(discovery + 4, version ? 136 : 88, 4);
    words(discovery + 8, (uint64_t[]){PEER_EPOCH, GRANT, GRANT, TOPOLOGY, 1, 1, 8, 3, 1920, 24}, 10);
    if (version)
        words(discovery + 88, (uint64_t[]){2, version, 8, 3, 340, 280}, 6);
    r->p.discovery = discovery;
    r->p.discovery_bytes = version ? 136 : 88;
}

static void bind_bar(struct rig *r)
{
    open_exact(r);
    discover(r, 0);
    assert(sophia_ss_panel_bind(&r->s, &panel, &bar, TOPOLOGY, source, sizeof source - 1) ==
           SOPHIA_9P_ARGUMENT);
    assert(!sophia_ss_panel_bind(&r->s, &panel, &bar, TOPOLOGY, source, sizeof source));
    assert(!sophia_ss_panel_ready(&panel));
    assert(!sophia_ss_panel_fill(&panel, 1, 1, BAR_PIXELS));
    rig_run(r, 8);
    assert(sophia_ss_panel_ready(&panel) && !r->p.discovery);
    assert(sophia_ss_panel_bind(&r->s, &panel, &bar, TOPOLOGY, source, sizeof source) ==
           SOPHIA_9P_ARGUMENT);
}

/* The next application event, peeked repeatedly, then consumed and acknowledged. */
static void taken(struct rig *r, uint16_t kind)
{
    const struct sophia_sf_record *e;
    unsigned i;
    rig_run(r, 8);
    for (i = 0; i < 3; ++i) {
        assert(!sophia_ss_event(&r->s, &e) && e->header.kind == kind);
        rig_step(r);
    }
    assert(!sophia_ss_consume(&r->s));
    rig_ack(r);
    assert(sophia_ss_event(&r->s, &e) == SOPHIA_9P_AGAIN);
    assert(r->p.acked == r->p.sequence);
}

static const uint8_t *offered(const struct rig *r)
{
    return r->p.ring_bytes[r->p.ring_writes - 1];
}

static void lend(struct rig *r, unsigned target, uint64_t id, uint64_t generation)
{
    const size_t bytes = target ? POP_PIXELS : BAR_PIXELS;
    const uint64_t version = target ? panel.panel.site[1].allocation_generation : 1;
    unsigned writes = r->p.ring_writes;
    assert(!sophia_ss_panel_fill(&panel, target + 1, version, bytes - 1));
    assert(sophia_ss_panel_offer(&panel, id, generation) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ss_panel_fill(&panel, target + 1, version, bytes) == source);
    assert(!sophia_ss_panel_ready(&panel));
    memset(source, (int)id, bytes);
    assert(!sophia_ss_panel_offer(&panel, id, generation));
    assert(sophia_ss_panel_offer(&panel, id, generation) == SOPHIA_9P_ARGUMENT);
    rig_run(r, 6);
    assert(r->p.ring_writes == writes + 1 && !memcmp(offered(r), "SP1O", 4));
    assert(peer_get(offered(r) + 40, 8) == id && peer_get(offered(r) + 48, 8) == generation);
    assert(peer_get(offered(r) + 56, 8) == target + 1);
}

static void control(struct rig *r, char letter, unsigned reason)
{
    const uint8_t *o = offered(r);
    uint8_t b[96] = "SP1";
    b[3] = (uint8_t)letter;
    peer_put(b + 4, 96, 4);
    words(b + 8, (uint64_t[]){PEER_EPOCH, GRANT, GRANT, ++r->p.sequence}, 4);
    memcpy(b + 40, o + 32, 24);
    if (letter == 'Q') {
        memcpy(b + 64, o + 112, 16);
        peer_put(b + 80, peer_get(o + 104, 4) * peer_get(o + 100, 4), 8);
    }
    b[88] = (uint8_t)reason;
    /* Split across two reads. */
    peer_raw(&r->p, b, 40);
    rig_run(r, 3);
    peer_raw(&r->p, b + 40, 56);
    rig_run(r, 6);
}

static void status(struct rig *r, int cancel)
{
    const uint8_t *o = offered(r);
    struct sophia_sf_record e = {0};
    e.header.kind = SOPHIA_SF_RESOURCE_STATUS;
    e.value.resource_status = (struct sophia_sf_resource_status){
        peer_get(o + 32, 8), PEER_EPOCH, GRANT, peer_get(o + 40, 8), peer_get(o + 48, 8),
        cancel ? 4 : 2, cancel ? 11 : 0, 0, cancel ? 0 : peer_get(o + 104, 4) * peer_get(o + 100, 4)};
    peer_record(&r->p, &e);
    taken(r, SOPHIA_SF_RESOURCE_STATUS);
}

/* late: hold the write reply until after the request (1), status (2) or return (3). */
static void transfer(struct rig *r, unsigned target, uint64_t id, uint64_t generation, int cancel, int late)
{
    r->p.hold_ring = late;
    lend(r, target, id, generation);
    control(r, 'Q', 0);
    if (late == 1)
        peer_count(&r->p, r->p.ring_tag, 128);
    assert(!sophia_ss_panel_ready(&panel));
    status(r, cancel);
    if (late == 2)
        peer_count(&r->p, r->p.ring_tag, 128);
    rig_run(r, 4);
    assert(!sophia_ss_panel_ready(&panel));
    control(r, 'R', cancel ? 11 : 0);
    if (late == 3) {
        assert(!sophia_ss_panel_ready(&panel));
        assert(!sophia_ss_panel_fill(&panel, target + 1, 1, target ? POP_PIXELS : BAR_PIXELS));
        peer_count(&r->p, r->p.ring_tag, 128);
        rig_run(r, 4);
    }
    r->p.hold_ring = 0;
    assert(sophia_ss_panel_ready(&panel));
    rig_ack(r);
}

static void submitted(struct rig *r, uint64_t ticket)
{
    assert(rig_until(r, ticket, 64) == SOPHIA_SS_SUBMITTED);
    rig_ack(r);
}

static void open_stream(struct rig *r)
{
    struct sophia_sf_record e = {0};
    uint64_t ticket;
    assert(!sophia_ss_panel_has_credit(&panel));
    assert(!sophia_ss_panel_open(&panel, 900, 1, &ticket));
    submitted(r, ticket);
    e.header.kind = SOPHIA_SFT_OPENED;
    e.value.frame.stream = (struct sophia_sft_stream){
        900, {PEER_EPOCH, GRANT, 8, 3, 1, 1, TOPOLOGY, 1}, 100, 0};
    peer_record(&r->p, &e);
    taken(r, SOPHIA_SFT_OPENED);
    assert(sophia_ss_panel_has_credit(&panel));
}

static struct sophia_sft_commit scene(uint64_t n, uint64_t bar_id, uint64_t pop_id)
{
    struct sophia_sft_commit v = {0};
    struct sophia_sf_candidate *c = &v.candidate;
    c->transaction = 100 + n;
    c->grant_connection_epoch = PEER_EPOCH;
    c->grant_content_epoch = GRANT;
    c->output_id = 8;
    c->output_generation = 3;
    c->facts_generation = TOPOLOGY;
    c->candidate_generation = n;
    c->pacing_permit = c->interaction_generation = 1;
    c->surface_count = c->placement_count = pop_id ? 2 : 1;
    c->surfaces[0] = (struct sophia_sf_content_surface){
        .allocation_id = 1, .allocation_generation = 1, .scale_generation = 1, .role = 1, .edge = 1,
        .reservation_extent = 24, .parent_surface_index = UINT16_MAX};
    c->surfaces[1] = (struct sophia_sf_content_surface){
        .allocation_id = 2, .allocation_generation = 1, .scale_generation = 1, .role = 2, .edge = 1,
        .anchor_width = 24, .anchor_height = 24};
    c->placements[0] = (struct sophia_sf_content_placement){bar_id, 1, 0, 0, 0};
    c->placements[1] = (struct sophia_sf_content_placement){pop_id, 1, 1, 0, 0};
    return v;
}

static void outcome(struct rig *r, uint64_t n, unsigned kind, unsigned reason)
{
    struct sophia_sf_record e = {0};
    struct sophia_sft_outcome *o = &e.value.frame.outcome;
    e.header.kind = SOPHIA_SFT_OUTCOME;
    o->stream_id = o->allocation_id = o->allocation_generation = 1;
    o->facts_generation = TOPOLOGY;
    o->candidate = (struct sophia_sf_candidate_outcome){
        100 + n, PEER_EPOCH, GRANT, n, 8, 3, (uint16_t)kind, (uint16_t)reason,
        kind == 2 ? 20 + n : 0, 1, 1};
    o->credit_expires_msec = 300;
    peer_record(&r->p, &e);
}

static void show(struct rig *r, struct sophia_sft_commit v)
{
    uint64_t n = v.candidate.candidate_generation, ticket, unchanged = 77;
    struct sophia_sft_record decoded;
    unsigned submits = r->p.submits;
    assert(sophia_ss_panel_has_credit(&panel));
    assert(!sophia_ss_panel_commit(&panel, &v, &ticket));
    /* One credit: gone at once, and spent by exactly one submission. */
    assert(!sophia_ss_panel_has_credit(&panel));
    assert(sophia_ss_panel_commit(&panel, &v, &unchanged) == SOPHIA_9P_BUSY && unchanged == 77);
    submitted(r, ticket);
    assert(r->p.submits == submits + 1);
    assert(!sophia_panel_decode(SOPHIA_PANEL_WELCOME, r->p.staged,
                                peer_get(r->p.last_submit + 16, 4), &decoded));
    assert(decoded.value.commit.candidate.surface_count == v.candidate.surface_count);
    outcome(r, n, 2, 0);
    taken(r, SOPHIA_SFT_OUTCOME);
    assert(sophia_ss_panel_has_credit(&panel));
}

static void returned(struct rig *r, uint64_t tx, uint64_t id)
{
    struct sophia_sf_record e = {0};
    e.header.kind = SOPHIA_SF_RESOURCE_RELEASED;
    e.value.resource_released = (struct sophia_sf_resource_released){tx, PEER_EPOCH, GRANT, id, 1, 0};
    peer_record(&r->p, &e);
}

static void whole_life(int late)
{
    struct rig r;
    struct sophia_sft_commit v;
    struct sophia_sf_resource_retire retire = {701, PEER_EPOCH, GRANT, 3, 1};
    struct sophia_sf_record e = {0};
    uint64_t ticket;
    uint32_t error;
    enum sophia_ss_outcome result;
    bind_bar(&r);
    open_stream(&r);
    transfer(&r, 0, 1, 1, 0, late);
    show(&r, scene(1, 1, 0));

    /* The popout: cancelled once, then accepted with the next generation. */
    discover(&r, 1);
    assert(!sophia_ss_panel_popout(&panel, &pop));
    assert(!sophia_ss_panel_ready(&panel));
    assert(sophia_ss_panel_popout(&panel, &pop) == SOPHIA_9P_BUSY);
    rig_run(&r, 6);
    assert(sophia_ss_panel_ready(&panel));
    transfer(&r, 1, 2, 1, 1, late);
    v = scene(2, 1, 2);
    assert(sophia_ss_panel_commit(&panel, &v, &ticket) == SOPHIA_9P_ARGUMENT); /* Cancelled. */
    assert(sophia_ss_panel_has_credit(&panel));
    transfer(&r, 1, 3, 1, 0, late);
    show(&r, scene(2, 1, 3));

    /* Settling a loan retires nothing: a shown picture keeps its id. */
    assert(sophia_ss_panel_retire(&panel, &retire, &ticket) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ss_panel_fill(&panel, 2, 1, POP_PIXELS));
    assert(sophia_ss_panel_offer(&panel, 3, 2) == SOPHIA_9P_ARGUMENT);
    sophia_ss_panel_abort(&panel);

    /* Session dismisses it. The bar alone retires the picture once. */
    e.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    e.value.allocation_result = pop;
    e.value.allocation_result.transaction = 60;
    e.value.allocation_result.status = 4;
    e.value.allocation_result.reason = 12;
    e.value.allocation_result.allocation_request_id = 0;
    peer_record(&r.p, &e);
    taken(&r, SOPHIA_SF_ALLOCATION_RESULT);
    assert(!sophia_ss_panel_release_popout(&panel, 2, 1));
    assert(sophia_ss_panel_release_popout(&panel, 2, 1) == SOPHIA_9P_ARGUMENT);
    v = scene(3, 1, 0);
    v.has_retire = 1;
    v.retire = (struct sophia_sft_retire){700, 3, 1};
    show(&r, v);
    assert(sophia_ss_panel_retire(&panel, &retire, &ticket) == SOPHIA_9P_ARGUMENT);
    returned(&r, 700, 3);
    taken(&r, SOPHIA_SF_RESOURCE_RELEASED);

    /* An accepted picture that was never shown is retired on its own, once. */
    transfer(&r, 0, 4, 1, 0, late);
    retire.resource_id = 4;
    assert(!sophia_ss_panel_retire(&panel, &retire, &ticket));
    assert(sophia_ss_panel_retire(&panel, &retire, &ticket) == SOPHIA_9P_ARGUMENT);
    submitted(&r, ticket);
    returned(&r, 701, 4);
    taken(&r, SOPHIA_SF_RESOURCE_RELEASED);
    assert(!sophia_ss_outcome(&r.s, ticket, &result, &error));

    assert(!sophia_ss_panel_close(&panel, 901, &ticket));
    assert(!sophia_ss_panel_has_credit(&panel));
    submitted(&r, ticket);
    sophia_ss_close(&r.s);
    assert(!sophia_ss_panel_ready(&panel) && !sophia_ss_panel_fill(&panel, 1, 1, BAR_PIXELS));
    assert(sophia_ss_panel_open(&panel, 902, 2, &ticket) == SOPHIA_9P_CLOSED);
    rig_close(&r);
}

/* A full queue refuses a scene and a retirement before either moves. */
static void queue_room_comes_first(void)
{
    struct rig r;
    struct sophia_sf_record request = rig_request(91);
    struct sophia_sf_resource_retire retire = {701, PEER_EPOCH, GRANT, 2, 1};
    struct sophia_sft_commit v = scene(1, 1, 0);
    struct sophia_ss_reservation held;
    uint64_t tickets[5], unchanged = 77;
    unsigned i;
    bind_bar(&r);
    open_stream(&r);
    transfer(&r, 0, 1, 1, 0, 0);
    transfer(&r, 0, 2, 1, 0, 0);
    assert(!sophia_ss_reserve(&r.s, 4, 8192, &held)); /* Every slot and byte. */
    assert(sophia_ss_panel_commit(&panel, &v, &unchanged) == SOPHIA_9P_BUSY);
    assert(sophia_ss_panel_retire(&panel, &retire, &unchanged) == SOPHIA_9P_BUSY);
    assert(!sophia_ss_cancel(&r.s, &held));
    r.p.policy = P_HOLD;
    for (i = 0; i < 5; ++i) /* One in flight and four queued. */
        assert(!sophia_ss_submit(&r.s, &request, 1, &tickets[i]));
    assert(sophia_ss_panel_commit(&panel, &v, &unchanged) == SOPHIA_9P_BUSY);
    assert(sophia_ss_panel_retire(&panel, &retire, &unchanged) == SOPHIA_9P_BUSY);
    assert(unchanged == 77 && sophia_ss_panel_has_credit(&panel) && !panel.stream.pending_transaction);
    rig_run(&r, 16);
    r.p.policy = P_ACCEPT;
    peer_answer_submit(&r.p, 0);
    peer_submitted(&r.p, peer_get(r.p.last_submit + 8, 8), SOPHIA_SF_ALLOCATION_REQUEST);
    for (i = 0; i < 5; ++i) {
        rig_run(&r, 16);
        rig_ack(&r);
        assert(rig_outcome(&r, tickets[i]) == SOPHIA_SS_SUBMITTED);
    }
    assert(!sophia_ss_panel_retire(&panel, &retire, &unchanged));
    submitted(&r, unchanged);
    show(&r, v);
    rig_close(&r);
}

/* Only the panel may send records that move its state. */
static void generic_submit_is_refused(void)
{
    struct rig r;
    struct sophia_ss_frame_stream other = {0};
    const struct sophia_sft_key key = {PEER_EPOCH, GRANT, 8, 3, 1, 1, TOPOLOGY, 1};
    struct sophia_sf_record e = {0};
    uint64_t ticket = 77;
    int bound;
    for (bound = 0; bound < 2; ++bound) {
        if (bound)
            bind_bar(&r);
        else
            open_exact(&r);
        assert(sophia_ss_frame_open(&r.s, &other, 900, &key, &ticket) == SOPHIA_9P_ARGUMENT);
        e.header.kind = SOPHIA_SFT_COMMIT;
        e.value.frame.commit = scene(1, 1, 0);
        assert(sophia_ss_submit(&r.s, &e, 1, &ticket) == SOPHIA_9P_ARGUMENT);
        memset(&e, 0, sizeof e);
        e.header.kind = SOPHIA_SF_RESOURCE_RETIRE;
        e.value.resource_retire = (struct sophia_sf_resource_retire){5, PEER_EPOCH, GRANT, 1, 1};
        assert(sophia_ss_submit(&r.s, &e, 1, &ticket) == SOPHIA_9P_ARGUMENT && ticket == 77);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
        rig_close(&r);
    }
}

/* Anything out of place on the journal or the fid ends the session. */
static void strays_end_the_session(void)
{
    unsigned i;
    for (i = 0; i < 11; ++i) {
        struct rig r;
        uint8_t b[96] = "SP1Q";
        struct sophia_sft_commit v = scene(1, 1, 0);
        uint64_t ticket;
        peer_put(b + 4, 96, 4);
        words(b + 8, (uint64_t[]){PEER_EPOCH, GRANT, GRANT, 3, 1, 1, 1}, 7);
        if (i == 0) { /* A revision 6 bar. */
            rig_ready(&r, &rig_config);
            peer_raw(&r.p, b, sizeof b);
        } else if (i < 3) { /* Revision 19, but nothing is bound. */
            open_exact(&r);
            if (i == 1)
                peer_raw(&r.p, b, sizeof b);
            else
                returned(&r, 1, 1);
        } else if (i == 3) { /* The wrong bar in discovery. */
            open_exact(&r);
            discover(&r, 0);
            discovery[40]++;
            assert(!sophia_ss_panel_bind(&r.s, &panel, &bar, TOPOLOGY, source, sizeof source));
        } else {
            bind_bar(&r);
            if (i == 4) { /* A release without a loan. */
                b[3] = 'R';
                peer_raw(&r.p, b, sizeof b);
            } else if (i == 5) { /* A journal gap. */
                r.p.sequence++;
                peer_app_event(&r.p);
            } else if (i == 6 || i == 7) { /* A short or refused offer write. */
                r.p.hold_ring = 1;
                lend(&r, 0, 1, 1);
                if (i == 6)
                    peer_count(&r.p, r.p.ring_tag, 127);
                else
                    peer_error(&r.p, r.p.ring_tag, 5);
            } else if (i == 8) { /* The same request twice. */
                lend(&r, 0, 1, 1);
                control(&r, 'Q', 0);
                assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
                control(&r, 'Q', 0);
            } else { /* The same outcome or picture return twice. */
                open_stream(&r);
                transfer(&r, 0, 1, 1, 0, 0);
                if (i == 9) {
                    assert(!sophia_ss_panel_commit(&panel, &v, &ticket));
                    submitted(&r, ticket);
                    outcome(&r, 1, 2, 0);
                    taken(&r, SOPHIA_SFT_OUTCOME);
                    outcome(&r, 1, 2, 0);
                } else {
                    struct sophia_sf_resource_retire retire = {701, PEER_EPOCH, GRANT, 1, 1};
                    assert(!sophia_ss_panel_retire(&panel, &retire, &ticket));
                    submitted(&r, ticket);
                    returned(&r, 701, 1);
                    taken(&r, SOPHIA_SF_RESOURCE_RELEASED);
                    returned(&r, 701, 1);
                }
            }
        }
        rig_run(&r, 8);
        if (sophia_ss_state(&r.s) != SOPHIA_SS_FAILED)
            fprintf(stderr, "stray %u left state %d\n", i, sophia_ss_state(&r.s));
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        assert(!i || !sophia_ss_panel_ready(&panel));
        rig_close(&r);
    }
}

/* A rejected scene returns the credit and leaves the last one showing. */
static void rejection(void)
{
    struct rig r;
    struct sophia_sft_commit v;
    uint64_t ticket;
    bind_bar(&r);
    open_stream(&r);
    transfer(&r, 0, 1, 1, 0, 0);
    show(&r, scene(1, 1, 0));
    transfer(&r, 0, 2, 1, 0, 0);
    v = scene(2, 2, 0);
    v.has_retire = 1;
    v.retire = (struct sophia_sft_retire){700, 1, 1};
    assert(!sophia_ss_panel_commit(&panel, &v, &ticket));
    submitted(&r, ticket);
    outcome(&r, 2, 3, 8);
    taken(&r, SOPHIA_SFT_OUTCOME);
    assert(sophia_ss_panel_has_credit(&panel) && panel.panel.shown[0]->id == 1);
    v = scene(3, 2, 0);
    v.has_retire = 1;
    v.retire = (struct sophia_sft_retire){700, 1, 1};
    show(&r, v);
    returned(&r, 700, 1);
    taken(&r, SOPHIA_SF_RESOURCE_RELEASED);
    rig_close(&r);
}

#if defined(__linux__) && defined(__x86_64__)
static int open_descriptors(void)
{
    int i, n = 0;
    for (i = 0; i < 256; ++i)
        n += fcntl(i, F_GETFD) >= 0;
    return n;
}

static void source_checks(void)
{
    const int seals = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
    void *p = &panel;
    char path[64];
    unsigned i;
    int before, fd, ro, state;
    pid_t child;
    assert(sophia_panel_source_map(-1, &p) == -1 && sophia_panel_source_map(0, &p) == -1);
    for (i = 0; i < 3; ++i) { /* Unsealed, the wrong size, sealed against writes. */
        fd = memfd_create("panel", MFD_ALLOW_SEALING);
        assert(fd >= 3 && !ftruncate(fd, SOPHIA_PANEL_BYTES - (i == 1)));
        if (i)
            assert(!fcntl(fd, F_ADD_SEALS, i == 2 ? seals | F_SEAL_WRITE : seals));
        assert(sophia_panel_source_map(fd, &p) == -1 && p == &panel);
        assert(fcntl(fd, F_GETFD) >= 0 && !close(fd));
    }
    fd = memfd_create("panel", MFD_ALLOW_SEALING);
    assert(fd >= 3 && !ftruncate(fd, SOPHIA_PANEL_BYTES) && !fcntl(fd, F_ADD_SEALS, seals));
    snprintf(path, sizeof path, "/proc/self/fd/%d", fd);
    ro = open(path, O_RDONLY);
    assert(ro >= 3 && sophia_panel_source_map(ro, &p) == -1 && !close(ro));
    assert(sophia_panel_source_map(fd, NULL) == -1);
    before = open_descriptors();
    assert(!sophia_panel_source_map(fd, &p) && p != &panel);
    ((uint8_t *)p)[SOPHIA_PANEL_BYTES - 1] = 47;
    child = fork();
    assert(child >= 0);
    if (!child)
        _exit(((volatile uint8_t *)p)[SOPHIA_PANEL_BYTES - 1]); /* Must fault. */
    assert(waitpid(child, &state, 0) == child && WIFSIGNALED(state));
    assert(!sophia_panel_source_unmap(p) && sophia_panel_source_unmap(NULL) == -1);
    assert(open_descriptors() == before && fcntl(fd, F_GETFD) >= 0 && !close(fd));
}

static void session_checks(void)
{
    struct sophia_session_pins pins = {{7, 7}};
    int role[2], packet[2], relay = -1, before, state, listener, away[2];
    struct sockaddr_un name = {.sun_family = AF_UNIX};
    socklen_t size = sizeof name;
    char byte;
    pid_t child;
    struct pollfd gone;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, role) && !socketpair(AF_UNIX, SOCK_SEQPACKET, 0, packet));
    before = open_descriptors();
    assert(sophia_session_pins_open(NULL, role[0], role[1]) == -1);
    assert(sophia_session_pins_open(&pins, role[0], role[0]) == -1 && pins.fd[0] == -1 && pins.fd[1] == -1);
    assert(sophia_session_pins_open(&pins, role[0], packet[0]) == -1);
    assert(sophia_session_pins_open(&pins, role[0], 1) == -1 && open_descriptors() == before);
    assert(!sophia_session_pins_open(&pins, role[0], role[1]));
    assert(pins.fd[0] >= 3 && pins.fd[1] >= 3 && pins.fd[0] != pins.fd[1]);
    assert(fcntl(pins.fd[0], F_GETFD) == FD_CLOEXEC && open_descriptors() == before + 2);
    assert(recv(role[1], &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    sophia_session_pins_close(&pins);
    sophia_session_pins_close(&pins);
    assert(open_descriptors() == before && fcntl(role[0], F_GETFD) >= 0);

    /* The same user, but another process answers one of the two. */
    listener = socket(AF_UNIX, SOCK_STREAM, 0);
    assert(listener >= 3 && !bind(listener, (struct sockaddr *)&name, sizeof(sa_family_t)) &&
           !getsockname(listener, (struct sockaddr *)&name, &size));
    assert(!pipe(away));
    child = fork();
    assert(child >= 0);
    if (!child) {
        int fd;
        if (listen(listener, 1) || write(away[1], "r", 1) != 1)
            _exit(1);
        fd = accept(listener, NULL, NULL);
        _exit(fd < 0 || read(fd, &byte, 1) != 1);
    }
    assert(read(away[0], &byte, 1) == 1);
    relay = socket(AF_UNIX, SOCK_STREAM, 0);
    assert(relay >= 3 && !connect(relay, (struct sockaddr *)&name, size));
    before = open_descriptors();
    assert(sophia_session_pins_open(&pins, role[0], relay) == -1 && open_descriptors() == before);
    /* One that has exited is refused even against itself. */
    assert(write(relay, "x", 1) == 1 && waitpid(child, &state, 0) == child && !state);
    assert(sophia_session_pins_open(&pins, relay, relay) == -1);
    gone = (struct pollfd){relay, POLLIN, 0};
    assert(poll(&gone, 1, 1000) == 1 && sophia_session_pins_open(&pins, role[0], relay) == -1);
    assert(open_descriptors() == before);
    close(relay);
    close(listener);
    close(role[0]);
    close(role[1]);
    close(packet[0]);
    close(packet[1]);
    close(away[0]);
    close(away[1]);
}
#endif

int main(void)
{
    int late;
    offers_are_exact();
    if (HOST) {
        welcomes_are_exact();
        for (late = 0; late < 4; ++late)
            whole_life(late);
        queue_room_comes_first();
        generic_submit_is_refused();
        rejection();
        strays_end_the_session();
#if defined(__linux__) && defined(__x86_64__)
        source_checks();
        session_checks();
#endif
        puts("shell panel session: exact profile, one loan, credit and journal, source and pins: ok");
    } else
        puts("shell panel session: refused on this host; the profile needs Linux x86-64");
    return 0;
}
