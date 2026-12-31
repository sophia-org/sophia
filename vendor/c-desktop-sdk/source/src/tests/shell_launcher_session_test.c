/* The launcher over shared pixels on the ordinary session. The admitted wire and
 * Session's side are scripted here; a live Session is a separate check. */
#include "shell_session_peer.h"
#include "../sophia_shell_launcher.h"

#if defined(__linux__) && defined(__x86_64__)
#define HOST 1
#else
#define HOST 0
#endif

static struct sophia_ns_pull p;
static uint8_t source[SOPHIA_PANEL_BYTES];

/* Draw and offer. The refusals must leave the drawing with the caller. */
static int offer(struct sophia_ns *n, uint64_t id, uint64_t generation, int value)
{
    uint8_t *pixels = sophia_ns_pull_fill(n, 32);
    int r;
    if (!pixels)
        return SOPHIA_9P_BUSY;
    assert(pixels == source && !sophia_ns_pull_fill(n, 32) && !sophia_ns_pull_ready(n));
    memset(pixels, value, 32);
    r = sophia_ns_pull_offer(n, id, generation);
    if (r)
        sophia_ns_pull_abort(n);
    return r;
}

static void words(uint8_t *out, const uint64_t *v, size_t count)
{
    size_t i;
    for (i = 0; i < count; i++)
        peer_put(out + 8 * i, v[i], 8);
}

static void loan(struct rig *r, struct sophia_ns *n, uint64_t id, uint64_t generation, int cancel)
{
    uint64_t grant = n->limits.grant_content_epoch;
    uint64_t frame = r->p.ring_writes + 1;
    int second = n->opening.opening == 2;
    uint64_t extent = second ? 2 + (4ULL << 32) : 4 + (2ULL << 32);
    uint8_t ctrl[96] = "SP1Q", expected[128] = "SP1O";
    struct sophia_sf_record e = {0};
    struct sophia_ns_event event;
    assert(offer(n, id, generation + 1, 0) == SOPHIA_9P_INVALID);
    assert(!offer(n, id, generation, (int)frame) && source[31] == frame);
    rig_run(r, 8);
    assert(r->p.ring_writes == frame);
    peer_put(expected + 4, 128, 4);
    words(expected + 8, (uint64_t[]){17, grant, grant, frame, id, generation,
                                      21, second ? 6 : 5, 2, 7, 9}, 11);
    words(expected + 96, (uint64_t[]){extent, (second ? 8 : 16) + (1ULL << 32), 0, extent}, 4);
    assert(!memcmp(expected, r->p.ring_bytes[frame - 1], 128));
    assert(!sophia_ns_pull_ready(n));
    peer_put(ctrl + 4, 96, 4);
    words(ctrl + 8, (uint64_t[]){17, grant, grant, ++r->p.sequence, frame, id, generation,
                                  0, extent, 32, 0}, 11);
    peer_raw(&r->p, ctrl, 4);
    rig_run(r, 4);
    assert(!sophia_ns_pull_ready(n));
    peer_raw(&r->p, ctrl + 4, 92);
    e.header.kind = SOPHIA_SF_RESOURCE_STATUS;
    e.value.resource_status = (struct sophia_sf_resource_status){
        frame, 17, grant, id, generation, cancel ? 4 : 2, cancel ? 11 : 0, 0, cancel ? 0 : 32};
    peer_record(&r->p, &e);
    rig_run(r, 8);
    assert(!sophia_ns_next(n, r->now, &event) && event.kind == SOPHIA_NS_EV_RESOURCE);
    assert(!sophia_ns_done(n));
    assert(!sophia_ns_pull_ready(n) && !sophia_ns_pull_fill(n, 32));
    ctrl[3] = 'R';
    peer_put(ctrl + 32, ++r->p.sequence, 8);
    words(ctrl + 64, (uint64_t[]){0, 0, 0, cancel ? 11 : 0}, 4);
    peer_raw(&r->p, ctrl, 96);
    rig_run(r, 8);
    assert(sophia_ns_pull_ready(n));
    rig_ack(r);
    assert(r->p.acked == r->p.sequence);
    /* Held until ResourceReleased, or cancelled and never adopted. */
    if (!cancel)
        assert(offer(n, id, generation + 1, 0) == SOPHIA_9P_INVALID);
}

