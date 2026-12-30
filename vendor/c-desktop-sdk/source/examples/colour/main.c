#define _GNU_SOURCE
#include "colour.h"
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <limits.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#ifdef __linux__
#include <sys/socket.h>
#include <sys/un.h>

/* One launch, one window. No stdin convention, display lookup or reconnect. */
static struct session session = {.image = -1};
static struct sophia_9p_client role, relay;
static struct sophia_ns_discovery names;
static int directory = -1, role_fd = -1, relay_fd = -1;
static uint64_t deadline;

void report(const char *format, ...)
{
    char line[512];
    va_list args;
    va_start(args, format);
    int n = vsnprintf(line, sizeof line, format, args);
    va_end(args);
    if (n >= 0 && (size_t)n < sizeof line) {
        line[n] = '\n';
        ssize_t sent = write(STDERR_FILENO, line, (size_t)n + 1);
        (void)sent;
    }
}

uint64_t now_ms(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t))
        exit(EXIT_FAILURE);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

int wait_until(struct pollfd *p, nfds_t n, uint64_t end)
{
    for (;;) {
        uint64_t now = now_ms();
        if (end && now >= end)
            return 0;
        int timeout = !end ? -1 : end - now > INT_MAX ? INT_MAX : (int)(end - now);
        int r = poll(p, n, timeout);
        if (r >= 0 || errno != EINTR)
            return r;
    }
}

struct pollfd interest(const struct sophia_9p_client *client)
{
    short flags = POLLIN | (sophia_9p_wants_write(client) ? POLLOUT : 0);
    return (struct pollfd){client->fd, flags, 0};
}

static int take_relay(void)
{
    const char *name = "SOPHIA_LAUNCH_AUTH_FD";
    const char *value = getenv(name);
    if (!value || !*value || value[strspn(value, "0123456789")])
        return -1;
    errno = 0;
    long n = strtol(value, NULL, 10);
    if (errno || n <= STDERR_FILENO || n > INT_MAX || unsetenv(name))
        return -1;
    int fd = (int)n;
    struct sockaddr_un addr;
    socklen_t len = sizeof addr;
    int type;
    socklen_t size = sizeof type;
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) || getpeername(fd, (struct sockaddr *)&addr, &len) ||
        addr.sun_family != AF_UNIX || getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &size) ||
        type != SOCK_STREAM)
        return -1;
    return fd;
}

static int login(void)
{
    static unsigned char a[17 * 4096], b[17 * 4096];
    struct sophia_la_client auth;
    relay_fd = take_relay();
    const char *path = getenv(SOPHIA_NS_DIRECTORY_ENV);
    if (relay_fd < 0 || !path || (directory = sophia_ns_open(path, &names)) < 0)
        return -1;
    role_fd = sophia_app_connect(directory, &names);
    if (role_fd < 0 || sophia_9p_init(&role, role_fd, 4096, 8, 16, a, sizeof a) ||
        sophia_9p_init(&relay, relay_fd, 4096, 8, 16, b, sizeof b) ||
        sophia_app_login(&auth, &role, &relay, now_ms()))
        return -1;
    uint64_t end = now_ms() + 5000;
    while (!sophia_la_ready(&auth)) {
        if (now_ms() >= end || sophia_la_service(&auth, now_ms(), 65536))
            return -1;
        if (!sophia_la_ready(&auth)) {
            struct pollfd p[] = {interest(&role), interest(&relay)};
            if (wait_until(p, 2, now_ms() + 20) < 0)
                return -1;
        }
    }
    return sophia_app_init(&session.app, &role, sophia_la_root(&auth));
}

/* The walk reached windows/ but the window name was gone. No new fid exists. */
enum { WINDOW_MISSING = 1 };

/* Startup is sequential. After RingReady, events and frame replies overlap. */
static int expect(enum sophia_app_file file, enum sophia_app_op op, struct sophia_app_result *out)
{
    struct sophia_app_result scratch;
    if (!out)
        out = &scratch;
    for (;;) {
        if (now_ms() >= deadline || sophia_9p_service(&role, 65536))
            return -1;
        int r = sophia_app_next(&session.app, out);
        if (!r && op == SOPHIA_APP_OPEN && out->op == SOPHIA_APP_PARTIAL_WALK &&
            out->file == file && out->window && out->walked == 1)
            return WINDOW_MISSING;
        if (r == SOPHIA_9P_REMOTE && out->file == file && out->op == op) {
            if (file == SOPHIA_APP_MAIN && op == SOPHIA_APP_WRITE &&
                out->remote_error == SOPHIA_9P_ENOENT)
                return SOPHIA_9P_ENOENT;
            return out->remote_error == SOPHIA_9P_ESTALE ? SOPHIA_9P_ESTALE : -1;
        }
        if (r != SOPHIA_9P_AGAIN)
            return r == 0 && out->file == file && out->op == op ? 0 : -1;
        struct pollfd p = interest(&role);
        if (wait_until(&p, 1, deadline) <= 0)
            return -1;
    }
}

