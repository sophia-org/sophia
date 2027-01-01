/* Reading output-bindings at draft revision 22, built with OUTPUT_BAR=1. The
 * host is scripted; none offers the revision yet. Its records are shared with
 * the Rust SDK and written from the layout, not by a codec. */
#include "shell_session_peer.h"
#include "../r22/pixels.h"
#include "sophia_shell_output_bar.h"

enum { BINDINGS = SF_R22_OUTPUT_BINDINGS, ROOM = 1100, ROWS = 32 };
static const struct sophia_sf_negotiated welcome = {22, PEER_EPOCH, SF_R22_BASE | 2, 16, 128, 16, 1};
static struct sophia_9p_client wire;
static uint8_t wire_memory[70000];
static struct row {
    char name[32], record[12], session[12], result[8];
    uint8_t bytes[ROOM];
    size_t size;
} rows[ROWS];
static unsigned row_count;

static void load(void)
{
    static char line[4096];
    FILE *f = fopen("src/tests/shell_r22_objects.tsv", "r");
    assert(f);
    while (fgets(line, sizeof line, f)) {
        struct row *r = &rows[row_count];
        const char *s;
        unsigned v;
        int used;
        if (*line == '#')
            continue;
        assert(row_count++ < ROWS);
        assert(sscanf(line, "%31s %*s %11s %11s %7s %n", r->name, r->record, r->session, r->result,
                      &used) == 4);
        for (s = line + used; sscanf(s, "%2x", &v) == 1; s += 2) {
            assert(r->size < ROOM);
            r->bytes[r->size++] = (uint8_t)v;
        }
        assert(*s == '\n');
    }
    fclose(f);
    assert(row_count == 27);
}
static const struct row *row(const char *name)
{
    unsigned i;
    for (i = 0; i < row_count; i++)
        if (!strcmp(rows[i].name, name))
            return &rows[i];
    fprintf(stderr, "no row %s\n", name);
    abort();
}
static void serve(struct rig *r, unsigned kind, const char *name, uint64_t qid)
{
    r->p.object_data[kind] = row(name)->bytes;
    r->p.object_bytes[kind] = row(name)->size;
    r->p.object_qids[kind] = qid;
}
/* The row as the next event of this journal, or only its first `part` bytes. */
static void say_part(struct rig *r, const char *name, size_t part)
{
    uint8_t b[ROOM];
    memcpy(b, row(name)->bytes, row(name)->size);
    peer_put(b + 24, ++r->p.sequence, 8);
    peer_raw(&r->p, b, part);
}
static void say(struct rig *r, const char *name) { say_part(r, name, row(name)->size); }
/* SP2D with one bar, or with no row. */
static uint8_t targets[360];
static int program; /* r22_bars_test.c: the program takes the events */
static void serve_targets(struct rig *r, unsigned count)
{
    static const uint64_t bar[8] = {0x61, 1, 1, 1, 1920, 32, 1, 1 | UINT64_C(1) << 32};
    unsigned i;
    memset(targets, 0, sizeof targets);
    memcpy(targets, "SP2D", 4);
    peer_put(targets + 4, 40 + 64 * count, 4);
    peer_put(targets + 8, PEER_EPOCH, 8);
    peer_put(targets + 16, 3, 8);
    peer_put(targets + 24, 3, 8);
    peer_put(targets + 32, count, 4);
    for (i = 0; i < 8; i++)
        peer_put(targets + 40 + 8 * i, bar[i], 8);
    r->p.targets = targets;
    r->p.targets_bytes = 40 + 64 * count;
}
static int attach(struct rig *r, const struct sophia_ss_config *c)
{
    return sophia_ss_open_attached(&r->s, &wire, 41, c, r->storage,
                                   sophia_ss_storage_bytes(4096, 8192));
}
static uint64_t extensions;
static struct sophia_ss_config asks(void)
{
    struct sophia_ss_config c = rig_config;
    c.offer = sf_r22_session_hello(extensions);
    return c;
}
static void admit(struct rig *r)
{
    memset(r, 0, sizeof *r);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, r->fd));
    r->storage = malloc(sophia_ss_storage_bytes(4096, 8192));
    assert(r->storage);
    r->p.fd = r->fd[1];
    r->p.attached_only = r->p.require_custody_ack = 1;
    r->p.welcome_override = &welcome;
    r->now = 1000;
    assert(!sophia_9p_init(&wire, r->fd[0], 4096, 8, 32, wire_memory,
                           sophia_9p_storage_bytes(4096, 8)));
    wire.phase = 2;
    wire.fid_count = 1;
    wire.fids[0] = 41;
    peer_bind(&r->p, 41, F_ROOT);
    serve(r, SOPHIA_SF_LIMITS, "limits", 0x101);
    serve_targets(r, 0);
}
static void open_bar(struct rig *r)
{
    struct sophia_ss_config c = asks();
    admit(r);
    assert(!attach(r, &c));
    assert(!sf_r22_session_limits(&r->s));
    /* Before negotiation the file can be neither asked for nor walked. */
    assert(sophia_sf_client_object(&r->s.files, BINDINGS, 0, 0) == SOPHIA_9P_ARGUMENT);
    rig_settle(r);
    assert(sophia_ss_state(&r->s) == SOPHIA_SS_READY && !r->p.object_walks[BINDINGS]);
    rig_ack(r);
    assert(sf_r22_session_limits(&r->s)->max_bar_sources == 3);
    assert(!sf_r22_session_bindings(&r->s));
    r->p.bindings_shown = 1;
}
/* Consumes the next announcement, which must be of this object. */
static void hear(struct rig *r, uint16_t kind, uint64_t generation, uint64_t qid)
{
    const struct sophia_sf_record *e = NULL;
    unsigned i;
    for (i = 0; i < 8 && sophia_ss_event(&r->s, &e); i++)
        rig_step(r);
    assert(e && e->header.kind == SOPHIA_SF_OBJECT_PUBLISHED);
    assert(e->value.object_published.object_kind == kind &&
           e->value.object_published.generation == generation &&
           e->value.object_published.qid == qid);
    assert(!sophia_ss_consume(&r->s));
}
static int result(struct rig *r, const struct sophia_sf_record **o)
{
    int status = SOPHIA_9P_BUSY;
    unsigned i;
    for (i = 0; i < 400 && status == SOPHIA_9P_BUSY; i++) {
        rig_step(r);
        status = sophia_ss_object_result(&r->s, o);
    }
    return status;
}
static int fetch(struct rig *r, uint16_t kind, uint64_t generation, uint64_t qid)
{
    const struct sophia_sf_record *o = NULL;
    int status = sophia_ss_object(&r->s, kind, generation, qid);
    if (!status)
        status = result(r, &o);
    assert(!!o == !status && (!o || o->header.kind == kind));
    return status;
}
static uint64_t revision(const struct rig *r)
{
    const struct sf_r22_bindings *v = sf_r22_session_bindings(&r->s);
    return v ? v->bindings_revision : 0;
}
static void open_first(struct rig *r)
{
    open_bar(r);
    serve(r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
    serve(r, BINDINGS, "bindings-1", 0x901);
    say(r, "say-outputs-5");
    say(r, "say-bindings-1");
    hear(r, SOPHIA_SF_OUTPUTS, 5, 0x501);
    assert(!fetch(r, SOPHIA_SF_OUTPUTS, 5, 0x501));
    hear(r, BINDINGS, 5, 0x901);
}

static void offers(void)
{
    struct rig r;
    struct sophia_ss_config c = asks(), v;
    unsigned i;
    assert(c.offer.minimum_revision == 22 && c.offer.maximum_revision == 22 &&
           c.offer.required_capabilities == UINT64_C(0x430040781));
    admit(&r);
    for (i = 0; i < 64; i++) {
        v = c;
        v.offer.required_capabilities ^= UINT64_C(1) << i;
        if (i == 30) { /* TARGET_POINTER, the one choice */
            extensions = SF_R20_POINTER;
            assert(!memcmp(&v.offer, &(struct sophia_sf_negotiate){22, 22, 0}, 4) &&
                   v.offer.required_capabilities == asks().offer.required_capabilities);
            extensions = 0;
            continue;
        }
        assert(attach(&r, &v) == SOPHIA_9P_ARGUMENT);
    }
    for (i = 0; i < 2; i++) {
        v = c;
        *(i ? &v.offer.minimum_revision : &v.offer.maximum_revision) = i ? 21 : 23;
        assert(attach(&r, &v) == SOPHIA_9P_ARGUMENT);
    }
    for (i = SOPHIA_SF_LAUNCHER; i <= SOPHIA_SF_EDGE; i++) {
        v = c;
        v.profile = (enum sophia_sf_profile)i;
        assert(attach(&r, &v) == SOPHIA_9P_ARGUMENT);
    }
    assert(sophia_ss_open_fd(&r.s, r.fd[0], &c, r.storage, sophia_ss_storage_bytes(4096, 8192)) ==
           SOPHIA_9P_ARGUMENT);
    rig_close(&r);
}

/* Only the exact welcome. An offer for a range is not moved to 22 either. */
static void answers(void)
{
    unsigned i;
    for (i = 0; i < 71; i++) {
        struct rig r;
        struct sophia_sf_negotiated w = welcome;
        struct sophia_ss_config c = asks();
        admit(&r);
        if (i < 64)
            w.capabilities ^= UINT64_C(1) << i;
        else if (i < 67)
            w.selected_revision = (uint16_t[]){19, 20, 21}[i - 64];
        else if (i == 67)
            w.limits_published = 0;
        else if (i == 68)
            r.p.refuse_negotiation = 1;
        else if (i == 69) {
            c.offer = (struct sophia_sf_negotiate){5, 22, 0};
            w.capabilities = 0x41;
        } else
            r.p.object_bytes[SOPHIA_SF_LIMITS] -= 32;
        r.p.welcome_override = &w;
        assert(!attach(&r, &c));
        rig_settle(&r);
        if (sophia_ss_state(&r.s) <= SOPHIA_SS_READY)
            fprintf(stderr, "answer %u left state %d\n", i, sophia_ss_state(&r.s));
        assert(sophia_ss_state(&r.s) > SOPHIA_SS_READY && !r.p.object_walks[BINDINGS]);
        rig_close(&r);
    }
}

/* The facts stay at 5, so only the qid tells the second file from the first. */
static void same_facts(void)
{
    struct rig r;
    const struct sf_r22_bindings *v;
    open_first(&r);
    assert(!fetch(&r, BINDINGS, 5, 0x901) && sophia_ss_ack_limit(&r.s) == 4);
    v = sf_r22_session_bindings(&r.s);
    assert(v->bindings_revision == 1 && v->facts_generation == 5 && v->count == 2);
    assert(v->rows[0].state == SF_R22_BOUND && v->rows[0].source == 1);
    assert(v->rows[1].state == SF_R22_NONE && v->rows[1].reason == 4);
    /* The same file again is not a new revision. */
    assert(!fetch(&r, BINDINGS, 5, 0x901) && revision(&r) == 1);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    assert(sophia_ss_ack_limit(&r.s) == 4); /* owed, though the facts are known */
    assert(!fetch(&r, BINDINGS, 5, 0x902) && sophia_ss_ack_limit(&r.s) == 5);
    v = sf_r22_session_bindings(&r.s);
    assert(v->bindings_revision == 2 && v->facts_generation == 5);
    assert(v->rows[1].state == SF_R22_BOUND && v->rows[1].source == 2 &&
           v->rows[1].binding_generation == 2);
    rig_ack(&r);
    assert(r.p.acked == 5);
    rig_close(&r);
}

/* Revision 2 is published while the first open is half read. */
static void pinned_open(void)
{
    struct rig r;
    const struct sophia_sf_record *o;
    unsigned i;
    open_first(&r);
    r.p.object_read_max = 7;
    assert(!sophia_ss_object(&r.s, BINDINGS, 5, 0x901));
    for (i = 0; i < 20 && r.s.files.object_used < 40; i++)
        rig_step(&r);
    assert(r.p.pins == 1 && r.s.files.object_used >= 40 && r.s.files.object_used < 100);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    /* No second open on the attach while this one is held. */
    assert(sophia_ss_object(&r.s, BINDINGS, 5, 0x902) == SOPHIA_9P_BUSY && r.p.pin_opens == 1);
    assert(!result(&r, &o) && revision(&r) == 1 && !r.p.pins);
    assert(sophia_ss_ack_limit(&r.s) == 3);
    assert(!fetch(&r, BINDINGS, 5, 0x902) && revision(&r) == 2 && r.p.pin_opens == 2);
    assert(sophia_ss_ack_limit(&r.s) == 5 && !r.p.pins);
    /* A pin held elsewhere: the fetch fails, the session and the file do not. */
    r.p.pins = 1;
    assert(fetch(&r, BINDINGS, 5, 0x902) == SOPHIA_9P_INVALID && r.s.files.remote_error == 16);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && revision(&r) == 2);
    r.p.pins = 0;
    assert(!fetch(&r, BINDINGS, 5, 0x902) && revision(&r) == 2);
    rig_close(&r);
}