/* Every request slot is taken. Nothing may change. */
static void crowded(struct rig *r, struct sophia_ns *n, int rebind)
{
    struct sophia_9p_client *w = r->s.files.wire;
    static struct sophia_ns_pull before;
    unsigned taken = 0;
    size_t i;
    if (!rebind)
        assert(sophia_ns_pull_fill(n, 32));
    before = p;
    for (i = 0; i < w->capacity; i++)
        if (!w->slots[i].state) {
            w->slots[i].state = 1;
            taken |= 1u << i;
        }
    assert(taken);
    assert((rebind ? sophia_ns_pull_rebind(n) : sophia_ns_pull_offer(n, 1, 1)) == SOPHIA_9P_BUSY);
    assert(!memcmp(&before, &p, sizeof p));
    for (i = 0; i < w->capacity; i++)
        if (taken & 1u << i)
            w->slots[i].state = 0;
    if (!rebind)
        sophia_ns_pull_abort(n);
}

/* ResourceReleased arrives before the write reply: the picture is gone. */
static void overtaken(struct rig *r, struct sophia_ns *n)
{
    uint64_t grant = n->limits.grant_content_epoch, extent = 4 + (2ULL << 32);
    uint8_t ctrl[96] = "SP1Q";
    struct sophia_sf_record e = {0};
    struct sophia_ns_event event;
    r->p.hold_ring = 1;
    assert(!offer(n, 1, 1, 7));
    rig_run(r, 8);
    peer_put(ctrl + 4, 96, 4);
    words(ctrl + 8, (uint64_t[]){17, grant, grant, ++r->p.sequence, 1, 1, 1, 0, extent, 32, 0}, 11);
    peer_raw(&r->p, ctrl, 96);
    e.header.kind = SOPHIA_SF_RESOURCE_STATUS;
    e.value.resource_status = (struct sophia_sf_resource_status){1, 17, grant, 1, 1, 2, 0, 0, 32};
    peer_record(&r->p, &e);
    rig_run(r, 8);
    assert(!sophia_ns_next(n, r->now, &event) && event.kind == SOPHIA_NS_EV_RESOURCE);
    assert(!sophia_ns_done(n));
    ctrl[3] = 'R';
    peer_put(ctrl + 32, ++r->p.sequence, 8);
    words(ctrl + 64, (uint64_t[]){0, 0, 0, 0}, 4);
    peer_raw(&r->p, ctrl, 96);
    e.header.kind = SOPHIA_SF_RESOURCE_RELEASED;
    e.value.resource_released = (struct sophia_sf_resource_released){4, 17, grant, 1, 1, 0};
    peer_record(&r->p, &e);
    rig_run(r, 8);
    assert(!sophia_ns_next(n, r->now, &event) && !event.current && !sophia_ns_pull_ready(n));
    assert(!sophia_ns_done(n));
    r->p.hold_ring = 0;
    peer_count(&r->p, r->p.ring_tag, 128);
    rig_run(r, 8);
    rig_ack(r);
    assert(sophia_ns_pull_ready(n) && !n->resources[0].state);
    assert(!offer(n, 1, 2, 7));
}

static void deliver(struct rig *r, struct sophia_ns *n, struct sophia_sf_record *e)
{
    struct sophia_ns_event event;
    peer_record(&r->p, e);
    rig_run(r, 8);
    assert(!sophia_ns_next(n, r->now, &event) && event.current);
    assert(!sophia_ns_done(n));
    rig_ack(r);
}

