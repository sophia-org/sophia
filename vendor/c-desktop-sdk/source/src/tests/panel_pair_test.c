/* A supplied role and grants. Exercise the actual 9P read/write queue on one fid. */
#include "sophia_shell_panel.h"
#include <string.h>
#include "panel_vector.h"
#include <sys/socket.h>
#include <unistd.h>

static struct sophia_panel p;
static struct sophia_9p_client wire;
static struct sophia_ss_frame_stream stream;
static int fd[2];
static uint32_t fid;
static uint8_t source[SOPHIA_PANEL_BYTES], memory[4096 * 3], request[512];
static struct sophia_sf_negotiate hello;
static struct sophia_sf_negotiated welcome;
static const struct sophia_sf_limits limits = {.grant_connection_epoch = 41,
                                               .grant_content_epoch = 42,
                                               .max_resource_bytes = SOPHIA_PANEL_BYTES,
                                               .max_width_px = 2048,
                                               .max_height_px = 1024,
                                               .max_popout_extent_px = 1024,
                                               .max_popouts_per_output = 1,
                                               .max_allocations_per_output = 2,
                                               .max_live_resources = 4,
                                               .max_resource_ids = 4,
                                               .max_candidate_surfaces = 2,
                                               .max_candidate_placements = 2,
                                               .max_candidate_targets = 8,
                                               .max_candidate_bytes = 8192};
static const struct sophia_sf_allocation_result bar = {.grant_connection_epoch = 41,
                                                       .grant_content_epoch = 42,
                                                       .status = 1,
                                                       .output_id = 8,
                                                       .output_generation = 3,
                                                       .scale_generation = 1,
                                                       .scale_numerator = 1,
                                                       .scale_denominator = 1,
                                                       .allocation_id = 1,
                                                       .allocation_generation = 1,
                                                       .pixel_width = 1920,
                                                       .pixel_height = 24,
                                                       .allowed_reservation_extent = 24};
static struct sophia_sf_allocation_result child;
static uint8_t discovery[136] = {
    'S',      'P',      '1',       'D',       136,        [8] = 41,   [16] = 42,  [24] = 43,
    [32] = 5, [40] = 1, [48] = 1,  [56] = 8,  [64] = 3,   [72] = 128, 7,          [80] = 24,
    [88] = 2, [96] = 1, [104] = 8, [112] = 3, [120] = 84, 1,          [128] = 24, 1};
static uint8_t expected[128] = {
    'S',        'P',      '1',        'O',      128,       [8] = 41,   [16] = 42, [24] = 43,  [32] = 2,
    [40] = 3,   [48] = 1, [56] = 2,   [64] = 1, [72] = 8,  [80] = 3,   [88] = 5,  [96] = 84,  1,
    [100] = 24, 1,        [104] = 80, 5,        [108] = 1, [120] = 84, 1,         [124] = 24, 1};
static uint8_t q[96] = {
    'S',      'P',      '1',       'Q', 96,        [8] = 41, [16] = 42,  [24] = 43, [32] = 12, [40] = 2,
    [48] = 3, [56] = 1, [72] = 84, 1,   [76] = 24, 1,        [80] = 128, 207,       5};
static uint8_t release[96] = {
    'S', 'P', '1', 'R', 96, [8] = 41, [16] = 42, [24] = 43, [32] = 14, [40] = 2, [48] = 3, [56] = 1};

/* The scripted peer builds its own little-endian records. It includes
 * only installed SDK headers. */
static uint64_t little(const uint8_t *p, size_t size)
{
    uint64_t value = 0;
    while (size)
        value = (value << 8) | p[--size];
    return value;
}

static void put(uint8_t *p, uint64_t value, size_t size)
{
    while (size--) {
        *p++ = (uint8_t)value;
        value >>= 8;
    }
}

static void receive(unsigned type)
{
    ssize_t n;
    assert(!sophia_9p_service(&wire, 4096));
    n = recv(fd[1], request, sizeof request, MSG_DONTWAIT);
    assert(n >= 7 && little(request, 4) == (size_t)n && request[4] == type);
    if (type == 116 || type == 118) {
        assert(little(request + 7, 4) == fid && !little(request + 11, 8));
        assert(little(request + 19, 4) == (type == 116 ? 136 : 128));
    }
}

