/* The bars while outputs change, against a scripted Session: one sequence, shared with the
 * Rust SDK. Output 2 comes, goes with its popout shown, comes back, goes while its source is
 * lent, comes back and is rescaled. Output 1 keeps its allocation and its binding. */
#define BARS_PARTS
#include "r22_bars_test.c"

enum { A, B, UP }; /* a bar on each output, and the popout */
static struct {
    unsigned submits, writes, offers;
    uint64_t allocation, event, facts, binding[2];
    unsigned scale, tone[2], frames[2], opens[2];
    int dark;                /* cancel the frames of output 2 */
    unsigned cancelled;      /* how many */
    int hold, keep;          /* hold output 2 after SP1Q; keep a popout request unanswered */
    uint8_t held[128], late[512];
    struct {
        uint64_t allocation;
        uint8_t request[512], row[64];
    } place[3];
    struct {
        int live;
        uint8_t offer[128];
    } picture[16];
    uint8_t opened[2][512];
    int open[2], up; /* output of the popout */
    uint64_t candidate[2];
} now;

/* SP2D as it is now. */
static void targets_now(struct rig *r)
{
    unsigned i, n = 0;
    for (i = 0; i < 3; i++)
        if (now.place[i].allocation)
            memcpy(targets + 40 + 64 * n++, now.place[i].row, 64);
    peer_put(targets + 4, 40 + 64 * n, 4);
    peer_put(targets + 32, n, 4);
    r->p.targets_bytes = 40 + 64 * n;
}

/* Both files under new facts. Output 2 is in Outputs or not, and has a row in this state. */
static void publish(struct rig *r, int there, unsigned state, unsigned row_reason)
{
    static uint8_t files[32][2][256];
    static unsigned used;
    const uint64_t at = ++now.facts;
    uint8_t *o = files[used % 32][0], *b = files[used % 32][1];
    uint8_t v[56];
    size_t n;
    struct sf_r22_bindings rows;
    unsigned i;
    used++;
    memcpy(o, row("outputs-5")->bytes, row("outputs-5")->size);
    peer_put(o, there ? 152 : 112, 4);
    peer_put(o + 56, at, 8);
    peer_put(o + 64, there ? 2 : 1, 4);
    if (there && now.scale == 2) {
        peer_put(o + 112 + 16, 960, 4);
        peer_put(o + 112 + 20, 540, 4);
        peer_put(o + 112 + 24, 2, 4);
        peer_put(o + 112 + 32, 2, 8);
    }
    assert(!sf_r22_bindings_decode(row("bindings-2")->bytes, row("bindings-2")->size, 3, &rows));
    rows.facts_generation = at;
    rows.bindings_revision = at;
    rows.count = state ? 2 : 1;
    rows.rows[1].binding_generation = now.binding[B];
    rows.rows[1].state = (uint16_t)state;
    rows.rows[1].reason = (uint16_t)row_reason;
    assert(!sf_r22_bindings_encode(b, 256, 3, &rows, &n));
    for (i = 0; i < 2; i++) {
        const unsigned kind = i ? BINDINGS : SOPHIA_SF_OUTPUTS;
        r->p.object_data[kind] = i ? b : o;
        r->p.object_bytes[kind] = i ? n : (there ? 152 : 112);
        r->p.object_qids[kind] = at * 256 + kind;
        memcpy(v, row(i ? "say-bindings-2" : "say-outputs-5")->bytes, 56);
        peer_put(v + 24, ++r->p.sequence, 8);
        peer_put(v + 40, at, 8);
        peer_put(v + 48, at * 256 + kind, 8);
        peer_raw(&r->p, v, 56);
    }
}

static void give_back(struct rig *r, unsigned id)
{
    assert(now.picture[id].live);
    now.picture[id].live = 0;
    picture(r, now.picture[id].offer, 0);
}

/* What is taken from an allocation by the time it is over, in the order of the contract. */
static void settle_output(struct rig *r, unsigned reason)
{
    const uint64_t binding = now.binding[B];
    unsigned i;
    if (now.place[UP].allocation && now.up == B) {
        answer(r, now.place[UP].request, 4, reason, now.place[UP].allocation, 1);
        now.place[UP].allocation = 0;
    }
    if (now.place[B].allocation)
        answer(r, now.place[B].request, 4, reason, now.place[B].allocation, 1);
    now.place[B].allocation = 0;
    targets_now(r);
    if (now.open[B])
        stream(r, SOPHIA_SFT_CLOSED, now.opened[B]);
    now.open[B] = 0;
    if (now.hold == 2) {
        picture(r, now.held, 4);
        control(r, now.held, R | CANCELLED);
        now.hold = 0;
    }
    for (i = 0; i < 16; i++)
        if (now.picture[i].live && peer_get(now.picture[i].offer + 88, 8) == binding)
            give_back(r, i);
}