static void reopen(struct rig *r, struct sophia_ns *n, int wrong)
{
    uint64_t grant = n->limits.grant_content_epoch, ticket;
    uint32_t fid = p.loan.fid;
    unsigned moved = wrong >= 7 ? (unsigned)wrong - 6 : 0;
    uint64_t output = moved == 1 ? 3 : 2, version = moved == 2 ? 8 : 7;
    struct sophia_sf_record e = {0};
    struct sophia_ns_allocation_params params = {1, 2, 4, 0, 0, 0, 0};
    uint8_t discovery[88] = "SP1D";
    if (wrong == 6) {
        assert(!offer(n, 1, 2, 4));
        rig_run(r, 8);
        assert(r->p.ring_writes == 4);
    }
    e.header.kind = SOPHIA_SF_NATIVE_CLOSED;
    e.value.native_closed = (struct sophia_sf_native_closed){61, 17, grant, 1, 11};
    deliver(r, n, &e);
    assert(!sophia_ns_allocation(n) && !sophia_ns_pull_fill(n, 32));
    assert(sophia_ns_pull_rebind(n) == SOPHIA_9P_INVALID);
    e.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    e.value.allocation_result = (struct sophia_sf_allocation_result){
        .transaction = 62, .grant_connection_epoch = 17, .grant_content_epoch = grant,
        .status = 4, .reason = 12, .output_id = 2, .output_generation = 7,
        .allocation_id = 21, .allocation_generation = 5};
    deliver(r, n, &e);
    if (moved == 6) {
        assert(!sophia_ns_facts(n, 10));
        n->facts_announced = 10;
    }
    e.header.kind = SOPHIA_SF_NATIVE_OPENING;
    e.value.native_opening = (struct sophia_sf_native_opening){63, 17, grant, 2, output, version, 3, 1};
    deliver(r, n, &e);
    assert(!sophia_ns_allocate(n, &params, r->now, &ticket));
    rig_run(r, 12);
    assert(rig_outcome(r, ticket) == SOPHIA_SS_SUBMITTED);
    e.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    e.value.allocation_result = (struct sophia_sf_allocation_result){
        .transaction = 5, .grant_connection_epoch = 17, .grant_content_epoch = grant,
        .allocation_request_id = 2, .status = 1, .output_id = output, .output_generation = version,
        .allocation_id = 21, .allocation_generation = 6, .scale_generation = moved == 3 ? 2 : 1,
        .logical_width = 2, .logical_height = 4, .pixel_width = 2, .pixel_height = 4,
        .scale_numerator = moved == 4 ? 2 : 1, .scale_denominator = moved == 5 ? 2 : 1};
    deliver(r, n, &e);
    assert(!sophia_ns_pull_ready(n) && !sophia_ns_pull_fill(n, 32));
    if (moved) {
        assert(sophia_ns_pull_rebind(n) == SOPHIA_LAUNCHER_PLACE_CHANGED);
        assert(sophia_ns_pull_rebind(n) == SOPHIA_LAUNCHER_PLACE_CHANGED);
        rig_run(r, 8);
        assert(r->p.ring_writes == 3 && sophia_ss_state(&r->s) == SOPHIA_SS_READY);
        return;
    }
    if (wrong == 6) {
        struct sophia_ns_event event;
        uint8_t release[96] = "SP1R";
        assert(sophia_ns_pull_rebind(n) == SOPHIA_9P_BUSY);
        e.header.kind = SOPHIA_SF_RESOURCE_STATUS;
        e.value.resource_status = (struct sophia_sf_resource_status){4, 17, grant, 1, 2, 4, 11, 0, 0};
        peer_record(&r->p, &e);
        rig_run(r, 8);
        assert(!sophia_ns_next(n, r->now, &event) && event.kind == SOPHIA_NS_EV_RESOURCE);
        assert(!sophia_ns_done(n));
        assert(sophia_ns_pull_rebind(n) == SOPHIA_9P_BUSY);
        peer_put(release + 4, 96, 4);
        words(release + 8, (uint64_t[]){17, grant, grant, ++r->p.sequence, 4, 1, 2, 0, 0, 0, 11}, 11);
        peer_raw(&r->p, release, 96);
        rig_run(r, 8);
        rig_ack(r);
    }
    peer_put(discovery + 4, 88, 4);
    words(discovery + 8, (uint64_t[]){17, grant, grant, 9, 21, wrong == 5 ? 5 : 6, 2, 7, 2, 4}, 10);
    r->p.discovery = discovery;
    crowded(r, n, 1);
    assert(!sophia_ns_pull_rebind(n));
    assert(sophia_ns_pull_rebind(n) == SOPHIA_9P_INVALID && !sophia_ns_pull_ready(n));
    rig_run(r, 12);
    assert(!r->p.discovery && p.loan.fid == fid);
    if (wrong == 5) {
        assert(sophia_ss_state(&r->s) == SOPHIA_SS_FAILED && !sophia_ns_pull_ready(n));
        return;
    }
    assert(sophia_ns_pull_ready(n));
    /* Picture 2/2 is still held from the first opening. */
    assert(offer(n, 2, 3, 0) == SOPHIA_9P_INVALID);
    loan(r, n, 1, wrong == 6 ? 3 : 2, 0);
    /* Limits grants two ids on this connection, not SOPHIA_LAUNCHER_IDS. */
    assert(offer(n, 5, 1, 0) == SOPHIA_9P_INVALID && sophia_ns_pull_ready(n));
}

