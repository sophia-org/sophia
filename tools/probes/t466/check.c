/* Correctness only. The in-memory controls below run without any desktop.
   The integration test uses one child process and a software target. */
#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include "t466.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

#define CHECK(c) do { if (!(c)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #c); exit(1); \
} } while (0)
#define OK(expr) CHECK((expr) == T466_OK)

static struct t466_counts counts(const struct t466_reader *r) {
    struct t466_counts c;
    t466_get_counts(r, &c);
    CHECK(c.live_slots <= 3 && c.peak_slots <= 3 && c.readers <= 2);
    CHECK(c.offers == c.live_slots + c.released);
    return c;
}

static void finished(const struct t466_counts *c) {
    CHECK(!c->live_slots && !c->readers && c->offers == c->released);
    CHECK(c->read + c->superseded + c->refused == c->offers);
}

/* This oracle is independent of the reference fill, the producer's damage
   and the selected transport. Inspect even the unchanged part of each image. */
static int correct(const struct t466_layout *l, const uint8_t *bytes,
                   uint64_t serial, int workload) {
    for (size_t y = 0; y < l->height; ++y) {
        for (size_t x = 0; x < l->width; ++x) {
            uint32_t shade = workload == T466_SMALL && (x >= 64 || y >= 64)
                ? 0 : (uint32_t)(serial & 127);
            uint32_t pixel;
            memcpy(&pixel, bytes + (y * l->width + x) * 4, sizeof pixel);
            if (pixel != (0xff000000u | shade * 0x010101u)) return 0;
        }
    }
    return 1;
}

static void local_notice(void *p, int kind, const struct t466_offer *o) {
    OK(t466_notify(p, kind, o));
}

static void controls(int path) {
    struct t466_layout l;
    CHECK(t466_layout_init(&l, 0, 1080) == T466_INVALID);
    OK(t466_layout_init(&l, 1920, 1080));
    CHECK(l.image_bytes == 8294400 && l.slot_stride == 8298496 &&
          l.source_bytes == 24895488);
    uint8_t *map = calloc(1, l.source_bytes);
    CHECK(map);
    CHECK(!t466_producer_new(&l, map, l.source_bytes - 1, T466_FULL));
    CHECK(!t466_reader_new(&l, map + 1, l.source_bytes, path, 0, local_notice, NULL));
    struct t466_producer *p = t466_producer_new(&l, map, l.source_bytes, T466_SMALL);
    struct t466_reader *r = t466_reader_new(&l, map, l.source_bytes, path, 0, local_notice, p);
    CHECK(p && r);
    struct t466_offer a[3], bad, next = {.serial = 99};
    struct t466_frame f, g, h;
    for (unsigned i = 0; i < 3; ++i) {
        OK(t466_produce(p, &a[i]));
        CHECK(a[i].slot == i && a[i].generation == 2 && a[i].serial == i + 1);
        CHECK(a[i].damage.width == l.width && a[i].damage.height == l.height);
        bad = a[i];
        bad.damage.width = 64;
        CHECK(t466_submit(r, &bad) == T466_INVALID);
        bad = a[i];
        bad.damage.x = UINT32_MAX;
        CHECK(t466_submit(r, &bad) == T466_INVALID);
        OK(t466_submit(r, &a[i]));
        CHECK(t466_submit(r, &a[i]) == T466_INVALID);
        CHECK(t466_notify(p, T466_RELEASED, &a[i]) == T466_INVALID);
    }
    CHECK(!t466_can_produce(p));
    CHECK(t466_produce(p, &next) == T466_AGAIN && next.serial == 99);
    OK(t466_acquire(r, &f));
    CHECK(f.offer.serial == 1);
    CHECK(t466_can_produce(p) == (path == T466_SNAPSHOT));
    OK(t466_acquire(r, &g));
    CHECK(t466_acquire(r, &h) == T466_AGAIN);
    bad = f.offer;
    bad.generation += 2;
    CHECK(t466_reader_done(r, &bad) == T466_INVALID);
    CHECK(counts(r).readers == 2);
    if (path == T466_DIRECT) {
        CHECK(!t466_can_produce(p));
        OK(t466_reader_done(r, &f.offer));
    }
    OK(t466_produce(p, &next));
    CHECK(next.serial == 4 && next.slot == 0 && next.generation == 4);
    CHECK(next.damage.width == 64 && next.damage.height == 64);
    CHECK(t466_notify(p, T466_RELEASED, &a[0]) == T466_INVALID);
    if (path == T466_SNAPSHOT) {
        CHECK(correct(&l, f.pixels, 1, T466_SMALL));
        OK(t466_reader_done(r, &f.offer));
    }
    CHECK(t466_reader_done(r, &f.offer) == T466_INVALID);
    OK(t466_submit(r, &next));
    OK(t466_acquire(r, &h));
    CHECK(h.offer.serial == 3 && correct(&l, g.pixels, 2, T466_SMALL));
    OK(t466_reader_done(r, &g.offer));
    OK(t466_reader_done(r, &h.offer));
    t466_cancel_pending(r);
    struct t466_counts c = counts(r);
    CHECK(c.offers == 4 && c.read == 3 && c.refused == 1 && c.peak_slots == 3);
    finished(&c);
    t466_reader_free(r);
    t466_producer_free(p);
    free(map);
}