/* The host moved on before the open. Nothing is delivered and the ack stays. */
static void superseded(void)
{
    struct rig r;
    open_first(&r);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    assert(fetch(&r, BINDINGS, 5, 0x901) == SOPHIA_9P_AGAIN);
    assert(!revision(&r) && sophia_ss_ack_limit(&r.s) == 3 && !r.p.pins);
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    /* Revision 1 is never read, so the first one read is 2. */
    assert(!fetch(&r, BINDINGS, 5, 0x902) && revision(&r) == 2);
    assert(sophia_ss_ack_limit(&r.s) == 5);
    rig_close(&r);
}

/* Newer facts are delivered before the caller has read their Outputs. */
static void ahead_of_outputs(void)
{
    struct rig r;
    open_first(&r);
    assert(!fetch(&r, BINDINGS, 5, 0x901));
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    say(&r, "say-outputs-6");
    hear(&r, SOPHIA_SF_OUTPUTS, 6, 0x601);
    say(&r, "say-bindings-3");
    hear(&r, BINDINGS, 6, 0x903);
    serve(&r, BINDINGS, "bindings-3", 0x903);
    assert(!fetch(&r, BINDINGS, 6, 0x903) && revision(&r) == 3);
    assert(sf_r22_session_bindings(&r.s)->facts_generation == 6);
    assert(sophia_ss_ack_limit(&r.s) == 5); /* Outputs is still owed */
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-6", 0x601);
    assert(!fetch(&r, SOPHIA_SF_OUTPUTS, 6, 0x601) && sophia_ss_ack_limit(&r.s) == 7);
    rig_close(&r);
}

static void ends(struct rig *r, uint64_t generation, uint64_t qid, const char *what)
{
    if (fetch(r, BINDINGS, generation, qid) != SOPHIA_9P_INVALID ||
        sophia_ss_state(&r->s) != SOPHIA_SS_FAILED) {
        fprintf(stderr, "%s left state %d\n", what, sophia_ss_state(&r->s));
        abort();
    }
    assert(!sf_r22_session_bindings(&r->s));
    rig_close(r);
}

static void refusals(void)
{
    struct rig r;
    unsigned i, files = 0, events = 0;
    uint8_t big[ROOM];
    for (i = 0; i < row_count; i++) {
        const struct row *v = &rows[i];
        if (strcmp(v->session, "bar-22") || strcmp(v->result, "refuse"))
            continue;
        if (!strcmp(v->record, "bindings")) {
            open_first(&r);
            serve(&r, BINDINGS, v->name, 0x901);
            ends(&r, 5, 0x901, v->name);
            files++;
        } else {
            open_bar(&r);
            peer_raw(&r.p, v->bytes, v->size);
            rig_run(&r, 8);
            if (sophia_ss_state(&r.s) != SOPHIA_SS_FAILED) {
                fprintf(stderr, "%s was heard\n", v->name);
                abort();
            }
            assert(!r.p.object_walks[BINDINGS] && sophia_ss_ack_limit(&r.s) == 2);
            rig_close(&r);
            events++;
        }
    }
    assert(files == 6 && events == 6);
    /* Other facts than announced, under the announced qid. */
    open_first(&r);
    serve(&r, BINDINGS, "bindings-3", 0x901);
    ends(&r, 5, 0x901, "other facts");
    /* A new file with the revision of the last one, then an older one. */
    for (i = 0; i < 2; i++) {
        open_first(&r);
        serve(&r, BINDINGS, "bindings-2", 0x901);
        assert(!fetch(&r, BINDINGS, 5, 0x901) && revision(&r) == 2);
        say(&r, "say-bindings-2");
        hear(&r, BINDINGS, 5, 0x902);
        serve(&r, BINDINGS, i ? "bindings-1" : "bindings-2", 0x902);
        ends(&r, 5, 0x902, "old revision");
    }
    /* One file whose bytes changed under its qid. */
    open_first(&r);
    assert(!fetch(&r, BINDINGS, 5, 0x901));
    serve(&r, BINDINGS, "bindings-2", 0x901);
    ends(&r, 5, 0x901, "changed file");
    /* The same qid announced again, where only the facts are newer. The announcement
     * already ends it, so the file is not opened again. */
    assert(!strcmp(row("reused-qid")->session, "bar-22-read"));
    open_first(&r);
    assert(!fetch(&r, BINDINGS, 5, 0x901));
    memcpy(big, row("say-bindings-2")->bytes, row("say-bindings-2")->size);
    peer_put(big + 32 + 8, 6, 8);
    peer_put(big + 32 + 16, 0x901, 8);
    peer_raw(&r.p, big, row("say-bindings-2")->size);
    serve(&r, BINDINGS, "reused-qid", 0x901);
    rig_run(&r, 8);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && r.p.pin_opens == 1);
    rig_close(&r);
    /* Older facts with a newer revision. */
    open_first(&r);
    serve(&r, BINDINGS, "bindings-3", 0x903);
    assert(!fetch(&r, BINDINGS, 0, 0) && revision(&r) == 3);
    memcpy(big, row("bindings-2")->bytes, row("bindings-2")->size);
    peer_put(big + 32 + 40, 4, 8);
    r.p.object_data[BINDINGS] = big;
    r.p.object_bytes[BINDINGS] = row("bindings-2")->size;
    r.p.object_qids[BINDINGS] = 0x904;
    ends(&r, 0, 0, "older facts");
    /* Above the size limit, cut short, and a byte after the whole file. */
    for (i = 0; i < 3; i++) {
        open_first(&r);
        if (i < 2) {
            memset(big, 0, sizeof big);
            memcpy(big, row("bindings-1")->bytes, row("bindings-1")->size);
            if (!i)
                peer_put(big, 1025, 4);
            r.p.object_data[BINDINGS] = big;
            r.p.object_bytes[BINDINGS] = i ? 100 : 1025;
        } else
            r.p.object_trailing = 1;
        ends(&r, 5, 0x901, "size");
    }
    /* A read error is the fetch's, not the session's. */
    open_first(&r);
    r.p.bindings_shown = 0;
    assert(fetch(&r, BINDINGS, 5, 0x901) == SOPHIA_9P_INVALID && r.s.files.remote_error == 2);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && sophia_ss_ack_limit(&r.s) == 3);
    rig_close(&r);
}

/* The bindings a new bar may be asked for now, in the order of their generations. */
static const char *may_ask(const struct rig *r)
{
    static char text[8];
    unsigned i, n = 0;
    for (i = 1; i < 6; i++)
        if (sf_r22_session_may_ask(&r->s, i))
            text[n++] = (char)('0' + i);
    text[n] = 0;
    return text;
}
static int asks_for(struct rig *r, const char *want, int files)
{
    rig_run(r, 4); /* a new bindings file is followed by a read of SP2D */
    return !strcmp(may_ask(r), want) &&
           sf_r22_client_to_read(sf_r22_session_client(&r->s)) == files;
}
/* Both files of facts 5, over the wire. */
static void fresh(struct rig *r, const char *say_bindings, const char *bindings, uint64_t qid)
{
    open_bar(r);
    assert(asks_for(r, "", SF_R22_READ_OUTPUTS | SF_R22_READ_BINDINGS));
    serve(r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
    serve(r, BINDINGS, bindings, qid);
    say(r, "say-outputs-5");
    hear(r, SOPHIA_SF_OUTPUTS, 5, 0x501);
    assert(!fetch(r, SOPHIA_SF_OUTPUTS, 5, 0x501) && asks_for(r, "", SF_R22_READ_BINDINGS));
    say(r, say_bindings);
    hear(r, BINDINGS, 5, qid);
    assert(asks_for(r, "", SF_R22_READ_BINDINGS));
    assert(!fetch(r, BINDINGS, 5, qid));
}

/* The two feeds joined. The Rust SDK runs the same sequences on the same rows. */
static void joined(void)
{
    struct rig r;
    const struct sophia_sf_record *o;
    uint8_t other[ROOM];
    unsigned i, submits;

    /* Fresh, then Outputs ahead of its bindings, then both again. */
    fresh(&r, "say-bindings-2", "bindings-2", 0x902);
    submits = r.p.submits;
    assert(asks_for(&r, "12", 0));
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-6", 0x601);
    say(&r, "say-outputs-6");
    hear(&r, SOPHIA_SF_OUTPUTS, 6, 0x601);
    assert(asks_for(&r, "", SF_R22_READ_OUTPUTS));
    assert(!fetch(&r, SOPHIA_SF_OUTPUTS, 6, 0x601) && asks_for(&r, "", SF_R22_READ_BINDINGS));
    serve(&r, BINDINGS, "bindings-3", 0x903);
    say(&r, "say-bindings-3");
    hear(&r, BINDINGS, 6, 0x903);
    assert(asks_for(&r, "", SF_R22_READ_BINDINGS));
    assert(!fetch(&r, BINDINGS, 6, 0x903) && asks_for(&r, "123", 0) && r.p.submits == submits);
    rig_close(&r);

    /* A newer file under the same facts. It counts before the caller takes the event. */
    fresh(&r, "say-bindings-1", "bindings-1", 0x901);
    submits = r.p.submits;
    assert(asks_for(&r, "1", 0));
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-bindings-2");
    rig_run(&r, 8);
    assert(asks_for(&r, "", SF_R22_READ_BINDINGS));
    hear(&r, BINDINGS, 5, 0x902);
    assert(asks_for(&r, "", SF_R22_READ_BINDINGS));
    assert(!fetch(&r, BINDINGS, 5, 0x902) && asks_for(&r, "12", 0) && r.p.submits == submits);
    rig_close(&r);

    /* The same facts, but output 2 has another generation than in Outputs. */
    fresh(&r, "say-bindings-1", "bindings-1", 0x901);
    submits = r.p.submits;
    memcpy(other, row("bindings-2")->bytes, row("bindings-2")->size);
    peer_put(other + 128, 2, 8);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    r.p.object_data[BINDINGS] = other;
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    assert(fetch(&r, BINDINGS, 5, 0x902) == SOPHIA_9P_INVALID);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && asks_for(&r, "", 0));
    assert(!sf_r22_session_client(&r.s) && !sf_r22_session_bindings(&r.s));
    assert(sophia_ss_ack_limit(&r.s) == 4 && r.p.acked < 5 && r.p.submits == submits);
    rig_close(&r);

    /* A file that was opened before the newer one is valid, and it is not the last. */
    open_first(&r);
    submits = r.p.submits;
    r.p.object_read_max = 7;
    assert(!sophia_ss_object(&r.s, BINDINGS, 5, 0x901));
    for (i = 0; i < 20 && r.s.files.object_used < 40; i++)
        rig_step(&r);
    assert(r.p.pins == 1 && r.s.files.object_used >= 40 && r.s.files.object_used < 100);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    assert(!result(&r, &o) && revision(&r) == 1);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && asks_for(&r, "", SF_R22_READ_BINDINGS));
    assert(!fetch(&r, BINDINGS, 5, 0x902) && asks_for(&r, "12", 0) && r.p.submits == submits);
    rig_close(&r);

    /* The caller's own read of Outputs, with the same facts and another width. */
    fresh(&r, "say-bindings-2", "bindings-2", 0x902);
    submits = r.p.submits;
    memcpy(other, row("outputs-5")->bytes, row("outputs-5")->size);
    peer_put(other + 88, 1919, 4);
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x502);
    r.p.object_data[SOPHIA_SF_OUTPUTS] = other;
    assert(fetch(&r, SOPHIA_SF_OUTPUTS, 0, 0) == SOPHIA_9P_INVALID);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && asks_for(&r, "", 0));
    assert(r.p.submits == submits);
    rig_close(&r);
}