static void took_offer(struct rig *r, const uint8_t *o)
{
    const uint64_t alloc = peer_get(o + 56, 8), id = peer_get(o + 40, 8);
    const int up = alloc == now.place[UP].allocation;
    const unsigned at = up ? (unsigned)now.up : alloc == now.place[A].allocation ? A : B;
    assert(peer_get(o + 88, 8) == now.binding[at] && id < 16 && !now.picture[id].live);
    assert(up || alloc == now.place[at].allocation);
    same_picture(memory[at], at + 1, up, up ? 0 : now.tone[at]++ % 4, (unsigned)peer_get(o + 120, 4),
                 (unsigned)peer_get(o + 124, 4));
    now.offers++;
    memcpy(now.picture[id].offer, o, 128);
    control(r, o, Q);
    if (now.hold && at == B) {
        now.hold = 2;
        memcpy(now.held, o, 128);
        return;
    }
    now.picture[id].live = 1;
    picture(r, o, 2);
    control(r, o, R);
}

static void grant(struct rig *r, const uint8_t *q)
{
    const int up = peer_get(q + 82, 2) == 2;
    const unsigned at = peer_get(q + 32 + 136, 8) == now.binding[A] ? A : B;
    const unsigned slot = up ? UP : at, k = at == B ? now.scale : 1;
    uint8_t b[208], *t = now.place[slot].row;
    assert(!now.place[slot].allocation && peer_get(q + 32 + 136, 8) == now.binding[at]);
    now.place[slot].allocation = ++now.allocation;
    memcpy(now.place[slot].request, q, 512);
    if (up) {
        now.up = (int)at;
        assert(peer_get(q + 144, 4) == 200 && peer_get(q + 148, 4) == 120);
    } else
        assert(peer_get(q + 144, 4) == 1920 / k && peer_get(q + 148, 4) == 24);
    grant_to(b, q, 1, 0, now.allocation, 1);
    peer_put(b + 32 + 88, k, 8);
    peer_put(b + 32 + 120, peer_get(q + 144, 4) * k, 4);
    peer_put(b + 32 + 124, peer_get(q + 148, 4) * k, 4);
    peer_put(b + 32 + 128, k, 4);
    memset(t, 0, 64);
    peer_put(t, now.allocation, 8);
    peer_put(t + 8, 1, 8);
    memcpy(t + 16, q + 56, 16);
    peer_put(t + 32, peer_get(q + 144, 4) * k, 8);
    peer_put(t + 40, peer_get(q + 148, 4) * k, 8);
    memcpy(t + 48, q + 32 + 136, 8);
    peer_put(t + 56, at + 1, 4);
    peer_put(t + 60, up ? 2 : 1, 4);
    targets_now(r);
    peer_put(b + 24, ++r->p.sequence, 8);
    peer_raw(&r->p, b, sizeof b);
}

static void took_record(struct rig *r, const uint8_t *q)
{
    const unsigned n = (unsigned)peer_get(q, 4);
    unsigned at;
    switch ((unsigned)peer_get(q + 6, 2)) {
    case SOPHIA_SF_ALLOCATION_REQUEST:
        if (now.keep && peer_get(q + 82, 2) == 2) {
            memcpy(now.late, q, 512);
            now.keep = 2;
            return;
        }
        if (peer_get(q + 80, 2) == 3) {
            answer(r, q, 3, 0, now.place[UP].allocation, 1);
            now.place[UP].allocation = 0;
            targets_now(r);
            return;
        }
        grant(r, q);
        return;
    case SOPHIA_SFT_OPEN:
        at = peer_get(q + 88, 8) == now.binding[A] ? A : B;
        assert(peer_get(q + 88, 8) == now.binding[at] && !now.open[at]);
        now.open[at] = 1;
        now.opens[at]++;
        memcpy(now.opened[at], q, 512);
        stream(r, SOPHIA_SFT_OPENED, q);
        return;
    case SOPHIA_SFT_COMMIT:
        at = peer_get(q + 88, 8) == now.binding[A] ? A : B;
        assert(peer_get(q + 88, 8) == now.binding[at] && now.open[at]);
        if (now.dark && at == B) {
            now.cancelled++;
            rejected = 11;
            outcome(r, q, 3);
            return;
        }
        now.frames[at]++;
        now.candidate[at] = peer_get(q + 64, 8);
        outcome(r, q, 1);
        outcome(r, q, 2);
        if (peer_get(q + 44, 2) & 2)
            give_back(r, (unsigned)peer_get(q + n - 16, 8));
        return;
    case SOPHIA_SF_ACTION_ACK:
        assert(peer_get(q + 32 + 104, 8) == now.event && peer_get(q + 32 + 112, 2) == 1);
        return;
    default:
        fprintf(stderr, "kind %u\n", (unsigned)peer_get(q + 6, 2));
        assert(!"a record that this sequence does not need");
    }
}

