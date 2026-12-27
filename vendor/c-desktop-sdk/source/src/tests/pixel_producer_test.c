#define _GNU_SOURCE 1
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/mman.h>
#endif
#include "shared_memory/producer.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum {
    SETTINGS,
    HELLO,
    CHANNEL,
    REQUEST,
    GRANT,
    SOURCE,
    MAPPED,
    READY,
    OFFER,
    ACCEPTED,
    RELEASED,
    PRESENTED,
    ROWS
};
static unsigned char wire[ROWS][160];
enum { BYTES = 810 * 528 * 4, EXTENT = 1716224 };
static const struct sm_px_configure config = {0xa1, 11, 540, 352, 180};
static void vectors(const char *path)
{
    const char *names[] = {"settings", "hello",     "ready", "request",  "granted",  "source",
                           "mapped",   "ringready", "offer", "accepted", "released", "presented"};
    const unsigned sizes[] = {160, 40, 160, 96, 120, 72, 56, 120, 80, 80, 80, 80};
    FILE *f = fopen(path, "r");
    assert(f);
    for (unsigned i = 0; i < ROWS; i++) {
        char name[32], hex[321];
        assert(fscanf(f, "%31s%320s", name, hex) == 2);
        assert(!strcmp(name, names[i]) && strlen(hex) == 2 * sizes[i]);
        for (unsigned j = 0; j < sizes[i]; ++j) {
            unsigned x;
            assert(sscanf(hex + 2 * j, "%2x", &x) == 1);
            wire[i][j] = (unsigned char)x;
        }
    }
    char tail;
    assert(fscanf(f, " %c", &tail) == EOF && !ferror(f));
    assert(!fclose(f));
}

static void dimensions(void)
{
    const uint32_t cases[][4] = {{0, 1, 120, 0},
                                 {1, 1, 0, 0},
                                 {3841, 1, 120, 0},
                                 {1, 2161, 120, 0},
                                 {UINT32_MAX, UINT32_MAX, UINT32_MAX, 0},
                                 {1, 1, 1, 4},
                                 {3, 1, 60, 8},
                                 {1920, 1080, 120, 8294400},
                                 {2560, 1440, 120, 14745600},
                                 {3840, 2160, 120, 33177600}};
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
        struct sm_px_producer p = {0};
        unsigned char out[96];
        assert(!sm_px_settings(&p, wire[SETTINGS], 160, out));
        struct sm_px_configure c = {0xa1, 11, cases[i][0], cases[i][1], cases[i][2]};
        int rc = sm_px_request(&p, wire[CHANNEL], 160, c, 7, 3, out);
        assert(rc == (cases[i][3] ? SOPHIA_SM_OK : SOPHIA_SM_INVALID));
        assert(p.capacity == cases[i][3]);
    }
}

static void prepare(struct sm_px_producer *p)
{
    unsigned char out[96];
    assert(!sm_px_settings(p, wire[SETTINGS], 160, out));
    assert(!memcmp(out, wire[HELLO], 40));
    wire[CHANNEL][8] = 5;
    assert(sm_px_request(p, wire[CHANNEL], 160, config, 7, 3, out) == SOPHIA_SM_STALE);
    wire[CHANNEL][8] = 6;
    wire[CHANNEL][16] ^= 1;
    assert(sm_px_request(p, wire[CHANNEL], 160, config, 7, 3, out) == SOPHIA_SM_STALE);
    wire[CHANNEL][16] ^= 1;
    assert(!sm_px_request(p, wire[CHANNEL], 160, config, 7, 3, out));
    assert(!memcmp(out, wire[REQUEST], 96));
    assert(!sm_px_free(p, 1));
    const unsigned bad[][2] = {{GRANT, 16},  {GRANT, 24},  {GRANT, 32},  {GRANT, 40},  {GRANT, 48},
                               {GRANT, 64},  {GRANT, 72},  {GRANT, 80},  {GRANT, 88},  {GRANT, 96},
                               {GRANT, 112}, {SOURCE, 16}, {SOURCE, 24}, {SOURCE, 32}, {SOURCE, 40},
                               {SOURCE, 48}, {SOURCE, 56}, {SOURCE, 64}};
    for (size_t i = 0; i < sizeof bad / sizeof bad[0]; ++i) {
        unsigned char *b = &wire[bad[i][0]][bad[i][1]];
        *b ^= 1;
        assert(sm_px_bind(p, wire[GRANT], 120, wire[SOURCE], 72) != SOPHIA_SM_OK);
        *b ^= 1;
    }
    assert(!sm_px_bind(p, wire[GRANT], 120, wire[SOURCE], 72));
    assert(p->slots == 2 && p->width == 810 && p->height == 528 && p->extent == EXTENT &&
           p->source_bytes == 2 * EXTENT);
    assert(sm_px_mapped(p, p->source_bytes - 1, out) == SOPHIA_SM_INVALID);
    assert(!sm_px_mapped(p, p->source_bytes, out));
    assert(!memcmp(out, wire[MAPPED], 56));
    assert(!sm_px_free(p, 1));
    const unsigned fields[] = {16, 24, 32, 40, 48, 56, 64};
    for (size_t i = 0; i < sizeof fields / sizeof fields[0]; ++i) {
        unsigned char *b = &wire[READY][fields[i]];
        *b ^= fields[i] == 56 ? 3 : 1;
        assert(sm_px_ready(p, wire[READY], 120) == SOPHIA_SM_STALE);
        *b ^= fields[i] == 56 ? 3 : 1;
    }
    assert(!sm_px_ready(p, wire[READY], 120));
    assert(sm_px_free(p, 1) && !sm_px_free(p, 2));
}

