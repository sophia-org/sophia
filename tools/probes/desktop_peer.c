/* Private t364 step 4 desktop trial peer. One connected 9P stream on
 * standard input, one mode argument. Prints no content, pixels or input. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_9p_client.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>

enum { KEY = 1, BUTTON, MOTION, SCROLL };
/* 9P reply types. */
enum { RLERROR = 7, RLOPEN = 13, RVERSION = 101, RATTACH = 105, RWALK = 111, RREAD = 117, RWRITE = 119 };
enum { E_AGAIN = 11, E_ACCES = 13, E_STALE = 116 };

struct header {
    uint64_t topology, scene, output;
    uint32_t serial, width, height;
};

static struct sophia_9p_client wire;
static uint32_t file;
static uint64_t end_ms, sequence;

static void die(const char *reason) {
    fprintf(stderr, "desktop_peer fail reason=%s\n", reason);
    exit(1);
}

static uint64_t now_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t))
        die("clock");
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

static uint64_t le(const uint8_t *p, int bytes) {
    uint64_t v = 0;
    while (bytes--)
        v = v << 8 | p[bytes];
    return v;
}

static void put(uint8_t *p, uint64_t v, int bytes) {
    for (int i = 0; i < bytes; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}

static void pause_briefly(void) {
    struct timespec t = {0, 5000000};
    if (now_ms() + 5 >= end_ms)
        die("timeout");
    nanosleep(&t, NULL);
}

/* Zero for the expected reply, with exactly want bytes where data is due,
 * or the server's error number. Waits at most two seconds. */
static uint32_t settle(struct sophia_9p_handle tag, int type, uint8_t *out, uint32_t want) {
    struct sophia_9p_reply r;
    uint64_t limit = now_ms() + 2000;
    uint32_t error = 0;
    int rc;
    if (limit > end_ms)
        limit = end_ms;
    while ((rc = sophia_9p_peek(&wire, &r)) == SOPHIA_9P_AGAIN) {
        struct pollfd p = {wire.fd, POLLIN, 0};
        uint64_t at = now_ms();
        if (at >= limit)
            die("timeout");
        if (sophia_9p_wants_write(&wire))
            p.events |= POLLOUT;
        if (poll(&p, 1, (int)(limit - at)) < 0 && errno != EINTR)
            die("transport");
        if (sophia_9p_service(&wire, 65536))
            die("transport");
    }
    if (rc || r.handle.serial != tag.serial)
        die("reply");
    if (r.type == RLERROR && r.error)
        error = r.error;
    else if (r.type != type || ((type == RREAD || type == RWRITE) && r.count != want))
        die("length");
    else if (out)
        memcpy(out, r.data, want);
    if (sophia_9p_consume(&wire, tag))
        die("transport");
    return error;
}

static void must(struct sophia_9p_handle tag, int type, const char *why) {
    if (settle(tag, type, NULL, 0))
        die(why);
}

/* Exactly count bytes into out, or the server's error number. */
static uint32_t get(uint64_t offset, uint8_t *out, uint32_t count) {
    struct sophia_9p_handle tag;
    if (sophia_9p_read(&wire, file, offset, count, &tag))
        die("transport");
    return settle(tag, RREAD, out, count);
}

/* Zero when queued, otherwise the server's error number. */
static uint32_t submit(int kind, int pressed, uint32_t code, uint64_t scene, uint64_t output,
                       int32_t x, int32_t y, int32_t vertical) {
    uint8_t r[48] = {(uint8_t)kind, (uint8_t)pressed};
    struct sophia_9p_handle tag;
    put(r + 4, code, 4);
    put(r + 8, 1, 8);
    put(r + 16, scene, 8);
    put(r + 24, output, 8);
    put(r + 32, (uint32_t)x, 4);
    put(r + 36, (uint32_t)y, 4);
    put(r + 44, (uint32_t)vertical, 4);
    if (sophia_9p_write(&wire, file, 0, r, sizeof r, &tag))
        die("transport");
    return settle(tag, RWRITE, NULL, sizeof r);
}

/* Queue one transition and require the next applied result. */
static void apply(int kind, int pressed, uint32_t code, uint64_t scene, uint64_t output, int32_t x,
                  int32_t y, int32_t vertical) {
    uint8_t result[16];
    if (submit(kind, pressed, code, scene, output, x, y, vertical))
        die("refused");
    if (get(0, result, sizeof result))
        die("result_refused");
    /* Outcome 1 applied, cause 0, as in docs/sophia-driver-files.md. */
    if (le(result, 8) != ++sequence || le(result + 8, 4) != 1 || le(result + 12, 4))
        die("result");
}

static int same(const struct header *a, const struct header *b) {
    return a->topology == b->topology && a->scene == b->scene && a->output == b->output &&
           a->serial == b->serial && a->width == b->width && a->height == b->height;
}

static void await_header(const struct header *want, const struct header *repeated) {
    for (;; pause_briefly()) {
        uint8_t h[48];
        uint32_t error = get(0, h, sizeof h);
        if (error == E_AGAIN)
            continue;
        if (error)
            die("header_refused");
        struct header found = {le(h, 8), le(h + 8, 8), le(h + 16, 8), (uint32_t)le(h + 24, 4),
                               (uint32_t)le(h + 28, 4), (uint32_t)le(h + 32, 4)};
        if (le(h + 36, 4) != (uint32_t)(found.width * 4) || memcmp(h + 40, "XR24", 4) ||
            le(h + 44, 4))
            die("header_format");
        if (same(&found, want))
            return;
        /* Anything but the frame already seen is an obsolete or foreign frame. */
        if (!repeated || !same(&found, repeated))
            die("header");
    }
}

static void pixels(uint32_t serial, uint32_t total, const uint8_t pixel[4]) {
    static uint8_t data[4096];
    for (uint32_t index = 0; index < total; index += 4096) {
        uint32_t count = total - index < 4096 ? total - index : 4096;
        if (get((uint64_t)serial << 32 | index, data, count))
            die("pixels_refused");
        for (uint32_t i = 0; i < count; i += 4)
            if (memcmp(data + i, pixel, 4))
                die("pixels");
    }
}

/* Installed witness: a topology 1 frame with one row holding 32 consecutive
 * fill pixels. Every inspected pixel must be opaque. */
static void observe(void) {
    static const uint8_t fill[4] = {0x7c, 0x36, 0xad, 0xff};
    static uint8_t data[4096];
    uint32_t seen = 0;
    for (;; pause_briefly()) {
        uint8_t h[48];
        uint32_t error = get(0, h, sizeof h);
        if (error == E_AGAIN)
            continue;
        if (error)
            die("header_refused");
        uint32_t serial = (uint32_t)le(h + 24, 4), width = (uint32_t)le(h + 28, 4),
                 height = (uint32_t)le(h + 32, 4), run = 0;
        uint64_t total = (uint64_t)width * height * 4;
        /* At most 32 MiB of packed XR24, no row padding. */
        if (le(h, 8) != 1 || !le(h + 8, 8) || !le(h + 16, 8) || !serial || !total ||
            (uint64_t)width * height > 8u << 20 || le(h + 36, 4) != (uint64_t)width * 4 ||
            memcmp(h + 40, "XR24", 4) || le(h + 44, 4))
            die("header_format");
        if (serial == seen)
            continue;
        seen = serial;
        for (uint64_t index = 0; index < total; index += 4096) {
            uint32_t count = total - index < 4096 ? (uint32_t)(total - index) : 4096;
            error = get((uint64_t)serial << 32 | index, data, count);
            if (error == E_STALE)
                break; /* Withdrawn. Take the next header. */
            if (error)
                die("pixels_refused");
            for (uint32_t i = 0; i < count; i += 4) {
                if (data[i + 3] != 0xff)
                    die("alpha");
                if ((index + i) / 4 % width == 0)
                    run = 0;
                run = memcmp(data + i, fill, 4) ? 0 : run + 1;
                if (run == 32)
                    return;
            }
        }
    }
}

int main(int argc, char **argv) {
    static uint8_t scratch[4096];
    const char *mode = argc == 2 ? argv[1] : "", *name = "frames-v1";
    int input = !strcmp(mode, "input"), watch = !strcmp(mode, "observe");
    struct sophia_9p_handle tag;
    uint32_t root;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    if (argc != 2)
        die("arguments");
    if (!input && !watch && strcmp(mode, "frames"))
        die("mode");
    if (input)
        name = "input-v1";
    end_ms = now_ms() + (watch ? 4000 : 10000);
    if (!storage || sophia_9p_init(&wire, 0, 8192, 4, 4, storage, bytes) ||
        sophia_9p_version(&wire, &tag))
        die("transport");
    must(tag, RVERSION, "version");
    if (sophia_9p_attach(&wire, "", "", &tag, &root))
        die("transport");
    must(tag, RATTACH, "attach");
    if (sophia_9p_walk(&wire, root, &name, 1, &tag, &file))
        die("transport");
    must(tag, RWALK, "walk");
    if (sophia_9p_lopen(&wire, file, input ? 2 : 0, &tag))
        die("transport");
    must(tag, RLOPEN, "open");
    if (input) {
        /* Pause is a physical stop and is never queued. */
        if (submit(KEY, 1, 119, 11, 1, 0, 0, 0) != E_ACCES)
            die("pause");
        apply(KEY, 1, 30, 11, 1, 0, 0, 0);
        apply(KEY, 0, 30, 11, 1, 0, 0, 0);
        apply(MOTION, 0, 0, 11, 1, 12, 34, 0);
        apply(MOTION, 0, 0, 21, 2, 8, 10, 0);
        apply(SCROLL, 0, 0, 21, 2, 8, 10, 120);
        apply(BUTTON, 1, 272, 21, 2, 8, 10, 0);
        apply(MOTION, 0, 0, 21, 2, 10, 12, 0);
        apply(BUTTON, 0, 272, 21, 2, 10, 12, 0);
    } else if (watch) {
        observe();
    } else {
        static const struct header first = {1, 11, 1, 1, 64, 32}, second = {2, 22, 2, 3, 32, 16};
        static const uint8_t a[4] = {0x11, 0x22, 0x33, 0xff}, b[4] = {0x44, 0x55, 0x66, 0xff};
        await_header(&first, NULL);
        pixels(1, 64 * 32 * 4, a);
        if (get((uint64_t)2 << 32, scratch, sizeof scratch) != E_STALE)
            die("wrong_serial");
        if (puts("desktop_peer frames first") < 0 || fflush(stdout))
            die("stdout");
        await_header(&second, &first);
        pixels(3, 32 * 16 * 4, b);
    }
    if (printf("desktop_peer %s pass\n", mode) < 0 || fflush(stdout))
        die("stdout");
    /* The agent keeps a clone through stop: leave without clunk or EOF. */
    if (watch)
        return 0;
    /* Hold the stream until the owner closes it. Only a clean EOF passes. */
    for (;;) {
        struct pollfd p = {0, POLLIN, 0};
        uint64_t at = now_ms();
        char byte;
        ssize_t n;
        if (at >= end_ms)
            die("no_eof");
        if (poll(&p, 1, (int)(end_ms - at)) < 0 && errno != EINTR)
            die("close");
        n = recv(0, &byte, 1, MSG_DONTWAIT);
        if (!n)
            return 0;
        if (n > 0 || (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR))
            die("close");
    }
}
