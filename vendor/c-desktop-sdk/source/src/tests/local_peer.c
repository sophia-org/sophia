/* Conformance peer. Stdin and stdout are the prebound role and side sockets. */
#define _POSIX_C_SOURCE 200809L
#include "sophia_9p_local.h"
#include <assert.h>
#include <errno.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static struct sophia_9p_client wire;
static struct sophia_9p_local local;
static uint64_t stop;
static uint64_t now(void)
{
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * 1000 + (uint64_t)t.tv_nsec / 1000000;
}

static void drive(void)
{
    struct pollfd fds[2] = {{0, POLLIN, 0}, {-1, 0, 0}};
    int immediate = 0;
    uint64_t at = now(), end = local.deadline ? local.deadline : stop;
    assert(at < end);
    if (local.wire) {
        immediate = sophia_9p_local_interest(&local, &fds[0].events, &fds[1].events);
        assert(immediate >= 0);
        if (fds[1].events) fds[1].fd = local.side;
    } else if (sophia_9p_wants_write(&wire)) fds[0].events |= POLLOUT;
    if (!immediate) assert(poll(fds, 2, (int)(end - at)) > 0);
    if (local.wire) assert(!sophia_9p_local_service(&local, 65536, now()));
    else assert(!sophia_9p_service(&wire, 65536));
}

static void expect(struct sophia_9p_handle tag, int type)
{
    static uint8_t snapshot[4096];
    static uint32_t size;
    struct sophia_9p_reply r;
    int rc;
    while ((rc = sophia_9p_peek(&wire, &r)) == SOPHIA_9P_AGAIN) drive();
    assert(!rc && r.type == type && r.handle.serial == tag.serial);
    if (type == 7) assert(r.error == ENOENT);
    if (type == 117) {
        assert(r.count && r.count <= sizeof snapshot);
        if (!size) {
            size = r.count;
            memcpy(snapshot, r.data, size);
        } else assert(size == r.count && !memcmp(snapshot, r.data, size));
    }
    assert(!sophia_9p_consume(&wire, tag));
}

static uint32_t file(uint32_t root, const char *name)
{
    struct sophia_9p_handle tag;
    uint32_t fid;
    assert(!sophia_9p_walk(&wire, root, &name, 1, &tag, &fid));
    expect(tag, 111);
    assert(!sophia_9p_lopen(&wire, fid, 0, &tag));
    expect(tag, 13);
    return fid;
}

int main(int argc, char **argv)
{
    const char *denied[] = {"image", "wm", "transport-ring-v1"};
    struct sophia_9p_handle tag, pending;
    uint32_t root, snapshot, events, unused;
    int i, legacy;
    size_t size = sophia_9p_storage_bytes(65536, 8);
    void *memory = malloc(size);
    assert(argc == 3 && memory);
    legacy = !strcmp(argv[1], "legacy");
    stop = now() + 4000;
    assert(!sophia_9p_init(&wire, 0, 65536, 8, 16, memory, size));
    assert(!sophia_9p_version(&wire, &tag));
    expect(tag, 101);
    assert(!sophia_9p_attach(&wire, "", "", &tag, &root));
    expect(tag, 105);
    snapshot = file(root, "snapshot");
    events = file(root, "events");
    assert(!sophia_9p_read(&wire, snapshot, 0, 4096, &tag));
    expect(tag, 117);
    assert(!sophia_9p_read(&wire, events, strtoull(argv[2], NULL, 10), 4096, &pending));
    if (!legacy) {
        assert(!sophia_9p_local_begin(&local, &wire, root, 1, now()));
        while (local.deadline) drive();
    }
    assert(sophia_9p_local_active(&local) ==
           (!strcmp(argv[1], "ring") || !strcmp(argv[1], "revoke")));
    assert(!sophia_9p_flush(&wire, pending, &tag));
    expect(tag, 109);
    for (i = 0; i < (legacy ? 2 : 3); i++) {
        assert(!sophia_9p_walk(&wire, root, &denied[i], 1, &tag, &unused));
        expect(tag, 7);
    }
    if (!strcmp(argv[1], "revoke")) {
        struct sophia_9p_reply r;
        struct pollfd watch = {0, POLLIN, 0};
        assert(!sophia_9p_read(&wire, snapshot, 0, 4096, &tag));
        assert(!sophia_9p_local_service(&local, 65536, now()));
        while (local.wire) {
            short side;
            int ready = sophia_9p_local_interest(&local, &watch.events, &side);
            assert(now() < stop && ready >= 0);
            assert(ready || poll(&watch, 1, 1000) > 0);
            if (sophia_9p_local_service(&local, 65536, now()) < 0) break;
            assert(sophia_9p_peek(&wire, &r) == SOPHIA_9P_AGAIN);
        }
        assert(!local.wire);
        free(memory);
        return 0;
    }
    for (i = 0; i < 64; i++) {
        assert(!sophia_9p_read(&wire, snapshot, 0, 4096, &tag));
        expect(tag, 117);
    }
    assert(!sophia_9p_clunk(&wire, events, &tag));
    expect(tag, 121);
    assert(!sophia_9p_clunk(&wire, snapshot, &tag));
    expect(tag, 121);
    assert(!sophia_9p_clunk(&wire, root, &tag));
    expect(tag, 121);
    if (legacy) sophia_9p_close(&wire);
    else sophia_9p_local_end(&local);
    free(memory);
    return 0;
}
