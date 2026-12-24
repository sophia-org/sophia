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
enum { E_AGAIN = 11, E_ACCES = 13, E_BUSY = 16, E_INVAL = 22, E_STALE = 116 };

struct header {
    uint64_t topology, scene, output;
    uint32_t serial, width, height;
};

/* Link 1 exists only in act mode. The helpers use the current link. */
static struct sophia_9p_client links[2], *wire = links;
static uint32_t files[2], file;
static uint64_t end_ms, sequence;
static uint64_t topology = 1;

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
    while ((rc = sophia_9p_peek(wire, &r)) == SOPHIA_9P_AGAIN) {
        struct pollfd p = {wire->fd, POLLIN, 0};
        uint64_t at = now_ms();
        if (at >= limit)
            die("timeout");
        if (sophia_9p_wants_write(wire))
            p.events |= POLLOUT;
        if (poll(&p, 1, (int)(limit - at)) < 0 && errno != EINTR)
            die("transport");
        if (sophia_9p_service(wire, 65536))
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
    if (sophia_9p_consume(wire, tag))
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
    if (sophia_9p_read(wire, file, offset, count, &tag))
        die("transport");
    return settle(tag, RREAD, out, count);
}

/* Zero when queued, otherwise the server's error number. */
static uint32_t submit(int kind, int pressed, uint32_t code, uint64_t scene, uint64_t output,
                       int32_t x, int32_t y, int32_t vertical) {
    uint8_t r[48] = {(uint8_t)kind, (uint8_t)pressed};
    struct sophia_9p_handle tag;
    put(r + 4, code, 4);
    put(r + 8, topology, 8);
    put(r + 16, scene, 8);
    put(r + 24, output, 8);
    put(r + 32, (uint32_t)x, 4);
    put(r + 36, (uint32_t)y, 4);
    put(r + 44, (uint32_t)vertical, 4);
    if (sophia_9p_write(wire, file, 0, r, sizeof r, &tag))
        die("transport");
    return settle(tag, RWRITE, NULL, 48);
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

static const uint8_t FILL[4] = {0x7c, 0x36, 0xad, 0xff};

/* Pin the latest installed frame: packed XR24 without row
 * padding, at most 32 MiB. Zero while there is none. */
static int pin(struct header *f) {
    uint8_t h[48];
    uint32_t error = get(0, h, sizeof h);
    if (error == E_AGAIN)
        return 0;
    if (error)
        die("header_refused");
    *f = (struct header){le(h, 8), le(h + 8, 8), le(h + 16, 8), (uint32_t)le(h + 24, 4),
                         (uint32_t)le(h + 28, 4), (uint32_t)le(h + 32, 4)};
    if (!f->topology || (topology && f->topology != topology) ||
        !f->scene || !f->output || !f->serial || !f->width || !f->height ||
        (uint64_t)f->width * f->height > 8u << 20 || le(h + 36, 4) != (uint64_t)f->width * 4 ||
        memcmp(h + 40, "XR24", 4) || le(h + 44, 4))
        die("header_format");
    return 1;
}

/* Nonzero at 32 consecutive fill pixels in one row of [row, end); x is the
 * last of them. Zero when the pin was withdrawn or no row has such a run.
 * Every inspected pixel must be opaque. */
static int find(const struct header *f, uint32_t row, uint32_t end, const uint8_t fill[4],
                uint32_t *x, uint32_t *y) {
    static uint8_t data[4096];
    uint64_t stride = (uint64_t)f->width * 4, total = (end < f->height ? end : f->height) * stride;
    uint32_t run = 0;
    for (uint64_t index = row * stride; index < total; index += 4096) {
        uint32_t count = total - index < 4096 ? (uint32_t)(total - index) : 4096;
        uint32_t error = get((uint64_t)f->serial << 32 | index, data, count);
        if (error == E_STALE)
            return 0; /* Withdrawn. Take the next header. */
        if (error)
            die("pixels_refused");
        for (uint32_t i = 0; i < count; i += 4) {
            uint64_t at = (index + i) / 4;
            if (data[i + 3] != 0xff)
                die("alpha");
            if (at % f->width == 0)
                run = 0;
            run = memcmp(data + i, fill, 4) ? 0 : run + 1;
            if (run == 32) {
                *x = (uint32_t)(at % f->width);
                *y = (uint32_t)(at / f->width);
                return 1;
            }
        }
    }
    return 0;
}

/* Installed witness: a frame with one row holding the first fill. */
static void observe(int capture) {
    struct header f;
    uint32_t seen = 0, x, y;
    for (;; pause_briefly()) {
        if (!pin(&f) || f.serial == seen)
            continue;
        seen = f.serial;
        if (find(&f, 0, f.height, FILL, &x, &y)) {
            struct header again;
            if (capture && (f.serial != 1 || !pin(&again) || !same(&f, &again)))
                die("capture_changed");
            return;
        }
    }
}

/* Nonzero when the pinned frame shows the witness mark exactly at x, y with
 * the second fill on both sides. Zero when it is not there or the pin went. */
static int marked(const struct header *f, const uint8_t fill[4], int32_t x, int32_t y,
                  const uint8_t mark[4]) {
    uint8_t p[12];
    uint32_t error = get((uint64_t)f->serial << 32 | ((uint64_t)y * f->width + x - 1) * 4, p, 12);
    if (error && error != E_STALE)
        die("pixels_refused");
    return !error && !memcmp(p, fill, 4) && !memcmp(p + 4, mark, 4) && !memcmp(p + 8, fill, 4);
}

static void use(int link) {
    wire = &links[link];
    file = files[link];
}

/* Installed combined grant: frames on link 0, input on link 1. Find the
 * first fill and apply key, scroll and press inside it. Link 1 stays
 * current and the first image stays pinned. */
static void begin(struct header *first, uint32_t *row, int32_t *px, int32_t *py) {
    uint32_t seen = 0, end;
    for (;; pause_briefly()) {
        if (!pin(first) || first->serial == seen)
            continue;
        seen = first->serial;
        if (find(first, 0, first->height, FILL, &end, row))
            break;
    }
    /* Inside the run and the rows below it, with room for the drag. */
    if (*row + 6 >= first->height)
        die("hit_edge");
    *px = (int32_t)end - 16;
    *py = (int32_t)*row + 5;
    use(1);
    apply(KEY, 1, 30, first->scene, first->output, 0, 0, 0);
    apply(KEY, 0, 30, first->scene, first->output, 0, 0, 0);
    apply(SCROLL, 0, 0, first->scene, first->output, *px, *py, 120);
    apply(BUTTON, 1, 272, first->scene, first->output, *px, *py, 0);
}

/* The owner's close on the current link, after at most the one owed reply.
 * Anything else that arrives fails. */
static void finish(const struct sophia_9p_handle *owed) {
    int got = 0, over = 0, rc;
    for (;;) {
        struct sophia_9p_reply r;
        while (sophia_9p_peek(wire, &r) == SOPHIA_9P_OK) {
            if (!owed || got || r.handle.serial != owed->serial || r.type != RREAD || r.count != 4096)
                die("reply");
            if (sophia_9p_consume(wire, *owed))
                die("transport");
            got = 1;
        }
        if (over)
            return;
        errno = 0;
        rc = sophia_9p_service(wire, 65536);
        /* A clean end, or a reset on either direction. No other failure. */
        if (rc == SOPHIA_9P_CLOSED ||
            (rc == SOPHIA_9P_IO && (errno == ECONNRESET || errno == EPIPE))) {
            over = 1;
        } else if (rc) {
            die("transport");
        } else if (sophia_9p_peek(wire, &r) == SOPHIA_9P_AGAIN) {
            struct pollfd p = {wire->fd, POLLIN, 0};
            uint64_t at = now_ms();
            if (at >= end_ms)
                die("no_close");
            if (sophia_9p_wants_write(wire))
                p.events |= POLLOUT;
            if (poll(&p, 1, (int)(end_ms - at)) < 0 && errno != EINTR)
                die("transport");
        }
    }
}

/* The owner stops the grant when the drag motion is queued. The motion gets
 * its full Rwrite and then both streams end. No release is written here. */
static void interrupt(void) {
    struct header first;
    struct sophia_9p_handle owed, result;
    uint32_t row;
    int32_t px, py;
    begin(&first, &row, &px, &py);
    use(0);
    /* Leave a pixel read outstanding on the pinned image. */
    if (sophia_9p_read(wire, file, (uint64_t)first.serial << 32, 4096, &owed))
        die("transport");
    while (sophia_9p_wants_write(wire)) {
        if (sophia_9p_service(wire, 65536))
            die("transport");
        if (sophia_9p_wants_write(wire))
            pause_briefly();
    }
    use(1);
    if (submit(MOTION, 0, 0, first.scene, first.output, px + 4, py + 1, 0))
        die("motion_write");
    /* Ask for the motion result. The close must come in its place. */
    if (sophia_9p_read(wire, file, 0, 16, &result))
        die("transport");
    finish(NULL);
    use(0);
    finish(&owed);
}

static void act(void) {
    /* The witness marks its delivered press and release points. */
    static const uint8_t next[4] = {0xda, 0x7c, 0x31, 0xff}, press[4] = {0x00, 0xe0, 0xff, 0xff},
                         release[4] = {0xff, 0xe0, 0x00, 0xff};
    struct header first, f;
    uint32_t seen, row, x, y;
    int32_t px, py;
    begin(&first, &row, &px, &py);
    seen = first.serial;
    apply(MOTION, 0, 0, first.scene, first.output, px + 4, py + 1, 0);
    apply(BUTTON, 0, 272, first.scene, first.output, px + 4, py + 1, 0);
    use(0);
    for (;; pause_briefly()) {
        if (!pin(&f) || f.serial <= first.serial || f.serial == seen)
            continue;
        /* A repaint may advance the scene. The output may not change. */
        if (f.output != first.output || f.width != first.width || f.height != first.height)
            die("identity");
        seen = f.serial;
        /* The same row and the two marks: a whole frame is hundreds of
         * round trips, and a moved layout would break the aim anyway. */
        if (find(&f, row, row + 1, next, &x, &y) && marked(&f, next, px, py, press) &&
            marked(&f, next, px + 4, py + 1, release))
            return;
    }
}

/* Version, attach, walk and open one preassigned stream. It stays current. */
static void open_stream(int link, int fd, const char *name, uint32_t flags) {
    struct sophia_9p_handle tag;
    uint32_t root;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    wire = &links[link];
    if (!storage || sophia_9p_init(wire, fd, 8192, 4, 4, storage, bytes) ||
        sophia_9p_version(wire, &tag))
        die("transport");
    must(tag, RVERSION, "version");
    if (sophia_9p_attach(wire, "", "", &tag, &root))
        die("transport");
    must(tag, RATTACH, "attach");
    if (sophia_9p_walk(wire, root, &name, 1, &tag, &files[link]))
        die("transport");
    must(tag, RWALK, "walk");
    if (sophia_9p_lopen(wire, files[link], flags, &tag))
        die("transport");
    must(tag, RLOPEN, "open");
    file = files[link];
}

/* A missing pin cannot establish that the notice was absent. */
static struct header checked_lock_frame(const struct header *f) {
    static const uint8_t notice[4] = {0x25, 0x19, 0x7e, 0xff};
    uint8_t data[4096];
    uint32_t total = 40 * f->width * 4;
    for (uint32_t i = 0; i < total; i += sizeof data) {
        uint32_t n = total - i < sizeof data ? total - i : sizeof data;
        uint32_t error = get((uint64_t)f->serial << 32 | i, data, n);
        if (error)
            die(error == E_STALE ? "withdrawn" : "pixels_refused");
        for (uint32_t j = 0; j < n; j += 4) {
            if (data[j + 3] != 255)
                die("alpha");
            if (!memcmp(data + j, notice, 4))
                die("notice");
        }
    }
    struct header latest;
    if (!pin(&latest))
        die("withdrawn");
    return latest;
}

/* The single-window virtual KMS guest owns its topology number. Require
 * a client repaint at every step of the held key or drag. Pause at
 * each color so that the host can sample its scanout during the exchange. */
static void locked_login(int drag) {
    static const uint8_t colors[][4] = {
        {0xce, 0x12, 0x6f, 0xff}, {0xde, 0x60, 0x23, 0xff},
        {0x54, 0x99, 0x17, 0xff}, {0xc3, 0x36, 0x91, 0xff},
    };
    struct header f, first = {0};
    uint32_t serial = 0, x = 0, y = 0;
    int32_t px = 0, py = 0;
    end_ms = now_ms() + 12000;
    open_stream(0, 0, "frames-v1", 0);
    open_stream(1, 1, "input-v1", 2);
    topology = 0;
    for (int stage = 0; stage < 4; stage++) {
        use(0);
        while (!pin(&f) || f.serial <= serial ||
               !find(&f, 0, 8, colors[stage], &x, &y))
            pause_briefly();
        serial = f.serial;
        if (!stage) {
            first = f;
            topology = f.topology;
        }
        if (f.scene != first.scene || f.output != first.output ||
            f.width != 1280 || f.height != 720)
            die("changed_route");
        fprintf(stderr, "remote_test=color %d\n", stage);
        for (uint64_t until = now_ms() + 300; now_ms() < until;)
            pause_briefly();
        use(1);
        if (!stage) {
            px = (int32_t)x - 10;
            py = (int32_t)y + 5;
            apply(BUTTON, 1, 272, f.scene, f.output, px, py, 0);
        } else if (drag && stage < 3)
            apply(MOTION, 0, 0, f.scene, f.output, px + stage * 4, py + stage, 0);
        else if (stage == 1)
            apply(BUTTON, 0, 272, f.scene, f.output, px, py, 0);
        else if (stage == 2)
            apply(KEY, 1, 45, f.scene, f.output, 0, 0, 0);
    }
    use(0);
    /* A header read pins the latest publication. Validate one repaint
     * during the host's sampling interval and require a stable final scan. */
    struct header latest = checked_lock_frame(&f);
    if (!same(&f, &latest)) {
        if (latest.serial <= f.serial)
            die("changed_image");
        f.serial = latest.serial;
        if (!same(&f, &latest))
            die("changed_route");
        if (!find(&latest, 0, 8, colors[3], &x, &y))
            die("changed_image");
        struct header end = checked_lock_frame(&latest);
        if (!same(&latest, &end))
            die("changed_image");
    }
    fprintf(stderr, "remote_test=held\n");
    use(1);
    finish(NULL);
    use(0);
    finish(NULL);
}

/* Zero for a full Rwrite of one launch control, or the error number. */
static uint32_t control(uint64_t value) {
    uint8_t b[8];
    struct sophia_9p_handle tag;
    put(b, value, 8);
    if (sophia_9p_write(wire, file, 0, b, sizeof b, &tag))
        die("transport");
    return settle(tag, RWRITE, NULL, sizeof b);
}

/* One start through the sole launch file. Nothing about it is printed. */
static void launch(void) {
    static const uint8_t started[16] = {1, 0, 0, 0, 0, 0, 0, 0, 1};
    uint8_t result[16];
    struct sophia_9p_handle tag;
    /* No result before a control: an empty Rread. */
    if (sophia_9p_read(wire, file, 0, 16, &tag))
        die("transport");
    if (settle(tag, RREAD, NULL, 0))
        die("early_result");
    if (control(2) != E_INVAL)
        die("invalid");
    if (control(1))
        die("refused");
    if (get(0, result, sizeof result))
        die("result_refused");
    if (memcmp(result, started, sizeof result))
        die("result");
    /* One start per grant, also after its result was read. */
    if (control(1) != E_BUSY)
        die("second");
}

int main(int argc, char **argv) {
    static uint8_t scratch[4096];
    const char *mode = argc == 2 ? argv[1] : "";
    int sender = !strcmp(mode, "send"), reader = !strcmp(mode, "receive");
    int capture = !strcmp(mode, "capture");
    int keys = !strcmp(mode, "keys"), input = keys || !strcmp(mode, "input"), watch = capture || !strcmp(mode, "observe"),
        stop = !strcmp(mode, "interrupt"), both = stop || !strcmp(mode, "act"),
        start = !strcmp(mode, "launch");
    if (argc != 2)
        die("arguments");
    if (!strcmp(mode, "locked-login") || !strcmp(mode, "locked-drag")) {
        locked_login(!strcmp(mode, "locked-drag"));
        return 0;
    }
    if (!sender && !reader && !input && !watch && !both && !start && strcmp(mode, "frames"))
        die("mode");
    end_ms = now_ms() + (watch || both || start || keys ? 4000 : 10000);
    if (sender || reader)
        open_stream(0, 0, sender ? "send-v1" : "receive-v1", sender ? 1 : 0);
    else
        open_stream(0, 0, start ? "launch-v1" : input ? "input-v1" : capture ? "capture-v1" : "frames-v1", input || start ? 2 : 0);
    if (sender || reader) {
        static const uint8_t text[] = "paste";
        struct sophia_9p_handle tag;
        for (;; pause_briefly()) {
            uint32_t error;
            if (sender) {
                if (sophia_9p_write(wire, file, 0, text, sizeof text - 1, &tag))
                    die("transport");
                error = settle(tag, RWRITE, NULL, sizeof text - 1);
            } else {
                if (sophia_9p_read(wire, file, 0, sizeof scratch, &tag))
                    die("transport");
                error = settle(tag, RREAD, scratch, sizeof text - 1);
            }
            if (error == E_AGAIN)
                continue;
            if (error || (reader && memcmp(scratch, text, sizeof text - 1)))
                die("paste");
            break;
        }
    } else if (both) {
        /* Standard output is the input stream here. Never print to it. */
        open_stream(1, 1, "input-v1", 2);
        use(0);
        if (stop)
            interrupt();
        else
            act();
        fprintf(stderr, "desktop_peer %s pass\n", mode);
        return 0;
    } else if (start) {
        launch();
    } else if (input) {
        uint8_t views[192];
        if (get(16, views, sizeof views) || le(views, 8) != 1)
            die("views_refused");
        uint64_t scene = le(views + 8, 8), output = le(views + 16, 8);
        if (!scene || !output || (!keys && (scene != 11 || output != 1 ||
            le(views + 24, 8) != 1 || le(views + 32, 8) != 21 || le(views + 40, 8) != 2)))
            die("views");
        for (size_t i = keys ? 24 : 48; i < sizeof views; i++)
            if (views[i])
                die("extra_view");
        /* Pause is a physical stop and is never queued. */
        if (submit(KEY, 1, 119, scene, output, 0, 0, 0) != E_ACCES)
            die("pause");
        apply(KEY, 1, 30, scene, output, 0, 0, 0);
        apply(KEY, 0, 30, scene, output, 0, 0, 0);
        if (!keys) {
            apply(MOTION, 0, 0, scene, output, 12, 34, 0);
            apply(MOTION, 0, 0, 21, 2, 8, 10, 0);
            apply(SCROLL, 0, 0, 21, 2, 8, 10, 120);
            apply(BUTTON, 1, 272, 21, 2, 8, 10, 0);
            apply(MOTION, 0, 0, 21, 2, 10, 12, 0);
            apply(BUTTON, 0, 272, 21, 2, 10, 12, 0);
        }
    } else if (watch) {
        observe(capture);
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
    if (watch || start || keys)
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
