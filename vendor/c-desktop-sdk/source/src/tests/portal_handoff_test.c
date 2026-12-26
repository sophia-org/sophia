#define _GNU_SOURCE
#include "sophia_namespace.h"
#include "sophia_portal_handoff.h"
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

enum { OPEN = 1, SAVE, HTTP, HTTPS, MAILTO, TEL };
enum {
    F_NONE,
    F_EMPTY,
    F_MISSING,
    F_OFFER_35,
    F_RECEIPT_35,
    F_IOUNIT,
    F_BAD_TYPE,
    F_DUP_TYPE,
    F_WRONG_OP,
    F_WRONG_GRANT,
    F_OFFER_TAIL,
    F_REFUSED,
    F_SHORT_ACK,
    F_STALE,
    F_INDEX,
    F_COUNT,
    F_OVERSIZE,
    F_CANCEL,
    F_EXPIRE_OFFER,
    F_EXPIRE_FD,
    F_CLOCK,
    F_UNSEALED,
    F_FD_MISMATCH,
    F_TWO_FDS,
    F_NO_FD,
    F_SHORT_PACKET,
    F_REPLAY_FD,
    F_EARLY_FD,
    F_FD_LATE,
    F_PEER,
    F_NO_CHANNEL,
    F_URI_SCHEME,
    F_URI_BACKSLASH,
    F_URI_AUTHORITY,
    F_URI_OFFER,
    F_URI_TAIL,
    FAULTS
};
static const char *const uris[] = {"http://example.test/a", "https://example.test/b",
                                   "mailto:user@example.test", "tel:+15550123"};
#define GRANT 9u
#define TRANSFER 17u
#define SOURCE 7u
#define START 900u
#define DEADLINE (START + 10000u)
/* The displayed offer identity, by value. */
#define ID (uint16_t)mode, GRANT, TRANSFER, SOURCE

static void put(unsigned char *p, uint64_t v, unsigned n)
{
    unsigned i;
    for (i = 0; i < n; i++)
        p[i] = (unsigned char)(v >> (8 * i));
}
static uint64_t get(const unsigned char *p, unsigned n)
{
    uint64_t v = 0;
    while (n--)
        v = v << 8 | p[n];
    return v;
}
/* Independent writer for the 32-byte header. */
static void header(unsigned char *b, const char *magic, unsigned op, unsigned index,
                   uint64_t grant, uint64_t transfer, uint64_t source)
{
    memcpy(b, magic, 4);
    put(b + 4, op, 2);
    put(b + 6, index, 2);
    put(b + 8, grant, 8);
    put(b + 16, transfer, 8);
    put(b + 24, source, 8);
}
static int file_mode(int mode)
{
    return mode == OPEN || mode == SAVE;
}
static const char *payload(int mode, int fault)
{
    if (fault == F_EMPTY)
        return "";
    return mode == OPEN ? "opened" : "saved";
}
static unsigned chosen(int mode)
{
    return file_mode(mode) ? 2 : 1;
}
static int open_fds(void)
{
    DIR *d = opendir("/proc/self/fd");
    struct dirent *e;
    int n = 0;
    assert(d);
    while ((e = readdir(d)))
        n += e->d_name[0] != '.';
    closedir(d);
    return n;
}

/* ---- scripted owner ---- */
static int exact(int fd, void *p, size_t n)
{
    size_t used = 0;
    while (used < n) {
        ssize_t r = read(fd, (unsigned char *)p + used, n - used);
        if (r < 0 && errno == EINTR)
            continue;
        if (r <= 0)
            return 0;
        used += (size_t)r;
    }
    return 1;
}
/* Set only for the reply after an early descriptor: the client may refuse the
 * descriptor and close first. */
