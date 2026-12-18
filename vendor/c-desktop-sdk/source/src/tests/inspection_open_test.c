/* Inspection and portal openers against a forked fake host. The full ring
 * switch needs a real Session; provision_peer covers it there. */
#define _GNU_SOURCE
#include "nine_p/ring.h"
#include "sophia_9p_local.h"
#include "sophia_namespace.h"
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#if SOPHIA_CONTROL_RING && defined(SO_PEERPIDFD)
#define RING 1
#else
#define RING 0
#endif

enum scenario { ABSENT, DISCOVERY_ENOENT, DENIED, DECLINE, MISMATCH, FILE_REFUSED, SILENT, NARROW };

static uint64_t now(void)
{
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

static int open_fds(void)
{
    DIR *d = opendir("/proc/self/fd");
    int n = 0;
    assert(d);
    while (readdir(d)) n++;
    closedir(d);
    return n;
}

static int full(int fd, unsigned char *b, size_t n)
{
    while (n) {
        ssize_t r = read(fd, b, n);
        if (r <= 0) return -1;
        b += r;
        n -= (size_t)r;
    }
    return 0;
}

static void reply(int fd, uint8_t type, const unsigned char *tag, const void *body, size_t n)
{
    unsigned char m[64] = {0};
    uint32_t size = (uint32_t)(7 + n);
    memcpy(m, &size, 4);
    m[4] = type;
    memcpy(m + 5, tag, 2);
    if (n) memcpy(m + 7, body, n);
    assert(write(fd, m, size) == (ssize_t)size);
}

static void error(int fd, const unsigned char *tag, uint32_t code)
{
    reply(fd, 7, tag, &code, 4);
}

/* Answers one request at a time and logs what it saw, one line each. */
static void host(int fd, int log, enum scenario s)
{
    unsigned char m[8192], zero[17] = {0}, walk[15] = {1, 0};
    for (;;) {
        uint32_t size;
        char line[96];
        if (full(fd, m, 4)) break;
        memcpy(&size, m, 4);
        if (size < 7 || size > sizeof m || full(fd, m + 4, size - 4)) break;
        if (m[4] == 110 && size >= 19) {
            uint16_t n;
            memcpy(&n, m + 17, 2);
            snprintf(line, sizeof line, "walk %.*s\n", (int)n, (const char *)m + 19);
        } else snprintf(line, sizeof line, "type %u\n", m[4]);
        assert(write(log, line, strlen(line)) == (ssize_t)strlen(line));
        if (s == SILENT && m[4] != 104) continue; /* Silent after attach. */
        switch (m[4]) {
        case 104: reply(fd, 105, m + 5, zero, 13); break;
        case 110:
            if (s == FILE_REFUSED || (s == DENIED && strstr(line, "transport-ring-v1")))
                error(fd, m + 5, EACCES);
            else if (strstr(line, "transport-ring-v1") && s == DISCOVERY_ENOENT)
                error(fd, m + 5, ENOENT);
            else reply(fd, 111, m + 5, walk, sizeof walk);
            break;
        case 12: reply(fd, 13, m + 5, zero, 17); break;
        case 116: error(fd, m + 5, EAGAIN); break;
        case 120: reply(fd, 121, m + 5, NULL, 0); break;
        default: error(fd, m + 5, EOPNOTSUPP);
        }
    }
}

static int listener(const char *directory)
{
    struct sockaddr_un a = {0};
    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    a.sun_family = AF_UNIX;
    assert(fd >= 0);
    assert((size_t)snprintf(a.sun_path, sizeof a.sun_path, "%s/transport", directory) <
           sizeof a.sun_path);
    assert(!bind(fd, (struct sockaddr *)&a, sizeof a) && !listen(fd, 4));
    return fd;
}

/* Attach so root is the stream's only fid, as launch authentication leaves it. */
static uint32_t attach(struct sophia_9p_client *c, int portal)
{
    struct sophia_9p_handle h;
    struct sophia_9p_reply r;
    uint32_t root;
    uint64_t end = now() + 2000;
    c->phase = 2; /* Ordinary version negotiation is outside this fixture. */
    assert(!sophia_9p_attach(c, "namespace-client", portal ? "portal-client" : "inspection", &h, &root));
    for (;;) {
        struct pollfd f = {c->fd, POLLIN | POLLOUT, 0};
        assert(now() < end && poll(&f, 1, 10) >= 0);
        assert(sophia_9p_service(c, 65536) >= 0);
        if (!sophia_9p_peek(c, &r)) break;
    }
    assert(r.type == 105 && !sophia_9p_consume(c, r.handle));
    return root;
}

struct run {
    int rc, error, active, wired, side, connected;
    uint32_t snapshot;
    uint64_t took;
    char seen[512];
};

static struct run scenario(enum scenario s, int portal)
{
    struct run out;
    struct sophia_9p_client c;
    struct sophia_9p_local local;
    unsigned char storage[3 * 4096];
    char directory[] = "/tmp/inspection-open-XXXXXX", path[64];
    int stream[2], log[2], ready[2], fds = open_fds(), directory_fd, listen_fd = -1;
    uint32_t root;
    uint64_t start;
    pid_t child;
    ssize_t n;
    char go;
    memset(&out, 0, sizeof out);
    memset(&local, 0, sizeof local);
    assert(mkdtemp(directory));
    /* The listener's owner is the side channel's peer. The parent owns it
     * except when the peers must differ. */
    if (s != ABSENT && s != MISMATCH) listen_fd = listener(directory);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, stream) && !pipe(log) && !pipe(ready));
    child = fork();
    assert(child >= 0);
    if (!child) {
        int mine = -1;
        close(stream[0]);
        close(log[0]);
        close(ready[0]);
        if (s == MISMATCH) mine = listener(directory);
        assert(write(ready[1], "G", 1) == 1);
        host(stream[1], log[1], s);
        if (mine >= 0) close(mine);
        _exit(0);
    }
    close(stream[1]);
    close(log[1]);
    close(ready[1]);
    assert(read(ready[0], &go, 1) == 1);
    close(ready[0]);
    /* Room for root and snapshot only leaves no fid for discovery. */
    assert(!sophia_9p_init(&c, stream[0], 4096, 1, s == NARROW ? 2 : 4, storage,
                           sizeof storage));
    root = attach(&c, portal);
    directory_fd = open(directory, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(directory_fd >= 0);
    start = now();
    out.rc = portal ? sophia_ns_portal_open(directory_fd, &c, root, &local, &out.snapshot)
                    : sophia_ns_inspection_open(directory_fd, &c, root, &local, &out.snapshot);
    out.error = errno;
    out.took = now() - start;
    out.active = sophia_9p_local_active(&local);
    out.wired = local.wire != NULL;
    out.side = local.wire ? local.side : -1;
    if (local.wire) sophia_9p_local_end(&local);
    else sophia_9p_close(&c);
    close(stream[0]);
    n = read(log[0], out.seen, sizeof out.seen - 1);
    while (n > 0 && (size_t)n < sizeof out.seen - 1) {
        ssize_t more = read(log[0], out.seen + n, sizeof out.seen - 1 - (size_t)n);
        if (more <= 0) break;
        n += more;
    }
    close(log[0]);
    assert(waitpid(child, NULL, 0) == child);
    if (listen_fd >= 0) {
        int accepted = accept4(listen_fd, NULL, NULL, SOCK_CLOEXEC);
        out.connected = accepted >= 0;
        if (accepted >= 0) close(accepted);
        close(listen_fd);
    }
    close(directory_fd);
    snprintf(path, sizeof path, "%s/transport", directory);
    unlink(path);
    assert(!rmdir(directory));
    /* Every descriptor the opener took, including the side channel, is gone. */
    assert(open_fds() == fds);
    return out;
}

