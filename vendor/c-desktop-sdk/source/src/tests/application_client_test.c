/* A local 9P peer supplies an admitted root. No production launch or pixels. */
#include "sophia_application_client.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static struct sophia_9p_client wire;
static struct sophia_app_client app;
static struct sophia_app_result out;
static uint8_t request[4096], storage[17 * 4096];
static int pair[2];

static void put(uint8_t *p, uint64_t v, unsigned n)
{
    while (n--) {
        *p++ = v & 255;
        v >>= 8;
    }
}

static uint64_t get(const uint8_t *p, unsigned n)
{
    uint64_t value = 0;
    while (n)
        value = value << 8 | p[--n];
    return value;
}

static void take(unsigned type)
{
    assert(!sophia_9p_service(&wire, sizeof(request)));
    assert(recv(pair[1], request, 7, MSG_WAITALL) == 7);
    size_t n = get(request, 4);
    assert(request[4] == type && n >= 7 && n <= sizeof(request));
    assert(recv(pair[1], request + 7, n - 7, MSG_WAITALL) == (ssize_t)n - 7);
}

static void answer(uint8_t type, const void *body, size_t n)
{
    uint8_t p[4096];
    assert(n <= sizeof(p) - 7);
    put(p, n + 7, 4);
    p[4] = type;
    memcpy(p + 5, request + 5, 2);
    if (n)
        memcpy(p + 7, body, n);
    assert(write(pair[1], p, n + 7) == (ssize_t)n + 7);
    assert(!sophia_9p_service(&wire, sizeof(p)));
}

static void complete(enum sophia_app_op op)
{
    assert(!sophia_app_next(&app, &out) && out.op == op);
}

static void opened(enum sophia_app_file file, uint64_t window, const char *leaf, unsigned flags)
{
    uint8_t qids[41] = {0}, info[17] = {0};
    unsigned count = window ? 3 : 1;
    assert(!sophia_app_open(&app, file, window));
    take(110);
    assert(get(request + 15, 2) == count);
    if (window) {
        assert(!memcmp(request + 19, "windows", 7));
        assert(!memcmp(request + 28, "00000000000000ab", 16));
        qids[2] = qids[15] = 0x80;
    }
    assert(!memcmp(request + (window ? 46 : 19), leaf, strlen(leaf)));
    qids[0] = count;
    answer(111, qids, 2 + 13 * count);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_AGAIN);
    take(12);
    assert(get(request + 11, 4) == flags);
    answer(13, info, 17);
    complete(SOPHIA_APP_OPEN);
}

static void start(void)
{
    struct sophia_9p_handle h;
    struct sophia_9p_reply r;
    uint8_t qid[13] = {0x80};
    uint32_t root;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    assert(!sophia_9p_init(&wire, pair[0], 4096, 8, 16, storage, sizeof(storage)));
    assert(!sophia_9p_version(&wire, &h));
    take(100);
    answer(101, request + 7, get(request, 4) - 7);
    assert(!sophia_9p_peek(&wire, &r) && !sophia_9p_consume(&wire, h));
    assert(!sophia_9p_attach(&wire, "fixture", "application", &h, &root));
    take(104);
    answer(105, qid, 13);
    assert(!sophia_9p_peek(&wire, &r) && !sophia_9p_consume(&wire, h));
    assert(!sophia_app_init(&app, &wire, root));
    opened(SOPHIA_APP_MAIN, 0, "app-v1", 2);
}

static void stop(void)
{
    sophia_app_cancel(&app);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_CLOSED);
    close(pair[0]);
    close(pair[1]);
}

static void data(const void *p, unsigned n)
{
    uint8_t body[164];
    assert(n <= 160);
    put(body, n, 4);
    memcpy(body + 4, p, n);
    answer(117, body, n + 4);
}

static void written(unsigned size)
{
    assert(get(request + 19, 4) == size && !get(request + 11, 8));
    answer(119, request + 19, 4);
    complete(SOPHIA_APP_WRITE);
}