static void carry_control(int path) {
    struct t466_layout l;
    OK(t466_layout_init(&l, 1920, 1080));
    void *map = calloc(1, l.source_bytes);
    struct t466_producer *p = t466_producer_new(&l, map, l.source_bytes, T466_FULL);
    struct t466_reader *r = t466_reader_new(&l, map, l.source_bytes, path, 1, local_notice, p);
    CHECK(p && r);
    struct t466_offer a, b, c;
    struct t466_frame frame;
    OK(t466_produce(p, &a));
    OK(t466_submit(r, &a));
    OK(t466_acquire(r, &frame));
    OK(t466_reader_done(r, &frame.offer));
    /* Synthetic rectangles isolate the union from the full-image fill. */
    OK(t466_produce(p, &a));
    a.damage = (struct t466_damage){7, 8, 10, 10};
    OK(t466_submit(r, &a));
    t466_cancel_pending(r);
    OK(t466_produce(p, &b));
    b.damage = (struct t466_damage){2, 12, 2, 10};
    OK(t466_submit(r, &b));
    OK(t466_produce(p, &c));
    c.damage = (struct t466_damage){40, 10, 10, 1};
    OK(t466_submit(r, &c));
    OK(t466_acquire(r, &frame));
    struct t466_damage d = frame.offer.damage;
    CHECK(frame.offer.serial == c.serial);
    CHECK(d.x == 2 && d.y == 8 && d.width == 48 && d.height == 14);
    OK(t466_reader_done(r, &frame.offer));
    OK(t466_produce(p, &a));
    a.damage = (struct t466_damage){l.width, l.height, 0, 0};
    OK(t466_submit(r, &a));
    OK(t466_acquire(r, &frame));
    CHECK(frame.offer.damage.width == 0 && frame.offer.damage.height == 0);
    OK(t466_reader_done(r, &frame.offer));
    struct t466_counts done = counts(r);
    CHECK(done.superseded == 1 && done.refused == 1 && done.read == 3);
    finished(&done);
    t466_reader_free(r);
    t466_producer_free(p);
    free(map);
}

struct trace {
    int kind[2];
    unsigned n;
};

static void trace_notice(void *context, int kind, const struct t466_offer *o) {
    struct trace *trace = context;
    CHECK(trace->n < 2 && o->serial == 1 && o->slot == 0);
    trace->kind[trace->n++] = kind;
}