static int client_may_leave;
static void reply(int fd, unsigned type, unsigned tag, const void *p, size_t n)
{
    static unsigned char b[8192];
    ssize_t sent;
    assert(n + 7 <= sizeof b);
    put(b, n + 7, 4);
    b[4] = (unsigned char)type;
    put(b + 5, tag, 2);
    memcpy(b + 7, p, n);
    sent = send(fd, b, n + 7, MSG_NOSIGNAL);
    assert(sent == (ssize_t)(n + 7) || (client_may_leave && sent < 0 && errno == EPIPE));
}
static void error(int fd, unsigned tag, unsigned code)
{
    unsigned char r[4];
    put(r, code, 4);
    reply(fd, 7, tag, r, 4);
}
static void send_packet(int side, const unsigned char *p, size_t n, const int *fds, int count)
{
    union {
        struct cmsghdr align;
        char bytes[CMSG_SPACE(2 * sizeof(int))];
    } control;
    struct iovec io = {(void *)p, n};
    struct msghdr m;
    memset(&m, 0, sizeof m);
    memset(&control, 0, sizeof control);
    m.msg_iov = &io;
    m.msg_iovlen = 1;
    if (count) {
        struct cmsghdr *h;
        m.msg_control = control.bytes;
        m.msg_controllen = CMSG_SPACE((size_t)count * sizeof(int));
        h = CMSG_FIRSTHDR(&m);
        h->cmsg_level = SOL_SOCKET;
        h->cmsg_type = SCM_RIGHTS;
        h->cmsg_len = CMSG_LEN((size_t)count * sizeof(int));
        memcpy(CMSG_DATA(h), fds, (size_t)count * sizeof(int));
    }
    /* A client that already refused the exchange may have closed its end. */
    if (sendmsg(side, &m, MSG_NOSIGNAL) != (ssize_t)n)
        assert(errno == EPIPE || errno == ECONNRESET);
}
static int memfd(const char *bytes, unsigned seals)
{
    int fd = memfd_create("owner", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    size_t n = strlen(bytes);
    assert(fd >= 0 && write(fd, bytes, n) == (ssize_t)n && !fcntl(fd, F_ADD_SEALS, seals));
    return fd;
}
/* The open descriptor packet, shaped by the fault. */
static void send_open(int side, int fault)
{
    const char *bytes = payload(OPEN, fault);
    unsigned char p[40];
    int fds[2], count = 1;
    unsigned seals = F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
    if (fault == F_UNSEALED)
        seals &= ~(unsigned)F_SEAL_WRITE;
    header(p, "SHF1", OPEN, 2, GRANT, fault == F_FD_MISMATCH ? TRANSFER + 1 : TRANSFER, SOURCE);
    put(p + 32, strlen(bytes), 8);
    fds[0] = memfd(bytes, seals);
    fds[1] = memfd(bytes, seals);
    if (fault == F_NO_FD)
        count = 0;
    if (fault == F_TWO_FDS)
        count = 2;
    send_packet(side, p, fault == F_SHORT_PACKET ? 39 : 40, fds, count);
    if (fault == F_REPLAY_FD)
        send_packet(side, p, 40, fds + 1, 1);
    close(fds[0]);
    close(fds[1]);
}
/* Session's pairing: the side's peer address is the stream's peer address. */
static void check_pairing(int stream, int side)
{
    struct sockaddr_un a, b;
    socklen_t la = sizeof a, lb = sizeof b;
    int type;
    socklen_t size = sizeof type;
    assert(!getpeername(stream, (struct sockaddr *)&a, &la) &&
           !getpeername(side, (struct sockaddr *)&b, &lb));
    assert(la == lb && la == offsetof(struct sockaddr_un, sun_path) + 33 && !a.sun_path[0] &&
           !memcmp(a.sun_path, b.sun_path, 33));
    assert(!getsockopt(side, SOL_SOCKET, SO_TYPE, &type, &size) && type == SOCK_SEQPACKET);
}
static void owner(int listen9, int listen_side, int mode, int fault)
{
    unsigned char b[8192], r[4200];
    unsigned reads = 0, writes = 0;
    int fd = accept4(listen9, NULL, NULL, SOCK_CLOEXEC), side = -1;
    assert(fd >= 0);
    while (exact(fd, b, 7)) {
        size_t n = (size_t)get(b, 4) - 7, k;
        unsigned type = b[4], tag = (unsigned)get(b + 5, 2), index = chosen(mode);
        const char *bytes = payload(mode, fault);
        assert(n <= sizeof b - 7 && exact(fd, b + 7, n));
        memset(r, 0, 64);
        switch (type) {
        case 100:
            assert(get(b + 7, 4) == 8192);
            reply(fd, 101, tag, b + 7, n);
            break;
        case 104:
            reply(fd, 105, tag, r, 13);
            break;
        case 110:
            assert(get(b + 15, 2) == 1 && get(b + 17, 2) == 10 &&
                   !memcmp(b + 19, "handoff-v1", 10));
            if (file_mode(mode) && listen_side >= 0) {
                side = accept4(listen_side, NULL, NULL, SOCK_CLOEXEC);
                assert(side >= 0);
                check_pairing(fd, side);
            }
            if (fault == F_MISSING) {
                error(fd, tag, 2);
                break;
            }
            r[0] = 1;
            reply(fd, 111, tag, r, 15);
            break;
        case 12:
            assert(get(b + 11, 4) == 2);
            if (fault == F_EARLY_FD) {
                client_may_leave = 1;
                send_open(side, fault);
            }
            put(r + 13, fault == F_IOUNIT ? 4127 : 4128, 4);
            reply(fd, 13, tag, r, 17);
            client_may_leave = 0;
            break;
        case 116:
            /* One read at a time, offset zero, count 4128. */
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == 4128);
            reads++;
            if (reads == 1 || reads == 3) {
                int refuse = reads == 1 ? fault == F_OFFER_35 : fault == F_RECEIPT_35;
                error(fd, tag, refuse ? 35 : 11);
                break;
            }
            assert(reads == 2 || (reads == 4 && writes == 1));
            if (reads == 2) {
                static const char *const files[] = {"application/octet-stream", "text/plain"};
                const char *types[2];
                unsigned count = file_mode(mode) ? 2 : 1, i;
                types[0] = file_mode(mode) ? files[0] : "text/uri-list";
                types[1] = files[1];
                if (fault == F_BAD_TYPE)
                    types[count - 1] = "text//plain";
                if (fault == F_DUP_TYPE)
                    types[1] = types[0], count = 2;
                if (fault == F_URI_OFFER)
                    types[0] = "text/plain";
                header(r + 4, "SHO1", fault == F_WRONG_OP ? (unsigned)(mode % 6 + 1) : (unsigned)mode,
                       count, fault == F_WRONG_GRANT ? GRANT + 1 : GRANT, TRANSFER, SOURCE);
                k = 32;
                for (i = 0; i < count; i++) {
                    size_t len = strlen(types[i]);
                    r[4 + k++] = (unsigned char)len;
                    memcpy(r + 4 + k, types[i], len);
                    k += len;
                }
                if (fault == F_OFFER_TAIL)
                    r[4 + k++] = 0;
            } else {
                uint64_t count = file_mode(mode) ? strlen(bytes) : strlen(uris[mode - HTTP]);
                header(r + 4, "SHR1", mode, fault == F_INDEX ? index + 1 : index, GRANT,
                       fault == F_STALE ? TRANSFER + 1 : TRANSFER, SOURCE);
                if (fault == F_COUNT)
                    count += mode == SAVE ? (uint64_t)-1 : 1;
                if (fault == F_OVERSIZE)
                    count = 65537;
                put(r + 4 + 32, count, 8);
                k = 40;
                if (!file_mode(mode)) {
                    const char *u = uris[mode - HTTP];
                    if (fault == F_URI_SCHEME)
                        u = mode == HTTPS ? "http://example.test/b" : "https://example.test/a";
                    if (fault == F_URI_BACKSLASH)
                        u = mode == HTTP ? "http://example.test\\a" : "tel:+1555\\0123";
                    if (fault == F_URI_AUTHORITY)
                        u = "http:///a";
                    memcpy(r + 4 + k, u, strlen(u));
                    k += strlen(u);
                    if (fault == F_URI_TAIL)
                        r[4 + k++] = 'x';
                }
            }
            put(r, k, 4);
            reply(fd, 117, tag, r, k + 4);
            if (reads == 4 && mode == OPEN && fault == F_FD_LATE)
                send_open(side, fault);
            break;
        case 118: {
            unsigned char want[40], packet[48];
            uint64_t length = mode == SAVE ? strlen(bytes) : 0;
            assert(get(b + 11, 8) == 0 && get(b + 19, 4) == 40 && n == 16 + 40 && !writes++);
            if (fault == F_CANCEL)
                index = 0, length = 0;
            header(want, "SHS1", mode, index, GRANT, TRANSFER, SOURCE);
            put(want + 32, length, 8);
            assert(!memcmp(b + 23, want, 40));
            if (mode == SAVE && index) {
                /* The descriptor came first, sealed, with exactly the bytes. */
                union {
                    struct cmsghdr align;
                    char bytes[64];
                } control;
                struct iovec io = {packet, sizeof packet};
                struct msghdr m;
                struct stat st;
                char got[8];
                int received;
                memset(&m, 0, sizeof m);
                m.msg_iov = &io;
                m.msg_iovlen = 1;
                m.msg_control = control.bytes;
                m.msg_controllen = sizeof control.bytes;
                assert(recvmsg(side, &m, MSG_CMSG_CLOEXEC | MSG_DONTWAIT) == 40);
                memcpy(want, "SHF1", 4);
                assert(!memcmp(packet, want, 40));
                assert(CMSG_FIRSTHDR(&m) && CMSG_FIRSTHDR(&m)->cmsg_type == SCM_RIGHTS);
                memcpy(&received, CMSG_DATA(CMSG_FIRSTHDR(&m)), sizeof received);
                assert((fcntl(received, F_GET_SEALS) & 15) == 15 && !fstat(received, &st) &&
                       (size_t)st.st_size == strlen(bytes) &&
                       pread(received, got, sizeof got, 0) == (ssize_t)strlen(bytes) &&
                       !memcmp(got, bytes, strlen(bytes)));
                close(received);
            }
            if (side >= 0 && (!index || mode != SAVE)) {
                /* A cancel or an open never sends a descriptor. */
                errno = 0;
                assert(recv(side, packet, sizeof packet, MSG_DONTWAIT) < 0 && errno == EAGAIN);
            }
            if (fault == F_REFUSED) {
                error(fd, tag, 13);
                break;
            }
            put(r, fault == F_SHORT_ACK ? 39 : 40, 4);
            reply(fd, 119, tag, r, 4);
            if (mode == OPEN && index && fault != F_FD_LATE && fault != F_EXPIRE_FD &&
                fault != F_EARLY_FD)
                send_open(side, fault);
            break;
        }
        default:
            assert(0);
        }
    }
    /* Expiry and cancellation never reach a write; others write once. */
    assert(writes <= 1);
    if (fault == F_EXPIRE_OFFER || fault == F_CLOCK)
        assert(!writes);
    if (side >= 0)
        close(side);
    close(fd);
    _exit(0);
}