static void refusals(void)
{
    struct sophia_9p_client c;
    struct sophia_9p_local local;
    struct sophia_9p_handle h;
    unsigned char storage[3 * 4096];
    uint32_t snapshot = 7, root;
    int stream[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, stream));
    assert(!sophia_9p_init(&c, stream[0], 4096, 1, 4, storage, sizeof storage));
    memset(&local, 0, sizeof local);
    /* Not attached: root is not the only fid. */
    assert(sophia_ns_inspection_open(0, &c, 1, &local, &snapshot) == SOPHIA_9P_ARGUMENT);
    assert(snapshot == SOPHIA_9P_NOFID);
    c.phase = 2;
    assert(!sophia_9p_attach(&c, "u", "a", &h, &root));
    /* A queued request is not quiescent, and nothing is sent or opened. */
    assert(sophia_ns_inspection_open(0, &c, root, &local, &snapshot) == SOPHIA_9P_ARGUMENT);
    assert(!local.wire && sophia_9p_wants_write(&c));
    assert(sophia_ns_inspection_open(-1, &c, root, &local, &snapshot) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ns_inspection_open(0, NULL, root, &local, &snapshot) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ns_inspection_open(0, &c, root, NULL, &snapshot) == SOPHIA_9P_ARGUMENT);
    assert(sophia_ns_inspection_open(0, &c, root, &local, NULL) == SOPHIA_9P_ARGUMENT);
    local.phase = 1;
    assert(sophia_ns_inspection_open(0, &c, root, &local, &snapshot) == SOPHIA_9P_ARGUMENT);
    sophia_9p_close(&c);
    close(stream[0]);
    close(stream[1]);
}