static void create(unsigned id)
{
    assert(!sophia_app_create(&app, id, 540, 352));
    take(118);
    assert(!memcmp(request + 23, "SAW1\1\0\0\0", 8));
    assert(get(request + 31, 8) == id);
    assert(get(request + 39, 4) == 540 && get(request + 43, 4) == 352);
    written(48);
    assert(sophia_app_create(&app, id + 1, 1, 1) == SOPHIA_9P_BUSY);
}

static void record(uint64_t window, uint8_t *b)
{
    assert(!sophia_app_read(&app, window));
    take(116);
    assert(get(request + 19, 4) == 48);
    data(b, 48);
    complete(SOPHIA_APP_READ);
}

#ifdef SOPHIA_APPLICATION_PULL
#include "application_pull_cases.h"
#else
static void short_walk(enum sophia_app_file file, unsigned n, int valid)
{
    uint8_t b[28] = {0};
    const uint16_t fids = wire.fid_count;
    assert(!sophia_app_open(&app, file, 0x31));
    take(110);
    assert(get(request + 15, 2) == 3 && !memcmp(request + 28, "0000000000000031", 16));
    b[0] = (uint8_t)n;
    b[2] = b[15] = 0x80;
    if (!valid)
        b[2 + 13 * (n - 1)] = 0;
    answer(111, b, 2 + 13 * n);
    int status = sophia_app_next(&app, &out);
    if (valid) {
        assert(!status && out.op == SOPHIA_APP_PARTIAL_WALK && out.walked == n);
        assert(out.remote_error == 0);
        assert(out.file == file && out.window == 0x31);
        assert(wire.fid_count == fids);
        assert(!sophia_9p_wants_write(&wire));
        assert(sophia_app_clunk(&app, file, 0x31) == SOPHIA_9P_ARGUMENT);
    } else {
        assert(status == SOPHIA_9P_INVALID);
        assert(sophia_app_next(&app, &out) == SOPHIA_9P_INVALID);
    }
}

static void pixel_read(enum sophia_app_file file, uint64_t w, const uint8_t *b, unsigned n)
{
    assert(!sophia_app_read_pixel(&app, file, w));
    take(116);
    assert(!get(request + 11, 8) && get(request + 19, 4) == n);
    data(b, n);
    complete(SOPHIA_APP_READ);
    assert(out.window == w && out.file == file && out.bytes == n && !memcmp(out.data, b, n));
}

enum fault { CLEAN, WRONG_READY, WRONG_RING, CLOSED, CLUNKED };

static void failed_pixel_walk(int v2)
{
    start();
    if (v2)
        assert(!sophia_app_accept_stall_and_session_loss_v2(&app));
    assert(!sophia_app_open(&app, SOPHIA_APP_PIXEL_CHANNEL, 0));
    take(110);
    assert(get(request + 17, 2) == 16);
    assert(!memcmp(request + 19, v2 ? "pixel-channel-v2" : "pixel-channel-v1", 16));
    answer(7, "\002\0\0\0", 4);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_REMOTE && out.remote_error == 2);
    assert(sophia_app_accept_stall_and_session_loss_v2(&app) == SOPHIA_9P_ARGUMENT);
    if (v2)
        assert(sophia_app_open(&app, SOPHIA_APP_PIXEL_CHANNEL, 0) == SOPHIA_9P_ARGUMENT);
    opened(SOPHIA_APP_KEYMAP, 0, "keymap", 0);
    stop();
}

static void invalid_pixel(enum sophia_app_file file, uint64_t w, const uint8_t *b, unsigned n)
{
    assert(!sophia_app_read_pixel(&app, file, w));
    take(116);
    data(b, n);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_INVALID);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_INVALID);
    stop();
}