/* ---- client side ---- */
static int listener(const char *dir, const char *name, int type)
{
    struct sockaddr_un a;
    int s = socket(AF_UNIX, type | SOCK_CLOEXEC, 0);
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    assert(s >= 0 && (size_t)snprintf(a.sun_path, sizeof a.sun_path, "%s/%s", dir, name) <
                         sizeof a.sun_path);
    assert(!bind(s, (struct sockaddr *)&a, sizeof a) && !listen(s, 4));
    return s;
}
static int connect_stream(const char *dir)
{
    struct sophia_ns_discovery unused;
    struct sockaddr_un a;
    int s = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    (void)unused;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    snprintf(a.sun_path, sizeof a.sun_path, "%s/ninep", dir);
    assert(s >= 0 && !connect(s, (struct sockaddr *)&a, sizeof a));
    return s;
}
static void wait_reply(struct sophia_9p_client *w, unsigned type)
{
    struct sophia_9p_reply r;
    do
        assert(sophia_9p_service(w, 65536) >= 0);
    while (sophia_9p_peek(w, &r) == SOPHIA_9P_AGAIN);
    assert(r.type == type && !sophia_9p_consume(w, r.handle));
}
/* Drives until ready, an offer, a result, cancellation or an error. 1 means
 * the limit passed with nothing to report. */
