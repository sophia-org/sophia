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

/* The two SDKs check the same fresh requests against the first-frame bytes.
 * A zero expected capacity denotes an invalid Configure. */
static void growth(void)
{
    const struct {
        uint32_t w, h, scale, ceiling, expected;
    } cases[] = {
        {1, 1, 1, 4, 4},
        {540, 352, 120, 33177600, 1044480},
        {540, 352, 180, 33177600, 2093056},
        {540, 352, 120, 760320, 760320},
        {540, 352, 120, 760316, 0},
        {1024, 255, 120, 33177600, 1044480},
        {1024, 256, 120, 33177600, 2093056},
        {1024, 511, 120, 33177600, 2093056},
        {1024, 512, 120, 33177600, 4190208},
        {1024, 1023, 120, 33177600, 4190208},
        {1024, 1024, 120, 33177600, 8384512},
        {1920, 1080, 120, 33177600, 8384512},
        {2560, 1440, 120, 33177600, 16773120},
        {3840, 2160, 120, 33177600, 33177600},
        {3841, 1, 120, 33177600, 0},
        {1, 2161, 120, 33177600, 0},
        {1, 1, 0, 33177600, 0},
        {UINT32_MAX, UINT32_MAX, UINT32_MAX, 33177600, 0},
    };
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
        struct sm_px_configure c = {0xa1, 11, cases[i].w, cases[i].h, cases[i].scale};
        unsigned char settings[160];
        memcpy(settings, wire[SETTINGS], sizeof settings);
        for (unsigned j = 0; j < 8; ++j)
            settings[40 + j] = (unsigned char)((uint64_t)cases[i].ceiling >> (8 * j));
        for (int v2 = 0; v2 <= 1; ++v2) {
            struct sm_px_producer p = {0};
            unsigned char out[96], expected[96];
            if (v2)
                assert(!sm_px_accept_stall_and_session_loss_v2(&p, settings, 160, out));
            else
                assert(!sm_px_settings(&p, settings, 160, out));
            uint32_t slots = v2 ? 2 : 3;
            memset(out, 0xaa, sizeof out);
            int rc = sm_px_request_growth(&p, wire[CHANNEL], 160, c, 7, slots, out);
            if (!cases[i].expected) {
                assert(rc == SOPHIA_SM_INVALID && !p.request && out[0] == 0xaa);
                continue;
            }
            assert(!rc && p.capacity == cases[i].expected && p.slots == 2);
            memcpy(expected, wire[REQUEST], sizeof expected);
            expected[7] = v2 ? '2' : '1';
            expected[56] = (unsigned char)slots;
            for (unsigned j = 0; j < 8; ++j)
                expected[64 + j] = (unsigned char)((uint64_t)cases[i].expected >> (8 * j));
            assert(!memcmp(out, expected, sizeof out));
        }
    }
}