static void go(struct rig *r)
{
    unsigned i;
    for (i = 0; i < 120; i++) {
        rig_step(r);
        assert(sophia_ss_state(&r->s) == SOPHIA_SS_READY && !bars_step(&bars));
        while (now.writes < r->p.ring_writes) {
            uint8_t o[128];
            const unsigned w = now.writes++;
            memcpy(o, r->p.ring_bytes[w], 128);
            if (!r->p.ring_error[w])
                took_offer(r, o);
        }
        if (now.submits != r->p.submits) {
            uint8_t q[512];
            memcpy(q, r->p.staged, 512);
            assert(r->p.submits == now.submits + 1);
            now.submits = r->p.submits;
            took_record(r, q);
        }
    }
}

static void click(struct rig *r, unsigned at, unsigned target)
{
    uint8_t b[152] = {0};
    px.session = &r->s;
    place(b, now.binding[at], now.candidate[at], target);
    if (!target) {
        peer_put(b + 96, now.place[UP].allocation, 8);
        peer_put(b + 120, 0, 8);
    }
    peer_put(b + 136, ++now.event, 8);
    peer_put(b + 144, target ? 1 : 2, 2);
    tell(r, SOPHIA_SF_ACTION, b, sizeof b);
    go(r);
}

/* A click on output 1 shows its next picture, whatever happens to output 2. */
static void other_goes_on(struct rig *r)
{
    const unsigned frames = now.frames[A];
    const uint64_t allocation = now.place[A].allocation;
    click(r, A, 1);
    assert(now.frames[A] == frames + 1 && now.place[A].allocation == allocation);
}

static void comes(struct rig *r)
{
    const unsigned frames = now.frames[B];
    now.binding[B]++;
    now.tone[B] = 0;
    publish(r, 1, SF_R22_BOUND, 0);
    go(r);
    assert(now.frames[B] == frames + 1 && now.place[B].allocation);
}

/* The binding of output 2 retires, and then its row goes or is Bound anew. */
static void goes(struct rig *r, int there)
{
    const unsigned submits = now.submits, offers = now.offers;
    publish(r, there, SF_R22_RETIRING, 0);
    settle_output(r, there ? 8 : 7);
    go(r);
    /* Nothing is asked of the client, and it sends nothing. */
    assert(now.submits == submits && now.offers == offers);
}

static void start(struct rig *r, uint64_t mask)
{
    memset(&now, 0, sizeof now);
    now.facts = 5;
    now.scale = 1;
    now.allocation = 0x60;
    now.binding[A] = now.binding[B] = 1;
    extensions = mask;
    program = 0;
    open_ready(r);
    assert(!bars_start(&bars, &r->s, sources, 3));
    program = 1;
    publish(r, 0, 0, 0);
    now.submits = r->p.submits;
    go(r);
    assert(now.frames[A] == 1);
    comes(r);
}

static void stop(struct rig *r)
{
    close(r->p.fd);
    r->p.fd = -1;
    rig_step(r);
    assert(sophia_ss_state(&r->s) == SOPHIA_SS_CLOSED);
    extensions = 0;
}

