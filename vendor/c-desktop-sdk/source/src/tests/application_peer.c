/* Explicit Linux launch fixture. No display, image transport or fallback. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_application_client.h"
#include <assert.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

static uint64_t now(void)
{
    struct timespec t;
    assert(!clock_gettime(CLOCK_MONOTONIC, &t));
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

static struct pollfd interest(struct sophia_9p_client *p)
{
    return (struct pollfd){p->fd, POLLIN | (sophia_9p_wants_write(p) ? POLLOUT : 0), 0};
}

static struct sophia_app_result wait_reply(struct sophia_app_client *app, enum sophia_app_op op,
                                           uint64_t deadline)
{
    struct sophia_app_result r;
    for (;;) {
        assert(now() < deadline);
        assert(!sophia_9p_service(app->wire, 65536));
        int status = sophia_app_next(app, &r);
        if (!status) {
            assert(r.op == op && r.file == SOPHIA_APP_MAIN);
            return r;
        }
        assert(status == SOPHIA_9P_AGAIN);
        struct pollfd p = interest(app->wire);
        assert(poll(&p, 1, 10) >= 0);
    }
}

int main(void)
{
    const char *directory = getenv(SOPHIA_NS_DIRECTORY_ENV);
    static struct sophia_ns_discovery names;
    static struct sophia_9p_client role, relay;
    static struct sophia_app_client app;
    static uint8_t a[17 * 4096], b[17 * 4096];
    struct sophia_la_client login;
    if (!directory || !*directory)
        return 2;
    assert(!fcntl(STDIN_FILENO, F_SETFD, FD_CLOEXEC));
    uint64_t deadline = now() + 10000;
    int dir = sophia_ns_open(directory, &names);
    assert(dir >= 0);
    int fd = sophia_app_connect(dir, &names);
    assert(fd >= 0);
    close(dir);
    assert(!sophia_9p_init(&role, fd, 4096, 8, 16, a, sizeof(a)));
    assert(!sophia_9p_init(&relay, STDIN_FILENO, 4096, 8, 16, b, sizeof(b)));
    assert(!sophia_app_login(&login, &role, &relay, now()));
    while (!sophia_la_ready(&login)) {
        struct pollfd p[] = {interest(&role), interest(&relay)};
        assert(now() < deadline && poll(p, 2, 10) >= 0);
        assert(!sophia_la_service(&login, now(), 65536));
    }
    assert(!sophia_app_init(&app, &role, sophia_la_root(&login)));
    assert(!sophia_app_open(&app, SOPHIA_APP_MAIN, 0));
    wait_reply(&app, SOPHIA_APP_OPEN, deadline);
    for (unsigned i = 1; i <= 2; ++i) {
        assert(!sophia_app_create(&app, i, 540, 352));
        wait_reply(&app, SOPHIA_APP_WRITE, deadline);
        assert(!sophia_app_read(&app, 0));
        struct sophia_app_result result = wait_reply(&app, SOPHIA_APP_READ, deadline);
        assert(result.record.kind == SOPHIA_APP_REFUSED && result.record.request == i &&
               result.record.cause == SOPHIA_APP_NO_PIXEL_PATH);
    }
    sophia_app_cancel(&app);
    sophia_9p_close(&relay);
    close(fd);
    puts("application: two Create requests refused with NoPixelPath");
    return 0;
}
