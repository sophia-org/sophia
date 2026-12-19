/* Independent file and URI handoff client (t362) for a joined host run.
 * Starts like policy_peer: fd 0 is the grant issuer and
 * SOPHIA_NS_DIRECTORY_ENV names the namespace directory. It issues one
 * `inspect` grant, authenticates role portal-client over the socket and
 * never offers a ring. argv[1] is open, save, http, https, mailto or tel.
 * It expects transfer 17 at source generation 7 under the provisioned grant.
 * Files: the offer is application/octet-stream then text/plain, it chooses 2,
 * and open verifies exactly "opened" read from offset zero while save sends
 * "saved".
 * URIs: the offer is text/uri-list, it chooses 1 and verifies the fixed URI.
 * It logs no path, payload or descriptor number. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_namespace.h"
#include "sophia_portal_handoff.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static const char *const modes[] = {"open", "save", "http", "https", "mailto", "tel"};
static const char *const uris[] = {"http://example.test/a", "https://example.test/b",
                                   "mailto:user@example.test", "tel:+15550123"};
static struct sophia_9p_client role, relay;
static struct sophia_handoff handoff;
static const char *mode = "?", *step = "provision";

static uint64_t now(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static void fail(int r)
{
    fprintf(stderr, "handoff_peer mode=%s step=%s status=fail error=%d remote=%u\n", mode, step,
            r, handoff.remote_error);
    exit(1);
}
static void need(int ok)
{
    if (!ok)
        fail(SOPHIA_9P_INVALID);
}
static int reached(int want)
{
    const struct sophia_handoff_offer *o;
    const struct sophia_handoff_result *r;
    return want ? sophia_handoff_result(&handoff, &r) : sophia_handoff_offer(&handoff, &o);
}
/* Polls on request until the offer (want 0) or the result (want 1). Idle
 * polls wait 20 ms. The single deadline is the client's. */
static void until(const char *name, int want)
{
    step = name;
    while (!reached(want)) {
        struct pollfd p[2] = {{role.fd, POLLIN, 0}, {-1, 0, 0}};
        int r;
        if (sophia_handoff_idle(&handoff))
            poll(NULL, 0, 20);
        if (sophia_handoff_ready(&handoff) && (r = sophia_handoff_poll(&handoff, now())))
            fail(r);
        if ((r = sophia_handoff_dispatch(&handoff, 65536, now())))
            fail(r);
        if (reached(want) || sophia_handoff_ready(&handoff))
            continue;
        if (sophia_handoff_wants_write(&handoff))
            p[0].events |= POLLOUT;
        p[1].fd = sophia_handoff_side(&handoff, &p[1].events);
        if (poll(p, 2, 20) < 0 && errno != EINTR)
            fail(SOPHIA_9P_IO);
    }
}
static int type_is(const struct sophia_handoff_offer *o, unsigned i, const char *t)
{
    return o->lengths[i] == strlen(t) && !memcmp(o->types[i], t, strlen(t));
}
int main(int argc, char **argv)
{
    const struct sophia_handoff_offer *o;
    const struct sophia_handoff_result *res;
    struct sophia_ns_discovery names;
    uint64_t transfer, source;
    struct sophia_ns_result result;
    struct sophia_la_client auth;
    uint64_t start = now(), deadline = start + SOPHIA_HANDOFF_MAX_WAIT_MS, grant;
    size_t n = sophia_9p_storage_bytes(65536, 2);
    void *a = malloc(n), *b = malloc(n);
    int root, directory, fd, side = -1, r, file;
    uint16_t op = 0, i;
    for (i = 0; argc == 2 && i < 6; i++)
        if (!strcmp(argv[1], modes[i]))
            op = (uint16_t)(i + 1);
    if (!op) {
        fprintf(stderr, "usage: handoff_peer open|save|http|https|mailto|tel\n");
        return 2;
    }
    mode = argv[1];
    file = op <= SOPHIA_HANDOFF_SAVE;
    alarm(30);
    need(a && b);
    root = sophia_ns_open(getenv(SOPHIA_NS_DIRECTORY_ENV), &names);
    need(root >= 0);
    need(!sophia_ns_provision_borrowed(root, 0, SOPHIA_NS_ISSUE, "inspect", 0, &result));
    grant = result.grant;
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
    if (file) {
        /* Pair the descriptor channel before any file operation. No ring. */
        step = "pair";
        if ((r = sophia_handoff_channel(directory, &role, &side)))
            fail(r);
    }
    step = "open";
    if ((r = sophia_handoff_init(&handoff, &role, sophia_la_root(&auth), op, grant, side, deadline,
                                 now())))
        fail(r);
    until("offer", 0);
    need(sophia_handoff_offer(&handoff, &o));
    need(o->operation == op && o->generation == grant && o->transfer == 17 &&
         o->source_generation == 7);
    if (file)
        need(o->count == 2 && type_is(o, 0, "application/octet-stream") &&
             type_is(o, 1, "text/plain"));
    else
        need(o->count == 1 && type_is(o, 0, "text/uri-list"));
    step = "select";
    /* The displayed identity, copied by value before selecting. */
    transfer = o->transfer;
    source = o->source_generation;
    if (op == SOPHIA_HANDOFF_SAVE) {
        int saved;
        if ((r = sophia_handoff_seal("saved", 5, &saved)))
            fail(r);
        r = sophia_handoff_select(&handoff, op, grant, transfer, source, 2, saved, now());
        close(saved);
    } else {
        r = sophia_handoff_select(&handoff, op, grant, transfer, source, file ? 2 : 1, -1, now());
    }
    if (r)
        fail(r);
    until("receipt", 1);
    need(sophia_handoff_result(&handoff, &res));
    need(res->operation == op && res->index == (file ? 2 : 1) && res->generation == grant &&
         res->transfer == 17 && res->source_generation == 7);
    step = "verify";
    if (op == SOPHIA_HANDOFF_OPEN) {
        unsigned char bytes[8];
        int opened = sophia_handoff_take_file(&handoff);
        need(opened >= 0 && res->bytes == 6 && pread(opened, bytes, sizeof bytes, 0) == 6 &&
             !memcmp(bytes, "opened", 6));
        memset(bytes, 0, sizeof bytes);
        close(opened);
    } else if (op == SOPHIA_HANDOFF_SAVE) {
        need(res->bytes == 5);
    } else {
        const char *u = uris[op - SOPHIA_HANDOFF_HTTP];
        need(res->bytes == strlen(u) && !memcmp(res->uri, u, strlen(u)));
    }
    sophia_handoff_close(&handoff);
    sophia_9p_close(&role);
    close(fd);
    close(result.relay);
    close(directory);
    close(root);
    free(a);
    free(b);
    printf("handoff_peer mode=%s status=pass\n", mode);
    return 0;
}