static int reply(unsigned type, const void *data, size_t n)
{
    struct sophia_9p_reply r;
    uint8_t b[180] = {0};
    int result = 0;
    put(b, 7 + n, 4);
    b[4] = type;
    memcpy(b + 5, request + 5, 2);
    memcpy(b + 7, data, n);
    assert(write(fd[1], b, 7 + n) == (ssize_t)(7 + n));
    assert(!sophia_9p_service(&wire, 4096) && !sophia_9p_peek(&wire, &r));
    if (type == 117 || type == 119)
        result = sophia_panel_reply(&p, &r);
    assert(!sophia_9p_consume(&wire, r.handle));
    return result;
}

static int discover(size_t n, size_t corrupt)
{
    uint8_t b[140] = {0};
    receive(116);
    put(b, n, 4);
    memcpy(b + 4, discovery, n);
    b[8] = (uint8_t)n;
    if (corrupt < n)
        b[4 + corrupt] ^= 1;
    return reply(117, b, n + 4);
}

static void start(void)
{
    uint8_t body[24] = {1};
    struct sophia_9p_handle h;
    const char *name = "pixel-pull-v1";
    uint32_t root;
    memset(&p, 0, sizeof p);
    child = bar;
    child.parent_id = child.parent_generation = 1;
    child.allocation_id = 2;
    child.pixel_width = 340;
    child.pixel_height = 280;
    child.allowed_reservation_extent = 0;
    child.acknowledged_anchor_width = child.acknowledged_anchor_height = 24;
    discovery[96] = 1;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, fd));
    assert(!sophia_9p_init(&wire, fd[0], 4096, 1, 4, memory, sizeof memory));
    assert(!sophia_9p_version(&wire, &h));
    receive(100);
    assert(!reply(101, request + 7, 14));
    assert(!sophia_9p_attach(&wire, "", "", &h, &root));
    receive(104);
    assert(!reply(105, body + 1, 13));
    assert(!sophia_9p_walk(&wire, root, &name, 1, &h, &fid));
    receive(110);
    assert(!reply(111, body, 15));
    assert(!sophia_9p_lopen(&wire, fid, 2, &h));
    receive(12);
    assert(!reply(13, body + 1, 17));
}

static void stop(void)
{
    close(fd[0]);
    close(fd[1]);
}

static int bind_bar(struct sophia_sf_negotiate h, struct sophia_sf_negotiated w, size_t cap)
{
    return sophia_panel_bind(&p, &wire, fid, &h, &w, &limits, &bar, 43, 5, source, cap);
}

static void ready(void)
{
    start();
    assert(!bind_bar(hello, welcome, sizeof source));
    assert(!sophia_panel_ready(&p) && !discover(88, 136) && sophia_panel_ready(&p));
}

static void invalid(void)
{
    struct sophia_sf_allocation_result a;
    unsigned i;
    start();
    for (i = 0; i < 64; ++i) {
        struct sophia_sf_negotiate h = hello;
        struct sophia_sf_negotiated w = welcome;
        h.required_capabilities ^= UINT64_C(1) << i;
        w.capabilities ^= UINT64_C(1) << i;
        assert(bind_bar(h, welcome, sizeof source) && bind_bar(hello, w, sizeof source));
    }
    assert(bind_bar(hello, welcome, sizeof source - 1));
    assert(!bind_bar(hello, welcome, sizeof source) && discover(136, 136));
    stop();
    ready();
    a = child;
    ++a.parent_generation;
    assert(sophia_panel_popout(&p, &a));
    a = child;
    ++a.output_generation;
    assert(sophia_panel_popout(&p, &a));
    a = child;
    ++a.scale_numerator;
    assert(sophia_panel_popout(&p, &a));
    a = child;
    a.pixel_width = 1025;
    assert(sophia_panel_popout(&p, &a));
    assert(sophia_panel_ready(&p));
    stop();
    for (i = 0; i < 136; ++i) {
        ready();
        assert(!sophia_panel_popout(&p, &child));
        assert(!sophia_panel_fill(&p, 2, 1, 380800));
        assert(discover(136, i) && !sophia_panel_ready(&p));
        stop();
    }
}