/* What the joining itself has to get right. */
static void joining(void)
{
    struct rig r;
    unsigned i;
    open_first(&r);
    /* The host moved on before the open. The next open is a new one. */
    serve(&r, BINDINGS, "bindings-2", 0x902);
    assert(fetch(&r, BINDINGS, 5, 0x901) == SOPHIA_9P_AGAIN);
    assert(asks_for(&r, "", SF_R22_READ_BINDINGS));
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    assert(!fetch(&r, BINDINGS, 5, 0x902) && asks_for(&r, "12", 0));
    /* An announcement crosses the open of an older file. That file is still valid. */
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
    assert(!sophia_ss_object(&r.s, SOPHIA_SF_OUTPUTS, 5, 0x501) && !r.s.files.object_used);
    say(&r, "say-outputs-6");
    assert(!result(&r, &(const struct sophia_sf_record *){NULL}));
    hear(&r, SOPHIA_SF_OUTPUTS, 6, 0x601);
    assert(asks_for(&r, "", SF_R22_READ_OUTPUTS));
    /* A later open may not show an older file than the one that was announced. */
    assert(fetch(&r, SOPHIA_SF_OUTPUTS, 0, 0) == SOPHIA_9P_INVALID);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
    /* The same when an open failed before that announcement. */
    open_first(&r);
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-6", 0x601);
    assert(fetch(&r, SOPHIA_SF_OUTPUTS, 5, 0x501) == SOPHIA_9P_AGAIN);
    say(&r, "say-outputs-6");
    hear(&r, SOPHIA_SF_OUTPUTS, 6, 0x601);
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
    assert(fetch(&r, SOPHIA_SF_OUTPUTS, 0, 0) == SOPHIA_9P_INVALID);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
    /* An Outputs file with a broken layout ends it too. */
    open_first(&r);
    r.p.object_bytes[SOPHIA_SF_OUTPUTS] -= 8;
    r.p.object_trailing = 0;
    assert(fetch(&r, SOPHIA_SF_OUTPUTS, 0, 0) == SOPHIA_9P_INVALID);
    rig_close(&r);
    /* An announcement that waited since before Limits counts as well. */
    {
        struct sophia_ss_config c = asks();
        admit(&r);
        r.p.bindings_shown = 1;
        assert(!attach(&r, &c));
        for (i = 0; i < 400 && !r.s.files.negotiated; i++)
            rig_step(&r);
        assert(!r.s.files.have_limits);
        say(&r, "say-outputs-6");
        for (i = 0; i < 400 && !r.s.files.have_limits; i++)
            rig_step(&r);
        assert(r.s.files.event_ready && r.s.files.r22.client.feeds[0].announced == 6);
        rig_settle(&r);
        serve(&r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
        assert(fetch(&r, SOPHIA_SF_OUTPUTS, 0, 0) == SOPHIA_9P_INVALID);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
}

/* SP2D over the wire. The Rust SDK runs the same sequences. */
static void discovery(void)
{
    struct rig r;
    unsigned i, acks;
    size_t size;
    uint8_t rest[ROOM];

    /* (a) The first read follows the first bindings file, and holds the ask alone. */
    open_bar(&r);
    rig_run(&r, 8);
    assert(r.p.pull_opens == 1 && !r.p.target_reads);
    rig_close(&r);
    fresh(&r, "say-bindings-1", "bindings-1", 0x901);
    assert(asks_for(&r, "1", 0) && r.p.target_reads == 1 && r.p.pull_opens == 1);
    assert(sf_r22_client_record(sf_r22_session_client(&r.s)) && r.p.targets_bytes == 40);
    /* A read that is due holds it before it is sent. */
    r.s.files.r22.discovery_due = 1;
    assert(!sf_r22_session_may_ask(&r.s, 1) && asks_for(&r, "1", 0) && r.p.target_reads == 2);
    r.p.target_reads = 1;
    /* The same file again is no change. */
    assert(!fetch(&r, BINDINGS, 5, 0x901) && asks_for(&r, "1", 0) && r.p.target_reads == 1);

    /* (h) Two newer files during one read give one more read. */
    r.p.hold_targets = 1;
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    assert(!fetch(&r, BINDINGS, 5, 0x902) && asks_for(&r, "", 0) && r.p.target_reads == 2);
    serve(&r, SOPHIA_SF_OUTPUTS, "outputs-6", 0x601);
    say(&r, "say-outputs-6");
    hear(&r, SOPHIA_SF_OUTPUTS, 6, 0x601);
    assert(!fetch(&r, SOPHIA_SF_OUTPUTS, 6, 0x601));
    serve(&r, BINDINGS, "bindings-3", 0x903);
    say(&r, "say-bindings-3");
    hear(&r, BINDINGS, 6, 0x903);
    assert(!fetch(&r, BINDINGS, 6, 0x903) && asks_for(&r, "", 0) && r.p.target_reads == 2);
    /* Reading and acknowledging went on. */
    assert(sophia_ss_ack_limit(&r.s) == r.p.sequence && !sophia_ss_ack(&r.s));
    rig_run(&r, 4);
    assert(r.p.acked == r.p.sequence);
    peer_answer_targets(&r.p);
    assert(asks_for(&r, "", 0) && r.p.target_reads == 3);
    peer_answer_targets(&r.p);
    assert(asks_for(&r, "123", 0) && r.p.target_reads == 3);
    rig_close(&r);

    /* (b) (c) (d) Each identity alone, and zero. */
    for (i = 0; i < 6; i++) {
        open_first(&r);
        peer_put(targets + 8 + 8 * (i % 3), i < 3 ? 99 : 0, 8);
        (void)fetch(&r, BINDINGS, 5, 0x901);
        rig_run(&r, 4);
        assert(r.p.target_reads == 1 && sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }

    /* (e) An untaken event of any kind holds the ask, and nothing else. */
    fresh(&r, "say-bindings-1", "bindings-1", 0x901);
    assert(asks_for(&r, "1", 0));
    peer_published(&r.p, SOPHIA_SF_INDICATORS, 1, 0x401);
    acks = r.p.acks;
    assert(asks_for(&r, "", 0) && !sophia_ss_ack(&r.s));
    assert(!fetch(&r, BINDINGS, 5, 0x901) && asks_for(&r, "", 0));
    assert(r.p.acks == acks + 1);
    hear(&r, SOPHIA_SF_INDICATORS, 1, 0x401);
    assert(asks_for(&r, "1", 0));

    /* (f) (g) So does a part of an event, whatever it will be. */
    size = row("say-bindings-2")->size;
    for (i = 0; i < 2; i++) {
        const size_t part = i ? size - 1 : 1;
        say_part(&r, "say-bindings-1", part);
        memcpy(rest, row("say-bindings-1")->bytes, size);
        peer_put(rest + 24, r.p.sequence, 8);
        assert(asks_for(&r, "", 0) && !r.s.files.event_ready && r.s.files.event_used == part);
        assert(!fetch(&r, SOPHIA_SF_OUTPUTS, 5, 0x501));
        peer_raw(&r.p, rest + part, size - part);
        assert(asks_for(&r, "", 0));
        hear(&r, BINDINGS, 5, 0x901);
        assert(asks_for(&r, "1", 0));
    }

    /* (i) A gap, and a number that was used. */
    for (i = 0; i < 2; i++) {
        if (i)
            fresh(&r, "say-bindings-1", "bindings-1", 0x901);
        r.p.sequence += i ? UINT64_MAX : 1;
        peer_published(&r.p, SOPHIA_SF_INDICATORS, 1, 0x401);
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && asks_for(&r, "", 0));
        rig_close(&r);
    }

    /* (j) Errors of the open and the read, sizes, and a small iounit. */
    for (i = 0; i < 6; i++) {
        struct sophia_ss_config c = asks();
        admit(&r);
        if (i == 0)
            r.p.pull_open_error = 13;
        if (i == 1)
            r.p.pull_read_error = 11;
        if (i == 2)
            r.p.targets_bytes--;
        if (i == 3)
            r.p.targets_bytes++;
        if (i == 4)
            r.p.targets_bytes = 0;
        if (i == 5)
            r.p.pull_iounit = 359;
        r.p.bindings_shown = 1;
        serve(&r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
        serve(&r, BINDINGS, "bindings-1", 0x901);
        assert(!attach(&r, &c));
        rig_settle(&r);
        if (i && i < 5) {
            assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && !r.p.target_reads);
            (void)fetch(&r, BINDINGS, 0, 0);
        }
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && !sf_r22_session_client(&r.s));
        assert(r.p.target_reads == (i && i < 5));
        rig_close(&r);
    }

    /* (k) A bar row without a grant: its ask is held, the other one is not. */
    open_first(&r);
    serve_targets(&r, 1);
    serve(&r, BINDINGS, "bindings-2", 0x902);
    say(&r, "say-bindings-2");
    hear(&r, BINDINGS, 5, 0x902);
    assert(!fetch(&r, BINDINGS, 5, 0x902) && asks_for(&r, "2", 0));
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && !sf_r22_session_may_change(&r.s, 0x61));
    assert(!sf_r22_client_record(sf_r22_session_client(&r.s))->usable);
    rig_close(&r);
}

