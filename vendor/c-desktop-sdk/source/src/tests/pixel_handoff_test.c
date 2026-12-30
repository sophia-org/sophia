/* Private SDK test. The same v2 TSV drives Rust. Each case has a fresh
 * channel. The fixture supplies external storage and grant timing. */
#include "shared_memory/producer.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static unsigned char rows[32][160];
struct memory {
    uint64_t word;
    unsigned char pixels[2093056];
};
static struct memory a_memory, b_memory;

static void load(FILE *f, const char *name)
{
    char line[1024];
    rewind(f);
    assert(fgets(line, sizeof line, f));
    memset(rows, 0, sizeof rows);
    unsigned count = 0;
    while (fgets(line, sizeof line, f)) {
        char *field[14];
        field[0] = strtok(line, "\t\n");
        for (unsigned k = 1; k < 14; k++) {
            field[k] = strtok(NULL, "\t\n");
            assert(field[k]);
        }
        if (strcmp(field[0], name))
            continue;
        unsigned i;
        assert(sscanf(field[1], "%u", &i) == 1 && i == ++count && i < 32);
        if (!strcmp(field[13], "-")) {
            assert(!strcmp(field[3], "store"));
            continue;
        }
        unsigned char *b = rows[i], back[160];
        size_t n = strlen(field[13]) / 2;
        assert(n >= 16 && n <= 160);
        for (size_t j = 0; j < n; j++) {
            unsigned byte;
            assert(sscanf(field[13] + 2*j, "%2x", &byte) == 1);
            b[j] = (unsigned char)byte;
        }
        enum sm_px_family family = b[0] == 'S' ? (n == 160 ? PX_CHANNEL_FILE : PX_FRAMES)
                                 : b[6] == 'C' ? PX_CONTROL : b[6] == 'E' ? PX_EVENT : PX_SOURCE;
        struct sm_px_record r;
        assert(sm_px_decode_version(PX_V2, PX_APP, family, b, n, &r));
        assert(sm_px_encode_version(PX_V2, PX_APP, family, &r, back, sizeof back) == n);
        assert(!memcmp(back, b, n));
    }
    assert(!ferror(f) && count > 5);
    a_memory.word = b_memory.word = 0;
}

static void request(struct sm_px_producer *p, unsigned second, unsigned row)
{
    struct sm_px_record s = {.kind = PX_CHANNEL_SETTINGS};
    uint64_t *v = s.value;
    v[PX_SERIAL] = 1;
    v[PX_CONNECTION] = 101;
    v[PX_GRANT] = 102;
    v[PX_CHANNEL] = 103;
    v[PX_MAX_SLOT_BYTES] = 33177600;
    v[PX_MAX_GRANT_BYTES] = 268435456;
    v[PX_MAX_WIDTH] = 3840;
    v[PX_MAX_HEIGHT] = 2160;
    v[PX_MAX_SLOTS] = 2;
    v[PX_ENDPOINT_LENGTH] = 1;
    s.endpoint[0] = 'p';
    v[PX_HELLO_TIMEOUT_MS] = 500;
    v[PX_VALIDATION_TIMEOUT_MS] = 2000;
    unsigned char b[160], out[96];
    assert(sm_px_encode(PX_APP, PX_CHANNEL_FILE, &s, b, 160) == 160);
    assert(!sm_px_accept_stall_and_session_loss_v2(p, b, 160, out));
    s = (struct sm_px_record){.kind = PX_CHANNEL_READY};
    s.value[PX_SERIAL] = 2;
    s.value[PX_CHANNEL] = 103;
    assert(sm_px_encode(PX_APP, PX_CHANNEL_FILE, &s, b, 160) == 160);
    struct sm_px_configure cfg = {161, 11+second, 540, 352, second ? 180u : 120u};
    assert(!sm_px_request_growth(p, b, 160, cfg, 7+second, 2, out));
    assert(!memcmp(rows[row], out, 96));
}

static void fresh(struct sm_px_producer *p, unsigned second)
{
    unsigned char out[56];
    request(p, second, second ? 8 : 1);
    assert(!sm_px_bind(p, rows[second ? 10 : 2], 120, rows[second ? 9 : 3], 72));
    assert(!sm_px_mapped(p, p->source_bytes, out));
    assert(!memcmp(out, rows[second ? 12 : 4], 56));
    assert(!sm_px_ready(p, rows[second ? 15 : 5], 120));
}