static void lend(unsigned target, unsigned id, unsigned gen)
{
    const struct sophia_sf_allocation_result *a = &p.site[target];
    size_t bytes = a->pixel_width * a->pixel_height * 4;
    assert(!sophia_panel_fill(&p, a->allocation_id, a->allocation_generation, bytes - 1));
    assert(sophia_panel_fill(&p, a->allocation_id, a->allocation_generation, bytes) == source);
    memset(source, 42, bytes);
    assert(!sophia_panel_offer(&p, id, gen));
    receive(118);
    assert(!sophia_panel_fill(&p, 1, 1, 184320));
    assert(little(request + 23 + 32, 8) == p.loan.frame);
    if (target && p.loan.frame == 2)
        assert(!memcmp(request + 23, expected, 128));
}

static void request_copy(uint64_t seq)
{
    uint8_t b[96];
    const uint8_t *o = request + 23;
    memcpy(b, q, sizeof b);
    put(b + 32, seq, 8);
    memcpy(b + 40, o + 32, 24);
    memcpy(b + 64, o + 112, 16);
    put(b + 80, little(o + 104, 4) * little(o + 100, 4), 8);
    assert(!sophia_panel_event(&p, b, sizeof b, seq));
}

static int status(uint64_t seq, int cancel)
{
    struct sophia_sf_record event = {0};
    const uint8_t *o = request + 23;
    uint8_t b[88];
    size_t n;
    event.header = (struct sophia_sf_header){SOPHIA_SF_RESOURCE_STATUS, 41, 0, seq};
    event.value.resource_status =
        (struct sophia_sf_resource_status){little(o + 32, 8),
                                           41,
                                           42,
                                           little(o + 40, 8),
                                           little(o + 48, 8),
                                           cancel ? 4 : 2,
                                           cancel ? 11 : 0,
                                           0,
                                           cancel ? 0 : little(o + 104, 4) * little(o + 100, 4)};
    assert(!sophia_sf_encode(b, sizeof b, &event, &n) && n == 88);
    return sophia_panel_event(&p, b, n, seq);
}

static void settle(uint64_t seq, int cancel, int late_write)
{
    uint8_t b[96], count[4] = {128};
    if (!late_write)
        assert(!reply(119, count, 4));
    assert(!status(seq, cancel) && !sophia_panel_ready(&p));
    memcpy(b, release, sizeof b);
    put(b + 32, seq + 1, 8);
    memcpy(b + 40, request + 23 + 32, 24);
    b[88] = cancel ? 11 : 0;
    assert(!sophia_panel_event(&p, b, sizeof b, seq + 1));
    if (late_write)
        assert(!sophia_panel_ready(&p) && !reply(119, count, 4));
    assert(sophia_panel_ready(&p));
}

static void open_child(void)
{
    assert(!sophia_panel_popout(&p, &child));
    assert(!discover(136, 136));
}

static void loans(void)
{
    uint8_t count[4] = {127};
    int after;
    ready();
    lend(0, 1, 1);
    assert(status(1, 0) && !sophia_panel_ready(&p));
    stop();
    ready();
    lend(0, 1, 1);
    assert(reply(119, count, 4) && !sophia_panel_ready(&p));
    stop();
    ready();
    lend(0, 1, 1);
    assert(sophia_panel_event(&p, release, 96, 14));
    stop();
    ready();
    lend(0, 1, 1);
    request_copy(1);
    assert(!status(2, 1));
    {
        uint8_t wrong[96] = {'S',       'P',       '1',      'R',      96,       [8] = 41,
                             [16] = 42, [24] = 43, [32] = 3, [40] = 1, [48] = 1, [56] = 1};
        assert(sophia_panel_event(&p, wrong, sizeof wrong, 3) && !sophia_panel_ready(&p));
    }
    stop();
    for (after = 0; after < 2; ++after) {
        ready();
        open_child();
        lend(1, 3, 1);
        if (after)
            request_copy(1);
        assert(sophia_panel_release_popout(&p, 2, 2));
        assert(!sophia_panel_release_popout(&p, 2, 1));
        assert(!sophia_panel_fill(&p, 1, 1, 184320));
        settle(2, 1, after);
        assert(!sophia_panel_fill(&p, 2, 1, 380800));
        assert(sophia_panel_fill(&p, 1, 1, 184320) && sophia_panel_offer(&p, 3, 2));
        sophia_panel_abort(&p);
        assert(sophia_panel_popout(&p, &child));
        ++child.allocation_generation;
        ++discovery[96];
        open_child();
        assert(sophia_panel_fill(&p, 2, 2, 380800));
        assert(sophia_panel_offer(&p, 3, 1) && sophia_panel_offer(&p, 3, 3) && !sophia_panel_offer(&p, 3, 2));
        receive(118);
        request_copy(4);
        settle(5, 0, 0);
        stop();
    }
}