static int open_file(enum sophia_app_file file, uint64_t window)
{
    if (sophia_app_open(&session.app, file, window))
        return -1;
    return expect(file, SOPHIA_APP_OPEN, NULL);
}

static int pixel(enum sophia_app_file file, uint64_t window, struct sophia_app_result *r)
{
    return sophia_app_read_pixel(&session.app, file, window) || expect(file, SOPHIA_APP_READ, r);
}

#ifndef SOPHIA_APPLICATION_PULL
/* Accept exactly one complete packet and one close-on-exec descriptor.
 * Account for padding in CMSG_SPACE, which can fit more than one fd. */
int source(unsigned char bytes[72], uint64_t end)
{
    struct pollfd p = {session.image, POLLIN, 0};
    if (wait_until(&p, 1, end) != 1 || p.revents != POLLIN)
        return -1;
    union { struct cmsghdr align; unsigned char bytes[CMSG_SPACE(sizeof(int))]; } control;
    struct iovec iov = {bytes, 72};
    struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = control.bytes,
                         .msg_controllen = sizeof control.bytes};
    ssize_t n = recvmsg(p.fd, &msg, MSG_CMSG_CLOEXEC | MSG_DONTWAIT);
    if (n < 0)
        return -1;
    int fd = -1, valid = n == 72 && !(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC));
    for (struct cmsghdr *h = CMSG_FIRSTHDR(&msg); h; h = CMSG_NXTHDR(&msg, h)) {
        if (h->cmsg_level != SOL_SOCKET || h->cmsg_type != SCM_RIGHTS) {
            valid = 0;
            continue;
        }
        size_t count = (h->cmsg_len - CMSG_LEN(0)) / sizeof(int);
        for (size_t i = 0; i < count; ++i) {
            int next;
            memcpy(&next, CMSG_DATA(h) + i * sizeof next, sizeof next);
            if (fd >= 0) {
                close(next);
                valid = 0;
            } else {
                fd = next;
            }
        }
    }
    if (valid)
        return fd;
    if (fd >= 0)
        close(fd);
    return -1;
}

#endif

static int hello(struct sophia_app_result *ready)
{
    struct sophia_app_result r;
    unsigned char packet[40];
#ifdef SOPHIA_APPLICATION_PULL
    struct sophia_pull *producer = &session.producer;
    if (open_file(SOPHIA_APP_PIXEL_CHANNEL, 0) || pixel(SOPHIA_APP_PIXEL_CHANNEL, 0, &r) ||
        sophia_pull_hello(producer, &session.app, &r, packet))
        return -1;
#else
    struct sm_px_producer *producer = &session.producer;
    report("COLOUR opt_in version=2 risks=desktop_stall,loss_of_desktop_session");
    if (sophia_app_accept_stall_and_session_loss_v2(&session.app) ||
        open_file(SOPHIA_APP_PIXEL_CHANNEL, 0) || pixel(SOPHIA_APP_PIXEL_CHANNEL, 0, &r) ||
        sm_px_accept_stall_and_session_loss_v2(producer, r.data, r.bytes, packet))
        return -1;
    session.settings = r;
#endif
    char leaf[65] = {0};
    const struct sm_px_record *c = &producer->channel;
    memcpy(leaf, c->endpoint, c->value[PX_ENDPOINT_LENGTH]);
    deadline = now_ms() + c->value[PX_HELLO_TIMEOUT_MS];
    session.image = sophia_ns_image_channel(directory, &names, "roles/application", leaf);
#ifdef SOPHIA_APPLICATION_PULL
    if (session.image < 0 || sophia_pull_send(producer, session.image, packet))
        return -1;
#else
    if (session.image < 0 || send(session.image, packet, sizeof packet,
                                MSG_DONTWAIT | MSG_NOSIGNAL) != (ssize_t)sizeof packet)
        return -1;
#endif
    return pixel(SOPHIA_APP_PIXEL_CHANNEL, 0, ready) || !session.app.channel_ready;
}

static int read_retired(uint64_t w, unsigned cause)
{
    struct sophia_app_result answer;
    if (sophia_app_read(&session.app, 0) || expect(SOPHIA_APP_MAIN, SOPHIA_APP_READ, &answer) ||
        answer.record.kind != SOPHIA_APP_RETIRED || answer.record.window != w ||
        (cause && answer.record.cause != cause))
        return -1;
    report("COLOUR retired window=%" PRIu64 " cause=%u", w, answer.record.cause);
    return 0;
}