static int paint(void *ctx, unsigned char *pixels, size_t n)
{
    memset(pixels, 3, n);
    return !ctx;
}
static void frame(struct sm_px_producer *p, struct memory *m, uint64_t id, unsigned row)
{
    struct sm_px_view v = {p->extent, &m->word, m->pixels, p->capacity};
    unsigned char out[80];
    assert(!sm_px_draw(p, 1, id, v, paint, NULL, out));
    assert(!memcmp(out, rows[row], 80));
}
static void drain(struct sm_px_producer *p, unsigned first)
{
    struct sm_px_record r;
    for (unsigned i = first; i < first+3; i++)
        assert(!sm_px_receipt(p, rows[i], 80, &r));
}

static void returned(struct sm_px_producer *p, struct sm_px_kept *k, unsigned row)
{
    unsigned char out[56];
    assert(!sm_px_begin_return(p, out));
    assert(!memcmp(out, rows[row], 56));
    assert(!sm_px_free(p, 0));
    assert(!sm_px_finish_return(p, rows[row+1], 120, k));
    assert(!sm_px_free(p, 1));
}

static void cross(FILE *f)
{
    load(f, "cross");
    struct sm_px_producer a = {0}, b = {0};
    struct sm_px_kept k = {0};
    struct sm_px_record r;
    fresh(&a, 0);
    frame(&a, &a_memory, 13, 6);
    assert(!sm_px_receipt(&a, rows[7], 80, &r));
    fresh(&b, 1);
    assert(!sm_px_replace(&a, &b));
    assert(!sm_px_free(&a, 0));
    unsigned char out[80];
    struct sm_px_view view = {b.extent, &b_memory.word, b_memory.pixels, b.capacity};
    assert(sm_px_draw(&b, 1, 13, view, paint, NULL, out));
    frame(&b, &b_memory, 14, 17);
    returned(&a, &k, 18);
    for (unsigned i = 20; i <= 27; ++i) {
        if (i == 21) {
            memcpy(out, rows[i], 80);
            out[8] = 2;
            assert(sm_px_receipt_pair(&a, &b, out, 80, &r) == SOPHIA_SM_STALE);
        }
        int expected = i >= 22 && i <= 24 ? SOPHIA_SM_STALE : SOPHIA_SM_OK;
        assert(sm_px_receipt_pair(&a, &b, rows[i], 80, &r) == expected);
        assert(!sm_px_free(&a, 1) && sm_px_free(&b, 1) == (i >= 25));
    }
    /* Reuse A for a smaller Configure on X after both sets of receipts
     * drained. Resume B's frame order, but A's generation and geometry. */
    uint64_t old_word = a_memory.word;
    load(f, "reuse");
    a_memory.word = old_word;
    unsigned char request_bytes[96], offer[80];
    struct sm_px_configure smaller = {161, 13, 320, 240, 120};
    struct sm_px_producer c = {0};
    assert(!sm_px_claim(&k, &b, smaller, 9, 524288, request_bytes));
    rows[16][56] = 6;
    rows[21][56] = 7;
    rows[16][64] = rows[21][64] = 9;
    assert(!sm_px_claim_granted(&k, rows[16], 120));
    assert(!sm_px_claim_ready(&k, rows[21], 120, &c));
    assert(!sm_px_replace(&b, &c));
    assert(c.last_serial == b.last_serial && c.last_frame == 14);
    struct sm_px_view small = {c.extent, &a_memory.word, a_memory.pixels, c.capacity};
    /* Reuse keeps A's generation but cannot inherit either picture. */
    assert(!sm_px_patch_base(&c, 1));
    struct sm_px_rect empty = {0};
    assert(sm_px_draw_with_damage(&c, 1, 15, small, empty, paint, NULL, offer) ==
           SOPHIA_SM_INVALID);
    assert(sm_px_draw(&c, 1, 14, small, paint, NULL, offer));
    assert(!sm_px_draw(&c, 1, 15, small, paint, NULL, offer));
    assert(offer[56] == 4);
}

/* A and B both use slot 1. Delay A's presentation until B has already
 * patched its first complete picture. Only B's exact release ends that draw. */