static struct sophia_sf_record scene(uint64_t n, unsigned count)
{
    struct sophia_sf_record r = {0};
    struct sophia_sf_candidate *c = &r.value.frame.commit.candidate;
    r.header = (struct sophia_sf_header){SOPHIA_SFT_COMMIT, 41, n, 0};
    c->transaction = 100 + n;
    c->grant_connection_epoch = 41;
    c->grant_content_epoch = 42;
    c->output_id = 8;
    c->output_generation = 3;
    c->facts_generation = 5;
    c->candidate_generation = n;
    c->pacing_permit = c->interaction_generation = 1;
    c->surface_count = c->placement_count = count;
    c->surfaces[0] = (struct sophia_sf_content_surface){.allocation_id = 1,
                                                        .allocation_generation = 1,
                                                        .scale_generation = 1,
                                                        .role = 1,
                                                        .edge = 1,
                                                        .reservation_extent = 24,
                                                        .parent_surface_index = UINT16_MAX};
    c->surfaces[1] = (struct sophia_sf_content_surface){.allocation_id = 2,
                                                        .allocation_generation = 1,
                                                        .scale_generation = 1,
                                                        .role = 2,
                                                        .edge = 1,
                                                        .anchor_width = 24,
                                                        .anchor_height = 24};
    c->placements[0] = (struct sophia_sf_content_placement){1, 1, 0, 0, 0};
    c->placements[1] = (struct sophia_sf_content_placement){3, 1, 1, 0, 0};
    return r;
}

static int commit(struct sophia_sf_record r)
{
    struct sophia_sft_record decoded;
    uint8_t b[512];
    size_t n;
    int rc = sophia_panel_commit(&p, &stream, &r, b, sizeof b, &n);
    if (!rc) {
        assert(!sophia_ss_frame_has_credit(&stream));
        assert(!sophia_panel_decode(SOPHIA_PANEL_WELCOME, b, n, &decoded));
        assert(sophia_panel_decode(0x10040783, b, n, &decoded));
        if (r.value.frame.commit.candidate.surface_count == 2) {
            assert(!sophia_sft_record_bytes(&decoded, 13));
            assert(sophia_sft_decode(b, n, SOPHIA_SFT_REQUEST, 13, sizeof b, &decoded));
            assert(sophia_panel_decode(SOPHIA_PANEL_WELCOME, b, n - 1, &decoded));
            assert(sophia_panel_encode(SOPHIA_PANEL_REQUIRED, &decoded, b, sizeof b, &n));
        }
    }
    return rc;
}

static void terminal(unsigned n, unsigned reason)
{
    struct sophia_sf_record r = {0};
    struct sophia_sft_outcome *o = &r.value.frame.outcome;
    r.header = (struct sophia_sf_header){SOPHIA_SFT_OUTCOME, 41, 0, 40 + n};
    o->stream_id = o->allocation_id = o->allocation_generation = 1;
    o->facts_generation = 5;
    o->candidate = (struct sophia_sf_candidate_outcome){
        100 + n, 41, 42, n, 8, 3, reason ? 3 : 2, reason, reason ? 0 : 20 + n, 1, 1};
    o->credit_expires_msec = 300;
    assert(!sophia_panel_outcome(&p, &stream, &r) && sophia_ss_frame_has_credit(&stream));
}