static void run(int wrong)
{
    struct rig r = {0};
    struct sophia_9p_client wire;
    struct sophia_ss_config config = rig_config;
    struct sophia_sf_negotiated hello = {19, PEER_EPOCH, SOPHIA_LAUNCHER_CAPABILITIES, 16, 128, 16, 1};
    struct sophia_ns ns;
    struct sophia_ns_config policy = {1, 20};
    struct sophia_sf_record e = {0};
    struct sophia_sf_allocation_result *a = &e.value.allocation_result;
    struct sophia_ns_event event;
    struct sophia_ns_allocation_params params = {1, 4, 2, 0, 0, 0, 0};
    uint64_t ticket;
    size_t size = sophia_ss_storage_bytes(config.msize, config.queue_bytes);
    size_t bytes = sophia_9p_storage_bytes(config.msize, 8);
    void *storage = malloc(bytes);
    uint8_t discovery[88] = "SP1D";
    assert(storage && !socketpair(AF_UNIX, SOCK_STREAM, 0, r.fd));
    r.storage = malloc(size);
    r.p.fd = r.fd[1];
    r.p.attached_only = 1;
    uint8_t limits[sizeof vector_Limits];
    r.p.object_bytes[SOPHIA_SF_LIMITS] = peer_object(&r.p, F_LIMITS, limits, sizeof limits);
    words(limits + 32 + 24, (uint64_t[]){32, 32, 64, 64, 192}, 5);
    peer_put(limits + 32 + 80, 8192, 4);
    peer_put(limits + 32 + 84, 8144, 4);
    peer_put(limits + 32 + 140, 8192, 4);
    peer_put(limits + 32 + 180, 8216, 4);
    peer_put(limits + 32 + 88, 4, 4);
    peer_put(limits + 32 + 92, 4, 4);
    peer_put(limits + 32 + 96, 2, 4);
    peer_put(limits + 32 + 100, 2, 4);
    r.p.object_data[SOPHIA_SF_LIMITS] = limits;
    r.p.api_override = "sophia-shell-files version=1 role=launcher epoch=17 fd_transfer=none\n";
    r.p.welcome_override = &hello;
    config.profile = SOPHIA_SF_LAUNCHER;
    config.offer = sophia_launcher_hello();
    assert(sophia_ss_open_fd(&r.s, r.fd[0], &config, r.storage, size) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_9p_init(&wire, r.fd[0], config.msize, 8, 32, storage, bytes));
    wire.phase = 2;
    wire.fid_count = 1;
    wire.fids[0] = 41;
    peer_bind(&r.p, 41, F_ROOT);
    r.p.discovery_bytes = 88;
    if (wrong < 0) {
        unsigned i;
        for (i = 0; i < 64; ++i) {
            struct sophia_ss_config v = config;
            v.offer.required_capabilities ^= UINT64_C(1) << i;
            /* Without bit 28 or 19 alone it may be another profile's offer. */
            assert(sophia_ss_open_attached(&r.s, &wire, 41, &v, r.storage, size) == SOPHIA_9P_ARGUMENT);
        }
        for (i = SOPHIA_SF_BAR; i <= SOPHIA_SF_EDGE; ++i) {
            struct sophia_ss_config v = config;
            v.profile = (enum sophia_sf_profile)i;
            if (i != SOPHIA_SF_LAUNCHER)
                assert(sophia_ss_open_attached(&r.s, &wire, 41, &v, r.storage, size) == SOPHIA_9P_ARGUMENT);
        }
        config.offer.maximum_revision = 20;
        assert(sophia_ss_open_attached(&r.s, &wire, 41, &config, r.storage, size) == SOPHIA_9P_ARGUMENT);
        config.offer = sophia_launcher_hello();
        if (!HOST)
            assert(sophia_ss_open_attached(&r.s, &wire, 41, &config, r.storage, size) == SOPHIA_9P_ARGUMENT);
        goto end;
    }
    if (wrong == 1)
        hello.capabilities |= 0x8000;
    assert(!sophia_ss_open_attached(&r.s, &wire, 41, &config, r.storage, size));
    rig_settle(&r);
    if (wrong == 1) {
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        goto end;
    }
    assert(!sophia_ns_init(&ns, &r.s, &policy));
    rig_ack(&r);
    assert(!sophia_ns_facts(&ns, 9));
    ns.facts_announced = 9;
    e.header.kind = SOPHIA_SF_NATIVE_OPENING;
    e.value.native_opening = (struct sophia_sf_native_opening){
        60, PEER_EPOCH, ns.limits.grant_content_epoch, 1, 2, 7, 3, 1};
    peer_record(&r.p, &e);
    rig_run(&r, 8);
    assert(!sophia_ns_next(&ns, r.now, &event) && event.kind == SOPHIA_NS_EV_OPENING);
    assert(!sophia_ns_done(&ns));
    assert(!sophia_ns_allocate(&ns, &params, r.now, &ticket));
    rig_run(&r, 12);
    assert(rig_outcome(&r, ticket) == SOPHIA_SS_SUBMITTED);
    memset(&e, 0, sizeof e);
    e.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    a->status = 1;
    a->allocation_request_id = a->transaction = 1;
    a->scale_generation = a->scale_numerator = a->scale_denominator = 1;
    a->logical_width = 4;
    a->logical_height = 2;
    a->grant_connection_epoch = PEER_EPOCH;
    a->grant_content_epoch = ns.limits.grant_content_epoch;
    a->allocation_id = 21;
    a->allocation_generation = 5;
    a->output_id = 2;
    a->output_generation = 7;
    a->pixel_width = 4;
    a->pixel_height = 2;
    peer_record(&r.p, &e);
    rig_run(&r, 8);
    assert(!sophia_ns_next(&ns, r.now, &event) && event.kind == SOPHIA_NS_EV_ALLOCATION);
    assert(!sophia_ns_done(&ns));
    rig_ack(&r);
    peer_put(discovery + 4, 88, 4);
    words(discovery + 8, (uint64_t[]){17, a->grant_content_epoch, a->grant_content_epoch,
                                      9, 21, wrong == 2 ? 6 : 5, 2, 7, 4, 2}, 10);
    r.p.discovery = discovery;
    assert(sophia_ns_pull_rebind(&ns) == SOPHIA_9P_INVALID);
    assert(sophia_ns_pull_bind(&ns, &p, source, 32) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_ns_pull_bind(&ns, &p, source, sizeof source));
    assert(sophia_ns_pull_bind(&ns, &p, source, sizeof source) == SOPHIA_9P_INVALID);
    assert(sophia_ns_pull_offer(&ns, 1, 1) == SOPHIA_9P_INVALID);
    rig_run(&r, 16);
    if (wrong == 2) {
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && !sophia_ns_pull_ready(&ns));
        goto end;
    }
    assert(sophia_ns_pull_ready(&ns));
    if (wrong == 3 || wrong == 4) {
        uint8_t ctrl[96] = "SP1R";
        uint64_t grant = a->grant_content_epoch;
        assert(!offer(&ns, 1, 1, 1));
        rig_run(&r, 8);
        peer_put(ctrl + 4, 96, 4);
        words(ctrl + 8, (uint64_t[]){17, grant, grant, ++r.p.sequence, 1, 1, 1}, 7);
        if (wrong == 4) {
            ctrl[3] = 'Q';
            words(ctrl + 72, (uint64_t[]){4 + (2ULL << 32), 32}, 2);
            ctrl[24] ^= 1;
        }
        peer_raw(&r.p, ctrl, sizeof ctrl);
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        goto end;
    }
    if (wrong == 13) {
        overtaken(&r, &ns);
        goto end;
    }
    crowded(&r, &ns, 0);
    loan(&r, &ns, 1, 1, 0);
    loan(&r, &ns, 2, 1, 1);
    loan(&r, &ns, 2, 2, 0);
    {
        /* The fixture supplies catalog and output publications. */
        struct sophia_ns_scene scene = {0};
        struct sophia_sf_record notice = {0};
        ns.catalog_announced = 3;
        assert(!sophia_ns_catalog(&ns, 3));
        assert(!sophia_ns_demand(&ns, 1, r.now, &ticket));
        rig_run(&r, 8);
        notice.header.kind = SOPHIA_SF_FRAME_PERMIT;
        notice.value.frame_permit = (struct sophia_sf_frame_permit){
            2, 17, a->grant_content_epoch, 2, 7, 1, 77, 1, 0, 100, 8192};
        peer_record(&r.p, &notice);
        rig_run(&r, 8);
        assert(!sophia_ns_next(&ns, r.now, &event) && event.kind == SOPHIA_NS_EV_PERMIT);
        assert(!sophia_ns_done(&ns));
        rig_ack(&r);
        scene.placement_count = 1;
        scene.placements[0] = (struct sophia_sf_content_placement){2, 1, 0, 0, 0};
        assert(sophia_ns_present(&ns, &scene, r.now, &ticket) == SOPHIA_9P_INVALID);
        scene.placements[0].resource_generation = 2;
        assert(!sophia_ns_present(&ns, &scene, r.now, &ticket));
        rig_run(&r, 8);
        assert(rig_outcome(&r, ticket) == SOPHIA_SS_SUBMITTED);
        notice.header.kind = SOPHIA_SF_CANDIDATE_OUTCOME;
        notice.value.candidate_outcome = (struct sophia_sf_candidate_outcome){
            3, 17, a->grant_content_epoch, 1, 2, 7, 2, 0, 101, 0, 0};
        peer_record(&r.p, &notice);
        rig_run(&r, 8);
        assert(!sophia_ns_next(&ns, r.now, &event) && event.current);
        assert(!sophia_ns_done(&ns));
        assert(sophia_ns_presented(&ns) && sophia_ns_presented(&ns)->presentation_epoch == 101);
        rig_ack(&r);
    }
    {
        struct sophia_sf_record e = {0};
        struct sophia_ns_event event;
        assert(!sophia_ns_retire(&ns, 1, 1, &ticket));
        rig_run(&r, 12);
        assert(offer(&ns, 1, 2, 0) == SOPHIA_9P_INVALID);
        e.header.kind = SOPHIA_SF_RESOURCE_RELEASED;
        e.value.resource_released = (struct sophia_sf_resource_released){4, 17, a->grant_content_epoch, 1, 1, 0};
        peer_record(&r.p, &e);
        rig_run(&r, 8);
        assert(!sophia_ns_next(&ns, r.now, &event) && event.current);
        assert(!sophia_ns_done(&ns));
        reopen(&r, &ns, wrong);
    }
end:
    rig_close(&r);
    free(storage);
}

int main(void)
{
    int wrong;
    run(-1);
    for (wrong = 0; HOST && wrong <= 13; ++wrong)
        run(wrong);
    puts(HOST ? "shell launcher session: exact offer, one loan, picture names, cancel and reopening: ok"
              : "shell launcher session: refused on this host; the profile needs Linux x86-64");
    return 0;
}
