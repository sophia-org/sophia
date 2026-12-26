/* FocusedLabels (Sophia t043): exact bytes, every refusal, the revision gate,
 * and the session's fetch over a scripted peer. */
#include "shell_session_peer.h"

#define ROW 64u
#define SET_BYTES (ROW + 2 * 152)

/* Written out by hand from the KDL. The Rust SDK's test has the same values;
 * only the epoch differs, to match this peer. */
static const uint8_t set_bytes[SET_BYTES] = {
    [0] = 0x70, [1] = 1, [4] = 1, [6] = 8, [8] = PEER_EPOCH, /* 368 bytes, API 1, kind 8 */
    [32] = 4, [40] = PEER_EPOCH, [48] = 5, [56] = 2, /* transaction, epoch, generation, rows */
    [ROW] = 7, [ROW + 8] = 9, [ROW + 16] = 1, [ROW + 18] = 1, /* output, present, redacted */
    [ROW + 20] = 5, [ROW + 24] = 'c', 'a', 'f', 0xc3, 0xa9,
    [ROW + 152] = 8, [ROW + 160] = 9}; /* no label */

static int decode(const uint8_t *b, size_t n, struct sophia_sf_record *r)
{
    return sophia_sf_decode_revision(b, n, 10, r);
}
static void set_and_clear_have_exact_bytes(void)
{
    struct sophia_sf_record r;
    struct sophia_sf_focused_label row;
    uint8_t rows[2 * 152], out[SET_BYTES], clear[ROW];
    size_t n;
    memset(&r, 0, sizeof(r));
    r.header.kind = SOPHIA_SF_FOCUSED_LABELS;
    r.header.epoch = PEER_EPOCH;
    r.value.focused_labels = (struct sophia_sf_focused_labels){4, PEER_EPOCH, 5, 2, rows,
                                                               sizeof(rows)};
    row = (struct sophia_sf_focused_label){7, 9, 1, 1, {(const uint8_t *)"caf\xc3\xa9", 5}};
    assert(!sophia_sf_focused_label_encode(rows, &row));
    row = (struct sophia_sf_focused_label){8, 9, 0, 0, {NULL, 0}};
    assert(!sophia_sf_focused_label_encode(rows + 152, &row));
    assert(!sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n));
    assert(n == SET_BYTES && !memcmp(out, set_bytes, n));
    assert(sophia_sf_encode_revision(out, n - 1, 10, &r, &n) == -4);

    assert(!decode(set_bytes, SET_BYTES, &r));
    assert(r.value.focused_labels.transaction == 4 && r.value.focused_labels.generation == 5 &&
           r.value.focused_labels.row_count == 2 && r.value.focused_labels.rows == set_bytes + ROW);
    assert(!sophia_sf_focused_label_decode(r.value.focused_labels.rows, &row));
    assert(row.output_id == 7 && row.output_generation == 9 && row.label_present &&
           row.label_redacted && row.label.size == 5 && !memcmp(row.label.data, "caf\xc3\xa9", 5));

    memcpy(clear, set_bytes, ROW);
    peer_put(clear, ROW, 4);
    clear[56] = 0;
    assert(!decode(clear, ROW, &r) && !r.value.focused_labels.row_count);
    assert(!sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n));
    assert(n == ROW && !memcmp(out, clear, n));
}
static void largest_object(void)
{
    uint8_t b[ROW + 17 * 152], out[4096];
    struct sophia_sf_record r;
    size_t i, n = ROW + 16 * 152;
    memset(b, 'x', sizeof(b));
    memcpy(b, set_bytes, ROW);
    for (i = 0; i < 17; i++) {
        memset(b + ROW + 152 * i, 0, 24);
        b[ROW + 152 * i] = (uint8_t)(i + 1);
        b[ROW + 152 * i + 8] = 9;
        b[ROW + 152 * i + 16] = 1;
        b[ROW + 152 * i + 20] = 128;
    }
    peer_put(b, n, 4);
    b[56] = 16;
    assert(n == 2496 && !decode(b, n, &r));
    assert(!sophia_sf_encode_revision(out, sizeof(out), 10, &r, &n) && !memcmp(b, out, n));
    peer_put(b, sizeof(b), 4);
    b[56] = 17;
    assert(decode(b, sizeof(b), &r));
}
static void malformed_fields_are_refused(void)
{
    static const struct {
        uint16_t at;
        uint8_t byte;
    } changes[] = {
        {4, 2},   /* API version */
        {8, 0},   /* header epoch */
        {16, 1},  /* an object has no submission */
        {24, 1},  /* or sequence */
        {32, 0},  /* transaction */
        {40, 2},  /* epoch differs from the header's */
        {48, 0},  /* generation */
        {56, 1},  /* fewer rows than bytes */
        {56, 3},  /* more rows than bytes */
        {58, 1},  /* reserved, both ends */
        {63, 1},
        {ROW, 0},      /* output */
        {ROW, 8},      /* the same output twice */
        {ROW + 8, 0},  /* output generation */
        {ROW + 16, 0}, /* absent, but redacted and with text */
        {ROW + 16, 2}, /* not a boolean */
        {ROW + 18, 2},
        {ROW + 20, 0},       /* present but empty */
        {ROW + 20, 4},       /* splits a character */
        {ROW + 20, 129},     /* over the text limit */
        {ROW + 22, 1},       /* text reserved */
        {ROW + 24, 7},       /* control character */
        {ROW + 151, 1},      /* padding */
        {ROW + 152 + 18, 1}, /* absent but redacted */
        {ROW + 152 + 20, 1}, /* absent with a length */
    };
    uint8_t b[SET_BYTES + 1] = {0};
    struct sophia_sf_record r, sentinel;
    struct sophia_sf_focused_label row;
    size_t i, n = 789;
    memset(&sentinel, 0xa5, sizeof(sentinel));
    for (i = 0; i < sizeof(changes) / sizeof(changes[0]); i++) {
        memcpy(b, set_bytes, SET_BYTES);
        b[changes[i].at] = changes[i].byte;
        r = sentinel;
        assert(decode(b, SET_BYTES, &r) == -1 && !memcmp(&r, &sentinel, sizeof(r)));
    }
    for (i = 0; i <= sizeof(b); i++) {
        memcpy(b, set_bytes, SET_BYTES);
        peer_put(b, i, 4);
        assert(!decode(b, i, &r) == (i == SET_BYTES));
    }
    /* U+202E, a bidirectional override. */
    memcpy(b, set_bytes, SET_BYTES);
    b[ROW + 20] = 3;
    memcpy(b + ROW + 24, "\xe2\x80\xae\0", 5);
    assert(decode(b, SET_BYTES, &r) == -1);
    /* The encoders refuse what a reader would, and leave the output alone. */
    assert(!decode(set_bytes, SET_BYTES, &r));
    r.value.focused_labels.generation = 0;
    memset(b, 0xa5, sizeof(b));
    assert(sophia_sf_encode_revision(b, sizeof(b), 10, &r, &n) == -1 && n == 789 && b[0] == 0xa5);
    row = (struct sophia_sf_focused_label){7, 9, 1, 0, {(const uint8_t *)"a\nb", 3}};
    assert(sophia_sf_focused_label_encode(b, &row) == -1 && b[0] == 0xa5);
}
static void only_revision_10_knows_the_kind(void)
{
    struct sophia_sf_record labels, r, published = {{SOPHIA_SF_OBJECT_PUBLISHED, PEER_EPOCH, 0, 1},
                                                    .value.object_published = {8, 5, 6}};
    uint8_t announced[56], b[SET_BYTES];
    uint16_t revision;
    size_t n;
    assert(!decode(set_bytes, SET_BYTES, &labels));
    assert(!sophia_sf_encode_revision(announced, sizeof(announced), 10, &published, &n));
    assert(n == 56 && announced[32] == 8 && announced[40] == 5 && announced[48] == 6);
    for (revision = 1; revision <= 13; revision++) {
        int known = revision == 10;
        assert((sophia_sf_decode_revision(set_bytes, SET_BYTES, revision, &r) == 0) == known);
        assert((sophia_sf_encode_revision(b, sizeof(b), revision, &labels, &n) == 0) == known);
        assert((sophia_sf_decode_revision(announced, sizeof(announced), revision, &r) == 0) == known);
        assert(!known || r.value.object_published.object_kind == SOPHIA_SF_FOCUSED_LABELS);
        assert((sophia_sf_encode_revision(b, sizeof(b), revision, &published, &n) == 0) == known);
    }
    assert(sophia_sf_decode(set_bytes, SET_BYTES, &r) == -1);
    assert(sophia_sf_encode(b, sizeof(b), &labels, &n) == -1);
    assert(sophia_sf_decode(announced, sizeof(announced), &r) == -1);
    assert(sophia_sf_encode(b, sizeof(b), &published, &n) == -1);
    /* A zero qid stays refused, and no other new kind came in with this one. */
    published.value.object_published.qid = 0;
    assert(sophia_sf_encode_revision(b, sizeof(b), 10, &published, &n) == -1);
    published.value.object_published = (struct sophia_sf_object_published){9, 5, 6};
    assert(sophia_sf_encode_revision(b, sizeof(b), 10, &published, &n) == -1);
}
/* A bar at one revision, granted bit 22 or not. */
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
    r->p.revision = 10; /* Only this encoder can write the announcement. */
    rig_settle(r);
    assert(sophia_ss_state(&r->s) == SOPHIA_SS_READY);
    rig_run(r, 4);
    rig_ack(r);
}
static int fetch(struct rig *r, uint64_t generation, uint64_t qid, const struct sophia_sf_record **o)
{
    unsigned i;
    int status = SOPHIA_9P_BUSY;
    assert(!sophia_ss_object(&r->s, SOPHIA_SF_FOCUSED_LABELS, generation, qid));
    for (i = 0; i < 64 && status == SOPHIA_9P_BUSY; i++) {
        rig_step(r);
        status = sophia_ss_object_result(&r->s, o);
    }
    return status;
}
static void announced_labels_are_fetched_before_ack(void)
{
    struct rig r;
    struct sophia_sf_negotiated welcome;
    struct sophia_ss_obligations owed;
    const struct sophia_sf_record *e = NULL, *o = NULL;
    uint8_t clear[ROW];
    unsigned i;
    open_bar(&r, &welcome, 10, SOPHIA_SF_CAP_FOCUSED_LABEL);
    r.p.object_data[8] = set_bytes;
    r.p.object_bytes[8] = SET_BYTES;
    r.p.object_qids[8] = 0x88;
    peer_published(&r.p, SOPHIA_SF_FOCUSED_LABELS, 5, 0x88);
    for (i = 0; i < 8 && sophia_ss_event(&r.s, &e); i++)
        rig_step(&r);
    assert(e && e->value.object_published.object_kind == SOPHIA_SF_FOCUSED_LABELS);
    assert(!sophia_ss_consume(&r.s) && sophia_ss_ack_limit(&r.s) == 2);
    assert(!sophia_ss_obligations(&r.s, &owed) && owed.objects == 0x80 && owed.blocked);
    assert(!fetch(&r, 5, 0x88, &o) && r.p.object_walks[8] == 1 && r.p.object_eofs[8] == 1);
    assert(o->value.focused_labels.row_count == 2 && sophia_ss_ack_limit(&r.s) == 3);
    /* The clear that replaces it is a whole object too. */
    memcpy(clear, set_bytes, ROW);
    peer_put(clear, ROW, 4);
    clear[48] = 6;
    clear[56] = 0;
    r.p.object_data[8] = clear;
    r.p.object_bytes[8] = ROW;
    assert(fetch(&r, 5, 0x88, &o) == SOPHIA_9P_AGAIN);
    assert(!fetch(&r, 6, 0x88, &o) && !o->value.focused_labels.row_count);
    /* Another connection's object is refused. */
    clear[8] = clear[40] = PEER_EPOCH + 1;
    assert(fetch(&r, 6, 0x88, &o) == SOPHIA_9P_INVALID);
    rig_close(&r);
}
static void ungranted_labels_fail_closed(void)
{
    static const struct {
        uint16_t revision;
        uint64_t capabilities;
    } bars[] = {{10, 0}, {9, SOPHIA_SF_CAP_FOCUSED_LABEL}, {6, SOPHIA_SF_CAP_FOCUSED_LABEL}};
    size_t i;
    for (i = 0; i < sizeof(bars) / sizeof(bars[0]); i++) {
        struct rig r;
        struct sophia_sf_negotiated welcome;
        open_bar(&r, &welcome, bars[i].revision, bars[i].capabilities);
        assert(sophia_ss_object(&r.s, SOPHIA_SF_FOCUSED_LABELS, 0, 0) == SOPHIA_9P_ARGUMENT);
        assert(!r.p.object_walks[8]);
        peer_published(&r.p, SOPHIA_SF_FOCUSED_LABELS, 5, 0x88);
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && sophia_ss_ack_limit(&r.s) == 2);
        rig_close(&r);
    }
}
int main(void)
{
    set_and_clear_have_exact_bytes();
    largest_object();
    malformed_fields_are_refused();
    only_revision_10_knows_the_kind();
    announced_labels_are_fetched_before_ack();
    ungranted_labels_fail_closed();
    puts("shell focused labels: bytes, refusals, revision gate, fetch and ack hold passed");
    return 0;
}