static void sequence(uint64_t mask)
{
    static const char want[] =
        "r22 ready 1 1 1\nr22 ready 2 2 2\nr22 action 2 2\nr22 popout 2\n"
        "r22 action 1 2\nr22 popout 1\nr22 dismiss 1\nr22 ready 2 3 2\n"
        "r22 action 2 1\nr22 action 1 1\nr22 action 1 1\nr22 ready 2 4 2\n"
        "r22 ready 2 5 2\nr22 action 1 1\n";
    char lines[1024] = {0};
    struct rig r;
    FILE *log = tmpfile();
    const int old = dup(2);
    assert(log && old >= 0);
    if (!getenv("SHOW"))
        dup2(fileno(log), 2);
    start(&r, mask);
    click(&r, B, 2);
    assert(now.place[UP].allocation && now.up == B && now.frames[B] == 2);
    goes(&r, 0);
    publish(&r, 0, 0, 0);
    go(&r);
    click(&r, A, 2);
    assert(now.place[UP].allocation && now.up == A);
    click(&r, A, 0);
    assert(!now.place[UP].allocation && !bars.popout.allocation);
    comes(&r);
    now.hold = 1;
    click(&r, B, 1);
    assert(now.hold == 2);
    other_goes_on(&r);
    goes(&r, 0);
    other_goes_on(&r);
    publish(&r, 0, 0, 0);
    go(&r);
    comes(&r);
    now.scale = 2;
    goes(&r, 1);
    comes(&r);
    assert(now.binding[B] == 5 && now.opens[A] == 1 && now.opens[B] == 4);
    stream(&r, SOPHIA_SFT_CLOSED, now.opened[A]); /* it has idled */
    now.open[A] = 0;
    go(&r);
    other_goes_on(&r);
    assert(now.opens[A] == 2);
    stop(&r);
    dup2(old, 2);
    close(old);
    rewind(log);
    assert(getenv("SHOW") || fread(lines, 1, sizeof lines - 1, log) > 0);
    fclose(log);
    assert(getenv("SHOW") || !strcmp(lines, want));
}

/* What the client sends can cross the end of the binding. */
static void crossings(void)
{
    struct rig r;
    /* The offer is refused before the client hears why. */
    start(&r, 0);
    r.p.ring_error[r.p.ring_writes] = 116;
    click(&r, B, 1);
    other_goes_on(&r);
    goes(&r, 1);
    comes(&r);
    /* A popout that was asked for on the old binding is refused after the new one is read. */
    now.keep = 1;
    click(&r, B, 2);
    assert(now.keep == 2);
    now.keep = 0;
    goes(&r, 1);
    comes(&r);
    answer(&r, now.late, 2, 1, 0, 0);
    go(&r);
    click(&r, B, 2);
    assert(now.place[UP].allocation && now.up == B);
    stop(&r);
    /* A picture of output 2 waits for the reply to an offer of output 1, and never goes. */
    start(&r, 0);
    r.p.hold_ring = 1;
    now.hold = 1;
    {
        uint8_t o[128];
        const unsigned w = r.p.ring_writes;
        unsigned i;
        uint8_t b[152] = {0};
        px.session = &r.s;
        for (i = 0; i < 2; i++) {
            memset(b, 0, sizeof b);
            place(b, now.binding[i], now.candidate[i], 1);
            peer_put(b + 136, ++now.event, 8);
            peer_put(b + 144, 1, 2);
            tell(&r, SOPHIA_SF_ACTION, b, sizeof b);
        }
        for (i = 0; i < 40; i++) {
            rig_step(&r);
            assert(!bars_step(&bars));
        }
        assert(r.p.ring_writes == w + 1 && bars.bar[B].filled);
        now.submits = r.p.submits;
        now.hold = 0;
        publish(&r, 1, SF_R22_RETIRING, 0);
        settle_output(&r, 8);
        for (i = 0; i < 40; i++) {
            rig_step(&r);
            assert(!bars_step(&bars));
        }
        r.p.hold_ring = 0;
        peer_count(&r.p, r.p.ring_tag, 128);
        memcpy(o, r.p.ring_bytes[w], 128);
    }
    go(&r);
    comes(&r);
    stop(&r);
}

/* The held loan of output 2 is cancelled, with its binding still Bound. */
static void cancel(struct rig *r)
{
    assert(now.hold == 2);
    now.hold = 1;
    picture(r, now.held, 4);
    control(r, now.held, R | CANCELLED);
}
/* A click on output 2, whose picture waits at Session. */
static void lend_and_hold(struct rig *r)
{
    const unsigned frames = now.frames[B], offers = now.offers;
    now.hold = 1;
    click(r, B, 1);
    assert(now.hold == 2 && now.offers == offers + 1 && now.frames[B] == frames);
}