static int settle(struct sophia_handoff *h, struct sophia_9p_client *w, uint64_t now, int limit)
{
    const struct sophia_handoff_offer *o;
    const struct sophia_handoff_result *r;
    while (!sophia_handoff_ready(h) && !sophia_handoff_offer(h, &o) &&
           !sophia_handoff_result(h, &r) && !sophia_handoff_cancelled(h)) {
        struct pollfd p[2] = {{w->fd, POLLIN, 0}, {-1, 0, 0}};
        int rc = sophia_handoff_dispatch(h, 65536, now);
        if (rc)
            return rc;
        if (!limit--)
            return 1;
        if (sophia_handoff_wants_write(h))
            p[0].events |= POLLOUT;
        p[1].fd = sophia_handoff_side(h, &p[1].events);
        poll(p, 2, 5);
    }
    return 0;
}
static int big_sealed(void)
{
    int fd = memfd_create("big", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    assert(fd >= 0 && !ftruncate(fd, 65537) &&
           !fcntl(fd, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL));
    return fd;
}
static int closed(int fd)
{
    return fcntl(fd, F_GETFD) < 0 && errno == EBADF;
}
static int exchange(struct sophia_handoff *h, struct sophia_9p_client *w, int mode, int fault)
{
    const struct sophia_handoff_offer *o;
    const struct sophia_handoff_result *res;
    int rc, fd = -1;
    if ((rc = settle(h, w, START, 400)))
        return rc;
    assert(sophia_handoff_ready(h) && !sophia_handoff_idle(h));
    assert(sophia_handoff_select(h, ID, 1, -1, START) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_handoff_poll(h, 1000) && sophia_handoff_poll(h, 1000) == SOPHIA_9P_ARGUMENT);
    if ((rc = settle(h, w, 1000, 400)))
        return rc;
    assert(sophia_handoff_idle(h));
    assert(!sophia_handoff_poll(h, 1000));
    if ((rc = settle(h, w, 1000, 400)))
        return rc;
    assert(sophia_handoff_offer(h, &o));
    assert(o->operation == mode && o->generation == GRANT && o->transfer == TRANSFER &&
           o->source_generation == SOURCE && o->count == (file_mode(mode) ? 2 : 1));
    if (file_mode(mode))
        assert(o->lengths[0] == 24 && !memcmp(o->types[0], "application/octet-stream", 24) &&
               o->lengths[1] == 10 && !memcmp(o->types[1], "text/plain", 10));
    else
        assert(o->lengths[0] == 13 && !memcmp(o->types[0], "text/uri-list", 13));
    /* Local refusals keep the offer. */
    assert(sophia_handoff_select(h, ID, 0, -1, 1100) == SOPHIA_9P_ARGUMENT);
    assert(sophia_handoff_select(h, ID, o->count + 1, -1, 1100) == SOPHIA_9P_ARGUMENT);
    if (mode == SAVE) {
        int big = big_sealed(), loose = memfd_create("loose", MFD_CLOEXEC);
        assert(loose >= 0 && write(loose, "saved", 5) == 5);
        assert(sophia_handoff_select(h, ID, 2, -1, 1100) == SOPHIA_9P_ARGUMENT);
        assert(sophia_handoff_select(h, ID, 2, big, 1100) == SOPHIA_9P_ARGUMENT);
        assert(sophia_handoff_select(h, ID, 2, loose, 1100) == SOPHIA_9P_ARGUMENT);
        close(big);
        close(loose);
    } else {
        int extra = dup(0);
        assert(sophia_handoff_select(h, ID, chosen(mode), extra, 1100) == SOPHIA_9P_ARGUMENT);
        assert(!closed(extra));
        close(extra);
    }
    assert(sophia_handoff_offer(h, &o) && !h->error);
    /* A stale identity from another grant or transfer leaves the offer as it
     * was, for both selection and cancellation. */
    {
        uint16_t other = (uint16_t)(mode % 6 + 1), index = (uint16_t)chosen(mode);
        int none = mode == SAVE ? 0 : -1;
        const uint64_t ids[][4] = {{other, GRANT, TRANSFER, SOURCE},     {mode, GRANT + 1, TRANSFER, SOURCE},
                                   {mode, GRANT - 1, TRANSFER, SOURCE},  {mode, GRANT, TRANSFER - 1, SOURCE},
                                   {mode, GRANT, TRANSFER + 1, SOURCE},  {mode, GRANT, TRANSFER, SOURCE + 1},
                                   {mode, 0, TRANSFER, SOURCE},          {mode, GRANT, TRANSFER, 0}};
        unsigned k;
        for (k = 0; k < sizeof ids / sizeof *ids; k++) {
            assert(sophia_handoff_select(h, (uint16_t)ids[k][0], ids[k][1], ids[k][2], ids[k][3],
                                         index, none, 1100) == SOPHIA_9P_ARGUMENT);
            assert(sophia_handoff_cancel(h, (uint16_t)ids[k][0], ids[k][1], ids[k][2], ids[k][3],
                                         1100) == SOPHIA_9P_ARGUMENT);
        }
        assert(sophia_handoff_offer(h, &o) && !h->error && o->transfer == TRANSFER &&
               o->generation == GRANT && o->count == (file_mode(mode) ? 2 : 1) &&
               !sophia_handoff_wants_write(h) && h->outgoing < 0);
    }
    if (fault == F_EXPIRE_OFFER) {
        assert(!sophia_handoff_dispatch(h, 65536, DEADLINE - 1));
        return sophia_handoff_dispatch(h, 65536, DEADLINE);
    }
    if (fault == F_CLOCK)
        return sophia_handoff_dispatch(h, 65536, START - 1);
    if (fault == F_CANCEL) {
        assert(!sophia_handoff_cancel(h, ID, 1100));
        assert(sophia_handoff_cancel(h, ID, 1100) == SOPHIA_9P_ARGUMENT);
        if ((rc = settle(h, w, 1100, 400)))
            return rc;
        assert(sophia_handoff_cancelled(h) && sophia_handoff_side(h, &(short){0}) < 0);
        return 2;
    }
    if (mode == SAVE) {
        const char *bytes = payload(mode, fault);
        assert(!sophia_handoff_seal(bytes, strlen(bytes), &fd));
        rc = sophia_handoff_select(h, ID, 2, fd, 1100);
        /* The caller's descriptor stays borrowed. */
        assert(!closed(fd));
        close(fd);
        fd = -1;
        if (rc)
            return rc;
    } else {
        if ((rc = sophia_handoff_select(h, ID, chosen(mode), -1, 1100)))
            return rc;
    }
    assert(sophia_handoff_select(h, ID, 1, -1, 1100) == SOPHIA_9P_ARGUMENT);
    if ((rc = settle(h, w, 1100, 400)))
        return rc;
    assert(sophia_handoff_ready(h));
    assert(!sophia_handoff_poll(h, 1200));
    if ((rc = settle(h, w, 1200, 400)))
        return rc;
    assert(sophia_handoff_idle(h) && !sophia_handoff_poll(h, 1200));
    rc = settle(h, w, 1200, fault == F_EXPIRE_FD ? 40 : 400);
    if (fault == F_EXPIRE_FD) {
        /* The receipt alone exposes nothing. */
        assert(rc == 1 && !sophia_handoff_result(h, &res) && sophia_handoff_take_file(h) < 0);
        return sophia_handoff_dispatch(h, 65536, DEADLINE);
    }
    if (rc)
        return rc;
    assert(sophia_handoff_result(h, &res));
    assert(res->operation == mode && res->index == chosen(mode) && res->generation == GRANT &&
           res->transfer == TRANSFER && res->source_generation == SOURCE);
    if (file_mode(mode)) {
        const char *bytes = payload(mode, fault);
        assert(res->bytes == strlen(bytes) && !res->uri);
        if (mode == OPEN) {
            char got[16];
            fd = sophia_handoff_take_file(h);
            assert(fd >= 0 && sophia_handoff_take_file(h) < 0);
            assert((fcntl(fd, F_GETFD) & FD_CLOEXEC) &&
                   pread(fd, got, sizeof got, 0) == (ssize_t)strlen(bytes) &&
                   !memcmp(got, bytes, strlen(bytes)));
            close(fd);
        } else {
            assert(sophia_handoff_take_file(h) < 0);
        }
    } else {
        const char *u = uris[mode - HTTP];
        assert(res->bytes == strlen(u) && res->uri && !memcmp(res->uri, u, strlen(u)));
        assert(sophia_handoff_take_file(h) < 0);
    }
    /* No second receipt, poll or selection. */
    assert(!sophia_handoff_ready(h) && sophia_handoff_poll(h, 1300) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_handoff_dispatch(h, 65536, DEADLINE + 1));
    return 0;
}
static int expected(int mode, int fault)
{
    switch (fault) {
    case F_NONE:
    case F_EMPTY:
    case F_FD_LATE:
        return 0;
    case F_CANCEL:
        return 2;
    case F_OFFER_35:
    case F_RECEIPT_35:
    case F_MISSING:
    case F_REFUSED:
        return SOPHIA_HANDOFF_REMOTE;
    case F_EXPIRE_OFFER:
    case F_EXPIRE_FD:
        return SOPHIA_HANDOFF_EXPIRED;
    case F_CLOCK:
        return SOPHIA_HANDOFF_CLOCK;
    case F_NO_CHANNEL:
        return SOPHIA_HANDOFF_UNAVAILABLE;
    default:
        (void)mode;
        return SOPHIA_9P_INVALID;
    }
}
static int applies(int mode, int fault)
{
    switch (fault) {
    case F_EMPTY:
    case F_COUNT:
    case F_OVERSIZE:
    case F_PEER:
    case F_NO_CHANNEL:
        return file_mode(mode);
    case F_EXPIRE_FD:
    case F_UNSEALED:
    case F_FD_MISMATCH:
    case F_TWO_FDS:
    case F_NO_FD:
    case F_SHORT_PACKET:
    case F_REPLAY_FD:
    case F_EARLY_FD:
    case F_FD_LATE:
        return mode == OPEN;
    case F_URI_SCHEME:
    case F_URI_BACKSLASH:
    case F_URI_OFFER:
    case F_URI_TAIL:
        return !file_mode(mode);
    case F_OFFER_35:
    case F_RECEIPT_35:
    case F_URI_AUTHORITY:
        return mode == HTTP;
    default:
        return 1;
    }
}
static void session(int mode, int fault)
{
    char dir[] = "/tmp/sophia-handoff-XXXXXX", path[128];
    struct sophia_9p_client wire;
    struct sophia_9p_handle h9;
    struct sophia_handoff h;
    size_t bytes = sophia_9p_storage_bytes(8192, 4);
    void *storage = malloc(bytes);
    uint32_t root;
    int ready[2], status, rc, directory, stream, side = -1, listen9, listen_side = -1;
    int before = open_fds(), want = expected(mode, fault);
    char byte;
    pid_t child;
    assert(storage && mkdtemp(dir) && !pipe2(ready, O_CLOEXEC));
    /* The peer check must see a different process behind the side channel. */
    if (fault == F_PEER)
        listen_side = listener(dir, "transport", SOCK_SEQPACKET);
    child = fork();
    assert(child >= 0);
    if (!child) {
        close(ready[0]);
        listen9 = listener(dir, "ninep", SOCK_STREAM);
        if (file_mode(mode) && fault != F_NO_CHANNEL && fault != F_PEER)
            listen_side = listener(dir, "transport", SOCK_SEQPACKET);
        else if (fault == F_PEER)
            listen_side = -1;
        assert(write(ready[1], "r", 1) == 1);
        owner(listen9, listen_side, mode, fault);
    }
    close(ready[1]);
    assert(read(ready[0], &byte, 1) == 1);
    close(ready[0]);
    directory = open(dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    stream = connect_stream(dir);
    assert(directory >= 0 && stream >= 0);
    assert(!sophia_9p_init(&wire, stream, 8192, 4, 4, storage, bytes));
    assert(!sophia_9p_version(&wire, &h9));
    wait_reply(&wire, 101);
    assert(!sophia_9p_attach(&wire, "", "", &h9, &root));
    wait_reply(&wire, 105);
    /* Init refusals close a supplied side and leave nothing behind. */
    {
        int pair[2];
        assert(!socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair));
        assert(sophia_handoff_init(&h, &wire, root, HTTP, GRANT, pair[0], START + 1000, START) ==
               SOPHIA_9P_ARGUMENT && closed(pair[0]));
        close(pair[1]);
        assert(sophia_handoff_init(&h, &wire, root, OPEN, GRANT, -1, START + 1000, START) ==
               SOPHIA_9P_ARGUMENT);
        assert(sophia_handoff_init(&h, &wire, root, mode, 0, -1, START + 1000, START) ==
               SOPHIA_9P_ARGUMENT);
        assert(sophia_handoff_init(&h, &wire, root, mode, GRANT, -1, START + 10001, START) ==
               SOPHIA_9P_ARGUMENT);
        assert(sophia_handoff_init(&h, &wire, root, 7, GRANT, -1, START + 1000, START) ==
               SOPHIA_9P_ARGUMENT);
        /* Entry guard: each unquiet or unattached wire is refused before any
         * I/O, including for URIs. */
        {
            static struct sophia_9p_client bad;
            int k, seq[2];
            assert(!socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, seq));
            for (k = 0; k < 14; k++) {
                int pair[2];
                uint32_t at = root;
                bad = wire;
                switch (k) {
                case 0: bad.phase = 1; break;
                case 1: bad.ring = (struct sophia_9p_ring *)&bad; break;
                case 2: bad.barrier_serial = 1; break;
                case 3: bad.confirm_serial = 1; break;
                case 4: bad.rx_used = 1; break;
                case 5: bad.fid_count = 0; break;
                case 6: bad.fid_count = 2; break;
                case 7: at = root + 1; break;
                case 8: bad.fid_limit = 1; break;
                case 9: bad.capacity = 0; break;
                case 10: bad.capacity = SOPHIA_9P_REQUESTS + 1; break;
                case 11: bad.slots[0].state = 1; break;
                case 12: bad.terminal = 1; break;
                case 13: bad.fd = seq[0]; break;
                }
                assert(sophia_handoff_init(&h, &bad, at, HTTP, GRANT, -1, START + 1000, START) ==
                       SOPHIA_9P_ARGUMENT);
                assert(!socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair));
                assert(sophia_handoff_init(&h, &bad, at, OPEN, GRANT, pair[0], START + 1000,
                                           START) == SOPHIA_9P_ARGUMENT &&
                       closed(pair[0]));
                close(pair[1]);
            }
            close(seq[0]);
            close(seq[1]);
            /* Nothing reached the real wire. */
            assert(!sophia_9p_wants_write(&wire));
            for (k = 0; k < 2 * wire.capacity; k++)
                assert(!wire.slots[k].state);
        }
    }
    if (file_mode(mode)) {
        rc = sophia_handoff_channel(directory, &wire, &side);
        if (fault == F_NO_CHANNEL) {
            assert(rc == want && side < 0);
            goto done;
        }
        assert(!rc && side >= 0);
    }
    rc = sophia_handoff_init(&h, &wire, root, mode, GRANT, side, DEADLINE, START);
    if (fault == F_PEER) {
        assert(rc == SOPHIA_9P_INVALID && closed(side) && h.side < 0);
        sophia_handoff_close(&h);
        goto done;
    }
    assert(!rc);
    rc = exchange(&h, &wire, mode, fault);
    if (rc != want)
        fprintf(stderr, "mode=%d fault=%d rc=%d want=%d remote=%u\n", mode, fault, rc, want,
                h.remote_error);
    assert(rc == want);
    if (fault == F_MISSING)
        assert(h.remote_error == 2);
    if (fault == F_REFUSED)
        assert(h.remote_error == 13);
    if (fault == F_OFFER_35 || fault == F_RECEIPT_35)
        assert(h.remote_error == 35);
    if (rc < 0) {
        /* Terminal: nothing exposed, every descriptor released. */
        const struct sophia_handoff_result *res;
        const struct sophia_handoff_offer *o;
        assert(h.error == rc && h.side < 0 && h.file < 0 && h.outgoing < 0);
        assert(!sophia_handoff_result(&h, &res) && !sophia_handoff_offer(&h, &o) &&
               sophia_handoff_take_file(&h) < 0 && sophia_handoff_dispatch(&h, 65536, 0) == rc);
    }
    sophia_handoff_close(&h);
    assert(h.side < 0 && h.file < 0 && h.outgoing < 0);
done:
    sophia_9p_close(&wire);
    close(stream);
    close(directory);
    if (listen_side >= 0 && fault == F_PEER)
        close(listen_side);
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status));
    snprintf(path, sizeof path, "%s/ninep", dir);
    unlink(path);
    snprintf(path, sizeof path, "%s/transport", dir);
    unlink(path);
    assert(!rmdir(dir));
    free(storage);
    /* No descriptor leaks on any path. */
    assert(open_fds() == before);
}
int main(void)
{
    int mode, fault, runs = 0, fd;
    alarm(120);
    assert(sophia_handoff_seal("x", 65537, &fd) == SOPHIA_9P_ARGUMENT);
    for (mode = OPEN; mode <= TEL; mode++)
        for (fault = F_NONE; fault < FAULTS; fault++)
            if (applies(mode, fault)) {
                session(mode, fault);
                runs++;
            }
    printf("portal_handoff_test: %d scenarios ok\n", runs);
    return 0;
}