static void pixel_files(int v2, enum fault fault)
{
    const uint64_t w = 0xab;
    uint8_t channel[160] = {'S', 'A', 'W', '1', 1};
    uint8_t control[96] = {96, 0, 0, 0, 'P', 'X', 'C', '1', 1};
    uint8_t offer[80] = {'S', 'A', 'W', '1', 1};
    uint8_t outcome[80] = {'S', 'A', 'W', '1', 2};
    uint8_t ready[120] = {120, 0, 0, 0, 'P', 'X', 'E', '1', 2};
    start();
    assert(sophia_app_open(&app, SOPHIA_APP_PIXEL_CHANNEL, w) == SOPHIA_9P_ARGUMENT);
    assert(sophia_app_open(&app, SOPHIA_APP_PIXEL_RING, 0) == SOPHIA_9P_ARGUMENT);
    if (v2) {
        assert(!sophia_app_accept_stall_and_session_loss_v2(&app));
        assert(sophia_app_create(&app, 1, 540, 352) == SOPHIA_9P_ARGUMENT);
    }
    opened(SOPHIA_APP_PIXEL_CHANNEL, 0, v2 ? "pixel-channel-v2" : "pixel-channel-v1", 0);
    assert(sophia_app_accept_stall_and_session_loss_v2(&app) == SOPHIA_9P_ARGUMENT);
    channel[8] = channel[16] = channel[24] = channel[32] = channel[48] = 1;
    channel[40] = 4;
    channel[56] = channel[60] = channel[68] = channel[72] = channel[76] = 1;
    channel[64] = 2;
    channel[80] = 'p';
    assert(sophia_app_write_pixel(&app, SOPHIA_APP_PIXEL_CHANNEL, 0, channel, 160) ==
           SOPHIA_9P_ARGUMENT);
    pixel_read(SOPHIA_APP_PIXEL_CHANNEL, 0, channel, 160);
    memset(channel + 8, 0, 152);
    channel[4] = channel[8] = 2;
    channel[16] = 1;
    if (v2) {
        assert(sophia_app_create(&app, 1, 540, 352) == SOPHIA_9P_ARGUMENT);
        assert(sophia_app_open(&app, SOPHIA_APP_PIXEL_RING, w) == SOPHIA_9P_ARGUMENT);
        assert(sophia_app_open(&app, SOPHIA_APP_FRAMES, w) == SOPHIA_9P_ARGUMENT);
    }
    if (fault == WRONG_READY) {
        channel[16] = 2;
        invalid_pixel(SOPHIA_APP_PIXEL_CHANNEL, 0, channel, 160);
        return;
    }
    pixel_read(SOPHIA_APP_PIXEL_CHANNEL, 0, channel, 160);
    if (v2) {
        uint8_t created[48] = {'S', 'A', 'W', '1', 2};
        created[8] = created[16] = 1;
        memcpy(created + 24, "00000000000000ab", 16);
        create(1);
        record(0, created);
        control[7] = ready[7] = '2';
    }
    opened(SOPHIA_APP_PIXEL_RING, w, v2 ? "pixel-ring-v2" : "pixel-ring-v1", 2);
    opened(SOPHIA_APP_FRAMES, w, "frames", 2);
    control[16] = control[24] = control[32] = control[40] = control[72] = 1;
    control[56] = 2;
    control[64] = 4;
    control[48] = w - 1;
    assert(sophia_app_write_pixel(&app, SOPHIA_APP_PIXEL_RING, w, control, 96) ==
           SOPHIA_9P_ARGUMENT);
    control[48] = w;
    control[7] = v2 ? '1' : '2';
    assert(sophia_app_write_pixel(&app, SOPHIA_APP_PIXEL_RING, w, control, 96) ==
           SOPHIA_9P_ARGUMENT);
    control[7] = v2 ? '2' : '1';
    assert(!sophia_app_write_pixel(&app, SOPHIA_APP_PIXEL_RING, w, control, 96));
    take(118);
    assert(!memcmp(request + 23, control, 96));
    written(96);
    ready[16] = ready[24] = ready[32] = ready[40] = ready[48] = ready[56] = ready[64] = 1;
    uint8_t grant[120];
    memcpy(grant, ready, sizeof(grant));
    grant[8] = 1;
    grant[72] = 2;
    grant[80] = 4;
    grant[88] = 1;
    grant[96] = v2 ? 0 : 15;
    if (fault == WRONG_RING) {
        grant[7] = v2 ? '1' : '2';
        grant[96] = 15;
        invalid_pixel(SOPHIA_APP_PIXEL_RING, w, grant, 120);
        return;
    }
    pixel_read(SOPHIA_APP_PIXEL_RING, w, grant, 120);
    ready[56] = 2;
    pixel_read(SOPHIA_APP_PIXEL_RING, w, ready, 120);

    offer[8] = offer[16] = offer[24] = offer[28] = offer[40] = offer[44] = offer[48] = 1;
    offer[56] = 2;
    outcome[8] = outcome[16] = 1;
    outcome[24] = 4;
    assert(sophia_app_write_pixel(&app, SOPHIA_APP_FRAMES, w, outcome, 80) == SOPHIA_9P_ARGUMENT);
    assert(sophia_app_write_pixel(&app, SOPHIA_APP_FRAMES, w, offer, 79) == SOPHIA_9P_ARGUMENT);

    /* A waiting outcome read must leave room to submit the offer. */
    assert(!sophia_app_read_pixel(&app, SOPHIA_APP_FRAMES, w));
    take(116);
    assert(get(request + 19, 4) == 80);
    uint8_t tag[2] = {request[5], request[6]};
    assert(!sophia_app_write_pixel(&app, SOPHIA_APP_FRAMES, w, offer, 80));
    take(118);
    assert(!memcmp(request + 23, offer, 80));
    written(80);
    memcpy(request + 5, tag, 2);
    data(outcome, 80);
    complete(SOPHIA_APP_READ);
    assert(out.bytes == 80 && !memcmp(out.data, outcome, 80));
    if (fault == CLUNKED) {
        assert(!sophia_app_clunk(&app, SOPHIA_APP_PIXEL_CHANNEL, 0));
        assert(sophia_app_write_pixel(&app, SOPHIA_APP_FRAMES, w, offer, 80) ==
               SOPHIA_9P_ARGUMENT);
        take(120);
        answer(121, NULL, 0);
        complete(SOPHIA_APP_CLUNK);
        assert(sophia_app_open(&app, SOPHIA_APP_PIXEL_CHANNEL, 0) == SOPHIA_9P_ARGUMENT);
        stop();
        return;
    }
    if (fault == CLOSED) {
        channel[4] = channel[8] = 3;
        channel[24] = 1;
        pixel_read(SOPHIA_APP_PIXEL_CHANNEL, 0, channel, 160);
        assert(sophia_app_create(&app, 2, 540, 352) == SOPHIA_9P_ARGUMENT);
        assert(sophia_app_write_pixel(&app, SOPHIA_APP_FRAMES, w, offer, 80) ==
               SOPHIA_9P_ARGUMENT);
        assert(!sophia_app_retire(&app, w));
        take(118);
        written(48);
        stop();
        return;
    }
    assert(!sophia_app_read_pixel(&app, SOPHIA_APP_FRAMES, w));
    take(116);
    data(offer, 80);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_INVALID);
    stop();
}