static void generation_control(int path) {
    struct t466_layout l;
    OK(t466_layout_init(&l, 1920, 1080));
    void *map = calloc(1, l.source_bytes);
    struct t466_producer *p = t466_producer_new(&l, map, l.source_bytes, T466_FULL);
    struct trace trace = {0};
    struct t466_reader *r = t466_reader_new(&l, map, l.source_bytes, path, 0,
                                            trace_notice, &trace);
    CHECK(p && r);
    struct t466_offer o;
    OK(t466_produce(p, &o));
    /* A local metadata mismatch must be refused before a copy or borrow. */
    o.generation += 2;
    OK(t466_submit(r, &o));
    struct t466_frame frame = {0};
    CHECK(t466_acquire(r, &frame) == T466_CHANGED && !frame.pixels);
    CHECK(trace.n == 2 && trace.kind[0] == T466_REFUSED && trace.kind[1] == T466_RELEASED);
    struct t466_counts c = counts(r);
    finished(&c);
    CHECK(c.read == 0 && c.refused == 1 && c.bytes_copied == 0);
    o.generation -= 2;
    OK(t466_notify(p, T466_REFUSED, &o));
    OK(t466_notify(p, T466_RELEASED, &o));
    t466_reader_free(r);
    t466_producer_free(p);
    free(map);
}

/* Control records only. The child always returns offers on a pipe. */
enum { FILL = 10, END = 11 };
struct message { int kind; struct t466_offer offer; };

#ifdef T466_WAKE_CHECK
#include "wake_check.h"
#endif

static void transfer(int fd, void *data, size_t n, int sending) {
    uint8_t *p = data;
    while (n > 0) {
        ssize_t k = sending ? write(fd, p, n) : read(fd, p, n);
        if (k < 0 && errno == EINTR) continue;
        CHECK(k > 0);
        p += k;
        n -= (size_t)k;
    }
}

static void send_notice(void *writer, int kind, const struct t466_offer *o) {
    struct message m = {kind, *o};
#ifdef T466_WAKE_CHECK
    post_notice(*(int *)writer, m);
#else
    transfer(*(int *)writer, &m, sizeof m, 1);
#endif
}

static void child(const struct t466_layout *l, void *map, int workload, int in, int out) {
    struct t466_producer *p = t466_producer_new(l, map, l->source_bytes, workload);
    CHECK(p);
    unsigned live = 0;
#ifdef T466_WAKE_CHECK
    unsigned end = 0;
#endif
    for (;;) {
#ifdef T466_WAKE_CHECK
        struct message m = take_notice(in, &end);
#else
        struct message m;
        transfer(in, &m, sizeof m, 0);
#endif
        if (m.kind == END) break;
        if (m.kind == FILL) {
            CHECK(t466_can_produce(p));
            OK(t466_produce(p, &m.offer));
            ++live;
            transfer(out, &m.offer, sizeof m.offer, 1);
        } else {
            OK(t466_notify(p, m.kind, &m.offer));
            if (m.kind == T466_RELEASED) --live;
        }
        CHECK(live <= T466_SLOTS);
    }
    CHECK(live == 0);
    t466_producer_free(p);
}

static void draw(uint8_t *target, const struct t466_layout *l, const struct t466_frame *f) {
    struct t466_damage d = f->offer.damage;
    for (size_t y = d.y; y < d.y + d.height; ++y) {
        size_t pos = 4 * (y * l->width + d.x);
        memcpy(target + pos, f->pixels + pos, d.width * 4);
    }
}

