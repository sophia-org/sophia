/* Independent portal policy provider (t360) for a joined host run. Starts like
 * provision_peer: fd 0 is the grant issuer and SOPHIA_NS_DIRECTORY_ENV names
 * the namespace directory. It issues an `inspect` grant, authenticates role
 * portal-client over the socket and walks `policy-v1`. It expects three
 * clipboard questions from namespace 41 to 42 at source generation 7 with
 * 5 declared bytes under the provisioned grant generation (result.grant),
 * answers allow once, deny, allow once, then waits for a
 * fourth question and disconnects without answering it. It collects no
 * credentials and performs no other operation. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_launch_auth.h"
#include "sophia_namespace.h"
#include "sophia_portal_policy.h"
#include <errno.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static struct sophia_9p_client role, relay;
static struct sophia_policy policy;
static const char *step = "provision";
static uint64_t grant;

static uint64_t now(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}
static void fail(int r)
{
    fprintf(stderr, "policy_peer step=%s status=fail error=%d remote=%u errno=%d\n", step, r,
            policy.remote_error, errno);
    exit(1);
}
static void need(int ok)
{
    if (!ok)
        fail(SOPHIA_9P_INVALID);
}
static void wait_fd(int fd, struct sophia_9p_client *w, int ms)
{
    struct pollfd p = {fd, POLLIN, 0};
    if (sophia_9p_wants_write(w))
        p.events |= POLLOUT;
    if (poll(&p, 1, ms) < 0 && errno != EINTR)
        fail(SOPHIA_9P_IO);
}
/* Polls until a question arrives, scheduling idle polls on a 20 ms timer. */
static const struct sophia_policy_question *next(const char *name, uint64_t end)
{
    const struct sophia_policy_question *q;
    step = name;
    for (;;) {
        int r;
        if (sophia_policy_question(&policy, &q))
            return q;
        if (now() >= end)
            fail(SOPHIA_9P_IO);
        if (sophia_policy_idle(&policy))
            wait_fd(role.fd, &role, 20);
        if (sophia_policy_ready(&policy) && (r = sophia_policy_poll(&policy, now())))
            fail(r);
        if ((r = sophia_policy_dispatch(&policy, 65536, now())))
            fail(r);
        if (!sophia_policy_ready(&policy) && !sophia_policy_question(&policy, &q))
            wait_fd(role.fd, &role, 20);
    }
}
static void decide(const char *name, uint16_t decision, uint64_t end)
{
    const struct sophia_policy_question *q = next(name, end);
    /* The displayed identity, copied by value before answering. */
    uint64_t generation = q->generation, number = q->question;
    int r;
    need(q->operation == 1 && q->source == 41 && q->destination == 42 &&
         q->source_generation == 7 && q->declared_bytes == 5 && generation == grant);
    fprintf(stderr, "policy_peer question=%llu generation=%llu decision=%u\n",
            (unsigned long long)number, (unsigned long long)generation, decision);
    if ((r = sophia_policy_answer(&policy, decision, generation, number, now())))
        fail(r);
    /* Wait for the full acknowledgement before polling again. */
    while (!sophia_policy_ready(&policy)) {
        if ((r = sophia_policy_dispatch(&policy, 65536, now())))
            fail(r);
        if (now() >= end)
            fail(SOPHIA_9P_IO);
        if (!sophia_policy_ready(&policy))
            wait_fd(role.fd, &role, 20);
    }
}
int main(void)
{
    struct sophia_ns_discovery names;
    struct sophia_ns_result result;
    struct sophia_la_client auth;
    size_t n = sophia_9p_storage_bytes(65536, 2);
    void *a = malloc(n), *b = malloc(n);
    int root, directory, fd, r;
    uint64_t deadline, end;
    alarm(120);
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
    deadline = now() + 5000;
    while (!sophia_la_ready(&auth)) {
        struct pollfd f[2] = {
            {fd, POLLIN | (sophia_9p_wants_write(&role) ? POLLOUT : 0), 0},
            {result.relay, POLLIN | (sophia_9p_wants_write(&relay) ? POLLOUT : 0), 0}};
        need(now() < deadline && poll(f, 2, 10) >= 0);
        if ((r = sophia_la_service(&auth, now(), 65536)))
            fail(r);
    }
    step = "open";
    if ((r = sophia_policy_init(&policy, &role, sophia_la_root(&auth), grant, now())))
        fail(r);
    end = now() + 60000;
    while (!sophia_policy_ready(&policy)) {
        if ((r = sophia_policy_dispatch(&policy, 65536, now())))
            fail(r);
        if (now() >= end)
            fail(SOPHIA_9P_IO);
        if (!sophia_policy_ready(&policy))
            wait_fd(fd, &role, 20);
    }
    fprintf(stderr, "policy_peer status=open\n");
    decide("question-1", SOPHIA_POLICY_ALLOW_ONCE, end);
    decide("question-2", SOPHIA_POLICY_DENY, end);
    decide("question-3", SOPHIA_POLICY_ALLOW_ONCE, end);
    /* The fourth is checked, left unanswered, and withdrawn by disconnecting. */
    {
        const struct sophia_policy_question *q = next("question-4", end);
        need(q->operation == 1 && q->source == 41 && q->destination == 42 &&
             q->source_generation == 7 && q->declared_bytes == 5 && q->generation == grant);
        fprintf(stderr, "policy_peer question=%llu unanswered\n", (unsigned long long)q->question);
    }
    sophia_policy_close(&policy);
    sophia_9p_close(&role);
    close(fd);
    close(result.relay);
    close(directory);
    close(root);
    free(a);
    free(b);
    printf("policy_peer status=pass\n");
    return 0;
}
