/* Independent notification sender or presenter (t363) for a joined host run.
 * Starts like handoff_peer: fd 0 is the grant issuer and
 * SOPHIA_NS_DIRECTORY_ENV names the namespace directory. It issues one
 * `inspect` grant, authenticates role portal-client over the socket and
 * never offers a ring. argv[1] is sender or presenter. Everything is bounded
 * by 15 seconds from startup.
 * sender: posts notice 77 generation 1, urgency 2, summary "First", no body,
 * labels "Later" and "Show". After the full Rwrite it replaces it with
 * generation 2, summary "Ready", body "untrusted" and the same urgency and
 * labels. It then polls until Activated with index 2 for generation 2.
 * presenter: expects only the generation 2 publication, checks its values
 * and keeps polling until idle EAGAIN or local expiry removes it, so the
 * host can settle its simulated target first.
 * Optional SOPHIA_TEST_REPORTS names a fresh directory that orders two
 * joined peers. The presenter creates an empty `ready` once its open
 * succeeds and waits for `published` before its first poll. On its first
 * valid generation 2 display it publishes `target` (by rename) as three u64
 * little-endian words: the target ID for index 2, its grant and 2. The
 * sender waits for `ready` before its first publication and creates an empty
 * `published` after the generation 2 Rwrite. Without it nothing changes.
 * It logs no text or path. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_namespace.h"
#include "sophia_portal_notification.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define WAIT_MS 15000u
static struct sophia_9p_client role, relay;
static struct sophia_notify_sender sender;
static struct sophia_notify_presenter presenter;
static const char *mode = "?", *step = "provision";
static uint64_t deadline;
static int reports = -1;

static uint64_t now(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static void fail(int r)
{
    fprintf(stderr, "notification_peer mode=%s step=%s status=fail error=%d remote=%u\n", mode,
            step, r, sender.link.remote_error | presenter.link.remote_error);
    exit(1);
}
static void need(int ok)
{
    if (!ok)
        fail(SOPHIA_9P_INVALID);
}
static void wait_io(int fd, int write)
{
    struct pollfd p = {fd, (short)(POLLIN | (write ? POLLOUT : 0)), 0};
    if (poll(&p, 1, 20) < 0 && errno != EINTR)
        fail(SOPHIA_9P_IO);
}
static void sender_settle(int fd)
{
    const struct sophia_notify_result *res;
    int r;
    while (!sophia_notify_sender_ready(&sender) && !sophia_notify_sender_result(&sender, &res)) {
        if ((r = sophia_notify_sender_dispatch(&sender, 65536, now())))
            fail(r);
        if (!sophia_notify_sender_ready(&sender) && !sophia_notify_sender_result(&sender, &res))
            wait_io(fd, sophia_notify_sender_wants_write(&sender));
    }
}
static void presenter_settle(int fd)
{
    int r;
    while (!sophia_notify_presenter_ready(&presenter)) {
        if ((r = sophia_notify_presenter_dispatch(&presenter, 65536, now())))
            fail(r);
        if (!sophia_notify_presenter_ready(&presenter))
            wait_io(fd, sophia_notify_presenter_wants_write(&presenter));
    }
}
/* Report files, only with SOPHIA_TEST_REPORTS. */
static void report(const char *name, const void *bytes, size_t n)
{
    char temp[32];
    int f;
    if (reports < 0)
        return;
    /* Each peer writes its own temporary name, then renames it into place. */
    snprintf(temp, sizeof temp, ".%s.tmp", name);
    f = openat(reports, temp, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0644);
    need(f >= 0);
    need(!n || write(f, bytes, n) == (ssize_t)n);
    need(!close(f) && !renameat(reports, temp, reports, name));
}
static void await_report(const char *name)
{
    if (reports < 0)
        return;
    while (faccessat(reports, name, F_OK, 0)) {
        need(errno == ENOENT && now() < deadline);
        poll(NULL, 0, 10);
    }
}
static void report_target(const struct sophia_notify_notice *n, uint64_t grant)
{
    uint64_t words[3];
    uint8_t bytes[24];
    unsigned i, k;
    words[0] = sophia_notify_target_id(n, 2);
    words[1] = grant;
    words[2] = 2;
    for (i = 0; i < 3; i++)
        for (k = 0; k < 8; k++)
            bytes[8 * i + k] = (uint8_t)(words[i] >> (8 * k));
    report("target", bytes, sizeof bytes);
}
static struct sophia_notify_text text(const char *s)
{
    struct sophia_notify_text t = {(const uint8_t *)s, (uint16_t)strlen(s)};
    return t;
}
static int equal(struct sophia_notify_text t, const char *s)
{
    return t.length == strlen(s) && (!t.length || !memcmp(t.bytes, s, t.length));
}
static void send_notice(int fd, uint32_t root, uint64_t grant)
{
    const struct sophia_notify_result *res;
    struct sophia_notify_content c;
    int r;
    memset(&c, 0, sizeof c);
    c.urgency = SOPHIA_NOTIFY_NORMAL;
    c.label_count = 2;
    c.summary = text("First");
    c.body = text("");
    c.labels[0] = text("Later");
    c.labels[1] = text("Show");
    step = "open";
    if ((r = sophia_notify_sender_init(&sender, &role, root, grant, deadline, now())))
        fail(r);
    sender_settle(fd);
    step = "await ready";
    await_report("ready");
    step = "publish";
    if ((r = sophia_notify_publish(&sender, grant, 77, 1, &c, deadline, now())))
        fail(r);
    sender_settle(fd);
    step = "replace";
    c.summary = text("Ready");
    c.body = text("untrusted");
    if ((r = sophia_notify_publish(&sender, grant, 77, 2, &c, deadline, now())))
        fail(r);
    sender_settle(fd);
    report("published", NULL, 0);
    step = "result";
    while (!sophia_notify_sender_result(&sender, &res)) {
        if (sophia_notify_sender_idle(&sender))
            poll(NULL, 0, 20);
        if ((r = sophia_notify_sender_poll(&sender, deadline, now())))
            fail(r);
        sender_settle(fd);
    }
    need(res->outcome == SOPHIA_NOTIFY_ACTIVATED && res->index == 2 && res->grant == grant &&
         res->number == 77 && res->generation == 2);
    sophia_notify_sender_close(&sender);
}
static void present_notice(int fd, uint32_t root, uint64_t grant)
{
    const struct sophia_notify_notice *n;
    uint64_t ticket = 0;
    int r, seen = 0;
    step = "open";
    if ((r = sophia_notify_presenter_init(&presenter, &role, root, grant, deadline, now())))
        fail(r);
    presenter_settle(fd);
    report("ready", NULL, 0);
    step = "await published";
    await_report("published");
    step = "display";
    for (;;) {
        if (sophia_notify_presenter_idle(&presenter)) {
            /* Idle after the display means the host removed it. */
            if (seen)
                break;
            poll(NULL, 0, 20);
        }
        if ((r = sophia_notify_presenter_poll(&presenter, deadline, now())))
            fail(r);
        presenter_settle(fd);
        if (!sophia_notify_presenter_notice(&presenter, now(), &n)) {
            /* Expired locally, or removed by idle. */
            if (seen && !sophia_notify_presenter_idle(&presenter))
                break;
            continue;
        }
        /* Only the replacement, and only that ticket. */
        need(n->generation == 2 && n->urgency == SOPHIA_NOTIFY_NORMAL && n->label_count == 2 &&
             equal(n->summary, "Ready") && equal(n->body, "untrusted") &&
             equal(n->labels[0], "Later") && equal(n->labels[1], "Show") &&
             (!seen || n->ticket == ticket) && sophia_notify_target_id(n, 2) == 8 * n->ticket + 2);
        if (!seen)
            report_target(n, grant);
        ticket = n->ticket;
        seen = 1;
        poll(NULL, 0, 20);
    }
    sophia_notify_presenter_close(&presenter);
}
int main(int argc, char **argv)
{
    struct sophia_ns_discovery names;
    struct sophia_ns_result result;
    struct sophia_la_client auth;
    size_t n = sophia_9p_storage_bytes(65536, 2);
    void *a = malloc(n), *b = malloc(n);
    int root, directory, fd, r, send;
    if (argc != 2 || (strcmp(argv[1], "sender") && strcmp(argv[1], "presenter"))) {
        fprintf(stderr, "usage: notification_peer sender|presenter\n");
        return 2;
    }
    mode = argv[1];
    send = !strcmp(mode, "sender");
    deadline = now() + WAIT_MS;
    if (getenv("SOPHIA_TEST_REPORTS") && *getenv("SOPHIA_TEST_REPORTS")) {
        reports = open(getenv("SOPHIA_TEST_REPORTS"), O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        need(reports >= 0);
    }
    alarm(WAIT_MS / 1000 + 1);
    need(a && b);
    root = sophia_ns_open(getenv(SOPHIA_NS_DIRECTORY_ENV), &names);
    need(root >= 0);
    need(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_ISSUE, "inspect", 0, &result));
    directory = sophia_ns_open(result.directory, &names);
    need(directory >= 0);
    step = "connect";
    fd = sophia_ns_connect(directory, &names, "roles/portal");
    need(fd >= 0);
    need(!sophia_9p_init(&role, fd, 65536, 2, 8, a, n));
    need(!sophia_9p_init(&relay, result.relay, 65536, 2, 8, b, n));
    step = "authenticate";
    need(!sophia_la_init(&auth, &role, &relay, "namespace-client", "portal-client", now()));
    while (!sophia_la_ready(&auth)) {
        struct pollfd f[2] = {
            {fd, POLLIN | (sophia_9p_wants_write(&role) ? POLLOUT : 0), 0},
            {result.relay, POLLIN | (sophia_9p_wants_write(&relay) ? POLLOUT : 0), 0}};
        need(now() < deadline && poll(f, 2, 10) >= 0);
        if ((r = sophia_la_service(&auth, now(), 65536)))
            fail(r);
    }
    if (send)
        send_notice(fd, sophia_la_root(&auth), result.grant);
    else
        present_notice(fd, sophia_la_root(&auth), result.grant);
    sophia_9p_close(&role);
    close(fd);
    close(result.relay);
    close(directory);
    close(root);
    if (reports >= 0)
        close(reports);
    free(a);
    free(b);
    printf("notification_peer mode=%s status=pass\n", mode);
    return 0;
}