int main(void)
{
    uint8_t b[48] = {'S', 'A', 'W', '1', 3}, header[16] = {9, 0, 0, 0, 1, 0, 0, 0, 3};
    const uint64_t w = 0xab;
    alarm(15);
    for (int version = 1; version >= 0; --version) {
        failed_pixel_walk(version);
        pixel_files(version, CLEAN);
        pixel_files(version, WRONG_RING);
    }
    pixel_files(1, WRONG_READY);
    pixel_files(1, CLOSED);
    pixel_files(1, CLUNKED);
    start();
    create(1);
    b[8] = b[16] = 1;
    b[24] = 4;
    record(0, b);
    assert(out.record.cause == SOPHIA_APP_NO_PIXEL_PATH);
    assert(sophia_app_create(&app, 1, 0, 0) == SOPHIA_9P_ARGUMENT);
    create(2);
    b[4] = 5;
    b[8] = 2;
    memcpy(b + 16, "0000000000000031", 16);
    b[32] = 2;
    record(0, b);
    assert(out.record.window == 0x31);
    assert(sophia_app_create(&app, 3, 0, 0) == SOPHIA_9P_BUSY);
    memset(b + 16, 0, 32);
    b[4] = 2;
    b[8] = 3;
    b[16] = 2;
    memcpy(b + 24, "00000000000000ab", 16);
    record(0, b);
    assert(out.record.window == w);
    opened(SOPHIA_APP_EVENTS, w, "events", 2);
    opened(SOPHIA_APP_LABEL, w, "label", 1);
    /* The window whose Retired we saw is gone. The other is still live.
     * Retry the same walk at both possible directory depths. */
    for (unsigned depth = 1; depth <= 2; ++depth) {
        short_walk(SOPHIA_APP_EVENTS, depth, 1);
        short_walk(SOPHIA_APP_LABEL, depth, 1);
    }
    opened(SOPHIA_APP_KEYMAP, 0, "keymap", 0);
    assert(sophia_app_label(&app, w, "bad\n", "ok") == SOPHIA_9P_ARGUMENT);
    assert(sophia_app_label(&app, w, "", "\xc2\x80") == SOPHIA_9P_ARGUMENT);
    assert(!sophia_app_label(&app, w, "demo", "DEMO"));
    take(118);
    assert(!memcmp(request + 23, "demo\nDEMO", 9));
    written(9);
    assert(!sophia_app_label(&app, w, "", ""));
    take(118);
    written(0);
    assert(!sophia_app_pin(&app));
    take(116);
    data(header, 16);
    complete(SOPHIA_APP_PIN);
    assert(out.generation == 9 && out.length == 3);
    assert(sophia_app_chunk(&app, 8, 0) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_app_chunk(&app, 9, 1));
    take(116);
    assert(get(request + 11, 8) == ((uint64_t)9 << 32) + 1);
    data("ap", 2);
    complete(SOPHIA_APP_CHUNK);
    assert(out.bytes == 2 && !memcmp(out.data, "ap", 2));

    memset(b + 4, 0, 44);
    b[4] = b[8] = 1;
    b[32] = 12;
    b[36] = 6;
    b[40] = 120;
    record(w, b);
    assert(sophia_app_read(&app, w) == SOPHIA_9P_BUSY);
    assert(sophia_app_ack(&app, w, 2) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_app_ack(&app, w, 1));
    take(118);
    assert(get(request + 27, 2) == 8 && get(request + 31, 8) == 1);
    written(48);
    memset(b + 4, 0, 44);
    b[4] = 4;
    b[8] = 2;
    b[16] = 10;
    b[32] = 16;
    b[34] = 3;
    record(w, b);
    assert(sophia_app_ack(&app, w, 2) == SOPHIA_9P_ARGUMENT);
    /* Keep app-v1 reading while writing Retire to the same fid. */
    assert(!sophia_app_read(&app, 0));
    take(116);
    uint8_t read_tag[2] = {request[5], request[6]};
    assert(!sophia_app_retire(&app, w));
    take(118);
    assert(get(request + 27, 2) == 4 && !memcmp(request + 39, "00000000000000ab", 16));
    written(48);
    memset(b + 4, 0, 44);
    memcpy(request + 5, read_tag, 2);
    b[4] = 5;
    b[8] = 4;
    memcpy(b + 16, "00000000000000ab", 16);
    b[32] = 1;
    data(b, 48);
    complete(SOPHIA_APP_READ);
    assert(out.record.kind == SOPHIA_APP_RETIRED && out.record.window == w);
    memset(b + 4, 0, 44);
    b[4] = 7;
    b[8] = 3;
    b[32] = 1;
    record(w, b);
    assert(sophia_app_read(&app, w) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_app_clunk(&app, SOPHIA_APP_EVENTS, w));
    take(120);
    answer(121, NULL, 0);
    complete(SOPHIA_APP_CLUNK);
    assert(!sophia_app_read(&app, 0));
    stop();
    start();
    assert(sophia_app_ack(&app, w, 1) == SOPHIA_9P_ARGUMENT);
    assert(sophia_app_chunk(&app, 9, 0) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_app_create(&app, 1, 0, 0));
    take(118);
    answer(7, "\013\0\0\0", 4);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_REMOTE && out.remote_error == 11);
    create(2);
    assert(!sophia_app_read(&app, 0));
    take(116);
    b[4] = 3;
    b[16] = 1;
    b[24] = 4;
    b[32] = 0;
    data(b, 48);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_INVALID);
    assert(sophia_app_next(&app, &out) == SOPHIA_9P_INVALID);
    stop();
    for (unsigned depth = 1; depth <= 2; ++depth) {
        start();
        short_walk(SOPHIA_APP_EVENTS, depth, 0);
        stop();
    }
    puts("application lifecycle passed");
    return 0;
}
#endif
