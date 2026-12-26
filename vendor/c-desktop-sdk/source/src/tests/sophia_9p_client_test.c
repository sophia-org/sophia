#include "../sophia_9p_client.h"
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

struct fixture {
    int fd[2];
    struct sophia_9p_client c;
    uint8_t *memory;
};
static void put(uint8_t *p, uint64_t v, size_t n)
{
    size_t i;
    for (i = 0; i < n; i++)
        p[i] = (uint8_t)(v >> (8 * i));
}
static unsigned get16(const uint8_t *p) { return p[0] + 256u * p[1]; }
static unsigned get32(const uint8_t *p) { return get16(p) + 65536u * get16(p + 2); }
static uint16_t request_matches(struct fixture *f, unsigned type,
                                const void *expected, size_t expected_bytes)
{
    uint8_t b[65536];
    size_t n, at = 0;
    ssize_t r;
    {
        int status = sophia_9p_service(&f->c, 65536);
        if (status)
            fprintf(stderr, "service before request type=%u: %d errno=%d fd=%d\n", type, status,
                    errno, f->c.fd);
        assert(!status);
    }
    while (at < 4) {
        r = recv(f->fd[1], b + at, 4 - at, MSG_DONTWAIT);
        assert(r > 0);
        at += (size_t)r;
    }
    n = get32(b);
    assert(n <= sizeof(b));
    while (at < n) {
        r = recv(f->fd[1], b + at, n - at, MSG_DONTWAIT);
        assert(r > 0);
        at += (size_t)r;
    }
    assert(b[4] == type);
    if (expected) {
        assert(n == expected_bytes + 7);
        assert(!memcmp(b + 7, expected, expected_bytes));
    }
    return (uint16_t)get16(b + 5);
}
static uint16_t request(struct fixture *f, unsigned type)
{
    return request_matches(f, type, NULL, 0);
}
static void answer(struct fixture *f, unsigned type, uint16_t tag, const void *body, size_t n)
{
    uint8_t b[65536];
    size_t at = 0;
    ssize_t r;
    put(b, n + 7, 4);
    b[4] = (uint8_t)type;
    put(b + 5, tag, 2);
    if (n)
        memcpy(b + 7, body, n);
    while (at < n + 7) {
        r = send(f->fd[1], b + at, n + 7 - at, MSG_DONTWAIT);
        assert(r > 0);
        at += (size_t)r;
    }
}
static struct sophia_9p_reply take(struct fixture *f, unsigned type)
{
    struct sophia_9p_reply r;
    assert(!sophia_9p_service(&f->c, 65536));
    assert(!sophia_9p_peek(&f->c, &r));
    assert(r.type == type);
    assert(!sophia_9p_consume(&f->c, r.handle));
    return r;
}
static void init(struct fixture *f, unsigned requests, unsigned fids)
{
    struct sophia_9p_handle h;
    uint8_t b[14];
    size_t n = sophia_9p_storage_bytes(4096, (uint16_t)requests);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, f->fd));
    f->memory = malloc(n);
    assert(f->memory);
    assert(
        !sophia_9p_init(&f->c, f->fd[0], 4096, (uint16_t)requests, (uint16_t)fids, f->memory, n));
    assert(!sophia_9p_version(&f->c, &h));
    assert(request(f, 100) == UINT16_MAX);
    put(b, 4096, 4);
    put(b + 4, 8, 2);
    memcpy(b + 6, "9P2000.L", 8);
    answer(f, 101, UINT16_MAX, b, 14);
    take(f, 101);
}
static void finish(struct fixture *f)
{
    close(f->fd[0]);
    close(f->fd[1]);
    free(f->memory);
}
static uint32_t attach(struct fixture *f)
{
    struct sophia_9p_handle h;
    uint32_t fid;
    uint8_t q[13] = {0x80};
    uint16_t tag;
    assert(!sophia_9p_attach(&f->c, "", "", &h, &fid));
    tag = request(f, 104);
    answer(f, 105, tag, q, sizeof(q));
    take(f, 105);
    return fid;
}
static void held_completions_and_tag_wrap(void)
{
    struct fixture f;
    struct sophia_9p_handle held, h;
    struct sophia_9p_reply r;
    uint8_t count[4] = {0};
    uint16_t retained, tag;
    unsigned i;
    init(&f, 2, 2);
    assert(!sophia_9p_write(&f.c, 0, 0, NULL, 0, &held));
    retained = request(&f, 118);
    answer(&f, 119, retained, count, 4);
    assert(!sophia_9p_service(&f.c, 65536));
    for (i = 0; i < 65536; i++) {
        assert(!sophia_9p_write(&f.c, 0, 0, NULL, 0, &h));
        tag = request(&f, 118);
        assert(tag != retained);
        answer(&f, 119, tag, count, 4);
        assert(!sophia_9p_service(&f.c, 65536));
        assert(!sophia_9p_peek(&f.c, &r));
        assert(r.handle.serial == held.serial);
        assert(sophia_9p_write(&f.c, 0, 0, NULL, 0, &h) == SOPHIA_9P_BUSY);
        /* Explicit handles can consume out of FIFO; the held oldest reply stays. */
        assert(!sophia_9p_consume(&f.c, h));
    }
    assert(!sophia_9p_consume(&f.c, held));
    assert(sophia_9p_consume(&f.c, held) == SOPHIA_9P_ARGUMENT);
    finish(&f);
}
static void flush_fids_and_capacity(void)
{
    struct fixture f;
    struct sophia_9p_handle h, fl;
    uint32_t fid;
    uint16_t tag, ft;
    uint8_t q[13] = {0x80};
    const char *name = "x";
    init(&f, 1, 1);
    assert(!sophia_9p_attach(&f.c, "", "", &h, &fid));
    tag = request(&f, 104);
    assert(f.c.fid_count == 1);
    assert(!sophia_9p_flush(&f.c, h, &fl));
    ft = request(&f, 108);
    answer(&f, 109, ft, NULL, 0);
    take(&f, 109);
    assert(!f.c.fid_count);
    fid = attach(&f);
    assert(f.c.fid_count == 1);
    assert(!sophia_9p_clunk(&f.c, fid, &h));
    assert(sophia_9p_flush(&f.c, h, &fl) == SOPHIA_9P_ARGUMENT);
    tag = request(&f, 120);
    answer(&f, 121, tag, NULL, 0);
    take(&f, 121);
    assert(!f.c.fid_count);
    /* A reply that beats Rflush preserves the attach's server-side effect. */
    assert(!sophia_9p_attach(&f.c, "", "", &h, &fid));
    tag = request(&f, 104);
    assert(!sophia_9p_flush(&f.c, h, &fl));
    ft = request(&f, 108);
    answer(&f, 105, tag, q, 13);
    take(&f, 105);
    assert(f.c.fid_count == 1);
    assert(sophia_9p_read(&f.c, fid, 0, 1, &h) == SOPHIA_9P_BUSY);
    answer(&f, 109, ft, NULL, 0);
    take(&f, 109);
    assert(f.c.fid_count == 1);
    finish(&f);
    init(&f, 1, 2);
    fid = attach(&f);
    assert(!sophia_9p_walk(&f.c, fid, &name, 1, &h, &fid));
    request(&f, 110);
    assert(f.c.fid_count == 2);
    assert(!sophia_9p_flush(&f.c, h, &fl));
    ft = request(&f, 108);
    answer(&f, 109, ft, NULL, 0);
    take(&f, 109);
    assert(f.c.fid_count == 1);
    finish(&f);
}
static void walk_shape_and_failures(void)
{
    unsigned bad;
    for (bad = 0; bad < 3; bad++) {
        struct fixture f;
        struct sophia_9p_handle h;
        uint32_t fid;
        uint16_t tag;
        const char *names[2] = {"one", "two"};
        uint8_t b[15] = {0};
        init(&f, 2, 2);
        fid = attach(&f);
        assert(!sophia_9p_walk(&f.c, fid, names, 2, &h, &fid));
        tag = request(&f, 110);
        if (bad == 0) {
            put(b, 65535, 2);
            answer(&f, 111, tag, b, 2);
        }
        if (bad == 1)
            answer(&f, 111, tag, b, 2);
        if (bad == 2) {
            put(b, 1, 2);
            b[2] = 0x80;
            answer(&f, 111, tag, b, 15);
        }
        if (bad < 2) {
            assert(sophia_9p_service(&f.c, 65536) == SOPHIA_9P_INVALID);
            assert(sophia_9p_read(&f.c, fid, 0, 1, &h) == SOPHIA_9P_INVALID);
        } else {
            take(&f, 111);
            assert(f.c.fid_count == 1);
        }
        finish(&f);
    }
}
/* Feed the peer's literal numbers independently of the SDK and libc. */
static void wire_errors(void)
{
    static const struct {
        uint32_t number;
        enum sophia_9p_errno name;
    } known[] = {
        {1, SOPHIA_9P_EPERM},
        {2, SOPHIA_9P_ENOENT},
        {5, SOPHIA_9P_EIO},
        {9, SOPHIA_9P_EBADF},
        {11, SOPHIA_9P_EAGAIN},
        {13, SOPHIA_9P_EACCES},
        {16, SOPHIA_9P_EBUSY},
        {20, SOPHIA_9P_ENOTDIR},
        {21, SOPHIA_9P_EISDIR},
        {22, SOPHIA_9P_EINVAL},
        {24, SOPHIA_9P_EMFILE},
        {28, SOPHIA_9P_ENOSPC},
        {34, SOPHIA_9P_ERANGE},
        {38, SOPHIA_9P_ENOSYS},
        {42, SOPHIA_9P_ENOMSG},
        {71, SOPHIA_9P_EPROTO},
        {90, SOPHIA_9P_EMSGSIZE},
        {93, SOPHIA_9P_EPROTONOSUPPORT},
        {95, SOPHIA_9P_EOPNOTSUPP},
        {110, SOPHIA_9P_ETIMEDOUT},
        {114, SOPHIA_9P_EALREADY},
        {116, SOPHIA_9P_ESTALE},
        {125, SOPHIA_9P_ECANCELED}
    };
    static const uint32_t other[] = {0, 35, 4096, UINT32_MAX};
    const size_t count = sizeof known / sizeof known[0];
    struct fixture f;
    size_t i;
    init(&f, 1, 1);
    for (i = 0; i < count + sizeof other / sizeof other[0]; i++) {
        struct sophia_9p_handle h;
        uint32_t number = i < count ? known[i].number : other[i - count];
        uint8_t body[4];
        if (i < count)
            assert(known[i].name == number);
        put(body, number, 4);
        assert(!sophia_9p_read(&f.c, 0, 0, 1, &h));
        answer(&f, 7, request(&f, 116), body, sizeof body);
        assert(take(&f, 7).error == number);
    }
    finish(&f);
}