static void trial(uint32_t width, uint32_t height, int path, int supersede,
                  int workload, unsigned batch, const char *name) {
    struct t466_layout l;
    OK(t466_layout_init(&l, width, height));
    uint8_t *map = mmap(NULL, l.source_bytes, PROT_READ | PROT_WRITE,
                        MAP_SHARED | MAP_ANON, -1, 0);
    CHECK(map != MAP_FAILED);
    int requests[2], replies[2];
#ifdef T466_WAKE_CHECK
    open_notices(requests);
#else
    CHECK(pipe(requests) == 0);
#endif
    CHECK(pipe(replies) == 0);
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (pid == 0) {
        close(requests[1]);
        close(replies[0]);
        child(&l, map, workload, requests[0], replies[1]);
        _exit(0);
    }
    close(requests[0]);
    close(replies[1]);
    struct t466_reader *r = t466_reader_new(&l, map, l.source_bytes, path,
                                             supersede, send_notice, &requests[1]);
    CHECK(r);
    uint8_t *target = malloc(l.image_bytes);
    CHECK(target);
    memset(target, 0x55, l.image_bytes);
    struct t466_frame held = {0};
    struct t466_offer msg = {0};
    unsigned sent = 0, seen = 0, replaced = 0;
    unsigned turns = batch ? 5 : 1;
    for (unsigned turn = 0; turn < turns; ++turn) {
        unsigned n = batch == 2 ? (turn == 0 ? 3 : 2) : 1;
        unsigned before = sent;
        for (unsigned i = 0; i < n; ++i) {
            send_notice(&requests[1], FILL, &msg);
            transfer(replies[0], &msg, sizeof msg, 0);
            CHECK(msg.serial == ++sent);
            OK(t466_submit(r, &msg));
        }
        if (held.pixels) CHECK(correct(&l, held.pixels, held.offer.serial, workload));
        for (unsigned i = 1; i <= n; ++i) {
            if (supersede && i < n && before + i != 1) {
                ++replaced;
                continue;
            }
            struct t466_frame current;
            OK(t466_acquire(r, &current));
            CHECK(current.offer.serial == before + i);
            CHECK(current.length == l.image_bytes);
            CHECK(current.copied == (path == T466_DIRECT ? 0 : l.image_bytes));
            const uint8_t *slot = map + current.offer.slot * l.slot_stride + T466_HEADER;
            CHECK((path == T466_DIRECT) == (current.pixels == slot));
            struct t466_damage d = current.offer.damage;
            int small = workload == T466_SMALL && current.offer.serial > 1;
            CHECK(!d.x && !d.y && d.width == (small ? 64 : width) &&
                  d.height == (small ? 64 : height));
            CHECK(correct(&l, current.pixels, current.offer.serial, workload));
            draw(target, &l, &current);
            CHECK(correct(&l, target, current.offer.serial, workload));
            if (!seen) {
                target[l.image_bytes - 1] ^= 1;
                CHECK(!correct(&l, target, current.offer.serial, workload));
                target[l.image_bytes - 1] ^= 1;
            }
            ++seen;
            if (held.pixels) OK(t466_reader_done(r, &held.offer));
            held = current;
        }
        struct t466_frame unused;
        CHECK(t466_acquire(r, &unused) == T466_AGAIN);
        struct t466_counts end = counts(r);
        CHECK(end.readers == 1 && end.live_slots == (unsigned)(path == T466_DIRECT));
    }
    CHECK(held.offer.serial == sent);
    OK(t466_reader_done(r, &held.offer));
    struct t466_counts end = counts(r);
    finished(&end);
    CHECK(end.offers == sent && end.read == seen && end.superseded == replaced);
    CHECK(end.bytes_copied == (path == T466_DIRECT ? 0 : seen * l.image_bytes));
    send_notice(&requests[1], END, &msg);
    close(requests[1]);
    close(replies[0]);
    int status;
    CHECK(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
#ifdef T466_WAKE_CHECK
    check_notices(width, height, path, name, sent);
#endif
    printf("%ux%u %s %s offers=%u read=%u superseded=%u copied=%llu peak=%llu\n",
           width, height, path == T466_DIRECT ? "direct" : "snapshot", name,
           sent, seen, replaced, (unsigned long long)end.bytes_copied,
           (unsigned long long)end.peak_slots);
    free(target);
    t466_reader_free(r);
    CHECK(munmap(map, l.source_bytes) == 0);
}

#ifdef T466_WAKE_CHECK
int main(int argc, char **argv) {
    CHECK(argc == 2);
    select_policy(argv[1]);
#else
int main(void) {
#endif
    const uint32_t sizes[][2] = {{1920,1080}, {2560,1440}, {3840,2160}};
    setbuf(stdout, NULL);
    for (int path = T466_SNAPSHOT; path <= T466_DIRECT; ++path) {
        controls(path);
        carry_control(path);
        generation_control(path);
        for (size_t i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
            uint32_t w = sizes[i][0], h = sizes[i][1];
            trial(w, h, path, 0, T466_FULL, 0, "idle");
            trial(w, h, path, 0, T466_FULL, 1, "fresh");
            trial(w, h, path, 0, T466_SMALL, 1, "small");
            trial(w, h, path, 0, T466_FULL, 2, "over-fifo");
            trial(w, h, path, 1, T466_FULL, 2, "over-replace");
        }
    }
    puts("t466: 30 software cases and controls for both paths passed");
}