/* Session has no memory for a copy: it cancels the loan, and the bar stays as it is. */
static void pressure(uint64_t mask)
{
    struct rig r;
    uint8_t first[128];
    unsigned frames, offers;
    start(&r, mask);
    /* Once more, by itself, with the next numbers. */
    lend_and_hold(&r);
    other_goes_on(&r);
    memcpy(first, now.held, 128);
    now.tone[B]--; /* the same picture again */
    frames = now.frames[B], offers = now.offers;
    cancel(&r);
    go(&r);
    assert(now.hold == 2 && now.offers == offers + 1 && now.frames[B] == frames);
    assert(peer_get(now.held + 32, 8) > peer_get(first + 32, 8) &&
           peer_get(now.held + 40, 8) == peer_get(first + 40, 8) &&
           peer_get(now.held + 48, 8) == peer_get(first + 48, 8) + 1);
    now.hold = 0;
    now.picture[peer_get(now.held + 40, 8)].live = 1;
    picture(&r, now.held, 2);
    control(&r, now.held, R);
    go(&r);
    assert(now.frames[B] == frames + 1 && now.offers == offers + 1);
    /* Cancelled again, it waits for the next click, which then shows both repaints. */
    lend_and_hold(&r);
    now.tone[B]--;
    cancel(&r);
    go(&r);
    now.tone[B]--;
    frames = now.frames[B], offers = now.offers;
    cancel(&r);
    go(&r);
    other_goes_on(&r);
    assert(now.offers == offers + 1 && now.frames[B] == frames);
    now.hold = 0;
    click(&r, B, 1);
    assert(now.frames[B] == frames + 2 && now.tone[B] == 4);
    /* The output goes with the cancellation: nothing more is offered on it. */
    lend_and_hold(&r);
    offers = now.offers;
    cancel(&r);
    now.hold = 0;
    publish(&r, 0, SF_R22_RETIRING, 0);
    go(&r);
    assert(now.offers == offers);
    settle_output(&r, 7);
    go(&r);
    assert(now.offers == offers);
    publish(&r, 0, 0, 0);
    go(&r);
    comes(&r);
    /* The client has tried again before it hears that. */
    lend_and_hold(&r);
    now.hold = 2;
    r.p.ring_error[r.p.ring_writes] = 116;
    cancel(&r);
    now.hold = 0;
    offers = r.p.ring_writes;
    go(&r);
    other_goes_on(&r);
    assert(r.p.ring_writes == offers + 2); /* the refused one, and that of output 1 */
    goes(&r, 0);
    publish(&r, 0, 0, 0);
    go(&r);
    comes(&r);
    stop(&r);
}

/* Session cancels a frame that it has accepted, as a lock does, and returns its credit. */
static void cancelled_frames(uint64_t mask)
{
    struct rig r;
    unsigned frames, offers;
    start(&r, mask);
    frames = now.frames[B], offers = now.offers;
    now.dark = 1;
    click(&r, B, 1);
    assert(now.cancelled == 1 && now.offers == offers + 1);
    other_goes_on(&r);
    assert(now.cancelled == 1 && now.offers == offers + 2);
    /* Each click tries once, with the picture that Session has. */
    click(&r, B, 1);
    assert(now.cancelled == 2 && now.offers == offers + 2);
    now.dark = 0;
    go(&r);
    assert(now.frames[B] == frames && now.offers == offers + 2);
    click(&r, B, 1);
    assert(now.frames[B] == frames + 3 && now.offers == offers + 4 && now.tone[B] == 4);
    /* The output goes meanwhile. */
    now.dark = 1;
    click(&r, B, 1);
    assert(now.cancelled == 3);
    now.dark = 0;
    goes(&r, 0);
    publish(&r, 0, 0, 0);
    go(&r);
    comes(&r);
    stop(&r);
}

/* A lock comes with a popout open: Session cancels the frame that takes it away. */
static void cancelled_hide(uint64_t mask)
{
    struct rig r;
    unsigned frames;
    start(&r, mask);
    click(&r, B, 2);
    assert(now.place[UP].allocation && now.up == B);
    frames = now.frames[B];
    now.dark = 1;
    bars.now_ms = 5000;
    click(&r, B, 0);
    assert(now.cancelled == 1 && bars_timeout(&bars) == 1000);
    bars.now_ms = 5999;
    other_goes_on(&r);
    assert(now.cancelled == 1);
    bars.now_ms = 6000; /* due */
    go(&r);
    assert(now.cancelled == 2);
    /* A click on that bar brings the next one forward. */
    now.dark = 0;
    bars.now_ms = 6500;
    go(&r);
    assert(now.cancelled == 2 && now.frames[B] == frames && now.place[UP].allocation);
    click(&r, B, 1);
    assert(now.frames[B] == frames + 2 && now.tone[B] == 2);
    assert(!now.place[UP].allocation && !bars.popout.allocation && bars_timeout(&bars) == -1);
    stop(&r);
}

