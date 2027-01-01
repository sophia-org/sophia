/* Reading output-bindings at draft revision 22, built with OUTPUT_BAR=1. The
 * host is scripted; none offers the revision yet. Its records are shared with
 * the Rust SDK and written from the layout, not by a codec. */
#include "shell_session_peer.h"
#include "../r22/session.h"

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
static void say(struct rig *r, const char *name)
{
    const struct row *v = row(name);
    peer_raw(&r->p, v->bytes, v->size);
}
static int attach(struct rig *r, const struct sophia_ss_config *c)
{
    return sophia_ss_open_attached(&r->s, &wire, 41, c, r->storage,
                                   sophia_ss_storage_bytes(4096, 8192));
}
static struct sophia_ss_config asks(void)
{
    struct sophia_ss_config c = rig_config;
    c.offer = sf_r22_session_hello();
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
        if (sf_r22_client_may_ask(sf_r22_session_client(&r->s), i))
            text[n++] = (char)('0' + i);
    text[n] = 0;
    return text;
}
static int asks_for(const struct rig *r, const char *want, int files)
{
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
    /* No channel is known, so the first SP2D record is foreign, whatever it names. */
    fresh(&r, "say-bindings-2", "bindings-2", 0x902);
    {
        uint8_t b[40] = "SP2D";
        struct sf_r22_client c = *sf_r22_session_client(&r.s);
        assert(!c.channel);
        peer_put(b + 4, 40, 4);
        peer_put(b + 8, PEER_EPOCH, 8);
        peer_put(b + 16, 3, 8);
        peer_put(b + 24, 43, 8);
        assert(sf_r22_client_discovery(&c, b, sizeof b) == -1);
    }
    rig_close(&r);
}

/* It reads only, and hears no record of a later slice. */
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
    reads_only();
    older_sessions();
    puts("revision 22 session: offer, welcome, same facts, pin, reopen, refusals, joined feeds, older sessions passed");
    return 0;
}