static int fill(void *context, unsigned char *image, size_t n)
{
    const unsigned char *generation = context;
    assert(n == BYTES && (*generation & 1));
    memset(image, 255, n);
    return 1;
}
static int abandon(void *context, unsigned char *image, size_t n)
{
    (void)context;
    (void)image;
    (void)n;
    return 0;
}

static void consumed(int fd)
{
    assert(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
}

static int bind_fd(struct sm_px_producer *p, int fd, unsigned char out[56])
{
    unsigned char request[96];
    assert(!sm_px_settings(p, wire[SETTINGS], 160, request));
    assert(!sm_px_request(p, wire[CHANNEL], 160, config, 7, 3, request));
    int rc = sm_px_bind_fd(p, wire[GRANT], 120, wire[SOURCE], 72, fd, out);
    consumed(fd);
    return rc;
}

#ifdef __linux__
static int paint(void *ctx, unsigned char *image, size_t n)
{
    assert(n == BYTES);
    memset(image, *(unsigned char *)ctx, n);
    return 1;
}

static void session_writer(void)
{
    unsigned char out[56], offer[80], colour = 0x5b;
    struct sm_px_producer p = {0};
    memset(out, 0xa5, sizeof out);
    /* Only this fixture acts as Session. The client owns the duplicate. */
    int owner = memfd_create("fixture", MFD_ALLOW_SEALING | MFD_CLOEXEC);
    assert(owner >= 0);
    for (int i = -1; i <= 1; i += 2) {
        assert(!ftruncate(owner, EXTENT * 2 + i));
        assert(bind_fd(&p, fcntl(owner, F_DUPFD_CLOEXEC, 0), out) == SOPHIA_SM_WRONG_LENGTH);
        assert(!p.mapping && out[0] == 0xa5);
        sm_px_drop(&p);
    }
    assert(!ftruncate(owner, EXTENT * 2));
    assert(!fallocate(owner, 0, 0, EXTENT * 2));
    const int size = F_SEAL_GROW | F_SEAL_SHRINK;
    assert(!fcntl(owner, F_ADD_SEALS, size));
    wire[SOURCE][40] ^= 1;
    assert(bind_fd(&p, fcntl(owner, F_DUPFD_CLOEXEC, 0), out) == SOPHIA_SM_STALE);
    wire[SOURCE][40] ^= 1;
    assert(!p.mapping && out[0] == 0xa5);
    sm_px_drop(&p);
    assert(!bind_fd(&p, fcntl(owner, F_DUPFD_CLOEXEC, 0), out));
    assert(!memcmp(out, wire[MAPPED], sizeof out));
    assert(fcntl(owner, F_GET_SEALS) == size);
    assert(sm_px_draw_mapped(&p, 1, 13, paint, &colour, offer) == SOPHIA_SM_INVALID);
    assert(!fcntl(owner, F_ADD_SEALS, F_SEAL_FUTURE_WRITE | F_SEAL_SEAL));
    assert(!sm_px_ready(&p, wire[READY], 120));
    assert(sm_px_draw_mapped(&p, 2, 13, paint, &colour, offer) == SOPHIA_SM_INVALID);
    assert(!sm_px_draw_mapped(&p, 1, 13, paint, &colour, offer));
    assert(!memcmp(offer, wire[OFFER], 80));
    assert(sm_px_draw_mapped(&p, 1, 14, paint, &colour, offer) == SOPHIA_SM_BUSY);
    unsigned char *readback = malloc(EXTENT * 2);
    assert(readback && pread(owner, readback, EXTENT * 2, 0) == EXTENT * 2);
    for (size_t i = 0; i < 2 * EXTENT; ++i) {
        unsigned char want = i == EXTENT ? 2 :
            (i >= EXTENT + 4096 && i < EXTENT + 4096 + BYTES) ? colour : 0;
        assert(readback[i] == want);
    }
    free(readback);
    struct sm_px_record r;
    assert(!sm_px_receipt(&p, wire[ACCEPTED], 80, &r));
    assert(!sm_px_receipt(&p, wire[RELEASED], 80, &r));
    assert(!sm_px_draw_mapped(&p, 1, 14, paint, &colour, offer));
    assert(pread(owner, out, 8, EXTENT) == 8 && out[0] == 4);
    sm_px_drop(&p);
    assert(!p.mapping && !sm_px_free(&p, 1));
    sm_px_drop(&p);
    /* Once the late seals are in place a fresh writer cannot be imported. */
    assert(bind_fd(&p, fcntl(owner, F_DUPFD_CLOEXEC, 0), out) == SOPHIA_SM_SYSTEM);
    assert(!p.mapping);
    assert(!close(owner));
    puts("Session writer: shared extent and redraw after late seals passed");
}
#else
static void session_writer(void)
{
    struct sm_px_producer p = {0};
    unsigned char out[56];
    int fd = open("/dev/null", O_RDONLY);
    assert(bind_fd(&p, fd, out) == SOPHIA_SM_UNSUPPORTED);
    assert(!p.mapping);
    sm_px_drop(&p);
    puts("Session writer: Unsupported and descriptor consumed");
}
#endif

/* The v2 draft changes only Hello, the PX magics and the guarantee
 * rule. Use the same endpoint as v1 to prove it cannot select a version. */
static void v2_grant(unsigned char out[120], uint64_t mask)
{
    memcpy(out, wire[GRANT], 120);
    memcpy(out + 4, "PXE2", 4);
    for (unsigned i = 0; i < 8; i++)
        out[96 + i] = (unsigned char)(mask >> (8 * i));
}

static void v2_shape(void)
{
    unsigned char bytes[160], out[160];
    const unsigned rows[] = {REQUEST, SOURCE, GRANT, MAPPED, READY, OFFER, SETTINGS};
    const enum sm_px_family families[] = {PX_CONTROL, PX_SOURCE, PX_EVENT, PX_CONTROL,
                                         PX_EVENT, PX_FRAMES, PX_CHANNEL_FILE};
    const unsigned sizes[] = {96, 72, 120, 56, 120, 80, 160};
    struct sm_px_record r;
    for (unsigned i = 0; i < sizeof rows / sizeof *rows; ++i) {
        enum sm_px_family f = families[i];
        unsigned n = sizes[i];
        memcpy(bytes, wire[rows[i]], n);
        if (f == PX_CONTROL || f == PX_SOURCE || f == PX_EVENT) {
            assert(!sm_px_decode_version(PX_V2, PX_APP, f, bytes, n, &r));
            bytes[7] = '2';
            assert(!sm_px_decode(PX_APP, f, bytes, n, &r));
        }
        assert(!sm_px_decode_version(PX_V2, PX_SHELL, f, bytes, n, &r));
        assert(!sm_px_decode_version(3, PX_APP, f, bytes, n, &r));
        assert(sm_px_decode_version(PX_V2, PX_APP, f, bytes, n, &r));
        assert(!sm_px_encode_version(PX_V2, PX_SHELL, f, &r, out, n));
        assert(sm_px_encode_version(PX_V2, PX_APP, f, &r, out, n) == n);
        assert(!memcmp(bytes, out, n));
    }
    for (uint64_t mask = 0; mask < 32; mask++) {
        v2_grant(bytes, mask);
        assert(sm_px_decode_version(PX_V2, PX_APP, PX_EVENT, bytes, 120, &r));
        assert(r.value[PX_GUARANTEES] == mask);
        assert(sm_px_encode_version(PX_V2, PX_APP, PX_EVENT, &r, out, 120) == 120);
        assert(!memcmp(bytes, out, 120));
        bytes[7] = '1';
        assert(sm_px_decode(PX_APP, PX_EVENT, bytes, 120, &r) == (mask == 15 || mask == 31));
    }
    for (unsigned bit = 5; bit < 64; bit++) {
        for (unsigned low = 0; low <= 7; low += 7) {
            uint64_t mask = (UINT64_C(1) << bit) | low;
            v2_grant(bytes, mask);
            assert(!sm_px_decode_version(PX_V2, PX_APP, PX_EVENT, bytes, 120, &r));
            r.value[PX_GUARANTEES] = mask;
            assert(!sm_px_encode_version(PX_V2, PX_APP, PX_EVENT, &r, out, 120));
        }
    }
}

static void v2_admission(void)
{
    unsigned char source[72], grant[120], ready[120], expected[96], out[96];
    memcpy(source, wire[SOURCE], sizeof source);
    memcpy(source + 4, "PXF2", 4);
    memcpy(ready, wire[READY], sizeof ready);
    memcpy(ready + 4, "PXE2", 4);
    for (uint64_t mask = 0; mask <= 32; mask++) {
        struct sm_px_producer p = {0};
        assert(!sm_px_accept_stall_and_session_loss_v2(&p, wire[SETTINGS], 160, out));
        memcpy(expected, wire[HELLO], 40);
        expected[4] = 2;
        assert(!memcmp(out, expected, 40));
        assert(!sm_px_request(&p, wire[CHANNEL], 160, config, 7, 3, out));
        memcpy(expected, wire[REQUEST], 96);
        expected[7] = '2';
        assert(!memcmp(out, expected, 96));
        v2_grant(grant, mask);
        assert(sm_px_bind(&p, wire[GRANT], 120, source, 72) == SOPHIA_SM_INVALID);
        assert(sm_px_bind(&p, grant, 120, wire[SOURCE], 72) == SOPHIA_SM_INVALID);
        /* Independently exercise a stricter minimum as a control. */
        assert(sm_px_meets_minimum(mask, 7) ==
               (mask == 7 || mask == 15 || mask == 23 || mask == 31));
        if (mask == 32) {
            int fd = open("/dev/null", O_RDONLY);
            assert(fd >= 0);
            memset(out, 0xaa, sizeof out);
            assert(sm_px_bind_fd(&p, grant, 120, source, 72, fd, out) == SOPHIA_SM_INVALID);
            consumed(fd);
            assert(!p.mapping && !p.source_bytes && out[0] == 0xaa);
        } else {
            assert(!sm_px_bind(&p, grant, 120, source, 72));
            assert(p.guarantees == mask);
            assert(!sm_px_mapped(&p, 2 * EXTENT, out));
            memcpy(expected, wire[MAPPED], 56);
            expected[7] = '2';
            assert(!memcmp(out, expected, 56));
            assert(sm_px_ready(&p, wire[READY], 120) == SOPHIA_SM_INVALID);
            assert(!sm_px_ready(&p, ready, 120));
            assert(sm_px_free(&p, 1));
        }
        sm_px_drop(&p);
    }
}

static int sized(void *context, unsigned char *pixels, size_t n)
{
    assert(n == *(const size_t *)context);
    memset(pixels, 1, n);
    return 1;
}

static void resize(void)
{
    struct sm_px_producer p = {0};
    unsigned char settings[160], out[96];
    memcpy(settings, wire[SETTINGS], sizeof settings);
    for (unsigned i = 0; i < 8; ++i)
        settings[40 + i] = (unsigned char)((uint64_t)BYTES >> (8 * i));
    assert(!sm_px_settings(&p, settings, sizeof settings, out));
    struct sm_px_configure c = config;
    c.scale = 120;
    assert(!sm_px_request_max(&p, wire[CHANNEL], 160, c, 7, 3, out));
    assert(!memcmp(out, wire[REQUEST], 96));
    assert(!sm_px_bind(&p, wire[GRANT], 120, wire[SOURCE], 72));
    assert(!sm_px_mapped(&p, p.source_bytes, out));
    assert(!sm_px_ready(&p, wire[READY], 120));
    uint64_t word = 0;
    unsigned char *buf = calloc(1, BYTES);
    assert(buf);
    struct sm_px_view v = {EXTENT, &word, buf, BYTES};
    size_t bytes = 540 * 352 * 4;
    assert(!sm_px_draw(&p, 1, 13, v, sized, &bytes, out));
    assert(buf[bytes - 1] && !buf[bytes]);
    assert(sm_px_reconfigure(&p, c) == SOPHIA_SM_STALE);
    c = config;
    c.serial = 20;
    c.window++;
    assert(sm_px_reconfigure(&p, c) == SOPHIA_SM_STALE);
    c.window--;
    struct sm_px_configure invalid[] = {
        {c.window, 20, 541, 352, 180}, {c.window, 20, 3841, 1, 120}, {c.window, 20, 1, 2161, 120}};
    for (size_t i = 0; i < sizeof invalid / sizeof *invalid; ++i)
        assert(sm_px_reconfigure(&p, invalid[i]) == SOPHIA_SM_INVALID);
    assert(p.width == 540 && p.height == 352 && p.configure == 11);
    assert(!sm_px_reconfigure(&p, c));
    assert(!sm_px_free(&p, 1));
    struct sm_px_record r;
    assert(!sm_px_receipt(&p, wire[ACCEPTED], 80, &r));
    assert(sm_px_not_admitted(&p, 1, 13) == SOPHIA_SM_STALE);
    assert(!sm_px_receipt(&p, wire[RELEASED], 80, &r));
    bytes = BYTES;
    assert(!sm_px_draw(&p, 1, 14, v, sized, &bytes, out));
    assert(sm_px_decode(PX_APP, PX_FRAMES, out, 80, &r));
    assert(r.value[PX_CONFIGURE] == 20 && r.value[PX_WIDTH] == 810 &&
           r.value[PX_HEIGHT] == 528 && r.value[PX_SLOT_GENERATION] == 4);
    assert(!sm_px_receipt(&p, wire[PRESENTED], 80, &r));
    assert(!sm_px_free(&p, 1));
    assert(sm_px_not_admitted(&p, 1, 13) == SOPHIA_SM_STALE);
    assert(!sm_px_not_admitted(&p, 1, 14) && sm_px_free(&p, 1));
    assert(!sm_px_draw(&p, 1, 15, v, sized, &bytes, out));
    assert(p.slot[1].generation == 6);
    free(buf);
}

int main(int argc, char **argv)
{
    assert(argc == 2);
    vectors(argv[1]);
    v2_shape();
    v2_admission();
    dimensions();
    resize();
    session_writer();
    struct sm_px_producer p = {0};
    prepare(&p);
    unsigned char *mapping = calloc(1, p.source_bytes);
    assert(mapping);
    unsigned char *header = mapping + p.extent;
    struct sm_px_view v = {p.extent, (uint64_t *)(void *)header, header + 4096, BYTES};
    unsigned char offer[80];
    v.offset = 0;
    assert(sm_px_draw(&p, 1, 13, v, fill, header, offer) == SOPHIA_SM_INVALID);
    v.offset = EXTENT;
    --v.length;
    assert(sm_px_draw(&p, 1, 13, v, fill, header, offer) == SOPHIA_SM_INVALID);
    ++v.length;
    assert(!header[0]);
    assert(!sm_px_draw(&p, 1, 13, v, fill, header, offer));
    assert(!memcmp(offer, wire[OFFER], 80) && header[0] == 2);
    for (size_t i = 0; i < p.source_bytes; ++i) {
        unsigned char expected = (i == EXTENT)                                       ? 2
                                 : (i >= EXTENT + 4096 && i < EXTENT + 4096 + BYTES) ? 255
                                                                                     : 0;
        assert(mapping[i] == expected);
    }
    struct sm_px_record r;
    assert(sm_px_receipt(&p, wire[RELEASED], 80, &r) == SOPHIA_SM_STALE);
    assert(!sm_px_receipt(&p, wire[ACCEPTED], 80, &r) && r.value[PX_RESULT] == 4);
    assert(sm_px_receipt(&p, wire[PRESENTED], 80, &r) == SOPHIA_SM_STALE);
    for (size_t i = 16; i <= 24; i += 4) {
        wire[RELEASED][i] ^= i == 24 ? 4 : 1;
        assert(sm_px_receipt(&p, wire[RELEASED], 80, &r) != SOPHIA_SM_OK);
        assert(!sm_px_free(&p, 1));
        wire[RELEASED][i] ^= i == 24 ? 4 : 1;
    }
    assert(sm_px_draw(&p, 1, 14, v, fill, header, offer) == SOPHIA_SM_BUSY);
    assert(!sm_px_receipt(&p, wire[RELEASED], 80, &r) && sm_px_free(&p, 1));
    assert(!sm_px_draw(&p, 1, 14, v, fill, header, offer) && header[0] == 4);
    assert(!sm_px_receipt(&p, wire[PRESENTED], 80, &r) && r.value[PX_FRAME] == 13);
    assert(sm_px_receipt(&p, wire[RELEASED], 80, &r) == SOPHIA_SM_STALE);
    assert(!sm_px_free(&p, 1));
    struct sm_px_view first = {0, (uint64_t *)(void *)mapping, mapping + 4096, BYTES};
    assert(sm_px_draw(&p, 0, 15, first, abandon, NULL, offer) == SOPHIA_SM_CHANGED);
    assert(mapping[0] == 1 && sm_px_free(&p, 0));
    assert(!sm_px_draw(&p, 0, 15, first, fill, mapping, offer) && mapping[0] == 4);
    free(mapping);
    puts("application pixels: grant, layout, full frame, receipt order and generation controls "
         "passed");
}
