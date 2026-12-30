/* Attached root and allocation are supplied. Walk/open/read/write, journal,
 * resource custody and ACK run on the regular nonblocking session. */
#define _GNU_SOURCE
#include "shell_session_peer.h"
#include "st1/launcher.h"
#include <fcntl.h>
#include <sys/mman.h>

static void words(uint8_t *out, const uint64_t *v, size_t count)
{
    size_t i;
    for (i = 0; i < count; i++)
        peer_put(out + 8 * i, v[i], 8);
}

static void loan(struct rig *r, struct sophia_ns *n, uint64_t id, uint64_t generation,
                 int cancel, uint8_t *source)
{
    uint64_t grant = n->limits.grant_content_epoch;
    uint64_t frame = r->p.ring_writes + 1;
    int second = n->opening.opening == 2;
    uint64_t topology = second ? 10 : 9;
    uint64_t extent = second ? 2 + (4ULL << 32) : 4 + (2ULL << 32);
    uint8_t pixels[32], ctrl[96] = "SP1Q", expected[128] = "SP1O";
    int accepted;
    struct sophia_sf_record e = {0};
    struct sophia_ns_event event;
    memset(pixels, (int)frame, sizeof pixels);
    assert(sophia_launcher_offer(n, topology + 1, source, pixels, 32, id) == SOPHIA_9P_INVALID);
    assert(!sophia_launcher_offer(n, topology, source, pixels, 32, id));
    assert(!memcmp(source, pixels, 32));
    rig_run(r, 8);
    assert(r->p.ring_writes == frame);
    peer_put(expected + 4, 128, 4);
    words(expected + 8, (uint64_t[]){17, grant, grant, frame, id, generation,
                                      21, second ? 6 : 5, 2, second ? 8 : 7, topology}, 11);
    words(expected + 96, (uint64_t[]){extent, (second ? 8 : 16) + (1ULL << 32), 0, extent}, 4);
    assert(!memcmp(expected, r->p.ring_bytes[frame - 1], 128));
    assert(sophia_launcher_finish(n, &accepted) == SOPHIA_9P_BUSY);
    peer_put(ctrl + 4, 96, 4);
    words(ctrl + 8, (uint64_t[]){17, grant, grant, ++r->p.sequence, frame, id, generation,
                                  0, extent, 32, 0}, 11);
    peer_raw(&r->p, ctrl, 4);
    rig_run(r, 4);
    assert(sophia_launcher_finish(n, &accepted) == SOPHIA_9P_BUSY);
    peer_raw(&r->p, ctrl + 4, 92);
    e.header.kind = SOPHIA_SF_RESOURCE_STATUS;
    e.value.resource_status = (struct sophia_sf_resource_status){
        frame, 17, grant, id, generation, cancel ? 4 : 2, cancel ? 11 : 0, 0, cancel ? 0 : 32};
    peer_record(&r->p, &e);
    rig_run(r, 8);
    assert(!sophia_ns_next(n, r->now, &event) && event.kind == SOPHIA_NS_EV_RESOURCE);
    assert(!sophia_ns_done(n));
    assert(sophia_launcher_finish(n, &accepted) == SOPHIA_9P_BUSY);
    assert(sophia_launcher_offer(n, topology, source, pixels, 32, id) == SOPHIA_9P_INVALID);
    ctrl[3] = 'R';
    peer_put(ctrl + 32, ++r->p.sequence, 8);
    words(ctrl + 64, (uint64_t[]){0, 0, 0, cancel ? 11 : 0}, 4);
    peer_raw(&r->p, ctrl, 96);
    rig_run(r, 8);
    assert(!sophia_launcher_finish(n, &accepted) && accepted == !cancel);
    rig_ack(r);
    assert(r->p.acked == r->p.sequence);
    if (!cancel)
        assert(sophia_launcher_offer(n, topology, source, pixels, 32, id) == SOPHIA_9P_INVALID);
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

static void reopen(struct rig *r, struct sophia_ns *n, struct sophia_launcher_pull *p,
                   uint8_t *source, int stale, int delayed)
{
    uint64_t grant = n->limits.grant_content_epoch, ticket;
    uint32_t fid = r->s.files.ctl_fid;
    struct sophia_sf_record e = {0};
    struct sophia_ns_allocation_params params = {1, 2, 4, 0, 0, 0, 0};
    uint8_t discovery[88] = "SP1D";
    if (delayed) {
        /* Exercise the SDK guard even when its caller pipelines allocation.
         * Bemenu itself waits before asking for another allocation. */
        assert(!sophia_launcher_offer(n, 9, source, discovery, 32, 1));
        rig_run(r, 8);
        assert(r->p.ring_writes == 4);
    }
    e.header.kind = SOPHIA_SF_NATIVE_CLOSED;
    e.value.native_closed = (struct sophia_sf_native_closed){61, 17, grant, 1, 11};
    deliver(r, n, &e);
    assert(!sophia_ns_allocation(n));
    e.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    e.value.allocation_result = (struct sophia_sf_allocation_result){
        .transaction = 62, .grant_connection_epoch = 17, .grant_content_epoch = grant,
        .status = 4, .reason = 12, .output_id = 2, .output_generation = 7,
        .allocation_id = 21, .allocation_generation = 5};
    deliver(r, n, &e);
    assert(!sophia_ns_facts(n, 10));
    n->facts_announced = 10;
    e.header.kind = SOPHIA_SF_NATIVE_OPENING;
    e.value.native_opening = (struct sophia_sf_native_opening){63, 17, grant, 2, 2, 8, 3, 1};
    deliver(r, n, &e);
    assert(!sophia_ns_allocate(n, &params, r->now, &ticket));
    rig_run(r, 12);
    assert(rig_outcome(r, ticket) == SOPHIA_SS_SUBMITTED);
    assert(rig_last_id(r) == 6);
    e.header.kind = SOPHIA_SF_ALLOCATION_RESULT;
    e.value.allocation_result = (struct sophia_sf_allocation_result){
        .transaction = 5, .grant_connection_epoch = 17, .grant_content_epoch = grant,
        .allocation_request_id = 2, .status = 1, .output_id = 2, .output_generation = 8,
        .allocation_id = 21, .allocation_generation = 6, .scale_generation = 2,
        .logical_width = 2, .logical_height = 4, .pixel_width = 2, .pixel_height = 4,
        .scale_numerator = 1, .scale_denominator = 1};
    deliver(r, n, &e);
    assert(sophia_launcher_offer(n, 10, source, discovery, 32, 1) == SOPHIA_9P_INVALID);
    peer_put(discovery + 4, 88, 4);
    words(discovery + 8, (uint64_t[]){17, grant, grant, 10, 21, stale ? 5 : 6, 2, 8, 2, 4}, 10);
    if (delayed) {
        struct sophia_ns_event event;
        int accepted;
        uint8_t release[96] = "SP1R";
        assert(sophia_launcher_bind(n, p, 10) == SOPHIA_9P_INVALID);
        e.header.kind = SOPHIA_SF_RESOURCE_STATUS;
        e.value.resource_status = (struct sophia_sf_resource_status){4, 17, grant, 1, 2, 4, 11, 0, 0};
        peer_record(&r->p, &e);
        rig_run(r, 8);
        assert(!sophia_ns_next(n, r->now, &event) && event.kind == SOPHIA_NS_EV_RESOURCE);
        assert(!sophia_ns_done(n));
        assert(sophia_launcher_finish(n, &accepted) == SOPHIA_9P_BUSY);
        assert(sophia_launcher_bind(n, p, 10) == SOPHIA_9P_INVALID);
        peer_put(release + 4, 96, 4);
        words(release + 8, (uint64_t[]){17, grant, grant, ++r->p.sequence, 4, 1, 2, 0, 0, 0, 11}, 11);
        peer_raw(&r->p, release, 96);
        rig_run(r, 8);
        assert(sophia_launcher_bind(n, p, 10) == SOPHIA_9P_INVALID);
        assert(!sophia_launcher_finish(n, &accepted) && !accepted);
        rig_ack(r);
    }
    r->p.discovery = discovery;
    assert(!sophia_launcher_bind(n, p, 10));
    assert(sophia_launcher_ready(n) == SOPHIA_9P_BUSY);
    assert(sophia_launcher_offer(n, 10, source, discovery, 32, 1) == SOPHIA_9P_INVALID);
    rig_run(r, 12);
    assert(!r->p.discovery && r->s.files.ctl_fid == fid);
    if (stale) {
        assert(sophia_launcher_ready(n) == SOPHIA_9P_INVALID);
        return;
    }
    assert(!sophia_launcher_ready(n));
    assert(sophia_launcher_bind(n, p, 10) == SOPHIA_9P_INVALID);
    /* Resource 2/2 is still held from the first opening. */
    assert(sophia_launcher_offer(n, 10, source, discovery, 32, 2) == SOPHIA_9P_INVALID);
    loan(r, n, 1, delayed ? 3 : 2, 0, source);
    assert(p->loan.frame == (delayed ? 5u : 4u) && p->generations[1] == 2);
}

static void run(int wrong)
{
    struct rig r = {0};
    struct sophia_9p_client wire;
    struct sophia_ss_config config = rig_config;
    struct sophia_sf_negotiated hello = {19, PEER_EPOCH, SOPHIA_LAUNCHER_PULL_MASK, 16, 128, 16, 1};
    struct sophia_ns ns;
    struct sophia_ns_config policy = {1, 20};
    struct sophia_launcher_pull p;
    struct sophia_sf_record e = {0};
    struct sophia_sf_allocation_result *a = &e.value.allocation_result;
    struct sophia_ns_event event;
    struct sophia_ns_allocation_params params = {1, 4, 2, 0, 0, 0, 0};
    uint64_t ticket;
    size_t size = sophia_ss_storage_bytes(config.msize, config.queue_bytes);
    size_t bytes = sophia_9p_storage_bytes(config.msize, 8);
    void *storage = malloc(bytes);
    uint8_t discovery[88] = "SP1D", source[32];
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
    config.offer = (struct sophia_sf_negotiate){19, 19, SOPHIA_LAUNCHER_PULL_MASK};
    assert(sophia_ss_open_fd(&r.s, r.fd[0], &config, r.storage, size) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_9p_init(&wire, r.fd[0], config.msize, 8, 32, storage, bytes));
    wire.phase = 2;
    wire.fid_count = 1;
    wire.fids[0] = 41;
    peer_bind(&r.p, 41, F_ROOT);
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
    assert(!sophia_launcher_bind(&ns, &p, 9));
    assert(sophia_launcher_bind(&ns, &p, 9) == SOPHIA_9P_INVALID);
    rig_run(&r, 16);
    if (wrong == 2) {
        assert(sophia_launcher_ready(&ns) == SOPHIA_9P_INVALID);
        goto end;
    }
    assert(!sophia_launcher_ready(&ns));
    if (wrong == 3 || wrong == 4) {
        uint8_t ctrl[96] = "SP1R";
        uint64_t grant = a->grant_content_epoch;
        assert(!sophia_launcher_offer(&ns, 9, source, discovery, 32, 1));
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
    loan(&r, &ns, 1, 1, 0, source);
    loan(&r, &ns, 2, 1, 1, source);
    loan(&r, &ns, 2, 2, 0, source);
    {
        /* The fixture supplies catalog and output publications. */
        struct sophia_ns_scene scene = {0};
        struct sophia_sf_record notice = {0};
        ns.facts_announced = 9;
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
        assert(sophia_launcher_offer(&ns, 9, source, discovery, 32, 1) == SOPHIA_9P_INVALID);
        e.header.kind = SOPHIA_SF_RESOURCE_RELEASED;
        e.value.resource_released = (struct sophia_sf_resource_released){4, 17, a->grant_content_epoch, 1, 1, 0};
        peer_record(&r.p, &e);
        rig_run(&r, 8);
        assert(!sophia_ns_next(&ns, r.now, &event) && event.current);
        assert(!sophia_ns_done(&ns));
        reopen(&r, &ns, &p, source, wrong == 5, wrong == 6);
    }
end:
    rig_close(&r);
    free(storage);
}

int main(void)
{
    int fd = memfd_create("source", MFD_ALLOW_SEALING);
    void *map;
    assert(fd >= 3 && !ftruncate(fd, SOPHIA_LAUNCHER_BYTES));
    assert(!sophia_launcher_map(fd));
    assert(!fcntl(fd, F_ADD_SEALS, F_SEAL_SEAL | F_SEAL_GROW | F_SEAL_SHRINK));
    assert((map = sophia_launcher_map(fd)));
    assert(!munmap(map, SOPHIA_LAUNCHER_BYTES));
    close(fd);
    run(1);
    run(2);
    run(3);
    run(4);
    run(5);
    run(6);
    run(0);
    puts("Launcher SP1 attached 9P, source, discovery, offer, cancellation, retirement, same-fid reopening and delayed settlement OK");
}