static int last_pixel(void *unused, unsigned char *image, size_t bytes)
{
    (void)unused;
    assert(bytes == 810 * 528 * 4 && image[bytes - 4] == 3);
    image[bytes - 4] = 1;
    return 1;
}

static void late_picture(FILE *f, int withdrawn, int refused)
{
    load(f, "cross");
    struct sm_px_producer a = {0}, b = {0};
    struct sm_px_record r;
    struct sm_px_kept kept = {0};
    fresh(&a, 0);
    frame(&a, &a_memory, 13, 6);
    assert(!sm_px_receipt(&a, rows[7], 80, &r));
    fresh(&b, 1);
    assert(!sm_px_replace(&a, &b));
    struct sm_px_view v = {b.extent, &b_memory.word, b_memory.pixels, b.capacity};
    struct sm_px_rect d = {809, 527, 1, 1};
    unsigned char offer[80];
    assert(sm_px_draw_with_damage(&b, 1, 14, v, d, last_pixel, NULL, offer) == SOPHIA_SM_INVALID);
    frame(&b, &b_memory, 14, 17);
    returned(&a, &kept, 18);
    assert(!sm_px_receipt_pair(&a, &b, rows[20], 80, &r));
    assert(!sm_px_receipt_pair(&a, &b, rows[21], 80, &r));
    assert(!sm_px_patch_base(&b, 1) && !sm_px_free(&b, 1));
    assert(!sm_px_receipt_pair(&a, &b, rows[25], 80, &r));
    assert(sm_px_patch_base(&b, 1) == 14 && !sm_px_patch_base(&b, 0));
    assert(!sm_px_draw_with_damage(&b, 1, 15, v, d, last_pixel, NULL, offer));
    assert(!sm_px_patch_base(&b, 1));
    assert(sm_px_decode(PX_APP, PX_FRAMES, offer, 80, &r));
    assert(r.value[PX_X] == 809 && r.value[PX_Y] == 527 &&
           r.value[PX_DAMAGE_WIDTH] == 1 && r.value[PX_DAMAGE_HEIGHT] == 1 &&
           r.value[PX_RING] == 38 && r.value[PX_SLOT_GENERATION] == 4);

    if (withdrawn) {
        memset(rows[26] + 24, 0, 56);
        rows[26][24] = 2;
        rows[26][28] = 1;
    }
    for (unsigned i = 26; i <= 27; ++i) {
        assert(!sm_px_receipt_pair(&a, &b, rows[i], 80, &r));
        assert(!sm_px_free(&b, 1) && !sm_px_patch_base(&b, 1));
    }
    rows[21][8] = 7;
    rows[21][16] = 15;
    if (refused) {
        rows[21][24] = 3;
        rows[21][28] = 3;
    }
    assert(!sm_px_receipt_pair(&a, &b, rows[21], 80, &r));
    rows[25][8] = 8;
    assert(sm_px_receipt_pair(&a, &b, rows[25], 80, &r) == SOPHIA_SM_STALE);
    assert(!sm_px_free(&b, 1) && !sm_px_patch_base(&b, 1));
    rows[25][24] = 4;
    assert(!sm_px_receipt_pair(&a, &b, rows[25], 80, &r));
    assert(sm_px_free(&b, 1) && sm_px_patch_base(&b, 1) == (refused ? 0u : 15u));
    rows[27][8] = 9;
    rows[27][16] = 15;
    assert(sm_px_receipt_pair(&a, &b, rows[27], 80, &r) ==
           (refused ? SOPHIA_SM_STALE : SOPHIA_SM_OK));
    for (size_t i = 0; i < 810 * 528 * 4; ++i)
        assert(b_memory.pixels[i] == (i == 810 * 528 * 4 - 4 ? 1 : 3));
    sm_px_drop_kept(&kept);
}

static void refuse(FILE *f)
{
    load(f, "refuse");
    struct sm_px_producer a = {0}, b = {0};
    fresh(&a, 0);
    frame(&a, &a_memory, 13, 6);
    drain(&a, 7);
    request(&b, 1, 10);
    unsigned char out[96];
    int retry = 0;
    assert(!sm_px_retry_exact(&b, rows[11], 120, 9, &retry, out));
    assert(retry && b.capacity == 810*528*4 && b.slots == 2 && b.request == 9);
    assert(sm_px_patch_base(&a, 1) == 13);
    frame(&a, &a_memory, 14, 12);
    drain(&a, 13);
}