static void preflight_and_errors(void)
{
    struct fixture f;
    struct sophia_9p_handle h;
    uint32_t fid;
    uint16_t tag;
    uint8_t error[4] = {13};
    init(&f, 1, 1);
    /* No read from this non-dereferenceable pointer is permitted before size refusal. */
    assert(sophia_9p_write(&f.c, 0, 0, (void *)(uintptr_t)1, 64u * 1024u * 1024u, &h) ==
           SOPHIA_9P_ARGUMENT);
    assert(!sophia_9p_attach(&f.c, "", "", &h, &fid));
    tag = request(&f, 104);
    answer(&f, 7, tag, error, 4);
    assert(take(&f, 7).error == 13);
    assert(!f.c.fid_count);
    assert(!sophia_9p_read(&f.c, 0, 0, 0, &h));
    tag = request(&f, 116);
    memset(error, 0, sizeof(error));
    answer(&f, 117, tag, error, 4);
    assert(!sophia_9p_service(&f.c, 65536));
    assert(sophia_9p_read(&f.c, 0, 0, 0, &h) == SOPHIA_9P_BUSY);
    take(&f, 117);
    finish(&f);
}
static void outstanding_read_fragmented_reply_and_eof(void)
{
    struct fixture f;
    struct sophia_9p_handle rd, wr;
    struct sophia_9p_reply reply;
    uint8_t b[11] = {11, 0, 0, 0, 119, 0, 0, 1, 0, 0, 0};
    uint16_t rt, wt;
    size_t i;
    init(&f, 2, 2);
    assert(!sophia_9p_read(&f.c, 0, 0, 100, &rd));
    rt = request(&f, 116);
    assert(!sophia_9p_write(&f.c, 1, 0, "x", 1, &wr));
    wt = request(&f, 118);
    put(b + 5, wt, 2);
    for (i = 0; i < sizeof(b); i++) {
        assert(send(f.fd[1], b + i, 1, 0) == 1);
        assert(!sophia_9p_service(&f.c, 1));
        if (i + 1 < sizeof(b))
            assert(sophia_9p_peek(&f.c, &reply) == SOPHIA_9P_AGAIN);
    }
    assert(!sophia_9p_peek(&f.c, &reply));
    assert(reply.handle.serial == wr.serial);
    assert(!sophia_9p_consume(&f.c, wr));
    b[4] = 117;
    put(b + 5, rt, 2);
    put(b + 7, 0, 4);
    assert(send(f.fd[1], b, sizeof(b), 0) == (ssize_t)sizeof(b));
    assert(!shutdown(f.fd[1], SHUT_WR));
    assert(!sophia_9p_service(&f.c, 4096));
    assert(!sophia_9p_peek(&f.c, &reply));
    assert(reply.handle.serial == rd.serial);
    assert(!sophia_9p_consume(&f.c, rd));
    assert(sophia_9p_service(&f.c, 4096) == SOPHIA_9P_CLOSED);
    finish(&f);
}
static void reply_shape_poisoning(void)
{
    unsigned test;
    for (test = 0; test < 5; test++) {
        struct fixture f;
        struct sophia_9p_handle h;
        uint16_t tag;
        uint8_t b[5] = {0};
        init(&f, 1, 1);
        assert(!sophia_9p_write(&f.c, 0, 0, "x", 1, &h));
        tag = request(&f, 118);
        if (test == 0) {
            b[0] = 2;
            answer(&f, 119, tag, b, 4);
        }
        if (test == 1)
            answer(&f, 119, tag, b, 5);
        if (test == 2)
            answer(&f, 117, tag, b, 4);
        if (test == 3)
            answer(&f, 119, (uint16_t)(tag + 1), b, 4);
        if (test == 4) {
            answer(&f, 119, tag, b, 4);
            answer(&f, 119, tag, b, 4);
        }
        assert(sophia_9p_service(&f.c, 4096) == SOPHIA_9P_INVALID);
        assert(sophia_9p_peek(&f.c, &(struct sophia_9p_reply){0}) == SOPHIA_9P_INVALID);
        finish(&f);
    }
}
static void authenticated_attach_and_afid_custody(void)
{
    struct fixture f;
    struct sophia_9p_handle h, fl;
    struct sophia_9p_reply r;
    uint32_t afid, root;
    uint16_t tag, ft;
    uint8_t auth_body[14] = {0,0,0,0, 1,0,'u', 1,0,'a', 255,255,255,255};
    uint8_t attach_body[18] = {0,0,0,0, 0,0,0,0, 1,0,'u', 1,0,'a', 255,255,255,255};
    uint8_t q[13] = {0x08}, denied[4] = {13}, empty[4] = {0};
    init(&f, 2, 2);
    assert(!sophia_9p_auth(&f.c, "u", "a", &h, &afid));
    put(auth_body, afid, 4);
    tag = request_matches(&f, 102, auth_body, sizeof(auth_body));
    q[1] = 9; q[5] = 77;
    answer(&f, 103, tag, q, sizeof(q));
    r = take(&f, 103);
    assert(r.qid.type == 8 && r.qid.version == 9 && r.qid.path == 77);
    assert(!sophia_9p_read(&f.c, afid, 0, 40, &h));
    tag = request(&f, 116);
    answer(&f, 117, tag, empty, sizeof(empty));
    take(&f, 117);
    assert(!sophia_9p_attach_with_afid(&f.c, afid, "u", "a", &h, &root));
    put(attach_body, root, 4); put(attach_body + 4, afid, 4);
    tag = request_matches(&f, 104, attach_body, sizeof(attach_body));
    answer(&f, 7, tag, denied, sizeof(denied));
    assert(take(&f, 7).error == 13);
    assert(f.c.fid_count == 1); /* Refusal frees only the root reservation. */
    assert(!sophia_9p_attach_with_afid(&f.c, afid, "u", "a", &h, &root));
    tag = request(&f, 104);
    q[0] = 0x80;
    answer(&f, 105, tag, q, sizeof(q)); take(&f, 105);
    assert(f.c.fid_count == 2);
    finish(&f);

    init(&f, 1, 1);
    assert(!sophia_9p_auth(&f.c, "u", "a", &h, &afid));
    tag = request(&f, 102);
    answer(&f, 7, tag, denied, sizeof(denied)); take(&f, 7);
    assert(!f.c.fid_count);
    assert(!sophia_9p_auth(&f.c, "u", "a", &h, &afid));
    request(&f, 102);
    assert(!sophia_9p_flush(&f.c, h, &fl)); ft = request(&f, 108);
    answer(&f, 109, ft, NULL, 0); take(&f, 109);
    assert(!f.c.fid_count); /* Unanswered Tauth releases its reservation. */
    assert(!sophia_9p_auth(&f.c, "u", "a", &h, &afid));
    tag = request(&f, 102);
    assert(!sophia_9p_flush(&f.c, h, &fl)); ft = request(&f, 108);
    q[0] = 8;
    answer(&f, 103, tag, q, sizeof(q)); take(&f, 103);
    answer(&f, 109, ft, NULL, 0); take(&f, 109);
    assert(f.c.fid_count == 1); /* Rauth winning the race retains the afid. */
    assert(!sophia_9p_clunk(&f.c, afid, &h)); tag = request(&f, 120);
    answer(&f, 121, tag, NULL, 0); take(&f, 121);
    assert(!f.c.fid_count);
    finish(&f);
}
static void authentication_qid_is_not_an_ordinary_file_qid(void)
{
    unsigned i;
    const uint8_t bad[] = {0, 0x80, 0x88};
    for (i = 0; i < 6; i++) {
        struct fixture f;
        struct sophia_9p_handle h;
        uint32_t fid;
        uint16_t tag;
        uint8_t q[14] = {8};
        init(&f, 1, 1);
        if (i == 5) {
            assert(!sophia_9p_attach(&f.c, "", "", &h, &fid));
            tag = request(&f, 104);
            answer(&f, 105, tag, q, 13); /* QTAUTH cannot be a root. */
        } else {
            assert(!sophia_9p_auth(&f.c, "", "", &h, &fid));
            tag = request(&f, 102);
            if (i < sizeof(bad)) q[0] = bad[i];
            answer(&f, 103, tag, q, i == 3 ? 12 : i == 4 ? 14 : 13);
        }
        assert(sophia_9p_service(&f.c, 4096) == SOPHIA_9P_INVALID);
        finish(&f);
    }
}
static void service_byte_budget_bounds_partial_requests(void)
{
    struct fixture f;
    struct sophia_9p_handle h;
    uint32_t fid;
    uint8_t bytes[128], extra;
    size_t used = 0, total = 4;
    ssize_t n;
    init(&f, 4, 4);
    assert(!sophia_9p_attach(&f.c, "", "", &h, &fid));
    assert(!sophia_9p_service(&f.c, 0));
    assert(recv(f.fd[1], &extra, 1, MSG_DONTWAIT) < 0 &&
           (errno == EAGAIN || errno == EWOULDBLOCK));
    while (used < total) {
        assert(!sophia_9p_service(&f.c, 3));
        n = recv(f.fd[1], bytes + used, sizeof(bytes) - used, MSG_DONTWAIT);
        assert(n > 0 && n <= 3);
        used += (size_t)n;
        if (used >= 4) {
            total = get32(bytes);
            assert(total <= sizeof(bytes));
        }
        assert(!sophia_9p_service(&f.c, 0));
        assert(recv(f.fd[1], &extra, 1, MSG_DONTWAIT) < 0 &&
               (errno == EAGAIN || errno == EWOULDBLOCK));
    }
    assert(used == total && bytes[4] == 104 && !sophia_9p_wants_write(&f.c));
    finish(&f);
}