/* The same two rows in the other order, under the same facts. The bars read it and send nothing. */
static void rows_turn(struct rig *r, unsigned first)
{
    static uint8_t files[2][256];
    const unsigned submits = now.submits, writes = r->p.ring_writes;
    struct sf_r22_bindings rows;
    struct sophia_ob_binding v;
    uint8_t *b = files[first], e[56];
    unsigned i;
    size_t n;
    assert(!sf_r22_bindings_decode(r->p.object_data[BINDINGS], r->p.object_bytes[BINDINGS], 3, &rows));
    assert(rows.count == 2 && rows.rows[1].binding_generation == now.binding[first]);
    rows.rows[2] = rows.rows[0];
    rows.rows[0] = rows.rows[1];
    rows.rows[1] = rows.rows[2];
    memset(&rows.rows[2], 0, sizeof rows.rows[2]);
    rows.bindings_revision++;
    assert(!sf_r22_bindings_encode(b, 256, 3, &rows, &n));
    r->p.object_data[BINDINGS] = b;
    r->p.object_bytes[BINDINGS] = n;
    r->p.object_qids[BINDINGS] += 16;
    memcpy(e, row("say-bindings-2")->bytes, 56);
    peer_put(e + 24, ++r->p.sequence, 8);
    peer_put(e + 40, now.facts, 8);
    peer_put(e + 48, r->p.object_qids[BINDINGS], 8);
    peer_raw(&r->p, e, 56);
    go(r);
    for (i = 0; i < 2; i++) {
        const unsigned at = i ? !first : first;
        assert(sophia_ob_get_binding(bars.px, i, &v) && v.state == SOPHIA_OB_BOUND);
        assert(v.output_id == at + 1 && v.source == at + 1 &&
               v.binding_generation == now.binding[at]);
    }
    assert(now.submits == submits && r->p.ring_writes == writes);
}

/* A click on one bar shows its next picture, and the other stays as it is. */
static void only(struct rig *r, unsigned at)
{
    const unsigned frames = now.frames[at], other = now.frames[!at], offers = now.offers;
    click(r, at, 1);
    assert(now.frames[at] == frames + 1 && now.frames[!at] == other && now.offers == offers + 1);
}

/* Output 2 is listed before output 1, and then after it again. Session itself sorts its rows,
 * so only this test sends them so. */
static void reordered(uint64_t mask)
{
    struct rig r;
    uint64_t bar[2];
    unsigned frames[2];
    start(&r, mask);
    bar[A] = now.place[A].allocation, bar[B] = now.place[B].allocation;
    /* The file comes while Session holds a picture of output 2. */
    lend_and_hold(&r);
    frames[A] = now.frames[A], frames[B] = now.frames[B];
    rows_turn(&r, B);
    only(&r, A);
    assert(now.hold == 2);
    now.hold = 0;
    now.picture[peer_get(now.held + 40, 8)].live = 1;
    picture(&r, now.held, 2);
    control(&r, now.held, R);
    go(&r);
    assert(now.frames[A] == frames[A] + 1 && now.frames[B] == frames[B] + 1);
    only(&r, B);
    only(&r, A);
    click(&r, B, 2);
    assert(now.place[UP].allocation && now.up == B && now.frames[A] == frames[A] + 2);
    click(&r, B, 0);
    assert(!now.place[UP].allocation && now.frames[A] == frames[A] + 2);
    rows_turn(&r, A);
    only(&r, A);
    only(&r, B);
    assert(now.place[A].allocation == bar[A] && now.place[B].allocation == bar[B]);
    assert(now.opens[A] == 1 && now.opens[B] == 1);
    stop(&r);
}

int main(void)
{
    load();
    reordered(0);
    reordered(SF_R20_POINTER);
    cancelled_hide(0);
    cancelled_hide(SF_R20_POINTER);
    cancelled_frames(0);
    cancelled_frames(SF_R20_POINTER);
    pressure(0);
    pressure(SF_R20_POINTER);
    sequence(0);
    sequence(SF_R20_POINTER);
    crossings();
    puts("revision 22 change of outputs: both masks, reordered rows, cancelled loans, frames and hides, and three crossings passed");
    return 0;
}