/* One request, filled in by the caller's part only. */
static int ask(struct rig *r, uint16_t operation, uint64_t name, uint64_t *id, uint64_t *ticket)
{
    struct sophia_sf_allocation_request v = {.transaction = 70, .operation = operation, .role = 1,
                                             .edge = 1, .prior_id = name};
    if (operation != 3) {
        v.desired_width = 1920;
        v.desired_height = operation == 1 ? 32 : 48;
    }
    return sf_r22_session_request(&r->s, &v, name, id, ticket);
}
static int ask_popout(struct rig *r, uint64_t bar, uint64_t *id, uint64_t *ticket)
{
    const struct sophia_sf_allocation_request v = {
        .transaction = 71, .operation = 1, .role = 2, .edge = 1, .parent_id = bar,
        .parent_presentation_epoch = 5, .anchor_width = 48, .anchor_height = 32,
        .desired_width = 320, .desired_height = 200};
    return sf_r22_session_request(&r->s, &v, 0, id, ticket);
}
/* The host's answer to a request that it holds, written at the offsets of the layout. */
static void grant_to(uint8_t *b, const uint8_t *q, unsigned status, unsigned reason, uint64_t alloc,
                     uint64_t generation)
{
    memset(b, 0, 208);
    peer_put(b, 208, 4);
    peer_put(b + 4, 1, 2);
    peer_put(b + 6, 32, 2);
    memcpy(b + 8, q + 8, 8);
    memcpy(b + 32, q + 32, 24);      /* transaction and grant */
    memcpy(b + 32 + 24, q + 72, 8);  /* request id */
    peer_put(b + 32 + 32, status, 2);
    peer_put(b + 32 + 34, reason, 2);
    memcpy(b + 32 + 40, q + 56, 16); /* output */
    peer_put(b + 32 + 56, alloc, 8);
    peer_put(b + 32 + 64, generation, 8);
    memcpy(b + 32 + 168, q + 32 + 136, 8);
    if (status != 1)
        return;
    memcpy(b + 32 + 72, q + 32 + 72, 16);   /* parent */
    peer_put(b + 32 + 88, 1, 8);
    memcpy(b + 32 + 104, q + 32 + 112, 8);  /* logical size */
    memcpy(b + 32 + 120, q + 32 + 112, 8);  /* pixel size */
    peer_put(b + 32 + 128, 1, 4);
    peer_put(b + 32 + 132, 1, 4);
    memcpy(b + 32 + 148, q + 32 + 96, 16);  /* anchor */
}
static void answer(struct rig *r, const uint8_t *q, unsigned status, unsigned reason, uint64_t alloc,
                   uint64_t generation)
{
    uint8_t b[208];
    grant_to(b, q, status, reason, alloc, generation);
    if (status == 4)
        peer_put(b + 32 + 24, 0, 8);
    peer_put(b + 24, ++r->p.sequence, 8);
    peer_raw(&r->p, b, sizeof b);
}
/* Takes the result, and acknowledges all that was heard. */
static void take(struct rig *r, unsigned status, uint64_t id)
{
    const struct sophia_sf_record *e = NULL;
    unsigned i;
    for (i = 0; i < 8 && sophia_ss_event(&r->s, &e); i++)
        rig_step(r);
    assert(e && e->header.kind == SOPHIA_SF_ALLOCATION_RESULT);
    assert(e->value.allocation_result.status == status &&
           e->value.allocation_result.allocation_request_id == id);
    assert(!sophia_ss_consume(&r->s));
    rig_ack(r);
}
static uint32_t held(struct rig *r) { return sf_r22_session_client(&r->s)->held_count; }

/* Requests and results over the wire. The Rust SDK runs the same sequences. */
/* Two bindings read, and no bar yet. The first host grants 2 MiB for an image. */
static void open_ready(struct rig *r)
{
    static uint8_t limits[ROOM];
    static struct sophia_sf_negotiated pointing;
    struct sophia_ss_config c = asks();
    pointing = welcome;
    assert(row("limits")->size == 360);
    memcpy(limits, row("limits")->bytes, 360);
    assert(peer_get(limits + 56, 8) == 4194304);
    /* The caps of the first Linux host. */
    peer_put(limits + 56, 2097152, 8);
    peer_put(limits + 64, 4u << 20, 8);
    peer_put(limits + 72, 12u << 20, 8);
    peer_put(limits + 80, 12u << 20, 8);
    if (extensions) { /* hover, press and drag granted, 64 steps of a drag */
        pointing.capabilities |= extensions;
        peer_put(limits + 296, 1, 2);
        peer_put(limits + 298, 1, 2);
        peer_put(limits + 300, 1, 2);
        peer_put(limits + 304, 64, 4);
        peer_put(limits + 308, 60000, 4);
    }
    admit(r);
    r->p.welcome_override = &pointing;
    r->p.object_data[SOPHIA_SF_LIMITS] = limits;
    r->p.bindings_shown = 1;
    assert(!attach(r, &c));
    rig_settle(r);
    rig_ack(r);
    r->p.revision = SOPHIA_SFT_REVISION; /* Submitted names frame records too */
    assert(sf_r22_session_limits(&r->s)->base.base.max_resource_bytes == 2097152);
}
static void open_two(struct rig *r)
{
    uint64_t id = 0, ticket = 0;
    open_ready(r);
    assert(ask(r, 1, 1, &id, &ticket) == SOPHIA_9P_BUSY);
    serve(r, SOPHIA_SF_OUTPUTS, "outputs-5", 0x501);
    serve(r, BINDINGS, "bindings-2", 0x902);
    say(r, "say-outputs-5");
    hear(r, SOPHIA_SF_OUTPUTS, 5, 0x501);
    assert(!fetch(r, SOPHIA_SF_OUTPUTS, 5, 0x501));
    say(r, "say-bindings-2");
    hear(r, BINDINGS, 5, 0x902);
    assert(!fetch(r, BINDINGS, 5, 0x902) && asks_for(r, "12", 0));
    rig_ack(r);
    /* SP2D was read before any grant, and had no row. */
    assert(r->p.target_reads == 1 && !held(r));
}