static void frames(unsigned reason)
{
    struct sophia_sf_record r;
    struct sophia_sf_resource_released released = {700, 41, 42, 3, 1, 0};
    struct sophia_sf_resource_retire retire = {701, 41, 42, 5, 1};
    struct sophia_sft_commit *v;
    ready();
    stream = (struct sophia_ss_frame_stream){
        .state = SOPHIA_SS_FRAME_OPEN, .credit = 1, .key = {41, 42, 8, 3, 1, 1, 5, 1}};
    lend(0, 1, 1);
    request_copy(4);
    settle(5, 0, 1);
    assert(!commit(scene(1, 1)));
    terminal(1, 0);
    open_child();
    lend(1, 3, 1);
    assert(!sophia_panel_event(&p, q, 96, 12));
    assert(!status(13, 0));
    assert(!sophia_panel_event(&p, release, 96, 14) && !sophia_panel_ready(&p));
    assert(!reply(119, (uint8_t[]){128, 0, 0, 0}, 4));
    assert(sophia_panel_ready(&p));
    assert(sophia_panel_fill(&p, 1, 1, 184320) && sophia_panel_offer(&p, 2, 1));
    sophia_panel_abort(&p);
    lend(0, 4, 1);
    request_copy(15);
    settle(16, 0, 0);
    r = scene(2, 2);
    v = &r.value.frame.commit;
    v->candidate.placements[0].resource_id = 4;
    assert(commit(r)); /* Two changed pictures. */
    r = scene(2, 2);
    v->candidate.surfaces[1].anchor_width++;
    assert(commit(r));
    r = scene(2, 2);
    v->candidate.surfaces[1].parent_surface_index = 1;
    assert(commit(r));
    r = scene(2, 2);
    v->candidate.surfaces[0].edge = 2;
    assert(commit(r));
    r = scene(2, 2);
    v->candidate.placements[1].destination_x_px = 1;
    assert(commit(r));
    r = scene(2, 2);
    v->has_image = 1;
    assert(commit(r));
    assert(!commit(scene(2, 2)));
    terminal(2, 0);
    lend(1, 5, 1);
    request_copy(18);
    settle(19, 0, 1);
    r = scene(3, 2);
    v->candidate.placements[1].resource_id = 5;
    v->has_retire = 1;
    v->retire = (struct sophia_sft_retire){699, 3, 1};
    assert(!commit(r));
    assert(!sophia_panel_release_popout(&p, 2, 1));
    terminal(3, reason);
    assert(!sophia_panel_retiring(&p, &retire));
    assert(!sophia_panel_returned(&p, &(struct sophia_sf_resource_released){701, 41, 42, 5, 1, 0}));
    assert(commit(scene(4, 2)) && commit(scene(4, 1)));
    r = scene(4, 1);
    v->has_retire = 1;
    v->retire = (struct sophia_sft_retire){700, 3, 1};
    assert(!commit(r) && sophia_panel_returned(&p, &released));
    terminal(4, 0);
    assert(!p.shown[1] && p.shown[0]->id == 1 && p.loan.frame == 4);
    assert(sophia_panel_fill(&p, 1, 1, 184320) && sophia_panel_offer(&p, 6, 1));
    sophia_panel_abort(&p);
    assert(!sophia_panel_returned(&p, &released) && sophia_panel_returned(&p, &released));
    stop();
}

static void negotiation(void)
{
    struct sophia_sf_record r = {0};
    uint8_t bytes[128];
    size_t n;
    r.header = (struct sophia_sf_header){SOPHIA_SF_NEGOTIATE, 41, 1, 0};
    r.value.negotiate = sophia_panel_hello();
    assert(!sophia_sf_encode(bytes, sizeof bytes, &r, &n));
    assert(!sophia_sf_decode(bytes, n, &r));
    hello = r.value.negotiate;
    assert(hello.minimum_revision == 19 && hello.maximum_revision == 19);
    assert(hello.required_capabilities == UINT64_C(0x30040781));
    r.header = (struct sophia_sf_header){SOPHIA_SF_NEGOTIATED, 41, 0, 1};
    r.value.negotiated = (struct sophia_sf_negotiated){19, 41, UINT64_C(0x30040783), 16, 128, 16, 1};
    assert(!sophia_sf_encode(bytes, sizeof bytes, &r, &n));
    assert(!sophia_sf_decode(bytes, n, &r));
    welcome = r.value.negotiated;
}

int main(int argc, char **argv)
{
    assert(argc == 1 || argc == 2);
    if (argc == 2) {
        FILE *f = fopen(argv[1], "r");
        assert(f);
        vector(f, discovery, sizeof discovery);
        vector(f, expected, sizeof expected);
        vector(f, q, sizeof q);
        vector(f, release, sizeof release);
        assert(fgetc(f) == EOF && !fclose(f));
    }
    negotiation();
    invalid();
    loans();
    frames(1);
    frames(8);
    frames(11);
    puts("SP1 pair: same fid, exact binding, one source, cancellation, mixed scenes and dismissal "
         "passed");
    return 0;
}
