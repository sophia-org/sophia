/* The workspace wheel (Sophia t040): exact bytes, every refusal, the revision
 * gate, and a step and its acknowledgement over a scripted peer. */
#include "shell_session_peer.h"

/* Written out by hand from the KDL. The Rust SDK's test has the same values;
 * only the epoch differs, to match this peer. */
static const uint8_t steps_bytes[152] = {
    [0] = 152, [4] = 1, [6] = 59, [8] = PEER_EPOCH, [24] = 6, /* 152 bytes, API 1, sequence 6 */
    [32] = 7, [40] = PEER_EPOCH, [48] = 8, [56] = 9, [64] = 10, [72] = 11, [80] = 12,
    [88] = 13, [96] = 14, [104] = 15, [112] = 16, [120] = 17, [128] = 18, [136] = 19,
    [144] = 0xfe, 0xff}; /* steps -2 */
static const uint8_t step_bytes[72] = {
    [0] = 72, [4] = 1, [6] = 0x1a, 1, [8] = PEER_EPOCH, [16] = 5, /* kind 282, submission 5 */
    [32] = 20, [40] = PEER_EPOCH, [48] = 8, [56] = 19, [64] = 21};

static struct sophia_sf_record steps_record(int16_t steps)
{
    struct sophia_sf_record r;
    memset(&r, 0, sizeof(r));
    r.header = (struct sophia_sf_header){SOPHIA_SF_WHEEL_STEPS, PEER_EPOCH, 0, 6};
    r.value.wheel_steps = (struct sophia_sf_wheel_steps){
        {.transaction = 7,
         .grant_connection_epoch = PEER_EPOCH,
         .grant_content_epoch = 8,
         .output_id = 9,
         .output_generation = 10,
         .candidate_generation = 11,
         .presentation_epoch = 12,
         .interaction_generation = 13,
         .allocation_id = 14,
         .allocation_generation = 15,
         .target_id = 16,
         .target_generation = 17,
         .action_id = 18,
         .event_id = 19},
        steps};
    return r;
}
static struct sophia_sf_record step_record(void)
{
    struct sophia_sf_record r;
    memset(&r, 0, sizeof(r));
    r.header = (struct sophia_sf_header){SOPHIA_SF_INDICATOR_STEP, PEER_EPOCH, 5, 0};
    r.value.indicator_step = (struct sophia_sf_indicator_step){20, PEER_EPOCH, 8, 19, 21};
    return r;
}
static int decode(const uint8_t *b, size_t n, struct sophia_sf_record *r)
{
    return sophia_sf_decode_revision(b, n, 10, r);
}
static void both_records_have_exact_bytes(void)
{
    struct sophia_sf_record want = steps_record(-2), r;
    uint8_t out[152];
    size_t n;
    assert(!sophia_sf_encode_revision(out, sizeof(out), 10, &want, &n));
    assert(n == 152 && !memcmp(out, steps_bytes, n));
    assert(!decode(steps_bytes, sizeof(steps_bytes), &r));
    assert(r.value.wheel_steps.steps == -2 && !r.value.wheel_steps.ack.disposition &&
           r.value.wheel_steps.ack.event_id == 19 && r.header.sequence == 6);
    assert(!sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n) &&
           !memcmp(out, steps_bytes, n));
    assert(sophia_sf_encode_revision(out, 151, 10, &want, &n) == -4);

    want = step_record();
    assert(!sophia_sf_encode_revision(out, sizeof(out), 10, &want, &n));
    assert(n == 72 && !memcmp(out, step_bytes, n));
    assert(!decode(step_bytes, sizeof(step_bytes), &r));
    assert(r.value.indicator_step.transaction == 20 && r.value.indicator_step.event_id == 19 &&
           r.value.indicator_step.snapshot_generation == 21 && r.header.submission == 5);
    assert(sophia_sf_encode_revision(out, 71, 10, &want, &n) == -4);
}
static void the_count_is_signed_bounded_and_never_zero(void)
{
    static const struct {
        int16_t steps;
        int ok;
    } counts[] = {{-16, 1}, {-1, 1}, {1, 1}, {16, 1}, {0, 0}, {17, 0}, {-17, 0},
                  {INT16_MIN, 0}, {INT16_MAX, 0}};
    size_t i, n;
    for (i = 0; i < sizeof(counts) / sizeof(counts[0]); i++) {
        struct sophia_sf_record want = steps_record(counts[i].steps), r;
        uint8_t b[152], out[152];
        memcpy(b, steps_bytes, sizeof(b));
        peer_put(b + 144, (uint16_t)counts[i].steps, 2);
        assert((!decode(b, sizeof(b), &r)) == counts[i].ok);
        assert(!counts[i].ok || r.value.wheel_steps.steps == counts[i].steps);
        assert((!sophia_sf_encode_revision(out, sizeof(out), 10, &want, &n)) == counts[i].ok);
        assert(!counts[i].ok || !memcmp(out, b, sizeof(b)));
    }
}
/* Every byte here is refused, and the destination is left alone. */
static void refused_at(const uint8_t *good, size_t n, size_t at, uint8_t byte)
{
    struct sophia_sf_record r, sentinel;
    uint8_t b[152];
    memcpy(b, good, n);
    b[at] = byte;
    memset(&sentinel, 0xa5, sizeof(sentinel));
    r = sentinel;
    assert(decode(b, n, &r) == -1 && !memcmp(&r, &sentinel, sizeof(r)));
}
static void malformed_fields_are_refused(void)
{
    struct sophia_sf_record r;
    uint8_t b[160], out[152];
    size_t at, n = 789;
    for (at = 32; at < 144; at += 8)
        refused_at(steps_bytes, 152, at, 0);
    for (at = 146; at < 152; at++)
        refused_at(steps_bytes, 152, at, 1);
    for (at = 32; at < 72; at += 8)
        refused_at(step_bytes, 72, at, 0);
    /* API, epoch against the grant's, and the event and candidate headers. */
    refused_at(steps_bytes, 152, 4, 2);
    refused_at(steps_bytes, 152, 40, PEER_EPOCH + 1);
    refused_at(steps_bytes, 152, 16, 1);
    refused_at(steps_bytes, 152, 24, 0);
    refused_at(step_bytes, 72, 4, 2);
    refused_at(step_bytes, 72, 40, PEER_EPOCH + 1);
    refused_at(step_bytes, 72, 16, 0);
    refused_at(step_bytes, 72, 24, 1);
    for (at = 0; at <= sizeof(b); at++) {
        memset(b, 0, sizeof(b));
        memcpy(b, steps_bytes, 152);
        peer_put(b, at, 4);
        assert(!decode(b, at, &r) == (at == 152));
        memset(b, 0, sizeof(b));
        memcpy(b, step_bytes, 72);
        peer_put(b, at, 4);
        assert(!decode(b, at, &r) == (at == 72));
    }
    /* The encoder refuses what a reader would. */
    memset(out, 0xa5, sizeof(out));
    r = steps_record(1);
    r.value.wheel_steps.ack.target_id = 0;
    assert(sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n) == -1);
    r = steps_record(1);
    r.value.wheel_steps.ack.disposition = 1;
    assert(sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n) == -1);
    r = step_record();
    r.value.indicator_step.snapshot_generation = 0;
    assert(sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n) == -1);
    assert(n == 789 && out[0] == 0xa5);
}
static void only_revision_10_carries_or_receipts_them(void)
{
    struct sophia_sf_record steps = steps_record(-2), step = step_record(), r,
                            receipt = {{SOPHIA_SF_SUBMITTED, PEER_EPOCH, 0, 1},
                                       .value.submitted = {5, SOPHIA_SF_INDICATOR_STEP}};
    uint8_t receipted[48], b[152];
    uint16_t revision;
    size_t n;
    assert(!sophia_sf_encode_revision(receipted, sizeof(receipted), 10, &receipt, &n) && n == 48);
    for (revision = 1; revision <= 13; revision++) {
        int known = revision == 10;
        assert((!sophia_sf_decode_revision(steps_bytes, 152, revision, &r)) == known);
        assert((!sophia_sf_decode_revision(step_bytes, 72, revision, &r)) == known);
        assert((!sophia_sf_decode_revision(receipted, 48, revision, &r)) == known);
        assert(!known || r.value.submitted.candidate_kind == SOPHIA_SF_INDICATOR_STEP);
        assert((!sophia_sf_encode_revision(b, sizeof(b), revision, &steps, &n)) == known);
        assert((!sophia_sf_encode_revision(b, sizeof(b), revision, &step, &n)) == known);
        assert((!sophia_sf_encode_revision(b, sizeof(b), revision, &receipt, &n)) == known);
    }
    assert(sophia_sf_decode(steps_bytes, 152, &r) == -1 && sophia_sf_decode(step_bytes, 72, &r) == -1);
    assert(sophia_sf_encode(b, sizeof(b), &steps, &n) == -1);
    assert(sophia_sf_encode(b, sizeof(b), &step, &n) == -1);
}
/* A bar at one revision, granted bit 21 or not. */
static void open_bar(struct rig *r, struct sophia_sf_negotiated *welcome, uint16_t revision,
                     uint64_t capabilities)
{
    struct sophia_ss_config c = rig_config;
    c.offer = (struct sophia_sf_negotiate){revision, revision, capabilities};
    *welcome = (struct sophia_sf_negotiated){.selected_revision = revision,
                                             .connection_epoch = PEER_EPOCH,
                                             .capabilities = capabilities,
                                             .max_descriptors = 16,
                                             .max_label_bytes = 128,
                                             .max_pending_activations = 16,
                                             .limits_published = 1};
    rig_start(r, &c);
    r->p.welcome_override = welcome;
    r->p.revision = 10; /* Only this encoder can write the event. */
    rig_settle(r);
    assert(sophia_ss_state(&r->s) == SOPHIA_SS_READY);
    rig_run(r, 4);
    rig_ack(r);
}
static void a_step_is_written_before_its_acknowledgement(void)
{
    struct rig r;
    struct sophia_sf_negotiated welcome;
    struct sophia_sf_record event = steps_record(-2), group[2];
    const struct sophia_sf_record *e = NULL;
    uint64_t first;
    unsigned i;
    open_bar(&r, &welcome, 10, SOPHIA_SF_CAP_WORKSPACE_WHEEL);
    peer_record(&r.p, &event);
    for (i = 0; i < 8 && sophia_ss_event(&r.s, &e); i++)
        rig_step(&r);
    assert(e && e->header.kind == SOPHIA_SF_WHEEL_STEPS && e->value.wheel_steps.steps == -2);
    group[0] = step_record();
    memset(&group[1], 0, sizeof(group[1]));
    group[1].header.kind = SOPHIA_SF_ACTION_ACK;
    group[1].value.action_ack = e->value.wheel_steps.ack;
    group[1].value.action_ack.disposition = 1;
    assert(!sophia_ss_consume(&r.s));
    rig_ack(&r);
    assert(sophia_ss_record_bytes(&group[0]) == 72);

    /* A step for another connection admits nothing, not even the ack. */
    group[0].value.indicator_step.grant_connection_epoch++;
    assert(sophia_ss_submit(&r.s, group, 2, &first) == SOPHIA_9P_INVALID);
    group[0] = step_record();
    assert(!sophia_ss_submit(&r.s, group, 2, &first));
    assert(rig_until(&r, first, 64) == SOPHIA_SS_SUBMITTED);
    assert(r.p.staged_used == 72 && peer_get(r.p.staged + 6, 2) == SOPHIA_SF_INDICATOR_STEP);
    assert(!memcmp(r.p.staged + 32, step_bytes + 32, 40));
    rig_ack(&r);
    assert(rig_until(&r, first + 1, 64) == SOPHIA_SS_SUBMITTED);
    assert(r.p.staged_used == 152 && peer_get(r.p.staged + 6, 2) == SOPHIA_SF_ACTION_ACK);
    /* The two bodies share every byte up to the count. */
    assert(!memcmp(r.p.staged + 32, steps_bytes + 32, 112) && r.p.staged[144] == 1);
    rig_close(&r);
}
static void ungranted_wheel_fails_closed(void)
{
    static const struct {
        uint16_t revision;
        uint64_t capabilities;
    } bars[] = {{10, 0},
                {10, SOPHIA_SF_CAP_FOCUSED_LABEL},
                {9, SOPHIA_SF_CAP_WORKSPACE_WHEEL},
                {6, SOPHIA_SF_CAP_WORKSPACE_WHEEL}};
    size_t i;
    for (i = 0; i < sizeof(bars) / sizeof(bars[0]); i++) {
        struct rig r;
        struct sophia_sf_negotiated welcome;
        struct sophia_sf_record event = steps_record(1), step = step_record();
        uint64_t ticket;
        open_bar(&r, &welcome, bars[i].revision, bars[i].capabilities);
        assert(sophia_ss_submit(&r.s, &step, 1, &ticket) == SOPHIA_9P_ARGUMENT);
        peer_record(&r.p, &event);
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && sophia_ss_ack_limit(&r.s) == 2);
        rig_close(&r);
    }
}
int main(void)
{
    both_records_have_exact_bytes();
    the_count_is_signed_bounded_and_never_zero();
    malformed_fields_are_refused();
    only_revision_10_carries_or_receipts_them();
    a_step_is_written_before_its_acknowledgement();
    ungranted_wheel_fails_closed();
    puts("shell workspace wheel: bytes, refusals, revision gate, step and ack order passed");
    return 0;
}