static int confirm_end(uint64_t w, unsigned cause)
{
    deadline = now_ms() + 5000;
    return read_retired(w, cause);
}

static int identify(uint64_t w)
{
    int rc = open_file(SOPHIA_APP_LABEL, w);
    if (rc)
        return rc;
    if (sophia_app_label(&session.app, w, "colour", "Colour C"))
        return -1;
    rc = expect(SOPHIA_APP_LABEL, SOPHIA_APP_WRITE, NULL);
    return rc ? rc : open_file(SOPHIA_APP_EVENTS, w);
}

static int create(int *ended)
{
    struct sophia_app_client *app = &session.app;
    struct sophia_app_result r;
    if (open_file(SOPHIA_APP_MAIN, 0) || sophia_app_create(app, 1, 540, 352) ||
        expect(SOPHIA_APP_MAIN, SOPHIA_APP_WRITE, NULL) || sophia_app_read(app, 0) ||
        expect(SOPHIA_APP_MAIN, SOPHIA_APP_READ, &r) || r.record.kind != SOPHIA_APP_CREATED)
        return -1;
    uint64_t w = r.record.window;
    int rc = identify(w);
    if (rc == WINDOW_MISSING || rc == SOPHIA_9P_ESTALE) {
        *ended = 1;
        return confirm_end(w, 0);
    }
    if (rc || sophia_app_read(app, w) || expect(SOPHIA_APP_EVENTS, SOPHIA_APP_READ, &r))
        return -1;
    const struct sophia_app_record *e = &r.record;
    if (e->kind == SOPHIA_APP_END) {
        report("COLOUR close serial=%" PRIu64 " reason=End cause=%u", e->serial, e->cause);
        *ended = 1;
        return confirm_end(w, e->cause);
    }
    if (e->kind != SOPHIA_APP_CONFIGURE)
        return -1;
    session.first = (struct sm_px_configure){w, e->serial, e->width, e->height, e->scale};
    report("COLOUR configure serial=%" PRIu64 " width=%u height=%u scale=%u",
           e->serial, e->width, e->height, e->scale);
    if (sophia_app_ack(app, w, e->serial))
        return -1;
    rc = expect(SOPHIA_APP_EVENTS, SOPHIA_APP_WRITE, NULL);
    if (rc != SOPHIA_9P_ESTALE)
        return rc;
    *ended = 1;
    return confirm_end(w, 0);
}

#ifndef SOPHIA_APPLICATION_PULL
static int retire_unallocated(uint64_t w, const char *reason)
{
    report("COLOUR close reason=%s", reason);
    deadline = now_ms() + 5000;
    if (sophia_app_retire(&session.app, w))
        return -1;
    /* Policy can close the window first. Either way app-v1 owes one Retired. */
    int rc = expect(SOPHIA_APP_MAIN, SOPHIA_APP_WRITE, NULL);
    if (rc && rc != SOPHIA_9P_ENOENT)
        return -1;
    return read_retired(w, 0);
}

/* A stale read on the first ring can precede End on the events file.
 * Only a matching Retired completes startup without a window. */
static int first_answer(uint64_t w, struct sophia_app_result *answer)
{
    if (sophia_app_read_pixel(&session.app, SOPHIA_APP_PIXEL_RING, w))
        return -1;
    int rc = expect(SOPHIA_APP_PIXEL_RING, SOPHIA_APP_READ, answer);
    if (rc != SOPHIA_9P_ESTALE)
        return rc;
    return confirm_end(w, 0) ? -1 : 1;
}

#else
static int pull_window(void)
{
    struct sophia_app_result discovery;
    struct pollfd p = {session.image, POLLIN, 0};
    uint64_t id = session.first.window;
    if (wait_until(&p, 1, deadline) != 1 || p.revents != POLLIN ||
        sophia_pull_receive(&session.producer, id) ||
        open_file(SOPHIA_APP_PULL, id) || pixel(SOPHIA_APP_PULL, id, &discovery) ||
        sophia_pull_bind(&session.producer, &discovery))
        return -1;
    report("COLOUR pull version=19 capacity=%zu", session.producer.capacity);
    return run_window(&session);
}
#endif