static void requests(void)
{
    struct rig r;
    uint8_t first[176], second[176];
    uint64_t id = 0, ticket = 0;
    enum sophia_ss_outcome outcome;
    uint32_t error;
    unsigned i, submits;

    /* Two bars, granted in reverse order. */
    open_two(&r);
    submits = r.p.submits;
    assert(!ask(&r, 1, 1, &id, &ticket) && id == 1);
    /* It went out at once, and nothing else goes until its Submitted is acknowledged. */
    assert(ask(&r, 1, 2, &id, &ticket) == SOPHIA_9P_BUSY && id == 1);
    rig_run(&r, 8);
    assert(r.p.submits == submits + 1 && peer_get(r.p.last_submit + 16, 4) == 176);
    memcpy(first, r.p.staged, 176);
    assert(peer_get(first + 72, 8) == 1 && peer_get(first + 32 + 136, 8) == 1);
    assert(!sophia_ss_outcome(&r.s, ticket, &outcome, &error) && outcome == SOPHIA_SS_SUBMITTED);
    assert(ask(&r, 1, 2, &id, &ticket) == SOPHIA_9P_BUSY);
    rig_ack(&r);
    assert(ask(&r, 1, 1, &id, &ticket) == SOPHIA_9P_BUSY); /* asked already */
    assert(!ask(&r, 1, 2, &id, &ticket) && id == 2);
    rig_run(&r, 8);
    memcpy(second, r.p.staged, 176);
    rig_ack(&r);
    answer(&r, second, 1, 0, 0x61, 1);
    answer(&r, first, 1, 0, 0x62, 1);
    rig_run(&r, 8);
    /* Each grant makes one read due, and the second event is not decoded yet. */
    assert(held(&r) == 1 && r.p.target_reads == 2);
    take(&r, 1, 2);
    rig_run(&r, 8);
    assert(held(&r) == 2 && r.p.target_reads == 3);
    assert(!sf_r22_session_may_change(&r.s, 0x61));
    take(&r, 1, 1);
    assert(sf_r22_session_may_change(&r.s, 0x61) && sf_r22_session_may_change(&r.s, 0x62));

    /* A popout holds its bar, and not the other one. */
    assert(!ask_popout(&r, 0x62, &id, &ticket) && id == 3);
    rig_run(&r, 8);
    rig_ack(&r);
    answer(&r, r.p.staged, 1, 0, 0x63, 1);
    take(&r, 1, 3);
    assert(held(&r) == 3 && ask_popout(&r, 0x61, &id, &ticket) == SOPHIA_9P_BUSY);
    assert(ask(&r, 3, 0x62, &id, &ticket) == SOPHIA_9P_BUSY);
    assert(!ask(&r, 3, 0x63, &id, &ticket) && id == 4);
    /* A release may wait in the queue, behind another. */
    assert(!ask(&r, 3, 0x61, &id, &ticket) && id == 5 && r.s.queued == 1);
    rig_run(&r, 8);
    memcpy(first, r.p.staged, 176);
    rig_ack(&r);
    rig_run(&r, 8);
    rig_ack(&r);
    memcpy(second, r.p.staged, 176);
    assert(peer_get(first + 72, 8) == 4 && peer_get(second + 72, 8) == 5);
    i = r.p.target_reads;
    answer(&r, first, 3, 0, 0x63, 1);
    take(&r, 3, 4);
    /* Status 4 crosses the other release, which then gets its rejection. */
    answer(&r, second, 4, 8, 0x61, 1);
    take(&r, 4, 0);
    assert(held(&r) == 1);
    answer(&r, second, 2, 8, 0, 0);
    take(&r, 2, 5);
    rig_run(&r, 4);
    assert(r.p.target_reads == i && held(&r) == 1); /* an end makes no read due */

    /* An untaken event holds a change, and a release goes out. */
    peer_published(&r.p, SOPHIA_SF_INDICATORS, 1, 0x401);
    rig_run(&r, 4);
    assert(ask(&r, 2, 0x62, &id, &ticket) == SOPHIA_9P_BUSY);
    submits = r.p.submits;
    assert(!ask(&r, 3, 0x62, &id, &ticket) && id == 6);
    rig_run(&r, 8);
    assert(r.p.submits == submits + 1);
    rig_close(&r);

    /* A refused submit frees the request, and its id is not used again. */
    fresh(&r, "say-bindings-1", "bindings-1", 0x901);
    assert(asks_for(&r, "1", 0));
    rig_ack(&r);
    r.p.policy = P_ERROR;
    r.p.error = 22;
    r.p.once = 1;
    assert(!ask(&r, 1, 1, &id, &ticket) && id == 1);
    rig_run(&r, 12);
    assert(!sophia_ss_outcome(&r.s, ticket, &outcome, &error) && outcome == SOPHIA_SS_REFUSED &&
           error == 22);
    assert(!ask(&r, 1, 1, &id, &ticket) && id == 2);
    rig_run(&r, 8);
    rig_ack(&r);
    answer(&r, r.p.staged, 1, 0, 0x61, 1);
    take(&r, 1, 2);
    rig_close(&r);

    /* A result that nobody asked for, after Limits and before. */
    for (i = 0; i < 2; i++) {
        struct sophia_ss_config c = asks();
        admit(&r);
        r.p.bindings_shown = 1;
        assert(!attach(&r, &c));
        for (error = 0; error < 400 && !(i ? r.s.files.negotiated : r.s.files.have_limits); error++)
            rig_step(&r);
        assert(!i || !r.s.files.have_limits);
        answer(&r, first, 1, 0, 0x61, 1);
        rig_run(&r, 20);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
}

/* One row of SP2D for what was asked in q, and how many rows it has now. */
static void show(struct rig *r, unsigned at, const uint8_t *q, uint64_t alloc, unsigned source,
                 unsigned role)
{
    uint8_t *b = targets + 40 + 64 * at;
    peer_put(b, alloc, 8);
    peer_put(b + 8, 1, 8);
    memcpy(b + 16, q + 56, 16);                       /* output */
    peer_put(b + 32, peer_get(q + 32 + 112, 4), 8);   /* pixels, at scale 1 */
    peer_put(b + 40, peer_get(q + 32 + 116, 4), 8);
    memcpy(b + 48, q + 32 + 136, 8);                  /* binding */
    peer_put(b + 56, source, 4);
    peer_put(b + 60, role, 4);
    peer_put(targets + 4, 40 + 64 * (at + 1), 4);
    peer_put(targets + 32, at + 1, 4);
    r->p.targets_bytes = 40 + 64 * (at + 1);
}
/* The bar of this binding, granted and shown as row binding - 1. */
static void bar(struct rig *r, uint64_t binding, uint64_t alloc)
{
    uint64_t id, ticket;
    assert(!ask(r, 1, binding, &id, &ticket));
    rig_run(r, 8);
    rig_ack(r);
    show(r, (unsigned)binding - 1, r->p.staged, alloc, (unsigned)binding, 1);
    answer(r, r->p.staged, 1, 0, alloc, 1);
    take(r, 1, id);
    rig_run(r, 8);
}
/* A popout of this size on a held bar of source 1. */
static int popout(struct rig *r, uint32_t width, uint32_t height, uint64_t *id)
{
    const struct sophia_sf_allocation_request v = {
        .transaction = 72, .operation = 1, .role = 2, .edge = 1, .parent_id = 0x61,
        .parent_presentation_epoch = 5, .anchor_width = 48, .anchor_height = 32,
        .desired_width = width, .desired_height = height};
    uint64_t ticket;
    const int status = sf_r22_session_request(&r->s, &v, 0, id, &ticket);
    if (!status) {
        rig_run(r, 8);
        rig_ack(r);
    }
    return status;
}
static void release_popout(struct rig *r, uint64_t alloc)
{
    uint64_t id, ticket;
    assert(!ask(r, 3, alloc, &id, &ticket));
    rig_run(r, 8);
    rig_ack(r);
    answer(r, r->p.staged, 3, 0, alloc, 1);
    take(r, 3, id);
}
/* Events of the loan that offer o opened. The records are written at their offsets. */
enum { Q = 1, R = 2, CANCELLED = 4 };
static void control(struct rig *r, const uint8_t *o, int what)
{
    uint8_t b[96] = {0};
    memcpy(b, what & Q ? "SP1Q" : "SP1R", 4);
    peer_put(b + 4, 96, 4);
    memcpy(b + 8, o + 8, 24);
    peer_put(b + 32, ++r->p.sequence, 8);
    memcpy(b + 40, o + 32, 24);
    if (what & Q) {
        memcpy(b + 64, o + 112, 16);
        peer_put(b + 80, peer_get(o + 120, 4) * peer_get(o + 124, 4) * 4, 8);
    } else if (what & CANCELLED)
        peer_put(b + 88, 11, 8);
    peer_raw(&r->p, b, sizeof b);
}
/* ResourceStatus 2 or 4, or with status 0 ResourceReleased. The caller takes both. */
static void picture(struct rig *r, const uint8_t *o, unsigned status)
{
    const struct sophia_sf_record *e = NULL;
    uint8_t b[88] = {0};
    const size_t n = status ? 88 : 74;
    unsigned i;
    peer_put(b, n, 4);
    peer_put(b + 4, 1, 2);
    peer_put(b + 6, status ? 33 : 34, 2);
    peer_put(b + 8, PEER_EPOCH, 8);
    peer_put(b + 24, ++r->p.sequence, 8);
    memcpy(b + 32, o + 32, 8);
    memcpy(b + 40, o + 8, 16);
    memcpy(b + 56, o + 40, 16);
    if (status) {
        peer_put(b + 72, status, 2);
        peer_put(b + 74, status == 4 ? 11 : 0, 2);
        peer_put(b + 80, status == 2 ? peer_get(o + 120, 4) * peer_get(o + 124, 4) * 4 : 0, 8);
    }
    peer_raw(&r->p, b, n);
    if (program)
        return;
    for (i = 0; i < 8 && sophia_ss_event(&r->s, &e); i++)
        rig_step(r);
    if (sophia_ss_state(&r->s) == SOPHIA_SS_FAILED)
        return;
    assert(e && e->header.kind == (status ? SOPHIA_SF_RESOURCE_STATUS : SOPHIA_SF_RESOURCE_RELEASED));
    assert(!sophia_ss_consume(&r->s));
}
static void settle(struct rig *r, const uint8_t *o)
{
    control(r, o, Q);
    picture(r, o, 2);
    control(r, o, R);
    rig_run(r, 4);
    rig_ack(r);
}
/* Paints, offers and returns the SP1O as it was received. */
static const uint8_t *lend(struct rig *r, struct sf_r22_pixels *p, uint64_t alloc, uint64_t id,
                           uint64_t generation)
{
    const unsigned at = r->p.ring_writes;
    const uint8_t *o = r->p.ring_bytes[at];
    assert(sf_r22_pixels_fill(p, alloc) && !sf_r22_pixels_offer(p, alloc));
    rig_run(r, 4);
    assert(r->p.ring_writes == at + 1 && r->p.ring_used[at] == 128);
    assert(peer_get(o + 32, 8) == p->loans.last_number && peer_get(o + 56, 8) == alloc);
    assert(peer_get(o + 40, 8) == id && peer_get(o + 48, 8) == generation);
    return o;
}

static uint8_t memory[3][4194304];
static uint8_t *const sources[3] = {memory[0], memory[1], memory[2]};
static struct sf_r22_pixels px;

static void open_bars(struct rig *r)
{
    open_two(r);
    assert(!sf_r22_pixels_attach(&r->s, &px, sources, 3));
    bar(r, 1, 0x61);
    bar(r, 2, 0x62);
    assert(held(r) == 2 && sophia_ss_state(&r->s) == SOPHIA_SS_READY);
}

static void pixels(void)
{
    struct rig r;
    const uint8_t *a, *b, *c;
    uint64_t id, ticket;
    unsigned i, writes;

    /* Two loans open, settled in reverse order. */
    open_bars(&r);
    assert(sf_r22_pixels_attach(&r.s, &px, sources, 3) == SOPHIA_9P_ARGUMENT);
    assert(!sf_r22_pixels_fill(&px, 0x63) && sf_r22_pixels_offer(&px, 0x61) == SOPHIA_9P_ARGUMENT);
    assert(sf_r22_pixels_fill(&px, 0x61) == memory[0] && !sf_r22_pixels_fill(&px, 0x61));
    assert(sf_r22_pixels_fill(&px, 0x62) == memory[1]);
    a = r.p.ring_bytes[0];
    b = r.p.ring_bytes[1];
    /* A read of SP2D holds no offer. */
    r.p.hold_targets = 1;
    r.s.files.r22.discovery_due = 1;
    rig_run(&r, 4);
    assert(r.p.targets_held && !sf_r22_session_may_ask(&r.s, 1));
    assert(!sf_r22_pixels_offer(&px, 0x61) && sf_r22_pixels_offer(&px, 0x62) == SOPHIA_9P_BUSY);
    rig_run(&r, 4);
    assert(r.p.ring_writes == 1 && !sf_r22_pixels_offer(&px, 0x62));
    rig_run(&r, 4);
    assert(r.p.ring_writes == 2 && r.p.targets_held);
    r.p.hold_targets = 0;
    peer_answer_targets(&r.p);
    rig_run(&r, 4);
    assert(peer_get(a + 40, 8) == 1 && peer_get(b + 40, 8) == 2 && peer_get(a + 88, 8) == 1 &&
           peer_get(b + 88, 8) == 2);
    settle(&r, b);
    assert(!sf_r22_pixels_picture(&px, 0x61) && !sf_r22_pixels_fill(&px, 0x61));
    assert(sf_r22_pixels_picture(&px, 0x62)->loan.resource_id == 2);
    settle(&r, a);
    assert(sf_r22_pixels_picture(&px, 0x61)->loan.resource_id == 1);

    /* A third picture waits for a return, and then uses the same id. */
    c = lend(&r, &px, 0x61, 3, 1);
    settle(&r, c);
    assert(sf_r22_pixels_picture(&px, 0x61)->loan.resource_id == 3);
    assert(!sf_r22_pixels_fill(&px, 0x61));
    picture(&r, a, 0);
    c = lend(&r, &px, 0x61, 1, 2);
    settle(&r, c);

    /* A popout of 2 MiB, in the source of its bar while the other source is lent. */
    b = lend(&r, &px, 0x62, 4, 1);
    assert(!popout(&r, 1024, 512, &id));
    show(&r, 2, r.p.staged, 0x63, 1, 2);
    answer(&r, r.p.staged, 1, 0, 0x63, 1);
    take(&r, 1, id);
    rig_run(&r, 8);
    /* SP1R comes before the reply of the write. */
    r.p.hold_ring = 1;
    assert(sf_r22_pixels_fill(&px, 0x63) == memory[0]);
    sf_r22_pixels_abort(&px, 0x63);
    a = lend(&r, &px, 0x63, 5, 1);
    assert(peer_get(a + 120, 4) * peer_get(a + 124, 4) * 4 == 2097152);
    settle(&r, a);
    assert(!sf_r22_pixels_fill(&px, 0x63) && sf_r22_pixels_picture(&px, 0x63));
    r.p.hold_ring = 0;
    peer_count(&r.p, r.p.ring_tag, 128);
    rig_run(&r, 4);
    c = lend(&r, &px, 0x63, 6, 1);
    settle(&r, b);

    /* It ends with one picture live and one loan open: each holds the next popout. */
    targets[32] = 2;
    peer_put(targets + 4, 168, 4);
    r.p.targets_bytes = 168;
    release_popout(&r, 0x63);
    assert(held(&r) == 2 && popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY);
    picture(&r, a, 0);
    assert(popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY);
    picture(&r, c, 4);
    assert(popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY);
    control(&r, c, R | CANCELLED);
    rig_run(&r, 4);
    assert(!popout(&r, 1024, 512, &id));
    show(&r, 2, r.p.staged, 0x64, 1, 2);
    answer(&r, r.p.staged, 1, 0, 0x64, 1);
    take(&r, 1, id);
    rig_run(&r, 8);
    /* An accepted picture holds it until it has come back, and not until SP1R only. */
    a = lend(&r, &px, 0x64, 5, 2);
    settle(&r, a);
    targets[32] = 2;
    peer_put(targets + 4, 168, 4);
    r.p.targets_bytes = 168;
    release_popout(&r, 0x64);
    assert(popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY);
    picture(&r, a, 0);
    assert(!popout(&r, 1024, 513, &id));
    answer(&r, r.p.staged, 1, 0, 0x65, 1); /* one row more than max_resource_bytes */
    rig_run(&r, 8);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && !sf_r22_pixels_fill(&px, 0x61));
    rig_close(&r);

    /* ESTALE on one source leaves the other running. EINVAL is told, and not sent again. */
    open_bars(&r);
    b = lend(&r, &px, 0x62, 1, 1);
    r.p.ring_error[1] = 116;
    (void)lend(&r, &px, 0x61, 2, 1);
    assert(px.refused == 116 && !sf_r22_pixels_fill(&px, 0x61));
    settle(&r, b);
    r.p.ring_error[2] = 22;
    (void)lend(&r, &px, 0x62, 2, 1);
    rig_run(&r, 8);
    assert(px.refused == 22 && r.p.ring_writes == 3);
    /* Nor does an event that waits to be taken hold one. */
    peer_published(&r.p, SOPHIA_SF_INDICATORS, 1, 0x401);
    rig_run(&r, 4);
    assert(!sf_r22_session_may_change(&r.s, 0x62));
    (void)lend(&r, &px, 0x62, 2, 1);
    assert(!px.refused && sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    rig_close(&r);

    /* A bar that ends while it is painted: nothing is sent, and the source is free. */
    open_bars(&r);
    assert(sf_r22_pixels_fill(&px, 0x62));
    assert(!ask(&r, 3, 0x62, &id, &ticket));
    rig_run(&r, 8);
    rig_ack(&r);
    answer(&r, r.p.staged, 3, 0, 0x62, 1);
    take(&r, 3, id);
    writes = r.p.ring_writes;
    assert(sf_r22_pixels_offer(&px, 0x62) == SOPHIA_9P_AGAIN);
    assert(sf_r22_pixels_offer(&px, 0x62) == SOPHIA_9P_ARGUMENT);
    rig_run(&r, 4);
    assert(r.p.ring_writes == writes && !px.loans.last_number);
    rig_close(&r);

    /* A bar that changes while it is painted. Its older picture is not one of it now. */
    open_bars(&r);
    settle(&r, lend(&r, &px, 0x62, 1, 1));
    assert(sf_r22_pixels_picture(&px, 0x62) && sf_r22_pixels_fill(&px, 0x62));
    assert(!ask(&r, 2, 0x62, &id, &ticket));
    rig_run(&r, 8);
    rig_ack(&r);
    show(&r, 1, r.p.staged, 0x62, 2, 1);
    peer_put(targets + 40 + 64 + 8, 2, 8);
    answer(&r, r.p.staged, 1, 0, 0x62, 2);
    take(&r, 1, id);
    rig_run(&r, 8);
    assert(sf_r22_pixels_offer(&px, 0x62) == SOPHIA_9P_AGAIN && r.p.ring_writes == 1);
    assert(!sf_r22_pixels_picture(&px, 0x62));
    settle(&r, lend(&r, &px, 0x62, 2, 1));
    assert(sf_r22_pixels_picture(&px, 0x62)->loan.row.height == 48);
    rig_close(&r);

    /* The picture of a popout holds no new bar. */
    open_two(&r);
    assert(!sf_r22_pixels_attach(&r.s, &px, sources, 3));
    bar(&r, 1, 0x61);
    assert(!popout(&r, 320, 200, &id));
    show(&r, 1, r.p.staged, 0x63, 1, 2);
    answer(&r, r.p.staged, 1, 0, 0x63, 1);
    take(&r, 1, id);
    rig_run(&r, 8);
    settle(&r, lend(&r, &px, 0x63, 1, 1));
    assert(!ask(&r, 1, 2, &id, &ticket));
    rig_close(&r);

    /* What ends the session: another error, a return of nothing, a short write, and a
     * wrong count. */
    for (i = 0; i < 3; i++) {
        open_bars(&r);
        r.p.ring_error[0] = i ? 0 : 5;
        r.p.hold_ring = i == 2;
        a = lend(&r, &px, 0x61, 1, 1);
        if (i == 1)
            picture(&r, a, 0);
        if (i == 2) {
            peer_count(&r.p, r.p.ring_tag, 127);
            rig_run(&r, 4);
        }
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
    open_two(&r);
    assert(sf_r22_pixels_attach(&r.s, &px, sources, 2) == SOPHIA_9P_INVALID);
    rig_run(&r, 2);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
    /* No source: the same events. */
    for (i = 0; i < 2; i++) {
        uint8_t o[128] = {0};
        peer_put(o + 8, PEER_EPOCH, 8);
        peer_put(o + 16, 3, 8);
        peer_put(o + 24, 3, 8);
        peer_put(o + 32, 1, 8);
        peer_put(o + 40, 1, 8);
        peer_put(o + 48, 1, 8);
        open_two(&r);
        if (i)
            control(&r, o, R);
        else
            picture(&r, o, 0);
        rig_run(&r, 4);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
}

/* The record that the last call submitted, once it is acknowledged. */
static void sent(struct rig *r, uint16_t kind, uint8_t *b)
{
    rig_run(r, 8);
    memcpy(b, r->p.staged, 512);
    assert(peer_get(b + 6, 2) == kind && peer_get(b, 4) <= 512);
    rig_ack(r);
    assert(sf_r22_session_idle(&r->s));
}
/* An event of Session's, which the caller takes. */
static void tell(struct rig *r, uint16_t kind, uint8_t *b, size_t n)
{
    const struct sophia_sf_record *e = NULL;
    unsigned i;
    peer_put(b, n, 4);
    peer_put(b + 4, 1, 2);
    peer_put(b + 6, kind, 2);
    peer_put(b + 8, PEER_EPOCH, 8);
    peer_put(b + 16, 0, 8);
    peer_put(b + 24, ++r->p.sequence, 8);
    peer_raw(&r->p, b, n);
    if (program)
        return;
    for (i = 0; i < 8 && sophia_ss_event(&r->s, &e); i++)
        rig_step(r);
    if (sophia_ss_state(&r->s) == SOPHIA_SS_FAILED)
        return;
    assert(e && e->header.kind == kind && !sophia_ss_consume(&r->s));
}
/* FrameStreamOpened or Closed for this open or close. */
static void stream(struct rig *r, uint16_t kind, const uint8_t *q)
{
    uint8_t b[112] = {0};
    memcpy(b + 32, q + 32, 72);
    peer_put(b + 104, kind == SOPHIA_SFT_OPENED ? 1 : 6, 4);
    peer_put(b + 108, kind == SOPHIA_SFT_OPENED ? 250 : 0, 4);
    tell(r, kind, b, sizeof b);
}
/* FrameOutcome of a commit, with a credit. */
static unsigned rejected = 6; /* the reason of kind 3 */
static void outcome(struct rig *r, const uint8_t *q, unsigned kind)
{
    uint8_t b[148] = {0};
    const uint8_t *c = q + 32 + 16; /* the scene, from its connection on */
    memcpy(b + 32, q + 32, 8);
    memcpy(b + 40, c, 40);
    peer_put(b + 80, kind, 2);
    peer_put(b + 82, kind == 3 ? rejected : 0, 2);
    peer_put(b + 84, kind == 2 ? 5 : 0, 8);
    peer_put(b + 92, 1, 8);
    peer_put(b + 100, 1, 8);
    memcpy(b + 108, c + 48, 8);       /* stream */
    memcpy(b + 116, c + 72, 16);      /* the bar's allocation */
    memcpy(b + 132, c + 40, 8);       /* binding */
    peer_put(b + 140, kind == 1 ? 0 : 9000, 8);
    tell(r, SOPHIA_SFT_OUTCOME, b, sizeof b);
}
static void refuse_commit(struct rig *r, const uint8_t *q, unsigned reason)
{
    uint8_t b[96] = {0};
    const uint8_t *c = q + 32 + 16;
    memcpy(b + 32, q + 32, 8);
    memcpy(b + 40, c, 16);
    memcpy(b + 56, c + 24, 16);
    memcpy(b + 72, c + 48, 8);
    memcpy(b + 80, c + 16, 8);
    peer_put(b + 88, SOPHIA_SFT_COMMIT, 2);
    peer_put(b + 90, reason, 2);
    tell(r, SOPHIA_SFT_REFUSED, b, sizeof b);
}
static int commit(uint64_t binding, enum sf_r22_change change, uint64_t *ticket)
{
    const struct sf_r20_target t = {{0, 1, 1, 1, 1, 0, 0, 10, 10}, 0};
    const struct sf_r22_scene v = {binding, change, 0, &t, 1};
    return sf_r22_pixels_commit(&px, &v, ticket);
}
/* Commits, and Session shows it. The picture that it retires comes back if asked. */
static void present(struct rig *r, uint64_t binding, enum sf_r22_change change, uint8_t *q)
{
    uint64_t ticket;
    assert(!commit(binding, change, &ticket));
    sent(r, SOPHIA_SFT_COMMIT, q);
    outcome(r, q, 1);
    outcome(r, q, 2);
}
static void open_stream(struct rig *r, uint64_t binding, uint8_t *q)
{
    uint64_t ticket;
    assert(!sf_r22_pixels_open(&px, binding, &ticket));
    sent(r, SOPHIA_SFT_OPEN, q);
    stream(r, SOPHIA_SFT_OPENED, q);
}
static void grant_popout(struct rig *r, uint64_t alloc)
{
    uint64_t id;
    assert(!popout(r, 1024, 512, &id));
    show(r, 2, r->p.staged, alloc, 1, 2);
    answer(r, r->p.staged, 1, 0, alloc, 1);
    take(r, 1, id);
    rig_run(r, 8);
}
static uint64_t shown(uint64_t binding, unsigned role)
{
    return sf_r22_pixels_stream(&px, binding)->shown[role].id;
}

static void streams(void)
{
    struct rig r;
    static uint8_t a[512], b[512], q[512];
    static const struct sf_r20_target none;
    const struct sophia_sf_allocation_request taller = {
        .transaction = 73, .operation = 2, .role = 2, .edge = 1, .prior_id = 0x63,
        .parent_id = 0x61, .parent_presentation_epoch = 5, .anchor_width = 48,
        .anchor_height = 32, .desired_width = 320, .desired_height = 400};
    const struct sf_r22_scene many = {1, SF_R22_CHANGE_NONE, 0, &none, 1000}; /* never read */
    uint8_t first[128], second[128];
    uint64_t id, ticket;
    enum sophia_ss_outcome done;
    uint32_t error;
    unsigned i, submits;

    /* Two streams, answered in reverse order, each with its own credit. */
    open_bars(&r);
    memcpy(first, lend(&r, &px, 0x61, 1, 1), 128);
    settle(&r, first);
    settle(&r, lend(&r, &px, 0x62, 2, 1));
    assert(!sf_r22_pixels_stream(&px, 1) && commit(1, SF_R22_CHANGE_BAR, &ticket) == SOPHIA_9P_BUSY);
    assert(!sf_r22_pixels_open(&px, 1, &ticket));
    assert(sf_r22_pixels_open(&px, 2, &ticket) == SOPHIA_9P_BUSY);
    sent(&r, SOPHIA_SFT_OPEN, a);
    assert(!sf_r22_pixels_open(&px, 2, &ticket));
    sent(&r, SOPHIA_SFT_OPEN, b);
    assert(peer_get(a + 88, 8) == 1 && peer_get(b + 88, 8) == 2); /* the binding */
    assert(peer_get(a + 96, 8) == 1 && peer_get(b + 96, 8) == 2); /* the stream */
    stream(&r, SOPHIA_SFT_OPENED, b);
    assert(commit(1, SF_R22_CHANGE_BAR, &ticket) == SOPHIA_9P_BUSY);
    /* An event to take and a read of SP2D hold no commit. */
    r.p.hold_targets = 1;
    r.s.files.r22.discovery_due = 1;
    rig_run(&r, 4);
    assert(!commit(2, SF_R22_CHANGE_BAR, &ticket));
    sent(&r, SOPHIA_SFT_COMMIT, b);
    assert(r.p.targets_held);
    r.p.hold_targets = 0;
    peer_answer_targets(&r.p);
    stream(&r, SOPHIA_SFT_OPENED, a);
    present(&r, 1, SF_R22_CHANGE_BAR, a);
    assert(shown(1, 0) == 1 && !shown(2, 0) && sf_r22_pixels_stream(&px, 1)->presentation_epoch == 5);
    assert(commit(2, SF_R22_CHANGE_NONE, &ticket) == SOPHIA_9P_BUSY);
    outcome(&r, b, 2);
    assert(shown(2, 0) == 2);
    /* A refusal on one leaves the other alone, and the same picture can go again. */
    settle(&r, lend(&r, &px, 0x62, 3, 1));
    assert(!commit(2, SF_R22_CHANGE_BAR, &ticket));
    sent(&r, SOPHIA_SFT_COMMIT, b);
    present(&r, 1, SF_R22_CHANGE_NONE, a);
    refuse_commit(&r, b, 2);
    assert(shown(2, 0) == 2);
    present(&r, 2, SF_R22_CHANGE_BAR, b);
    assert(shown(2, 0) == 3);

    /* A popout of 2 MiB is shown, and its bar can neither change nor lose it unasked. */
    grant_popout(&r, 0x63);
    memcpy(second, lend(&r, &px, 0x63, 4, 1), 128);
    settle(&r, second);
    present(&r, 1, SF_R22_CHANGE_POPOUT, a);
    assert(shown(1, 0) == 1 && shown(1, 1) == 4);
    assert(ask(&r, 2, 0x61, &id, &ticket) == SOPHIA_9P_BUSY);
    assert(!sf_r22_session_request(&r.s, &taller, 0, &id, &ticket)); /* the popout can */
    sent(&r, SOPHIA_SF_ALLOCATION_REQUEST, q);
    answer(&r, q, 2, 1, 0, 0);
    take(&r, 2, id);
    /* It is released. Its picture stays until the next commit of the bar retires it. */
    targets[32] = 2;
    peer_put(targets + 4, 168, 4);
    r.p.targets_bytes = 168;
    release_popout(&r, 0x63);
    assert(ask(&r, 2, 0x61, &id, &ticket) == SOPHIA_9P_BUSY);
    assert(popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY && shown(1, 1) == 4);
    assert(sf_r22_pixels_retire(&px, 4, &ticket) == SOPHIA_9P_BUSY);
    assert(commit(1, SF_R22_CHANGE_NONE, &ticket) == SOPHIA_9P_BUSY);
    present(&r, 1, SF_R22_CHANGE_LEAVE, a);
    i = (unsigned)peer_get(a, 4); /* it ends with the retire */
    assert(peer_get(a + 32 + 12, 2) == 2 && peer_get(a + i - 16, 8) == 4);
    assert(!shown(1, 1) && popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY);
    picture(&r, second, 0);
    grant_popout(&r, 0x64);
    /* One that is never shown is given back outside a commit, also behind another record. */
    memcpy(second, lend(&r, &px, 0x64, 4, 2), 128);
    settle(&r, second);
    targets[32] = 2;
    peer_put(targets + 4, 168, 4);
    r.p.targets_bytes = 168;
    release_popout(&r, 0x64);
    submits = r.p.submits;
    assert(!sf_r22_pixels_close(&px, 2, &ticket) && !sf_r22_pixels_retire(&px, 4, &ticket));
    assert(commit(1, SF_R22_CHANGE_NONE, &ticket) == SOPHIA_9P_BUSY);
    rig_run(&r, 8);
    memcpy(b, r.p.staged, 512);
    assert(peer_get(b + 6, 2) == SOPHIA_SFT_CLOSE && r.p.submits == submits + 1);
    rig_ack(&r);
    sent(&r, SOPHIA_SF_RESOURCE_RETIRE, q);
    assert(peer_get(q + 56, 8) == 4 && peer_get(q + 64, 8) == 2);
    assert(popout(&r, 1024, 512, &id) == SOPHIA_9P_BUSY);
    picture(&r, second, 0);
    stream(&r, SOPHIA_SFT_CLOSED, b);

    /* A bar that changes needs a new stream, which retires the old picture. */
    assert(!ask(&r, 2, 0x61, &id, &ticket));
    sent(&r, SOPHIA_SF_ALLOCATION_REQUEST, q);
    show(&r, 1, q, 0x61, 1, 1);
    memcpy(targets + 40, targets + 104, 64);
    peer_put(targets + 48, 2, 8);
    peer_put(targets + 4, 104, 4);
    peer_put(targets + 32, 1, 4);
    r.p.targets_bytes = 104;
    answer(&r, q, 1, 0, 0x61, 2);
    take(&r, 1, id);
    rig_run(&r, 8);
    memcpy(second, lend(&r, &px, 0x61, 5, 1), 128);
    settle(&r, second);
    assert(commit(1, SF_R22_CHANGE_BAR, &ticket) == SOPHIA_9P_BUSY);
    assert(sf_r22_pixels_open(&px, 1, &ticket) == SOPHIA_9P_BUSY);
    assert(!sf_r22_pixels_close(&px, 1, &ticket));
    sent(&r, SOPHIA_SFT_CLOSE, a);
    stream(&r, SOPHIA_SFT_CLOSED, a);
    open_stream(&r, 1, a);
    present(&r, 1, SF_R22_CHANGE_BAR, a);
    i = (unsigned)peer_get(a, 4);
    assert(shown(1, 0) == 5 && peer_get(a + i - 16, 8) == 1);
    picture(&r, first, 0);

    /* Submits that are refused: the numbers go on, and each can be tried again. */
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    for (i = 0; i < 4; i++) {
        unsigned again;
        uint64_t tx = 0;
        if (i == 1)
            settle(&r, lend(&r, &px, 0x61, 1, 2));
        for (again = 0; again < 2; again++) {
            const int s = i == 0   ? sf_r22_pixels_open(&px, 2, &ticket)
                          : i == 1 ? commit(1, SF_R22_CHANGE_BAR, &ticket)
                          : i == 2 ? sf_r22_pixels_retire(&px, 1, &ticket)
                                   : sf_r22_pixels_close(&px, 1, &ticket);
            assert(!s);
            r.p.policy = again ? P_ACCEPT : P_ERROR;
            r.p.error = 22;
            r.p.once = !again;
            if (again) {
                sent(&r, i == 0   ? SOPHIA_SFT_OPEN
                         : i == 1 ? SOPHIA_SFT_COMMIT
                         : i == 2 ? SOPHIA_SF_RESOURCE_RETIRE
                                  : SOPHIA_SFT_CLOSE, q);
                assert(peer_get(q + 32, 8) > tx);
                if (i == 1)
                    outcome(&r, q, 3);
            } else {
                rig_run(&r, 12);
                assert(!sophia_ss_outcome(&r.s, ticket, &done, &error) &&
                       done == SOPHIA_SS_REFUSED && error == 22);
                tx = px.streams.last_transaction - (i == 1); /* a commit with a retire has two */
            }
        }
    }
    assert(shown(1, 0) == 5 && sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    assert(sf_r22_pixels_commit(&px, &many, &ticket) == SOPHIA_9P_ARGUMENT);
    picture(&r, second, 0);
    assert(!shown(1, 0));
    rig_close(&r);

    /* An event that answers nothing ends it: twice, and without any source. */
    for (i = 0; i < 2; i++) {
        if (i)
            open_two(&r);
        else {
            open_bars(&r);
            open_stream(&r, 1, a);
        }
        stream(&r, SOPHIA_SFT_OPENED, a);
        rig_run(&r, 2);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        rig_close(&r);
    }
    /* The sources come before the first request. */
    open_two(&r);
    assert(!ask(&r, 1, 1, &id, &ticket));
    assert(sf_r22_pixels_attach(&r.s, &px, sources, 3) == SOPHIA_9P_ARGUMENT);
    rig_close(&r);
}

/* A place as Session names it: of the bar on binding 1 or 2. */
static void place(uint8_t *b, uint64_t binding, uint64_t candidate, uint64_t target)
{
    const struct sf_r22_target *t = sf_r22_session_client(px.session)->held;
    unsigned i;
    while (t->binding_generation != binding)
        t++;
    peer_put(b + 32, 77, 8);
    peer_put(b + 40, PEER_EPOCH, 8);
    peer_put(b + 48, sf_r22_session_client(px.session)->content_epoch, 8);
    peer_put(b + 56, t->output_id, 8);
    peer_put(b + 64, t->output_generation, 8);
    peer_put(b + 72, candidate, 8);
    peer_put(b + 80, 5, 8);
    peer_put(b + 88, 1, 8);
    peer_put(b + 96, t->allocation_id, 8);
    peer_put(b + 104, t->allocation_generation, 8);
    for (i = 0; i < 3; i++)
        peer_put(b + 112 + 8 * i, i == 1 ? 1 : target, 8);
}
static void action(struct rig *r, uint64_t binding, uint64_t candidate, uint64_t target,
                   uint64_t event)
{
    uint8_t b[152] = {0};
    place(b, binding, candidate, target);
    peer_put(b + 136, event, 8);
    peer_put(b + 144, 1, 2);
    tell(r, SOPHIA_SF_ACTION, b, sizeof b);
}
static void hover(struct rig *r, uint64_t binding, uint64_t candidate, uint64_t event, uint64_t at)
{
    uint8_t b[160] = {0};
    if (binding)
        place(b, binding, candidate, 1);
    peer_put(b + 32, 77, 8);
    peer_put(b + 40, PEER_EPOCH, 8);
    peer_put(b + 48, sf_r22_session_client(px.session)->content_epoch, 8);
    peer_put(b + 136, event, 8);
    peer_put(b + 144, binding ? 1 : 2, 2);
    peer_put(b + 146, binding ? 0 : 1, 2);
    peer_put(b + 152, at, 8);
    tell(r, SF_R20_POINTER_HOVER, b, sizeof b);
}
/* Two bars shown, by candidates 1 and 2. */
static void show_two(struct rig *r)
{
    static uint8_t q[512];
    uint64_t b;
    open_bars(r);
    for (b = 1; b <= 2; b++) {
        settle(r, lend(r, &px, 0x60 + b, b, 1));
        open_stream(r, b, q);
        present(r, b, SF_R22_CHANGE_BAR, q);
    }
}

static void input(void)
{
    struct rig r;
    static uint8_t a[512], b[512], q[512];
    uint64_t ticket;
    unsigned i, submits;
    for (i = 0; i < 2; i++) { /* the same at both masks */
        extensions = i ? SF_R20_POINTER : 0;
        show_two(&r);
        assert(sf_r22_session_limits(&r.s)->base.hover_granted == i);
        /* One bar repaints twice for two clicks, and the other waits after SP1Q. */
        action(&r, 1, 1, 1, 1);
        assert(!sf_r22_pixels_answer(&px, 1, 1, &ticket));
        assert(sf_r22_pixels_answer(&px, 1, 1, &ticket) == SOPHIA_9P_AGAIN);
        sent(&r, SOPHIA_SF_ACTION_ACK, q);
        assert(peer_get(q + 32 + 104, 8) == 1 && peer_get(q + 32 + 112, 2) == 1);
        memcpy(a, lend(&r, &px, 0x61, 3, 1), 128);
        control(&r, a, Q);
        rig_run(&r, 2);
        assert(!sf_r22_pixels_fill(&px, 0x61));
        action(&r, 2, 2, 1, 2);
        /* The answer does not wait for a record before it, and a commit waits for the answer. */
        submits = r.p.submits;
        assert(!sf_r22_pixels_answer(&px, 2, 1, &ticket));
        assert(commit(2, SF_R22_CHANGE_NONE, &ticket) == SOPHIA_9P_BUSY);
        sent(&r, SOPHIA_SF_ACTION_ACK, q);
        assert(r.p.submits == submits + 1);
        memcpy(b, lend(&r, &px, 0x62, 4, 1), 128);
        settle(&r, b);
        present(&r, 2, SF_R22_CHANGE_BAR, q);
        assert(shown(2, 0) == 4 && shown(1, 0) == 1);
        action(&r, 2, 3, 1, 3);
        assert(!sf_r22_pixels_fill(&px, 0x62)); /* both names are out */
        assert(!sf_r22_pixels_answer(&px, 3, 2, &ticket));
        sent(&r, SOPHIA_SF_ACTION_ACK, q);
        assert(peer_get(q + 32 + 112, 2) == 2);
        {
            uint8_t old[128];
            memcpy(old, b, 128);
            peer_put(old + 40, 2, 8); /* picture 2.1 comes back */
            peer_put(old + 48, 1, 8);
            picture(&r, old, 0);
        }
        settle(&r, lend(&r, &px, 0x62, 2, 2));
        present(&r, 2, SF_R22_CHANGE_BAR, q);
        assert(shown(2, 0) == 2 && shown(1, 0) == 1);
        picture(&r, a, 2); /* the rest of its loan */
        control(&r, a, R);
        rig_run(&r, 2);
        present(&r, 1, SF_R22_CHANGE_BAR, q);
        assert(shown(1, 0) == 3);
        if (!i) {
            assert(sf_r22_pixels_ack(&px, &ticket) == SOPHIA_9P_AGAIN);
            hover(&r, 1, 5, 4, 1);
            rig_run(&r, 2);
            assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        } else {
            hover(&r, 1, 5, 4, 1);
            hover(&r, 0, 0, 5, 2);
            hover(&r, 2, 4, 6, 3);
            assert(!sf_r22_pixels_ack(&px, &ticket));
            sent(&r, SF_R20_POINTER_ACK, q);
            assert(peer_get(q + 56, 8) == 3 && peer_get(q + 64, 2) == 1);
            assert(sf_r22_pixels_ack(&px, &ticket) == SOPHIA_9P_AGAIN);
            /* Session does not take an answer: nobody knows what it still holds. */
            action(&r, 2, 4, 1, 7);
            r.p.policy = P_ERROR;
            r.p.error = 22;
            r.p.once = 1;
            assert(!sf_r22_pixels_answer(&px, 7, 1, &ticket));
            rig_run(&r, 4);
            assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
        }
        rig_close(&r);
    }
    extensions = 0;
    /* Input without sources, though a bar is held. */
    open_two(&r);
    px.session = &r.s;
    {
        uint8_t e[152] = {0};
        for (i = 32; i < 144; i += 8)
            peer_put(e + i, 1, 8);
        peer_put(e + 40, PEER_EPOCH, 8);
        peer_put(e + 48, sf_r22_session_client(&r.s)->content_epoch, 8);
        peer_put(e + 144, 1, 2);
        tell(&r, SOPHIA_SF_ACTION, e, sizeof e);
    }
    rig_run(&r, 2);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
}

/* A click on an indicator, and a pointer record, through the installed calls. */
static void indicator(void)
{
    struct sophia_ob *const bar = (struct sophia_ob *)&px; /* its only member */
    struct rig r;
    static uint8_t q[512];
    uint8_t b[68] = {0};
    const struct sophia_sf_record *e = NULL;
    struct sophia_ob_pointer v;
    uint64_t first, second, before;
    unsigned i;
    extensions = SF_R20_POINTER;
    show_two(&r);
    action(&r, 2, 2, 7, 1);
    assert(sophia_ob_activate(bar, 1, 4, &second) == SOPHIA_9P_AGAIN); /* not answered yet */
    assert(!sophia_ob_answer(bar, 1, 1, &first));
    assert(sophia_ob_activate(bar, 1, 0, &second) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_ob_activate(bar, 1, 4, &second) && second != first);
    assert(sophia_ob_activate(bar, 1, 4, &second) == SOPHIA_9P_AGAIN); /* once */
    rig_run(&r, 8); /* the answer goes first */
    assert(peer_get(r.p.staged + 6, 2) == SOPHIA_SF_ACTION_ACK);
    before = peer_get(r.p.staged + 32, 8);
    rig_ack(&r);
    sent(&r, SOPHIA_SF_INDICATOR_ACTIVATE, q);
    assert(peer_get(q, 4) == 32 + 56 && peer_get(q + 32, 8) == before + 1);
    assert(peer_get(q + 40, 8) == PEER_EPOCH && peer_get(q + 48, 8) == 4);
    assert(peer_get(q + 56, 8) == sf_r22_session_client(&r.s)->held[1].output_id);
    assert(peer_get(q + 64, 8) == 7 && peer_get(q + 72, 8) == 7 && peer_get(q + 80, 8) == 1);
    /* The outcome comes whole, whatever it says. */
    memcpy(b + 32, q + 32, 24);
    peer_put(b + 56, 1, 8);
    peer_put(b + 64, 1, 2);
    peer_put(b + 66, 1, 2);
    program = 1;
    tell(&r, SOPHIA_SF_INDICATOR_ACTIVATION_OUTCOME, b, sizeof b);
    for (i = 0; i < 8 && sophia_ss_event(&r.s, &e); i++)
        rig_step(&r);
    assert(e && e->header.kind == SOPHIA_SF_INDICATOR_ACTIVATION_OUTCOME);
    assert(e->value.indicator_activation_outcome.transaction == before + 1 &&
           e->value.indicator_activation_outcome.snapshot_generation == 4 &&
           e->value.indicator_activation_outcome.event_id == 1 &&
           e->value.indicator_activation_outcome.status == 1 &&
           e->value.indicator_activation_outcome.reason == 1);
    assert(!sophia_ob_get_pointer(bar, &v) && !sophia_ss_consume(&r.s));
    hover(&r, 1, 1, 2, 1);
    for (i = 0; i < 8 && sophia_ss_event(&r.s, &e); i++)
        rig_step(&r);
    assert(sophia_ob_get_pointer(bar, &v) && v.kind == SOPHIA_OB_EVENT_HOVER && v.over == 1);
    assert(v.event_id == 2 && v.target_id == 1 && v.candidate_generation == 1 &&
           v.output_id == sf_r22_session_client(&r.s)->held[0].output_id);
    assert(!sophia_ss_consume(&r.s) && !sophia_ob_ack(bar, &first));
    program = 0;
    sent(&r, SF_R20_POINTER_ACK, q);
    assert(sophia_ob_ack(bar, &first) == SOPHIA_9P_AGAIN);
    action(&r, 1, 1, 1, 3);
    assert(!sophia_ob_answer(bar, 3, 0, &first)); /* stale: nothing to ask for */
    assert(sophia_ob_activate(bar, 3, 4, &second) == SOPHIA_9P_AGAIN);
    sent(&r, SOPHIA_SF_ACTION_ACK, q);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    rig_close(&r);
    extensions = 0;
}

/* Only requests go out, and it hears no record of a later slice. */
static void reads_only(void)
{
    struct rig r;
    struct sophia_sf_record request = rig_request(1);
    uint64_t ticket = 0;
    unsigned submits;
    open_bar(&r);
    submits = r.p.submits;
    assert(sophia_ss_submit(&r.s, &request, 1, &ticket) == SOPHIA_9P_ARGUMENT && !ticket);
    rig_run(&r, 8);
    assert(r.p.submits == submits && sophia_ss_state(&r.s) == SOPHIA_SS_READY);
    peer_app_event(&r.p);
    rig_run(&r, 8);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
    /* Limits never changes, so it is never announced. Indicators is. */
    open_bar(&r);
    peer_published(&r.p, SOPHIA_SF_INDICATORS, 1, 0x401);
    hear(&r, SOPHIA_SF_INDICATORS, 1, 0x401);
    peer_published(&r.p, SOPHIA_SF_LIMITS, 9, 0x101);
    rig_run(&r, 8);
    assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED);
    rig_close(&r);
}

/* Without revision 22 the file is never walked and kind 9 ends the session. */
static void older_sessions(void)
{
    struct rig r;
    unsigned i, seen = 0;
    for (i = 0; i < row_count; i++) {
        struct sophia_sf_record v;
        if (!strncmp(rows[i].session, "bar-22", 6))
            continue;
        seen++;
        assert(!strcmp(rows[i].result, "refuse"));
        assert(sophia_sf_decode(rows[i].bytes, rows[i].size, &v));
        assert(sophia_sf_decode_revision(rows[i].bytes, rows[i].size, SOPHIA_SFT_REVISION, &v));
        rig_ready(&r, &rig_config);
        r.p.bindings_shown = 1;
        assert(!sf_r22_session_limits(&r.s) && !sf_r22_session_bindings(&r.s));
        assert(sophia_ss_object(&r.s, BINDINGS, 0, 0) == SOPHIA_9P_ARGUMENT);
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_READY && !r.p.object_walks[BINDINGS]);
        peer_raw(&r.p, rows[i].bytes, rows[i].size);
        rig_run(&r, 8);
        assert(sophia_ss_state(&r.s) == SOPHIA_SS_FAILED && !r.p.object_walks[BINDINGS]);
        rig_close(&r);
    }
    assert(seen == 3);
}

int main(void)
{
    load();
    offers();
    answers();
    same_facts();
    pinned_open();
    superseded();
    ahead_of_outputs();
    refusals();
    joined();
    joining();
    discovery();
    requests();
    pixels();
    streams();
    input();
    indicator();
    reads_only();
    older_sessions();
    puts("revision 22 session: offer, welcome, same facts, pin, reopen, refusals, joined feeds, discovery, requests, pixels, streams, input, indicator, older sessions passed");
    return 0;
}
