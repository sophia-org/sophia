#define _GNU_SOURCE
#include "nine_p/ring.h"
#include "sophia_9p_local.h"
#if SOPHIA_CONTROL_RING
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static void packet(int sock, const unsigned char *data, size_t bytes, int file, size_t count)
{
    union { struct cmsghdr align; unsigned char b[CMSG_SPACE(2 * sizeof(int))]; } buf;
    struct msghdr msg = {0};
    int rights[2] = {file, file};
    struct iovec io = {(void *)data, bytes};
    msg.msg_iov = &io;
    msg.msg_iovlen = 1;
    if (count) {
        struct cmsghdr *h;
        memset(&buf, 0, sizeof buf);
        msg.msg_control = buf.b;
        msg.msg_controllen = CMSG_SPACE(count * sizeof(int));
        h = CMSG_FIRSTHDR(&msg);
        h->cmsg_level = SOL_SOCKET;
        h->cmsg_type = SCM_RIGHTS;
        h->cmsg_len = CMSG_LEN(count * sizeof(int));
        memcpy(CMSG_DATA(h), rights, count * sizeof(int));
    }
    assert(sendmsg(sock, &msg, MSG_DONTWAIT) == (ssize_t)bytes);
}

#ifdef SO_PEERPIDFD
static void discovery_output_budget(void)
{
    struct sophia_9p_client wire;
    struct sophia_9p_local local = {0};
    unsigned char storage[3 * 4096], bytes[128];
    unsigned char walk[22] = {22, 0, 0, 0, 111, 0, 0, 1};
    unsigned char open[24] = {24, 0, 0, 0, 13, 1};
    int stream[2], side[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, stream));
    assert(!socketpair(AF_UNIX, SOCK_SEQPACKET, 0, side));
    assert(!sophia_9p_init(&wire, stream[0], 4096, 1, 4, storage, sizeof storage));
    wire.phase = 2;
    assert(!sophia_9p_local_begin(&local, &wire, 1, side[0], 1));
    assert(!sophia_9p_local_service(&local, 4096, 2));
    assert(recv(stream[1], bytes, sizeof bytes, MSG_DONTWAIT) > 4 && bytes[4] == 110);
    assert(write(stream[1], walk, sizeof walk) == sizeof walk);
    assert(!sophia_9p_local_service(&local, 18, 3));
    assert(!sophia_9p_local_service(&local, 4, 4));
    /* The last four reply bytes allow only four outgoing bytes this turn. */
    assert(recv(stream[1], bytes, sizeof bytes, MSG_DONTWAIT) == 4 && bytes[0] == 15);
    assert(sophia_9p_wants_write(&wire));
    assert(write(stream[1], open, sizeof open) == sizeof open);
    assert(!sophia_9p_local_service(&local, 4096, 5));
    /* Finishing Tlopen spent the output pass. Tread must remain queued. */
    assert(recv(stream[1], bytes, sizeof bytes, MSG_DONTWAIT) == 11 && bytes[0] == 12);
    assert(sophia_9p_wants_write(&wire));
    sophia_9p_local_end(&local);
    close(stream[0]);
    close(stream[1]);
    close(side[1]);
}

static void replaced_side_before_offer(const unsigned char *prepare)
{
    struct sophia_9p_client wire;
    struct sophia_9p_local local = {0};
    unsigned char storage[3 * 4096];
    unsigned char walk[22] = {22, 0, 0, 0, 111, 0, 0, 1};
    unsigned char open[24] = {24, 0, 0, 0, 13, 1};
    unsigned char read[83] = {83, 0, 0, 0, 117, 2, 0, 72};
    int stream[2], side[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, stream));
    assert(!socketpair(AF_UNIX, SOCK_SEQPACKET, 0, side));
    assert(!sophia_9p_init(&wire, stream[0], 4096, 1, 4, storage, sizeof storage));
    wire.phase = 2; /* The fixture starts after ordinary version negotiation. */
    assert(!sophia_9p_local_begin(&local, &wire, 1, side[0], 1));
    assert(write(stream[1], walk, sizeof walk) == sizeof walk);
    assert(!sophia_9p_local_service(&local, 4096, 2));
    assert(write(stream[1], open, sizeof open) == sizeof open);
    assert(!sophia_9p_local_service(&local, 4096, 3));
    assert(dup2(stream[0], side[0]) == side[0]);
    memcpy(read + 11, prepare, 72);
    assert(write(stream[1], read, sizeof read) == sizeof read);
    assert(sophia_9p_local_service(&local, 4096, 4) == SOPHIA_9P_INVALID);
    assert(!local.wire && !local.queues.writer);
    close(stream[0]);
    close(stream[1]);
    close(side[1]);
}
#endif

int main(void)
{
    struct sophia_9p_ring a = {0}, b = {0};
    int x = p9_ring_create(&a), y = p9_ring_create(&b), side[2];
    unsigned char vectors[3][72], bad[73] = {0};
    FILE *data = fopen("spec/transport-v1.txt", "r");
    size_t i, j;
    char comment[256];
    assert(data && fgets(comment, sizeof comment, data));
    for (i = 0; i < 3; i++) {
        char name[5];
        unsigned count;
        assert(fscanf(data, " %4s %u", name, &count) == 2 && count == (i != 0));
        for (j = 0; j < 72; j++)
            assert(fscanf(data, "%2hhx", &vectors[i][j]) == 1);
        assert(!memcmp(vectors[i] + 4, name, 4));
        assert(!memcmp(vectors[i] + 8, vectors[0] + 8, 64));
    }
    fclose(data);
#ifdef SO_PEERPIDFD
    discovery_output_budget();
    replaced_side_before_offer(vectors[0]);
#endif
    assert(x >= 0 && y >= 0 && !socketpair(AF_UNIX, SOCK_SEQPACKET, 0, side));
    for (i = 0; i < 72; i++) {
        memcpy(bad, vectors[2], 72);
        bad[i] ^= 1;
        packet(side[0], bad, 72, y, 1);
        assert(p9_ring_ready(side[1], vectors[2], 72, x, &a) < 0);
        packet(side[0], vectors[2], i, y, 1);
        assert(p9_ring_ready(side[1], vectors[2], 72, x, &a) < 0);
    }
    memcpy(bad, vectors[2], 72);
    packet(side[0], bad, 73, y, 1);
    assert(p9_ring_ready(side[1], vectors[2], 72, x, &a) < 0);
    for (i = 0; i < 3; i++) {
        packet(side[0], vectors[2], 72, i == 1 ? x : y, i);
        assert(p9_ring_ready(side[1], vectors[2], 72, x, &a) < 0);
    }
    packet(side[0], vectors[2], 72, y, 1);
    assert(p9_ring_ready(side[1], vectors[2], 72, x, &a) == 1);
    close(side[0]);
    close(side[1]);
    close(x);
    close(y);
    p9_ring_close(&a);
    p9_ring_close(&b);
    return 0;
}
#else
int main(void) { return 0; }
#endif