static const struct sm_px_configure y = {162,11,320,240,120};

static void claim(struct sm_px_kept *k, struct sm_px_producer *live, unsigned req, unsigned row)
{
    unsigned char out[96], bad[120];
    assert(!sm_px_claim(k, live, y, req, 524288, out));
    assert(!memcmp(out, rows[row], 96));
    assert(sm_px_claim(k, live, y, req+1, 524288, out) == SOPHIA_SM_BUSY);
    unsigned at[] = {16,24,32,64,72,80,112};
    for (size_t i = 0; i < sizeof at/sizeof *at; i++) {
        memcpy(bad, rows[row+1], 120);
        bad[at[i]] ^= 1;
        assert(sm_px_claim_granted(k, bad, 120));
    }
    assert(!sm_px_claim_granted(k, rows[row+1], 120));
    assert(sm_px_claim_granted(k, rows[row+1], 120));
    assert(!sm_px_free(&k->claim, 1));
}

static void reuse(FILE *f)
{
    load(f, "reuse");
    struct sm_px_producer a = {0}, c = {0};
    struct sm_px_kept k = {0};
    fresh(&a, 0);
    frame(&a, &a_memory, 13, 6);
    drain(&a, 7);
    unsigned char out[96];
    struct sm_px_view v = {a.extent, &a_memory.word, a_memory.pixels, a.capacity};
    assert(sm_px_draw(&a, 1, 14, v, paint, &a, out) == SOPHIA_SM_CHANGED);
    assert(*(unsigned char *)&a_memory.word == 3);
    /* Finish the external writer's abandoned generation before return. */
    memset(&a_memory.word, 0, 8);
    *(unsigned char *)&a_memory.word = 4;
    returned(&a, &k, 11);
    assert(sm_px_claim(&k, &a, y, 7, 2093056, out) == SOPHIA_SM_INVALID);
    claim(&k, &a, 7, 15);
    assert(!sm_px_claim_ready(&k, rows[21], 120, &c));
    assert(c.extent == 1048576 && c.capacity == 1044480 && !c.slot[0].generation);
    assert(rows[26][56] == 4 && c.slot[1].generation == 4);
    frame(&c, &a_memory, 13, 27);
    assert(*(unsigned char *)&a_memory.word == 6);
    drain(&c, 28);
}

static void end_case(FILE *f, const char *name)
{
    load(f, name);
    struct sm_px_producer a = {0}, d = {0};
    struct sm_px_kept k = {0};
    unsigned char out[96];
    fresh(&a, 0);
    returned(&a, &k, 6);
    if (!strcmp(name, "lost")) {
        a.channel.value[PX_CONNECTION]++;
        assert(sm_px_claim(&k, &a, y, 7, 524288, out) == SOPHIA_SM_STALE);
    } else if (!strcmp(name, "discard_returned")) {
        assert(!sm_px_discard_kept(&k, out));
        assert(!memcmp(out, rows[8], 56));
    } else {
        int discarded = !strcmp(name, "discard");
        claim(&k, &a, 7, 8);
        if (discarded) {
            assert(!sm_px_discard_kept(&k, out));
            assert(!memcmp(out, rows[10], 56));
        }
        int restored = -1;
        assert(!sm_px_claim_refused(&k, rows[discarded ? 11 : 10], 120, &restored));
        assert(restored == !strcmp(name, "timeout"));
        if (restored) {
            claim(&k, &a, 8, 11);
            assert(!sm_px_claim_ready(&k, rows[13], 120, &d));
            assert(sm_px_free(&d, 1));
        } else {
            assert(sm_px_claim(&k, &a, y, 8, 524288, out));
        }
    }
    sm_px_drop_kept(&k);
}

int main(int argc, char **argv)
{
    assert(argc == 2);
    FILE *f = fopen(argv[1], "r");
    assert(f);
    cross(f);
    for (int withdrawn = 0; withdrawn <= 1; ++withdrawn)
        for (int refused = 0; refused <= 1; ++refused)
            late_picture(f, withdrawn, refused);
    refuse(f);
    reuse(f);
    end_case(f, "timeout");
    end_case(f, "secure");
    end_case(f, "discard");
    end_case(f, "lost");
    end_case(f, "discard_returned");
    assert(!fclose(f));
    puts("application handoff: all eight v2 transcripts passed on external storage");
}