static size_t directory_entry(uint8_t *b, uint64_t cookie, uint8_t kind, const char *name)
{
    size_t n = strlen(name);
    memset(b, 0, 24 + n);
    b[0] = kind;
    put(b + 5, 42, 8);
    put(b + 13, cookie, 8);
    b[21] = kind == 0x80 ? 4 : 8;
    put(b + 22, n, 2);
    memcpy(b + 24, name, n);
    return 24 + n;
}
static void metadata_and_directory_pages(void)
{
    struct fixture f;
    struct sophia_9p_handle h;
    struct sophia_9p_reply r;
    struct sophia_9p_dirent entry;
    struct sophia_9p_attr fields;
    uint8_t attr[153] = {0}, expected[16] = {0}, page[128] = {0};
    uint32_t fid;
    uint16_t tag;
    size_t n, position;
    unsigned i;
    init(&f, 2, 2);
    fid = attach(&f);
    assert(!sophia_9p_getattr(&f.c, fid, &h));
    put(expected, fid, 4); put(expected + 4, 0x3fff, 8);
    tag = request_matches(&f, 24, expected, 12);
    put(attr, 0x3fff, 8); attr[8] = 0x80;
    put(attr + 13, 42, 8); put(attr + 21, 0040755, 4);
    put(attr + 33, 2, 8); put(attr + 49, 4096, 8);
    answer(&f, 25, tag, attr, sizeof attr);
    assert(!sophia_9p_service(&f.c, 4096));
    assert(!sophia_9p_peek(&f.c, &r));
    assert(!sophia_9p_attributes(&r, &fields));
    assert(!sophia_9p_consume(&f.c, r.handle));
    assert(fields.valid == 0x3fff && fields.qid.type == 0x80 && fields.qid.path == 42);
    assert(fields.mode == 0040755 && fields.nlink == 2 && fields.size == 4096);
    assert(!sophia_9p_readdir(&f.c, fid, 7, UINT32_MAX, &h));
    put(expected + 4, 7, 8); put(expected + 12, 4096 - 11, 4);
    tag = request_matches(&f, 40, expected, 16);
    n = directory_entry(page + 4, 8, 0x80, "roles");
    n += directory_entry(page + 4 + n, 10, 0, "api");
    put(page, n, 4);
    answer(&f, 41, tag, page, n + 4);
    for (i = 0; i < 256; i++) {
        assert(!sophia_9p_service(&f.c, 1));
        if (!sophia_9p_peek(&f.c, &r)) break;
    }
    assert(i < 256 && r.type == 41 && r.count == n);
    position = 0;
    assert(!sophia_9p_dirent_next(&r, &position, &entry));
    assert(entry.next == 8 && entry.type == 4 && entry.name_bytes == 5 && !memcmp(entry.name, "roles", 5));
    assert(!sophia_9p_dirent_next(&r, &position, &entry));
    assert(entry.next == 10 && entry.type == 8 && entry.name_bytes == 3 && !memcmp(entry.name, "api", 3));
    assert(sophia_9p_dirent_next(&r, &position, &entry) == SOPHIA_9P_AGAIN && position == n);
    assert(!sophia_9p_consume(&f.c, r.handle));
    assert(!sophia_9p_readdir(&f.c, fid, 10, 128, &h));
    tag = request(&f, 40);
    memset(page, 0, 4); answer(&f, 41, tag, page, 4);
    r = take(&f, 41);
    assert(!r.count);
    finish(&f);
}
static void malformed_metadata_and_directories_fail_closed(void)
{
    unsigned mode;
    for (mode = 0; mode < 10; mode++) {
        struct fixture f;
        struct sophia_9p_handle h;
        uint8_t b[256] = {0};
        uint16_t tag;
        uint32_t fid;
        size_t n;
        init(&f, 2, 2); fid = attach(&f);
        if (mode < 2) {
            assert(!sophia_9p_getattr(&f.c, fid, &h));
            tag = request(&f, 24);
            b[8] = mode == 1 ? 8 : 0x80;
            answer(&f, 25, tag, b, mode == 0 ? 152 : 153);
        } else {
            assert(!sophia_9p_readdir(&f.c, fid, 7, mode == 9 ? 1 : 128, &h));
            tag = request(&f, 40);
            n = directory_entry(b + 4, mode == 2 ? 7 : 8, 0, mode == 4 ? "a/b" : mode == 5 ? ".." : "api");
            if (mode == 3) b[4 + 21] = 4;
            if (mode == 6) b[4] = 8;
            if (mode == 7) n--;
            put(b, mode == 8 ? n + 1 : n, 4);
            answer(&f, 41, tag, b, n + 4);
        }
        assert(sophia_9p_service(&f.c, 4096) == SOPHIA_9P_INVALID);
        assert(sophia_9p_getattr(&f.c, fid, &h) == SOPHIA_9P_INVALID);
        finish(&f);
    }
}