static void check_opener(int portal)
{
    struct run r;
    const char *walk = portal ? "walk api\n" : "walk snapshot\n";

    /* No endpoint: the socket is kept and discovery is never attempted. */
    r = scenario(ABSENT, portal);
    assert(!r.rc && r.snapshot != SOPHIA_9P_NOFID && !r.active && !r.wired);
    assert(strstr(r.seen, walk) && !strstr(r.seen, "transport-ring-v1"));

    /* A refused file fails before any switch begins. */
    r = scenario(FILE_REFUSED, portal);
    assert(r.rc == SOPHIA_9P_INVALID && r.error == EACCES && r.snapshot == SOPHIA_9P_NOFID);
    assert(!r.wired && !strstr(r.seen, "transport-ring-v1"));

    /* A silent host meets the three-second bound. */
    r = scenario(SILENT, portal);
    assert(r.rc == SOPHIA_9P_INVALID && r.error == ETIMEDOUT && !r.wired);
    assert(r.took >= 2900 && r.took < 3500);
#if RING
    /* The host withholds discovery: the switch ends on the socket. */
    r = scenario(DISCOVERY_ENOENT, portal);
    assert(r.connected);
    assert(!r.rc && r.snapshot != SOPHIA_9P_NOFID && !r.active && r.wired && r.side < 0);
    {
        const char *a = strstr(r.seen, walk);
        const char *b = strstr(r.seen, "walk transport-ring-v1");
        assert(a && b && a < b); /* Snapshot round trips precede discovery. */
    }

    /* A permission error at discovery must never select the socket. */
    r = scenario(DENIED, portal);
    assert(r.rc == SOPHIA_9P_INVALID && r.snapshot == SOPHIA_9P_NOFID && !r.wired);
    assert(strstr(r.seen, "walk transport-ring-v1"));

    /* A clean Prepare refusal declines and clunks, keeping the socket. */
    r = scenario(DECLINE, portal);
    assert(!r.rc && r.snapshot != SOPHIA_9P_NOFID && !r.active && r.wired && r.side < 0);
    assert(strstr(r.seen, "walk transport-ring-v1") && strstr(r.seen, "type 116") &&
           strstr(r.seen, "type 120"));

    /* A side channel served by another process stays terminal, before discovery. */
    r = scenario(MISMATCH, portal);
    assert(r.rc == SOPHIA_9P_INVALID && r.snapshot == SOPHIA_9P_NOFID && !r.wired);
    assert(strstr(r.seen, walk) && !strstr(r.seen, "transport-ring-v1"));
    /* Endpoint present but no third fid: no side channel, no discovery. */
    r = scenario(NARROW, portal);
    assert(!r.rc && r.snapshot != SOPHIA_9P_NOFID && !r.active && !r.wired && !r.connected);
    assert(strstr(r.seen, walk) && !strstr(r.seen, "transport-ring-v1"));
#endif
}

int main(void)
{
    signal(SIGPIPE, SIG_IGN);
    refusals();
    check_opener(0);
    check_opener(1);
    fprintf(stderr, "inspection and portal openers: %d scenarios each passed\n", RING ? 8 : 3);
    return 0;
}