static void retry_exact(void)
{
    /* A reason 2 applies to the original geometry, not to a smaller request.
     * Mode 0 reduces capacity, 1 reduces slots, 2 is effectively minimal. */
    for (int version = 1; version <= 2; version++)
        for (int mode = 0; mode < 3; mode++)
            for (int reason = 1; reason <= 5; reason++) {
                struct sm_px_producer p = {0};
                unsigned char settings[160], grant[120], source[72], out[96], expected[96],
                              refused[120] = {0};
                memcpy(settings, wire[SETTINGS], 160);
                settings[64] = mode == 1 ? 3 : 2;
                if (version == 1)
                    assert(!sm_px_settings(&p, settings, 160, out));
                else
                    assert(!sm_px_accept_stall_and_session_loss_v2(&p, settings, 160, out));
                assert(!(mode ? sm_px_request : sm_px_request_growth)(
                    &p, wire[CHANNEL], 160, config, 7, 3, out));
                memcpy(grant, wire[GRANT], 120);
                memcpy(source, wire[SOURCE], 72);
                grant[7] = source[7] = '0' + version;
                memcpy(refused, grant, 40);
                refused[8] = 3;
                refused[56] = 8;
                refused[64] = 7;
                refused[104] = (unsigned char)reason;
                memset(out, 0xaa, sizeof out);
                int retry = -1;
                refused[16]++;
                assert(sm_px_retry_exact(&p, refused, 120, 8, &retry, out) == SOPHIA_SM_STALE);
                refused[16]--;
                refused[64]++;
                assert(sm_px_retry_exact(&p, refused, 120, 8, &retry, out) == SOPHIA_SM_STALE);
                refused[64]--;
                assert(retry == -1 && out[0] == 0xaa);
                if (reason <= 2 && mode != 2)
                    assert(sm_px_retry_exact(&p, refused, 120, 7, &retry, out) == SOPHIA_SM_STALE);
                assert(!sm_px_retry_exact(&p, refused, 120, 8, &retry, out));
                if (reason > 2 || mode == 2) {
                    assert(!retry && out[0] == 0xaa);
                    assert(sm_px_bind(&p, grant, 120, source, 72) == SOPHIA_SM_INVALID);
                    continue;
                }
                memcpy(expected, wire[REQUEST], 96);
                expected[7] = grant[7];
                expected[40] = 8;
                expected[56] = 2;
                assert(retry && !memcmp(out, expected, 96));
                grant[64] = 8;
                grant[56] = 8;
                assert(sm_px_bind(&p, grant, 120, source, 72) == SOPHIA_SM_STALE);
                grant[56] = 9;
                struct sm_px_producer again = p;
                assert(!sm_px_bind(&p, grant, 120, source, 72));
                refused[56] = 9;
                refused[64] = 8;
                assert(!sm_px_retry_exact(&again, refused, 120, 9, &retry, out) && !retry);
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

static int patch_tile(void *context, unsigned char *image, size_t n)
{
    assert(n == BYTES && (*(const unsigned char *)context & 1));
    for (unsigned y = 29; y < 93; ++y)
        memset(image + (810 * y + 17) * 4, 42, 64 * 4);
    return 1;
}

static void damage_after_acceptance(void)
{
    const struct sm_px_rect small = {17, 29, 64, 64};
    const struct sm_px_rect empty = {810, 528, 0, 0};
    const struct sm_px_rect full = {0, 0, 810, 528};
    struct sm_px_configure newer = config;
    newer.serial++;
    unsigned char *pixels = malloc(BYTES);
    assert(pixels);
    for (unsigned scenario = 0; scenario < 5; ++scenario) {
        struct sm_px_producer p = {0};
        prepare(&p);
        uint64_t word = 0;
        struct sm_px_view v = {EXTENT, &word, pixels, BYTES};
        unsigned char out[80], outcome[80];
        struct sm_px_record record;
        assert(sm_px_draw_with_damage(&p, 1, 13, v, small, abandon, NULL, out) ==
               SOPHIA_SM_INVALID);
        assert(!word && sm_px_free(&p, 1));
        assert(!sm_px_draw_with_damage(&p, 1, 13, v, full, fill, &word, out));
        assert(!memcmp(out, wire[OFFER], 80));
        memcpy(outcome, wire[ACCEPTED], 80);
        if (scenario == 1) {
            outcome[24] = 3; /* refused */
            outcome[28] = 1;
        } else if (scenario == 2) {
            /* Same size, new Configure. The old result arrives late. */
            assert(!sm_px_reconfigure(&p, newer));
        }
        assert(!sm_px_receipt(&p, outcome, 80, &record));
        assert(!sm_px_receipt(&p, wire[RELEASED], 80, &record));
        if (scenario == 3)
            assert(!sm_px_reconfigure(&p, newer));
        const struct sm_px_rect invalid[] = {
            {747, 29, 64, 64}, {17, 465, 64, 64}, {UINT32_MAX, 0, 1, 1},
            {0, 1, 0, UINT32_MAX}, {811, 528, 0, 0}
        };
        for (size_t i = 0; i < sizeof invalid / sizeof *invalid; ++i)
            assert(sm_px_draw_with_damage(&p, 1, 14, v, invalid[i], abandon, NULL, out) ==
                   SOPHIA_SM_INVALID);
        assert(!sm_px_patch_base(&p, 0));
        assert(sm_px_patch_base(&p, 1) == (scenario == 0 || scenario == 4 ? 13u : 0u));
        if (scenario == 4) {
            assert(sm_px_draw_with_damage(&p, 1, 14, v, small, abandon, NULL, out) ==
                   SOPHIA_SM_CHANGED);
            assert(!sm_px_patch_base(&p, 1));
            assert(!sm_px_draw(&p, 1, 14, v, fill, &word, out));
            assert(p.slot[1].generation == 6);
            continue;
        }
        if (scenario) {
            assert(sm_px_draw_with_damage(&p, 1, 14, v, empty, abandon, NULL, out) ==
                   SOPHIA_SM_INVALID);
            assert(sm_px_draw_with_damage(&p, 1, 14, v, small, abandon, NULL, out) ==
                   SOPHIA_SM_INVALID);
            assert(!sm_px_draw(&p, 1, 14, v, fill, &word, out));
        } else {
            assert(!sm_px_draw_with_damage(&p, 1, 14, v, small, patch_tile, &word, out));
            for (unsigned j = 0; j < BYTES; ++j) {
                unsigned x = j / 4 % 810, y = j / 4 / 810;
                assert(pixels[j] == ((x >= 17 && x < 81 && y >= 29 && y < 93) ? 42 : 255));
            }
            unsigned char expected[80];
            memcpy(expected, wire[OFFER], 80);
            expected[8] = 14;
            memset(expected + 32, 0, 16);
            expected[32] = 17;
            expected[36] = 29;
            expected[40] = expected[44] = 64;
            expected[56] = 4;
            assert(!memcmp(out, expected, 80));
            assert(sm_px_decode(PX_APP, PX_FRAMES, out, 80, &record));
            assert(record.value[PX_X] == 17 && record.value[PX_Y] == 29 &&
                   record.value[PX_DAMAGE_WIDTH] == 64 && record.value[PX_DAMAGE_HEIGHT] == 64);
            assert(!sm_px_not_admitted(&p, 1, 14));
            assert(!sm_px_patch_base(&p, 1));
            assert(!sm_px_draw_with_damage(&p, 1, 15, v, empty, fill, &word, out));
            assert(sm_px_decode(PX_APP, PX_FRAMES, out, 80, &record));
            assert(record.value[PX_X] == 810 && record.value[PX_Y] == 528 &&
                   !record.value[PX_DAMAGE_WIDTH] && !record.value[PX_DAMAGE_HEIGHT]);
        }
        assert(p.slot[1].generation == (scenario ? 4 : 6));
    }
    free(pixels);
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
    assert(sm_px_resume_answered(&p) == SOPHIA_SM_STALE);
    assert(!sm_px_reconfigure(&p, c));
    assert(!sm_px_free(&p, 1));
    struct sm_px_record r;
    assert(!sm_px_receipt(&p, wire[ACCEPTED], 80, &r));
    assert(sm_px_resume_answered(&p) == SOPHIA_SM_BUSY);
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

    /* The late acceptance belongs to 11, even though 20 was current.
     * Both stale attempts spent generations. Neither answered a size. */
    assert(!sm_px_not_admitted(&p, 1, 15));
    assert(!sm_px_resume_answered(&p));
    assert(!sm_px_patch_base(&p, 1));
    assert(sm_px_reconfigure(&p, c) == SOPHIA_SM_STALE);
    bytes = 540 * 352 * 4;
    assert(!sm_px_draw(&p, 1, 16, v, sized, &bytes, out));
    assert(sm_px_decode(PX_APP, PX_FRAMES, out, 80, &r));
    assert(r.value[PX_CONFIGURE] == 11 && r.value[PX_WIDTH] == 540 &&
           r.value[PX_HEIGHT] == 352 && r.value[PX_SLOT_GENERATION] == 8);
    free(buf);
}

int main(int argc, char **argv)
{
    assert(argc == 2);
    vectors(argv[1]);
    v2_shape();
    v2_admission();
    dimensions();
    growth();
    retry_exact();
    damage_after_acceptance();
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