static void zero_bytes(const uint8_t *bytes, size_t n)
{
    size_t i;
    for (i = 0; i < n; i++) assert(!bytes[i]);
}
static void secret_writes_scrub_sent_bytes_without_changing_the_wire(void)
{
    struct fixture f;
    struct sophia_9p_handle h, plain;
    uint8_t expected[29], observed[29], body[4] = {6, 0, 0, 0};
    uint8_t *slot;
    size_t i;
    init(&f, 2, 2);
    assert(sophia_9p_write_secret(&f.c, 3, 0, "secret", 4096, &h) == SOPHIA_9P_ARGUMENT);
    assert(!sophia_9p_scrubbing_output(&f.c));
    assert(!sophia_9p_write_secret(&f.c, 3, 0, "secret", 6, &h));
    slot = f.memory + h.slot * 4096;
    memcpy(expected, slot, sizeof expected);
    assert(!sophia_9p_write(&f.c, 4, 0, "plain", 5, &plain));
    for (i = 0; i < sizeof expected; i++) {
        assert(sophia_9p_scrubbing_output(&f.c));
        assert(!sophia_9p_service(&f.c, 1));
        assert(recv(f.fd[1], observed + i, 1, MSG_DONTWAIT) == 1);
        zero_bytes(slot, i + 1);
        assert(!memcmp(slot + i + 1, expected + i + 1, sizeof expected - i - 1));
    }
    assert(!memcmp(expected, observed, sizeof expected));
    assert(!sophia_9p_scrubbing_output(&f.c));
    answer(&f, 119, (uint16_t)get16(expected + 5), body, 4);
    take(&f, 119);
    sophia_9p_close(&f.c);
    assert(!sophia_9p_wants_write(&f.c));
    assert(sophia_9p_write_secret(&f.c, 3, 0, "secret", 6, &h) == SOPHIA_9P_CLOSED);
    finish(&f);
}
static void secret_cleanup_on_close_disconnect_and_bad_reply(void)
{
    unsigned mode;
    for (mode = 0; mode < 3; mode++) {
        struct fixture f;
        struct sophia_9p_handle h;
        uint8_t *slot;
        size_t n;
        int r;
        init(&f, 2, 2);
        assert(!sophia_9p_write_secret(&f.c, 3, 0, "secret", 6, &h));
        slot = f.memory + h.slot * 4096;
        n = f.c.slots[h.slot].bytes;
        if (!mode) {
            sophia_9p_close(&f.c);
            sophia_9p_close(&f.c);
        } else if (mode == 1) {
            assert(!close(f.fd[1])); f.fd[1] = -1;
            assert(sophia_9p_service(&f.c, 1) == SOPHIA_9P_IO);
        } else {
            const uint8_t invalid[4] = {6, 0, 0, 0};
            assert(send(f.fd[1], invalid, sizeof invalid, MSG_DONTWAIT) == 4);
            do { r = sophia_9p_service(&f.c, 1); } while (!r);
            assert(r == SOPHIA_9P_INVALID);
        }
        assert(!sophia_9p_scrubbing_output(&f.c));
        zero_bytes(slot, n);
        assert(sophia_9p_service(&f.c, 4096) < 0);
        finish(&f);
    }
}
static void close_preserves_validated_replies_but_scrubs_queued_secrets(void)
{
    struct fixture f;
    struct sophia_9p_handle ordinary, secret;
    struct sophia_9p_reply r;
    uint8_t count[4] = {0};
    uint16_t tag;
    init(&f, 2, 2);
    assert(!sophia_9p_write(&f.c, 3, 0, NULL, 0, &ordinary));
    tag = request(&f, 118); answer(&f, 119, tag, count, 4);
    assert(!sophia_9p_service(&f.c, 4096));
    assert(!sophia_9p_write_secret(&f.c, 3, 0, "secret", 6, &secret));
    sophia_9p_close(&f.c);
    zero_bytes(f.memory + secret.slot * 4096, 29);
    assert(!sophia_9p_service(&f.c, 4096));
    assert(!sophia_9p_peek(&f.c, &r) && r.type == 119 && r.handle.serial == ordinary.serial);
    assert(!sophia_9p_consume(&f.c, r.handle));
    assert(sophia_9p_service(&f.c, 4096) == SOPHIA_9P_CLOSED);
    finish(&f);
}

int main(void)
{
    puts("tag wrap");
    fflush(stdout);
    held_completions_and_tag_wrap();
    puts("flush");
    fflush(stdout);
    flush_fids_and_capacity();
    walk_shape_and_failures();
    wire_errors();
    preflight_and_errors();
    outstanding_read_fragmented_reply_and_eof();
    reply_shape_poisoning();
    authenticated_attach_and_afid_custody();
    authentication_qid_is_not_an_ordinary_file_qid();
    service_byte_budget_bounds_partial_requests();
    metadata_and_directory_pages();
    malformed_metadata_and_directories_fail_closed();
    secret_writes_scrub_sent_bytes_without_changing_the_wire();
    secret_cleanup_on_close_disconnect_and_bad_reply();
    close_preserves_validated_replies_but_scrubs_queued_secrets();
    puts("Tauth/afid wire and custody controls passed");
    puts("sophia_9p_client: R4-1..R4-7 controls passed");
    return 0;
}