#ifndef SOPHIA_APPLICATION_PULL
static int ring(const struct sophia_app_result *ready)
{
    struct sm_px_producer *producer = &session.producer;
    uint64_t w = session.first.window;
    unsigned char request[96], record[72], mapped[56];
    struct sophia_app_result answer;
    struct sm_px_record event;
    session.ready = *ready;
    if (sm_px_request_growth(producer, ready->data, ready->bytes, session.first, 7, PREFERENCE, request))
        return retire_unallocated(w, "outside_grant");
    int opened = open_file(SOPHIA_APP_PIXEL_RING, w);
    if (!opened)
        opened = open_file(SOPHIA_APP_FRAMES, w);
    if (opened == WINDOW_MISSING || opened == SOPHIA_9P_ESTALE)
        return confirm_end(w, 0);
    if (opened)
        return -1;
    uint64_t start = now_ms();
    uint64_t stop = deadline;
    for (;;) {
        report("COLOUR request slots=%u capacity=%zu", producer->slots, producer->capacity);
        deadline = stop;
        if (sophia_app_write_pixel(&session.app, SOPHIA_APP_PIXEL_RING, w, request, sizeof request))
            return -1;
        int status = expect(SOPHIA_APP_PIXEL_RING, SOPHIA_APP_WRITE, NULL);
        if (status && status != SOPHIA_9P_ESTALE)
            return -1;
        deadline = now_ms() + producer->channel.value[PX_VALIDATION_TIMEOUT_MS] + RING_DELIVERY_MS;
        if (deadline > stop)
            deadline = stop;
        int rc = first_answer(w, &answer);
        if (rc)
            return rc < 0 ? -1 : 0;
        if (status || !sm_px_decode_version(PX_V2, PX_APP, PX_EVENT, answer.data, answer.bytes, &event))
            return -1;
        if (event.kind == PX_GRANTED)
            break;
        int retry = 0;
        if (sm_px_retry_exact(producer, answer.data, answer.bytes, 8, &retry, request))
            return -1;
        if (!retry)
            return retire_unallocated(w, "ring_refused");
    }
    int fd = source(record, deadline);
    if (fd < 0 || sm_px_bind_fd(producer, answer.data, answer.bytes, record, sizeof record, fd, mapped) ||
        sophia_app_write_pixel(&session.app, SOPHIA_APP_PIXEL_RING, w, mapped, sizeof mapped))
        return -1;
    int status = expect(SOPHIA_APP_PIXEL_RING, SOPHIA_APP_WRITE, NULL);
    if (status && status != SOPHIA_9P_ESTALE)
        return -1;
    int rc = first_answer(w, &answer);
    if (rc)
        return rc < 0 ? -1 : 0;
    struct sm_px_record reply;
    if (!sm_px_decode_version(PX_V2, PX_APP, PX_EVENT, answer.data, answer.bytes, &reply))
        return -1;
    if (reply.kind == PX_REFUSED) {
        const uint64_t *v = reply.value;
        const uint64_t *g = event.value;
        if (v[PX_CONNECTION] != g[PX_CONNECTION] || v[PX_CHANNEL] != g[PX_CHANNEL] ||
            v[PX_GRANT] != g[PX_GRANT] || v[PX_RING] != g[PX_RING] ||
            v[PX_RING_GENERATION] != g[PX_RING_GENERATION] ||
            v[PX_REQUEST_NUMBER] != g[PX_REQUEST_NUMBER] || v[PX_SEQUENCE] <= g[PX_SEQUENCE])
            return -1;
        return retire_unallocated(w, "ring_refused");
    }
    if (status || sm_px_ready(producer, answer.data, answer.bytes))
        return -1;
    report("COLOUR ring ready_ms=%" PRIu64 " capacity=%zu", now_ms() - start, producer->capacity);
    return run_window(&session);
}

#endif

int main(int argc, char **argv)
{
    int status = -1;
    const char *stage = "launch";
    struct sophia_app_result ready;
    if (argc == 2 && !strcmp(argv[1], "--native") && !login()) {
        deadline = now_ms() + 15000;
        stage = "Hello";
        if (!hello(&ready)) {
            stage = "Create";
            deadline = now_ms() + 15000;
            int ended = 0;
            if (!create(&ended)) {
#ifdef SOPHIA_APPLICATION_PULL
                stage = "pull or window";
                status = ended ? 0 : pull_window();
#else
                stage = "ring or window";
                status = ended ? 0 : ring(&ready);
#endif
            }
        }
    }
    if (status)
        report("COLOUR failed %s", stage);
#ifdef SOPHIA_APPLICATION_PULL
    sophia_pull_drop(&session.producer);
#else
    sm_px_drop(&session.spare);
    sm_px_drop(&session.producer);
#endif
    sophia_app_cancel(&session.app);
    if (relay.storage)
        sophia_9p_close(&relay);
    if (session.image >= 0)
        close(session.image);
    if (role_fd >= 0)
        close(role_fd);
    if (relay_fd >= 0)
        close(relay_fd);
    if (directory >= 0)
        close(directory);
    return status ? EXIT_FAILURE : EXIT_SUCCESS;
}
#else
int main(void)
{
    fputs("COLOUR unsupported host\n", stderr);
    return EXIT_FAILURE;
}
#endif
